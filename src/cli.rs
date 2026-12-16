use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "gossnab",
    author = "Lumen Pink",
    version,
    about = "Gossnab - Órgão Central de Abastecimento, Catálogo SSOT e Gestor de Forjas"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// URL do servidor remoto do Gossnab
    #[arg(long, global = true, env = "GOSSNAB_URL")]
    pub server: Option<String>,

    /// Diretório de trabalho base
    #[arg(short = 'C', long, global = true)]
    pub dir: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Visualização da configuração do cliente e teste de resolução
    Config(ConfigArgs),

    /// Gestão de tickets e issues diretamente na forja remota
    Ticket(TicketArgs),

    /// Triagem inteligente de demandas e divisão de épicos/tickets via IA
    #[command(alias = "triage")]
    Divan(DivanArgs),

    /// Gerenciamento do catálogo do ecossistema e repositórios locais
    #[command(alias = "repo")]
    Catalog(CatalogArgs),

    /// Operações em lote em múltiplos repositórios do catálogo
    Batch(BatchArgs),

    /// Gerenciamento de webhooks e integração contínua de repositórios
    Hook(HookArgs),

    /// Gestão de forjas remotas (detecção, issues e pull requests)
    #[command(alias = "forges")]
    Forge(ForgeArgs),

    /// Provisiona um novo repositório padronizado sob a norma GOST
    #[command(alias = "init")]
    New(NewArgs),

    /// Despachos do servidor: lista filtrável ou detalhe com log (token de serviço, ticket #84)
    Dispatches(DispatchesArgs),

    /// Fila de jobs ativos no servidor (token de serviço, ticket #84)
    Queue(QueueArgs),

    /// Últimos runs de CI conhecidos pelo servidor (token de serviço, ticket #84)
    Ci(CiArgs),
}

#[derive(Args, Debug, Clone, Default)]
pub struct DispatchesArgs {
    /// Id de um despacho específico (detalhe completo, com log)
    pub id: Option<String>,

    /// Filtro parcial pelo nome do app
    #[arg(long)]
    pub app: Option<String>,

    /// Filtro por status (pending, running, success, failed)
    #[arg(long)]
    pub status: Option<String>,

    /// Limite de registros na listagem
    #[arg(long)]
    pub limit: Option<usize>,
}

#[derive(Args, Debug, Clone, Default)]
pub struct QueueArgs {}

#[derive(Args, Debug, Clone, Default)]
pub struct CiArgs {}

#[derive(Args, Debug, Clone, Default)]
pub struct ConfigArgs {}

#[derive(Args, Debug, Clone)]
pub struct NewArgs {
    /// Nome do repositório/projeto
    pub name: String,

    /// Linguagem do projeto (rust, python, ts, shell, generic)
    #[arg(short = 'l', long, default_value = "rust")]
    pub lang: String,

    /// Licença SPDX (GPL-3.0, AGPL-3.0, Apache-2.0, CC-BY-SA-4.0, MIT)
    #[arg(long, default_value = "GPL-3.0")]
    pub license: String,

    /// Diretório de destino
    #[arg(short = 'd', long)]
    pub dir: Option<PathBuf>,

    /// Descrição curta do projeto
    #[arg(long)]
    pub desc: Option<String>,

    /// Perfil normativo GOST (ex: lilya, kollontai ou URL base)
    #[arg(long)]
    pub profile: Option<String>,

    /// Versão do perfil normativo (padrão: 2.3.0)
    #[arg(long = "profile-version")]
    pub profile_version: Option<String>,

    /// Tipo de site/aplicação no metadata.json (app, library, service, doc)
    #[arg(long = "site-type")]
    pub site_type: Option<String>,

    /// Proprietária na forja primária (padrão: lumen)
    #[arg(long)]
    pub owner: Option<String>,

    /// Não executar 'cccp gost assemble' após criar o repositório
    #[arg(long = "no-assemble", default_value_t = false)]
    pub no_assemble: bool,

