use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "gossnabd",
    author = "Lumen Pink",
    version,
    about = "Gossnab Daemon - Servidor HTTP REST e OpenAPI do Órgão Central de Abastecimento"
)]
pub struct DaemonCli {
    /// Porta TCP para escuta HTTP (padrão: 8080 ou GOSSNAB_PORT)
    #[arg(short, long, env = "GOSSNAB_PORT", default_value_t = 8080)]
    pub port: u16,

    /// Endereço de bind IP (padrão: 0.0.0.0 ou GOSSNAB_HOST)
    #[arg(short = 'H', long, env = "GOSSNAB_HOST", default_value = "0.0.0.0")]
    pub host: String,

    #[command(subcommand)]
    pub command: Option<DaemonCommands>,
}

#[derive(Subcommand, Debug)]
pub enum DaemonCommands {
    /// Exporta o esquema da API OpenAPI 3.1
    Openapi,
}

pub async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = DaemonCli::parse();

    match cli.command {
        Some(DaemonCommands::Openapi) => {
            println!("{}", crate::openapi_yaml()?);
        }
        None => {
            let addr = format!("{}:{}", cli.host, cli.port);
            println!(
                "★ [GOSSNABD] Servidor HTTP REST iniciando em http://{}",
                addr
            );
            let listener = tokio::net::TcpListener::bind(&addr).await?;
            // Autenticação segmentada (Ticket #83): configuração
            // parcial é erro fatal (ERR_AUTH_CONFIG); nenhuma variável
            // mantém o comportamento histórico, com aviso ruidoso.
            let auth = crate::auth::AuthConfig::from_env()
                .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            if auth.armed {
                println!("★ [GOSSNABD] Autenticação de entrada segmentada ARMADA");
            } else {
                eprintln!(
                    "★ [GOSSNABD] AVISO: autenticação de entrada DESARMADA \
                     (nenhuma variável GOSSNAB_*_SECRET/GOSSNAB_SERVICE_TOKENS definida)"
                );
            }
            let state = std::sync::Arc::new(crate::models::AppState {
                auth,
                db: crate::db::Database::open(&crate::db::default_db_path())
                    .ok()
                    .map(std::sync::Arc::new),
                // Ticket #85: notificador montado do ambiente
                // (canais ntfy/Telegram; sem config, fica desligado).
                notifier: std::sync::Arc::new(crate::notifications::Notifier::from_env()),
                ..Default::default()
            });

            // Flush das notificações (Ticket #85): libera os pushes
            // retidos pela janela de silêncio e o resumo agregado de
            // sucessos, uma vez por minuto.
            let flush_state = std::sync::Arc::clone(&state);
            tokio::spawn(async move {
                let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(60));
                interval.tick().await;
                loop {
                    interval.tick().await;
                    let notifier = std::sync::Arc::clone(&flush_state.notifier);
                    let _ = tokio::task::spawn_blocking(move || {
                        let now = chrono::Utc::now().timestamp();
                        for (kind, result) in notifier.flush(now) {
                            if let Err(e) = result {
                                eprintln!(
                                    "★ [NOTIFICAÇÕES] falha ao notificar via {:?}: {}",
                                    kind, e
                                );
                            }
                        }
                    })
                    .await;
                }
            });

            // Inicia tarefa periódica de convergência eventual em segundo plano (padrão: 60 minutos)
            let conv_state = std::sync::Arc::clone(&state);
            let interval_secs: u64 = std::env::var("GOSSNAB_CONVERGENCE_INTERVAL_SECS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(3600);
            tokio::spawn(async move {
                let mut interval =
                    tokio::time::interval(tokio::time::Duration::from_secs(interval_secs));
                // O primeiro tick é imediato; aguarda o primeiro ciclo antes de varrer
                interval.tick().await;
                loop {
                    interval.tick().await;
                    eprintln!(
                        "★ [CONVERGÊNCIA] Executando ciclo de convergência eventual com a forja..."
                    );
                    match crate::convergence::reconcile_forge_packages(
                        &conv_state,
                        "gambi.2lp.in",
                        "lumen",
                    ) {
                        Ok(rep) => {
                            if rep.dispatches_enqueued > 0 {
                                eprintln!(
                                    "★ [CONVERGÊNCIA] Reconciliação concluída: {} pacotes escaneados, {} dispatches enfileirados",
                                    rep.packages_scanned, rep.dispatches_enqueued
                                );
                            }
                        }
                        Err(e) => eprintln!("★ [CONVERGÊNCIA] Erro ao reconciliar pacotes: {}", e),
                    }
                }
            });

            // Reconciliação de CI com orçamento de carga (Ticket #79):
            // sem rajada no boot — o estado vem dos webhooks (#78) e o
            // primeiro tique só roda após o intervalo inicial, diluído.
            let ci_state = std::sync::Arc::clone(&state);
            tokio::spawn(async move {
                let budget = crate::ci_reconcile::ReconcileBudget::from_env();
                let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(60));
                interval.tick().await;
                loop {
                    interval.tick().await;
                    let s = std::sync::Arc::clone(&ci_state);
                    let b = budget.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        crate::ci_reconcile::run_reconciliation_tick(&s, &b)
                    })
                    .await;
                }
            });

            // Reconciliação do GitHub (Ticket #94): webhook perdido do
            // check_suite é recuperado por polling lento (600 s) das
            // check suites dos repos catalogados — mesma decisão e
            // mesma idempotência do webhook; polling só reconcilia.
            let gh_state = std::sync::Arc::clone(&state);
            tokio::spawn(async move {
                let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(600));
                interval.tick().await;
                loop {
                    interval.tick().await;
                    let s = std::sync::Arc::clone(&gh_state);
                    let _ = tokio::task::spawn_blocking(move || {
                        crate::github_webhook::run_github_reconcile_tick(&s)
                    })
                    .await;
                }
            });

            // Reaper de órfãos (Ticket #81): na subida, todo dispatch
            // pending/running é órfão por definição; depois, recolhimento
            // periódico por idade máxima configurável.
            let reaped = crate::reap_orphan_dispatches(&state, None);
            if reaped > 0 {
                eprintln!(
                    "★ [REAPER] boot: {} dispatch(es) órfão(s) recolhido(s)",
                    reaped
                );
            }
            let reap_state = std::sync::Arc::clone(&state);
            tokio::spawn(async move {
                let max_age_secs: u64 = std::env::var("GOSSNAB_ORPHAN_MAX_AGE_SECS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1800);
                let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(300));
                interval.tick().await;
                loop {
                    interval.tick().await;
                    crate::reap_orphan_dispatches(
                        &reap_state,
                        Some(std::time::Duration::from_secs(max_age_secs)),
                    );
                }
            });

            axum::serve(listener, crate::app_router_with_state(state)).await?;
        }
    }

    Ok(())
}
