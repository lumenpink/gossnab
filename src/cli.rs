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
}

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

    /// Versão do perfil normativo (padrão: 2.2.0)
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

    /// Executar Protocolo do Dia Zero remoto (criar repo na Gambi, origin SSH, Ticket #1, catálogo e webhook)
    #[arg(long, default_value_t = false)]
    pub remote: bool,

    /// Criar repositório remoto como privado (usado com --remote)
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

#[derive(Subcommand, Debug, Clone)]
pub enum CatalogAction {
    /// Listar repositórios indexados no catálogo
    List {
        /// Filtrar apenas repositórios presentes no workspace local
        #[arg(short, long, default_value_t = false)]
        local: bool,
    },

    /// Varrer diretório de trabalho e indexar repositórios git locais
    Scan {
        /// Diretório a varrer (padrão: workspace.root da configuração)
        path: Option<PathBuf>,
    },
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

#[derive(Args, Debug, Clone)]
pub struct DivanArgs {
    /// Demanda ou descrição do problema a triar
    pub prompt: Vec<String>,

    /// Provedor de IA (gemini ou ollama)
    #[arg(short = 'p', long, default_value = "gemini")]
    pub provider: String,

    /// Modelo específico a utilizar
    #[arg(short = 'm', long)]
    pub model: Option<String>,

    /// Cria automaticamente os tickets triados na forja remota
    #[arg(long, default_value_t = false)]
    pub create: bool,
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
            let prompt = divan_args.prompt.join(" ");
            if prompt.trim().is_empty() {
                eprintln!("Erro: Forneça uma demanda ou descrição para triagem.");
                std::process::exit(1);
            }
            if let Err(e) = crate::ai::cmd_divan_triage(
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
            Some(CatalogAction::List { local }) => {
                if let Err(e) = crate::catalog::cmd_catalog_list(cli.server.as_deref(), local) {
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
            let opts = crate::scaffold::ScaffoldOptions {
                name: new_args.name,
                lang: new_args.lang,
                license: new_args.license,
                target_dir: new_args.dir,
                profile_url: new_args.profile,
                profile_version: new_args.profile_version,
                desc: new_args.desc,
                site_type: new_args.site_type,
                owner: new_args.owner,
                run_assemble: !new_args.no_assemble,
                install_hooks: !new_args.no_hooks,
                remote: new_args.remote,
                private: new_args.private,
                server_url: cli.server.clone(),
            };
            if let Err(e) = crate::scaffold::cmd_new(&opts) {
                eprintln!("Erro no provisionamento: {}", e);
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