    /// Não instalar hooks Git via 'cccp hook --install'
    #[arg(long = "no-hooks", default_value_t = false)]
    pub no_hooks: bool,

    /// Forja do Dia Zero (host, ex.: gambi.2lp.in) — obrigatória; o gn new verifica nela o ticket de inauguração antes de qualquer ação (perguntada no terminal se ausente)
    #[arg(long)]
    pub forge: Option<String>,

    /// Número do ticket de inauguração na forja (padrão: 1)
    #[arg(long = "genesis-ticket", default_value_t = 1)]
    pub genesis_ticket: u64,

    /// Legado: o rito do Dia Zero é o comportamento padrão do gn new (não cria repo nem ticket; verifica os existentes)
    #[arg(long, default_value_t = false)]
    pub remote: bool,

    /// Legado, sem efeito: a visibilidade do repo é definida quando a operadora o cria na forja
    #[arg(long, default_value_t = false)]
    pub private: bool,
}

#[derive(Args, Debug, Clone, Default)]
pub struct CatalogArgs {
    #[command(subcommand)]
    pub action: Option<CatalogAction>,

    /// Caminho do arquivo de catálogo customizado
    #[arg(long)]
    pub catalog_file: Option<PathBuf>,
}

#[derive(Args, Debug, Clone, Default)]
pub struct CatalogListArgs {
    /// Filtrar apenas repositórios presentes no workspace local
    #[arg(short, long, default_value_t = false)]
    pub local: bool,

    /// Filtrar repositórios com alterações locais não commitadas
    #[arg(long, default_value_t = false, conflicts_with = "unpushed")]
    pub dirty: bool,

    /// Filtrar repositórios limpos com commits pendentes de envio
    #[arg(long, default_value_t = false, conflicts_with = "dirty")]
    pub unpushed: bool,

    /// Filtrar por status de CI (pass/success, fail/failure, pending/queued, none)
    #[arg(long)]
    pub ci: Option<String>,

    /// Filtrar repositórios com número mínimo de tickets abertos
    #[arg(short = 't', long = "tickets")]
    pub min_tickets: Option<usize>,

    /// Incluir repositórios espelho na listagem
    #[arg(long = "include-mirrors", default_value_t = false)]
    pub include_mirrors: bool,

    /// Ordenar por campo (name, tickets, status, ci)
    #[arg(long, default_value = "name")]
    pub sort: String,

    /// Inverter ordem de ordenação
    #[arg(short = 'r', long, default_value_t = false)]
    pub reverse: bool,
}

#[derive(Args, Debug, Clone, Default)]
pub struct CatalogTopArgs {
    /// Intervalo de atualização automática em segundos
    #[arg(short = 'i', long, default_value_t = 10)]
    pub interval: u64,

    /// Filtro inicial de CI (all, fail+pending, ok, fail, queued, none)
    #[arg(short = 'f', long)]
    pub filter: Option<String>,

    /// Ordenação inicial (status, name, tickets)
    #[arg(short = 's', long)]
    pub sort: Option<String>,
}

#[derive(Args, Debug, Clone)]
pub struct CatalogAliasArgs {
    #[command(subcommand)]
    pub action: Option<CatalogAliasAction>,

    /// Nome ou slug do repositório alvo (atalho direto)
    pub repo: Option<String>,

    /// Aliases a associar diretamente
    #[arg(num_args = 0..)]
    pub aliases: Vec<String>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum CatalogAliasAction {
    /// Adicionar aliases a um repositório
    #[command(alias = "set")]
    Add {
        repo: String,
        #[arg(required = true, num_args = 1..)]
        aliases: Vec<String>,
    },
    /// Remover aliases de um repositório
    #[command(alias = "rm")]
    Remove {
        repo: String,
        #[arg(required = true, num_args = 1..)]
        aliases: Vec<String>,
    },
    /// Listar aliases de um repositório ou de todo o catálogo
    #[command(alias = "ls")]
    List { repo: Option<String> },
}

#[derive(Subcommand, Debug, Clone)]
pub enum CatalogAction {
    /// Listar repositórios indexados no catálogo
    List(CatalogListArgs),

