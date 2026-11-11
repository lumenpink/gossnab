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

    /// Diretório de trabalho base
    #[arg(short = 'C', long, global = true)]
    pub dir: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Inicia o daemon e servidor HTTP/REST do Gossnab
    Serve(ServeArgs),

    /// Gestão de tickets e issues diretamente na forja remota
    Ticket(TicketArgs),

    /// Triagem inteligente de demandas e divisão de épicos/tickets via IA
    #[command(alias = "triage")]
    Divan(DivanArgs),

    /// Gerenciamento do catálogo do ecossistema e repositórios locais
    Catalog(CatalogArgs),

    /// Operações em lote em múltiplos repositórios do catálogo
    Batch(BatchArgs),

    /// Provisiona um novo repositório padronizado sob a norma GOST
    #[command(alias = "init")]
    New(NewArgs),

    /// Exporta o esquema da API OpenAPI 3.1
    Openapi,
}

#[derive(Args, Debug, Clone)]
pub struct NewArgs {
    /// Nome do repositório/projeto
    pub name: String,

    /// Linguagem do projeto (rust, python, ts, generic)
    #[arg(short = 'l', long, default_value = "rust")]
    pub lang: String,

    /// Licença SPDX (GPL-3.0, MIT, Apache-2.0)
    #[arg(long, default_value = "GPL-3.0")]
    pub license: String,

    /// Diretório de destino
    #[arg(short = 'd', long)]
    pub dir: Option<PathBuf>,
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
    List,

    /// Varrer diretório de trabalho e indexar repositórios git locais
    Scan {
        /// Diretório a varrer (padrão: .)
        #[arg(default_value = ".")]
        path: PathBuf,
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

#[derive(Args, Debug, Clone, Default)]
pub struct ServeArgs {
    /// Porta TCP para escuta HTTP (padrão: 8080 ou GOSSNAB_PORT)
    #[arg(short, long, env = "GOSSNAB_PORT", default_value_t = 8080)]
    pub port: u16,

    /// Endereço de bind IP (padrão: 0.0.0.0 ou GOSSNAB_HOST)
    #[arg(long, env = "GOSSNAB_HOST", default_value = "0.0.0.0")]
    pub host: String,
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

    /// Fechar ticket existente na forja
    Close {
        /// Número do ticket
        number: u64,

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
