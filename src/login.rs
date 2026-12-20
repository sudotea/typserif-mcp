use std::io::{self, BufRead, Write};
use std::time::Duration;

use anyhow::{bail, Context};
use url::Url;

use crate::api::http_client;
use crate::connection::{connect_page, exchange};
use crate::saved_login::{self, SavedLogin};
use crate::sign_in::clients::is_this_computer;
use crate::terminal::Terminal;

const TIMEOUT: Duration = Duration::from_secs(30);
const CLIENT_GUIDE: &str = "https://sudotea.github.io/Typserif/guide/mcp/";

fn ask(question: &str) -> anyhow::Result<String> {
    print!("{question}");
    io::stdout().flush()?;
    let mut answer = String::new();
    if io::stdin().lock().read_line(&mut answer)? == 0 {
        bail!("Nothing was entered");
    }
    Ok(answer.trim().to_string())
}

fn usual_scheme(address: &str) -> &'static str {
    let is_local = Url::parse(&format!("http://{address}")).is_ok_and(|url| is_this_computer(&url));
    if is_local { "http" } else { "https" }
}

fn server_address(entered: &str) -> anyhow::Result<Url> {
    let entered = entered.trim();
    let complete = if entered.contains("://") { entered.to_string() } else { format!("{}://{entered}", usual_scheme(entered)) };
    let mut url = Url::parse(&complete).context("This is not a valid address")?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        bail!("The address must start with https:// or http://");
    }
    let has_login = !url.username().is_empty() || url.password().is_some();
    if has_login {
        bail!("Leave the user name and password out of the address");
    }
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

pub async fn log_in(address: Option<String>) -> anyhow::Result<()> {
    let terminal = Terminal::detect();
    terminal.banner("Connect your AI apps to Typserif");
    let entered = match address.or_else(|| std::env::var("TYPSERIF_URL").ok().filter(|url| !url.trim().is_empty())) {
        Some(address) => address,
        None => ask("\n  Address of your Typserif server: ")?,
    };
    let server = server_address(&entered)?;
    let folder = saved_login::folder()?;
    let replaced = SavedLogin::load(&folder).ok().flatten();
    if server.scheme() == "http" && !is_this_computer(&server) {
        terminal.warning(&format!("{server} does not use HTTPS, so others on the network could read your key."));
        if !ask("     Continue anyway? [y/N] ")?.eq_ignore_ascii_case("y") {
            bail!("Stopped. Nothing was saved.");
        }
    }

    terminal.step(1, "Open this page and choose what the agent may do");
    println!("     {}", terminal.accent(connect_page(&server)?.as_str()));
    terminal.step(2, "Enter the code from that page");
    let code = ask("     Code: ")?;
    let connection = exchange(&http_client(TIMEOUT)?, &server, &code).await.map_err(|problem| anyhow::anyhow!(problem.message))?;

    let saved = SavedLogin { url: server, key: connection.key, name: connection.name, username: connection.username, expires_at: connection.expires_at };
    let path = saved.save(&folder)?;
    terminal.success(&format!("Connected as {}", saved.username));
    terminal.detail("Permissions", &connection.scopes.join(", "));
    if let Some(expires_at) = &saved.expires_at {
        terminal.detail("Access ends", &format!("{} (UTC)", expires_at.get(..10).unwrap_or(expires_at)));
    }
    terminal.detail("Key saved in", &path.display().to_string());
    terminal.detail("", &terminal.dim("Only your user account can read it."));
    if let Some(replaced) = replaced {
        terminal.warning(&format!("This replaces \"{}\". Delete that key in Typserif under Settings, API Keys if you no longer need it.", replaced.name));
    }

    println!("\n  {}", terminal.bold("Add it to your AI app"));
    terminal.detail("Claude Code", "claude mcp add --scope user typserif -- typserif-mcp");
    terminal.detail("Other apps", "Add an MCP server with the command typserif-mcp");
    terminal.detail("Guide", CLIENT_GUIDE);
    println!();
    Ok(())
}

pub fn log_out() -> anyhow::Result<()> {
    let folder = saved_login::folder()?;
    let name = SavedLogin::load(&folder).ok().flatten().map(|saved| saved.name);
    if !SavedLogin::remove(&folder)? {
        println!("There is no saved login.");
        return Ok(());
    }
    let key = name.map(|name| format!("\"{name}\"")).unwrap_or_else(|| "the key".to_string());
    println!("The saved login was removed from this computer.\nAlso delete {key} in Typserif under Settings, API Keys, so it stops working everywhere.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_completed_and_cleaned() {
        assert_eq!(server_address(" typst.example.com ").unwrap().as_str(), "https://typst.example.com/");
        assert_eq!(server_address("localhost:3000").unwrap().as_str(), "http://localhost:3000/");
        assert_eq!(server_address("127.0.0.1:3000").unwrap().as_str(), "http://127.0.0.1:3000/");
        assert_eq!(server_address("https://localhost:3000").unwrap().as_str(), "https://localhost:3000/");
        assert_eq!(connect_page(&server_address("https://example.com/typst/?a=b#c").unwrap()).unwrap().as_str(), "https://example.com/typst/connect");
        assert!(server_address("ftp://example.com").is_err() && server_address("https://me:secret@example.com").is_err() && server_address("").is_err());
    }

    #[test]
    fn only_this_computer_is_trusted_without_https() {
        let is_local = |address: &str| is_this_computer(&Url::parse(address).unwrap());
        assert!(is_local("http://localhost:3000") && is_local("http://127.0.0.1") && is_local("http://[::1]:3000"));
        assert!(!is_local("http://192.168.1.5") && !is_local("http://localhost.example.com"));
    }
}