    /// Varrer diretório de trabalho e indexar repositórios git locais
    Scan {
        /// Diretório a varrer (padrão: workspace.root da configuração)
        path: Option<PathBuf>,
    },

    /// Adicionar repositório manualmente ao catálogo
    Add {
        /// URL remota, URN ou slug 'owner/repo'
        repo: String,

        /// Nome customizado para o repositório
        #[arg(short = 'n', long)]
        name: Option<String>,

        /// Descrição opcional
        #[arg(short = 'd', long)]
        description: Option<String>,

        /// Aliases iniciais separados por vírgula
        #[arg(short = 'a', long = "alias", value_delimiter = ',')]
        aliases: Vec<String>,
    },

    /// Remover repositório do catálogo (opcionalmente apagando diretório limpo)
    #[command(alias = "rm")]
    Remove {
        /// Nome, slug ou alias do repositório
        repo: String,

        /// Remover diretório local se o repositório estiver limpo
        #[arg(long = "delete-dir", default_value_t = false)]
        delete_dir: bool,
    },

    /// Gerenciar aliases de repositórios no catálogo
    Alias(CatalogAliasArgs),

    /// Atualizar contagem de tickets abertos a partir da forja remota
    #[command(alias = "sync-tickets", alias = "sync")]
    UpdateTickets {
        /// Repositórios específicos a atualizar
        #[arg(num_args = 0..)]
        repos: Vec<String>,

        /// Atualizar todos os repositórios do catálogo
        #[arg(short = 'a', long, default_value_t = false)]
        all: bool,
    },

    /// Monitor interativo de CI e status de repositórios em tempo real
    #[command(alias = "monitor")]
    Top(CatalogTopArgs),
}

#[derive(Args, Debug, Clone)]
pub struct BatchArgs {
    #[command(subcommand)]
    pub action: BatchAction,

    /// Caminho do arquivo de catálogo customizado
    #[arg(long)]
    pub catalog_file: Option<PathBuf>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum BatchAction {
    /// Dispara git push para todos os repositórios limpos com commits locais à frente
    Push,
}

#[derive(Args, Debug, Clone)]
pub struct HookArgs {
    #[command(subcommand)]
    pub action: HookAction,
}

#[derive(Subcommand, Debug, Clone)]
pub enum HookAction {
    /// Registra webhook na forja remota e na SSOT central
    Register {
        /// Repositório alvo (nome da pasta, slug 'owner/repo' ou URN 'forge:owner/repo'). Padrão: diretório corrente
        repo: Option<String>,

        /// URL customizada do endpoint de webhook (padrão: <server_url>/api/v1/webhooks/<forja>)
        #[arg(long)]
        target_url: Option<String>,
    },
}

#[derive(Args, Debug, Clone)]
pub struct ForgeArgs {
    #[command(subcommand)]
    pub action: Option<ForgeAction>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum ForgeAction {
    /// Detectar forja remota e exibir metadados de conexão
    Detect,

    /// Listar issues remotas do repositório
    Issues {
        /// Estado das issues (open, closed, all)
        #[arg(short, long, default_value = "open")]
        state: String,

        /// Limite máximo de issues
        #[arg(short, long, default_value_t = 30)]
        limit: usize,
    },

    /// Listar pull requests remotos do repositório
    Prs {
        /// Estado dos PRs (open, closed, all)
        #[arg(short, long, default_value = "open")]
        state: String,

        /// Limite máximo de PRs
        #[arg(short, long, default_value_t = 30)]
        limit: usize,
    },
}

#[derive(Args, Debug, Clone, Default)]
pub struct DivanArgs {
    /// Repositório alvo ou descrição da demanda
    pub target: Option<String>,

