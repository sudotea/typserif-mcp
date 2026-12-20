mod api;
mod config;
mod connection;
mod http;
mod login;
mod problem;
mod saved_login;
mod scopes;
mod server;
mod sign_in;
mod terminal;
#[cfg(test)]
mod tests;
mod text;
mod tools;

use anyhow::{bail, Context};
use rmcp::ServiceExt;
use tracing_subscriber::EnvFilter;

use api::Api;
use config::{Config, Transport};
use server::TypserifServer;

const HELP: &str = "Lets AI agents work with Typserif.

  typserif-mcp                  Start the server
  typserif-mcp login [address]  Connect to a Typserif server with a code
  typserif-mcp logout           Remove the saved login
  typserif-mcp --version        Show the version";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] => start().await,
        ["login"] => login::log_in(None).await,
        ["login", address] => login::log_in(Some(address.to_string())).await,
        ["logout"] => login::log_out(),
        ["--version" | "-V"] => {
            println!("typserif-mcp {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["--help" | "-h" | "help"] => {
            println!("{HELP}");
            Ok(())
        }
        _ => bail!("Unknown command\n\n{HELP}"),
    }
}

async fn start() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "typserif_mcp=info,rmcp=warn".into()))
        .with_writer(std::io::stderr)
        .init();

    let config = Config::from_environment()?;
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
