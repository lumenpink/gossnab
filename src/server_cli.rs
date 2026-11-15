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
            axum::serve(listener, crate::app_router()).await?;
        }
    }

    Ok(())
}