    /// Descrição da demanda quando o repositório foi informado no primeiro argumento
    #[arg(num_args = 0..)]
    pub prompt: Vec<String>,

    /// Repositório alvo explícito ('cccp', 'lumen/cccp' ou URL da forja)
    #[arg(short = 'r', long = "repo")]
    pub repo: Option<String>,

    /// Provedor de IA ('gemini', 'ollama' ou 'local')
    #[arg(short = 'p', long = "provider")]
    pub provider: Option<String>,

    /// Atalho para usar Ollama local (-o, --ollama, --po)
    #[arg(short = 'o', long = "ollama", visible_alias = "po")]
    pub ollama: bool,

    /// Atalho para usar servidor local OpenAI-compatible (-l, --local, --pl)
    #[arg(short = 'l', long = "local", visible_alias = "pl")]
    pub local: bool,

    /// Atalho para usar Google Gemini (-g, --gemini, --pg)
    #[arg(short = 'g', long = "gemini", visible_alias = "pg")]
    pub gemini: bool,

    /// Modelo específico a utilizar
    #[arg(short = 'm', long = "model")]
    pub model: Option<String>,

    /// URL base do servidor de IA local/Ollama
    #[arg(long = "host")]
    pub host: Option<String>,

    /// Temperatura de geração
    #[arg(long = "temperature")]
    pub temperature: Option<f32>,

    /// Ignorar decomposição via IA e criar ticket único diretamente
    #[arg(long = "direct", alias = "no-llm", default_value_t = false)]
    pub direct: bool,

    /// Pré-visualizar resultado sem publicar na forja
    #[arg(long = "dry-run", default_value_t = false)]
    pub dry_run: bool,

    /// Número do ticket para comentar diretamente
    #[arg(short = 'c', long = "comment")]
    pub comment: Option<u64>,

    /// Publica automaticamente os tickets triados sem confirmação interativa
    #[arg(long, default_value_t = false)]
    pub create: bool,
}

impl DivanArgs {
    pub fn resolve_repo_and_prompt(&self) -> (Option<String>, Option<String>) {
        let rest = self
            .prompt
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let rest_opt = if rest.is_empty() { None } else { Some(rest) };

        if let Some(ref r) = self.repo {
            let prompt = match (&self.target, rest_opt) {
                (Some(t), Some(p)) => Some(format!("{} {}", t.trim(), p)),
                (Some(t), None) => Some(t.trim().to_string()),
                (None, Some(p)) => Some(p),
                (None, None) => None,
            };
            (Some(r.trim().to_string()), prompt)
        } else {
            match (&self.target, rest_opt) {
                (Some(t), Some(p)) => {
                    let trimmed = t.trim();
                    if trimmed.contains(' ')
                        || (self.prompt.len() > 1
                            && !trimmed.contains('/')
                            && !trimmed.contains(':'))
                    {
                        (None, Some(format!("{} {}", trimmed, p)))
                    } else {
                        (Some(trimmed.to_string()), Some(p))
                    }
                }
                (Some(t), None) => {
                    let trimmed = t.trim();
                    if trimmed.contains(' ') {
                        (None, Some(trimmed.to_string()))
                    } else {
                        (Some(trimmed.to_string()), None)
                    }
                }
                (None, Some(p)) => (None, Some(p)),
                (None, None) => (None, None),
            }
        }
    }
}

#[derive(Args, Debug, Clone)]
pub struct TicketArgs {
    #[command(subcommand)]
    pub action: Option<TicketAction>,

    /// Listar tickets abertos (atalho caso nenhuma ação seja passada)
    #[arg(short, long, default_value = "open")]
    pub state: String,

