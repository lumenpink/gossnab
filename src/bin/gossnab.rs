use clap::Parser;
use gossnab::cli::{BatchAction, CatalogAction, Cli, Commands, TicketAction};
use std::path::PathBuf;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let root = cli
        .dir
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    match cli.command {
        Some(Commands::Serve(serve_args)) => {
            let addr = format!("{}:{}", serve_args.host, serve_args.port);
            println!("★ [GOSSNAB] Servidor e Daemon iniciando em http://{}", addr);
            let listener = tokio::net::TcpListener::bind(&addr).await?;
            axum::serve(listener, gossnab::app_router()).await?;
        }
        Some(Commands::Ticket(ticket_args)) => match ticket_args.action {
            Some(TicketAction::List { state, limit }) => {
                if let Err(e) = gossnab::tickets::cmd_ticket_list(&root, &state, limit) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(TicketAction::Create {
                title,
                body,
                labels,
            }) => {
                if let Err(e) = gossnab::tickets::cmd_ticket_create(&root, &title, &body, &labels) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(TicketAction::Close { number, comment }) => {
                if let Err(e) =
                    gossnab::tickets::cmd_ticket_close(&root, number, comment.as_deref())
                {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(TicketAction::Comment { number, body }) => {
                if let Err(e) = gossnab::tickets::cmd_ticket_comment(&root, number, &body) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(TicketAction::Sync { output, limit }) => {
                if let Err(e) = gossnab::tickets::cmd_ticket_sync(&root, output.as_deref(), limit) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            None => {
                if let Err(e) =
                    gossnab::tickets::cmd_ticket_list(&root, &ticket_args.state, ticket_args.limit)
                {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
        },
        Some(Commands::Divan(divan_args)) => {
            let prompt = divan_args.prompt.join(" ");
            if prompt.trim().is_empty() {
                eprintln!("Erro: Forneça uma demanda ou descrição para triagem.");
                std::process::exit(1);
            }
            if let Err(e) = gossnab::ai::cmd_divan_triage(
                &root,
                &prompt,
                &divan_args.provider,
                divan_args.model.as_deref(),
                divan_args.create,
            ) {
                eprintln!("Erro na triagem inteligente: {}", e);
                std::process::exit(1);
            }
        }
        Some(Commands::Catalog(catalog_args)) => match catalog_args.action {
            Some(CatalogAction::List) | None => {
                if let Err(e) =
                    gossnab::catalog::cmd_catalog_list(catalog_args.catalog_file.as_deref())
                {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(CatalogAction::Scan { path }) => {
                let scan_path = if path.is_relative() {
                    root.join(path)
                } else {
                    path
                };
                if let Err(e) = gossnab::catalog::cmd_catalog_scan(
                    &scan_path,
                    catalog_args.catalog_file.as_deref(),
                ) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
        },
        Some(Commands::Batch(batch_args)) => match batch_args.action {
            BatchAction::Push => {
                if let Err(e) = gossnab::catalog::cmd_batch_push(batch_args.catalog_file.as_deref())
                {
                    eprintln!("Erro no batch push: {}", e);
                    std::process::exit(1);
                }
            }
        },
        Some(Commands::New(new_args)) => {
            let opts = gossnab::scaffold::ScaffoldOptions {
                name: new_args.name,
                lang: new_args.lang,
                license: new_args.license,
                target_dir: new_args.dir,
                profile_url: None,
            };
            if let Err(e) = gossnab::scaffold::cmd_new(&opts) {
                eprintln!("Erro no provisionamento: {}", e);
                std::process::exit(1);
            }
        }
        Some(Commands::Openapi) => {
            println!("{}", gossnab::openapi_yaml()?);
        }
        None => {
            // Comportamento padrão: inicia o daemon
            let addr = "0.0.0.0:8080";
            println!("★ [GOSSNAB] Servidor e Daemon iniciando em http://{}", addr);
            let listener = tokio::net::TcpListener::bind(addr).await?;
            axum::serve(listener, gossnab::app_router()).await?;
        }
    }

    Ok(())
}
