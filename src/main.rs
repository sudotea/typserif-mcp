mod api;
mod command;
mod config;
mod connection;
mod http;
mod login;
mod problem;
mod profiles;
mod scopes;
mod server;
mod sign_in;
mod terminal;
#[cfg(test)]
mod tests;
mod text;
mod tools;

use anyhow::Context;
use rmcp::ServiceExt;
use tracing_subscriber::EnvFilter;

use api::Api;
use command::{Command, HELP};
use config::{Config, Transport};
use server::TypserifServer;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match Command::parse(std::env::args().skip(1))? {
        Command::Start { profile } => start(profile).await?,
        Command::LogIn { address, profile } => login::log_in(address, profile).await?,
        Command::LogOut { profile } => profiles::commands::log_out(profile)?,
        Command::ListProfiles => profiles::commands::list()?,
        Command::UseProfile { profile } => profiles::commands::switch_to(&profile)?,
        Command::ShowVersion => println!("typserif-mcp {}", env!("CARGO_PKG_VERSION")),
        Command::ShowHelp => println!("{HELP}"),
    }
    Ok(())
}

async fn start(profile: Option<String>) -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "typserif_mcp=info,rmcp=warn".into()))
        .with_writer(std::io::stderr)
        .init();

    let config = Config::from_environment(profile)?;
    let api = Api::new(&config)?;
    match config.transport.clone() {
        Transport::Stdio { credentials } => {
            let server = TypserifServer::new(api, config.scopes.clone(), Some(credentials));
            let running = server.serve(rmcp::transport::stdio()).await.context("The MCP connection could not be started")?;
            running.waiting().await?;
        }
        Transport::Http(options) => http::serve(TypserifServer::new(api, config.scopes.clone(), None), *options).await?,
    }
    Ok(())
}