    /// Limite máximo de tickets
    #[arg(short, long, default_value_t = 30)]
    pub limit: usize,
}

#[derive(Subcommand, Debug, Clone)]
pub enum TicketAction {
    /// Listar tickets na forja
    List {
        /// Estado dos tickets (open, closed, all)
        #[arg(short, long, default_value = "open")]
        state: String,

        /// Limite de tickets
        #[arg(short, long, default_value_t = 30)]
        limit: usize,
    },

    /// Criar novo ticket na forja
    Create {
        /// Título do ticket
        #[arg(short, long)]
        title: String,

        /// Descrição / corpo do ticket
        #[arg(short, long, default_value = "")]
        body: String,

        /// Labels associadas (separadas por vírgula)
        #[arg(short, long, value_delimiter = ',')]
        labels: Vec<String>,
    },

    /// Fechar um ou mais tickets existentes na forja
    Close {
        /// Números dos tickets a fechar
        #[arg(required = true, num_args = 1..)]
        numbers: Vec<u64>,

        /// Comentário de encerramento opcional
        #[arg(short, long)]
        comment: Option<String>,
    },

    /// Adicionar comentário em um ticket
    Comment {
        /// Número do ticket
        number: u64,

        /// Texto do comentário
        body: String,
    },

    /// Sincronizar tickets para .antigravity/tickets.md
    Sync {
        /// Caminho do arquivo de destino
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Limite de tickets
        #[arg(short, long, default_value_t = 30)]
        limit: usize,
    },
}

/// Parâmetro obrigatório do Dia Zero (gossnab#92): usa o valor dado;
/// se ausente e o stdin é um terminal, pergunta; se ausente fora do
/// terminal, falha nomeando o parâmetro — nunca inventa um default
/// para forja ou perfil.
fn prompt_mandatory(value: Option<String>, flag: &str, prompt: &str) -> Result<String, String> {
    use std::io::{IsTerminal, Write};
    if let Some(v) = value {
        let v = v.trim().to_string();
        if !v.is_empty() {
            return Ok(v);
        }
    }
    if !std::io::stdin().is_terminal() {
        return Err(format!(
            "parâmetro obrigatório {} ausente e stdin não é um terminal — informe {} explicitamente",
            flag, flag
        ));
    }
    print!("{}", prompt);
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|e| format!("falha ao ler {} do terminal: {}", flag, e))?;
    let v = line.trim().to_string();
    if v.is_empty() {
        return Err(format!("parâmetro obrigatório {} não pode ser vazio", flag));
    }
    Ok(v)
}

pub async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let root = cli
        .dir
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    match cli.command {
        Some(Commands::Ticket(ticket_args)) => match ticket_args.action {
            Some(TicketAction::List { state, limit }) => {
                if let Err(e) = crate::tickets::cmd_ticket_list(&root, &state, limit) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(TicketAction::Create {
                title,
                body,
                labels,
            }) => {
                if let Err(e) = crate::tickets::cmd_ticket_create(&root, &title, &body, &labels) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(TicketAction::Close { numbers, comment }) => {
                if let Err(e) =
                    crate::tickets::cmd_ticket_close_batch(&root, &numbers, comment.as_deref())
                {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(TicketAction::Comment { number, body }) => {
                if let Err(e) = crate::tickets::cmd_ticket_comment(&root, number, &body) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(TicketAction::Sync { output, limit }) => {
                if let Err(e) = crate::tickets::cmd_ticket_sync(&root, output.as_deref(), limit) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            None => {
                if let Err(e) =
                    crate::tickets::cmd_ticket_list(&root, &ticket_args.state, ticket_args.limit)
                {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
        },
        Some(Commands::Divan(divan_args)) => {
            let (repo, prompt) = divan_args.resolve_repo_and_prompt();
            let provider = if divan_args.local {
                Some(crate::ai::AiProvider::Local)
            } else if divan_args.ollama {
                Some(crate::ai::AiProvider::Ollama)
            } else if divan_args.gemini {
                Some(crate::ai::AiProvider::Gemini)
            } else if let Some(ref p) = divan_args.provider {
                match p.parse::<crate::ai::AiProvider>() {
                    Ok(parsed) => Some(parsed),
                    Err(e) => {
                        eprintln!("Erro: {}", e);
                        std::process::exit(1);
                    }
                }
            } else {
                None
            };

            let req = crate::ai::DivanRequest {
                repo,
                prompt,
                provider,
                model: divan_args.model,
                host: divan_args.host,
                temperature: divan_args.temperature,
                direct: divan_args.direct,
                dry_run: divan_args.dry_run,
                comment_issue: divan_args.comment,
                create_on_forge: divan_args.create,
            };

            if let Err(e) = crate::ai::cmd_divan(&root, &req) {
                eprintln!("Erro no Divan: {}", e);
                std::process::exit(1);
            }
        }
        Some(Commands::Catalog(catalog_args)) => match catalog_args.action {
            Some(CatalogAction::List(list_args)) => {
                let filter = crate::catalog::CatalogListFilter {
                    local_only: list_args.local,
                    dirty: list_args.dirty,
                    unpushed: list_args.unpushed,
                    ci: list_args.ci,
                    min_tickets: list_args.min_tickets,
                    include_mirrors: list_args.include_mirrors,
                    sort: list_args.sort,
                    reverse: list_args.reverse,
                };
                if let Err(e) =
                    crate::catalog::cmd_catalog_list_filtered(cli.server.as_deref(), &filter)
                {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(CatalogAction::Scan { path }) => {
                let scan_path = path.map(|p| if p.is_relative() { root.join(p) } else { p });
                if let Err(e) =
                    crate::catalog::cmd_catalog_scan(scan_path.as_deref(), cli.server.as_deref())
                {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(CatalogAction::Add {
                repo,
                name,
                description,
                aliases,
            }) => {
                if let Err(e) = crate::catalog::cmd_catalog_add(
                    cli.server.as_deref(),
                    &repo,
                    name.as_deref(),
                    description.as_deref(),
                    &aliases,
                ) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(CatalogAction::Remove { repo, delete_dir }) => {
                if let Err(e) =
                    crate::catalog::cmd_catalog_remove(cli.server.as_deref(), &repo, delete_dir)
                {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(CatalogAction::Alias(alias_args)) => {
                let op = match alias_args.action {
                    Some(CatalogAliasAction::Add { repo, aliases }) => {
                        crate::catalog::CatalogAliasOp::Add { repo, aliases }
                    }
                    Some(CatalogAliasAction::Remove { repo, aliases }) => {
                        crate::catalog::CatalogAliasOp::Remove { repo, aliases }
                    }
                    Some(CatalogAliasAction::List { repo }) => {
                        crate::catalog::CatalogAliasOp::List { repo }
                    }
                    None => match (alias_args.repo, alias_args.aliases.is_empty()) {
                        (Some(repo), false) => crate::catalog::CatalogAliasOp::Add {
                            repo,
                            aliases: alias_args.aliases,
                        },
                        (repo, true) => crate::catalog::CatalogAliasOp::List { repo },
                        (None, false) => crate::catalog::CatalogAliasOp::List { repo: None },
                    },
                };
                if let Err(e) = crate::catalog::cmd_catalog_alias(cli.server.as_deref(), op) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(CatalogAction::UpdateTickets { repos, all }) => {
                if let Err(e) =
                    crate::catalog::cmd_catalog_update_tickets(cli.server.as_deref(), &repos, all)
                {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            Some(CatalogAction::Top(top_args)) => {
                if let Err(e) = crate::repo_top::run_catalog_top(
                    cli.server.as_deref(),
                    top_args.interval,
                    top_args.filter.as_deref(),
                    top_args.sort.as_deref(),
                ) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            None => {
                if let Err(e) = crate::catalog::cmd_catalog_list(cli.server.as_deref(), false) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
        },
        Some(Commands::Batch(_batch_args)) => {
            if let Err(e) = crate::catalog::cmd_batch_push() {
                eprintln!("Erro no batch push: {}", e);
                std::process::exit(1);
            }
        }
        Some(Commands::Hook(hook_args)) => match hook_args.action {
            HookAction::Register { repo, target_url } => {
                if let Err(e) = crate::hooks::cmd_hook_register(
                    &root,
                    repo.as_deref(),
                    target_url.as_deref(),
                    cli.server.as_deref(),
                ) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
        },
        Some(Commands::Config(_cfg_args)) => {
            match crate::config::resolve_server_url(cli.server.as_deref()) {
                Ok(url) => {
                    println!("{}", url);
                }
                Err(e) => {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
        }
        Some(Commands::Forge(forge_args)) => match forge_args.action.unwrap_or(ForgeAction::Detect)
        {
            ForgeAction::Detect => {
                if let Err(e) = crate::tickets::cmd_forge_detect(&root) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            ForgeAction::Issues { state, limit } => {
                if let Err(e) = crate::tickets::cmd_forge_issues(&root, &state, limit) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
            ForgeAction::Prs { state, limit } => {
                if let Err(e) = crate::tickets::cmd_forge_prs(&root, &state, limit) {
                    eprintln!("Erro: {}", e);
                    std::process::exit(1);
                }
            }
        },
        Some(Commands::New(new_args)) => {
            // Parâmetros obrigatórios do Dia Zero (gossnab#92): forja e
            // norma/perfil são perguntados no terminal quando ausentes.
            let forge = match prompt_mandatory(
                new_args.forge,
                "--forge",
                "Forja do Dia Zero (host, ex.: gambi.2lp.in): ",
            ) {
                Ok(v) => Some(v),
                Err(e) => {
                    eprintln!("Erro no provisionamento: {}", e);
                    std::process::exit(1);
                }
            };
            let profile = match prompt_mandatory(
                new_args.profile,
                "--profile",
                "Norma/perfil (ex.: lilya, kollontai ou URL base): ",
            ) {
                Ok(v) => Some(v),
                Err(e) => {
                    eprintln!("Erro no provisionamento: {}", e);
                    std::process::exit(1);
                }
            };
            let opts = crate::scaffold::ScaffoldOptions {
                name: new_args.name,
                lang: new_args.lang,
                license: new_args.license,
                target_dir: new_args.dir,
                profile_url: profile,
                profile_version: new_args.profile_version,
                desc: new_args.desc,
                site_type: new_args.site_type,
                owner: new_args.owner,
                run_assemble: !new_args.no_assemble,
                install_hooks: !new_args.no_hooks,
                remote: new_args.remote,
                private: new_args.private,
                server_url: cli.server.clone(),
                forge_host: forge,
                genesis_ticket: new_args.genesis_ticket,
            };
            if let Err(e) = crate::scaffold::cmd_new(&opts) {
                eprintln!("Erro no provisionamento: {}", e);
                std::process::exit(1);
            }
        }
        Some(Commands::Dispatches(args)) => {
            if let Err(e) = crate::server_reads::cmd_dispatches(
                cli.server.as_deref(),
                args.id.as_deref(),
                args.app.as_deref(),
                args.status.as_deref(),
                args.limit,
            ) {
                eprintln!("Erro: {}", e);
                std::process::exit(1);
            }
        }
        Some(Commands::Queue(_args)) => {
            if let Err(e) = crate::server_reads::cmd_queue(cli.server.as_deref()) {
                eprintln!("Erro: {}", e);
                std::process::exit(1);
            }
        }
        Some(Commands::Ci(_args)) => {
            if let Err(e) = crate::server_reads::cmd_ci(cli.server.as_deref()) {
                eprintln!("Erro: {}", e);
                std::process::exit(1);
            }
        }
        None => {
            use clap::CommandFactory;
            let _ = Cli::command().print_help();
            println!();
        }
    }

    Ok(())
}
