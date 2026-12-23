use std::io::{self, BufRead, Write};
use std::time::Duration;

use anyhow::{bail, Context};
use url::Url;

use crate::api::http_client;
use crate::connection::{connect_page, exchange};
use crate::profiles::{check_name, is_same_server, storage, Profiles, SavedLogin};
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

fn choose_server(address: Option<String>, profile: Option<&SavedLogin>) -> anyhow::Result<Url> {
    let from_environment = || std::env::var("TYPSERIF_URL").ok().filter(|url| !url.trim().is_empty());
    match address.or_else(|| profile.map(|login| login.url.to_string())).or_else(from_environment) {
        Some(address) => server_address(&address),
        None => server_address(&ask("\n  Address of your Typserif server: ")?),
    }
}

fn confirm_unsafe_server(terminal: &Terminal, server: &Url) -> anyhow::Result<()> {
    if server.scheme() == "https" || is_this_computer(server) {
        return Ok(());
    }
    terminal.warning(&format!("{server} does not use HTTPS, so others on the network could read your key."));
    if !ask("     Continue anyway? [y/N] ")?.eq_ignore_ascii_case("y") {
        bail!("Stopped. Nothing was saved.");
    }
    Ok(())
}

fn show_next_steps(terminal: &Terminal, profile_count: usize) {
    if profile_count > 1 {
        println!("\n  {}", terminal.bold("Switch between your profiles"));
        terminal.detail("Show all", "typserif-mcp profiles");
        terminal.detail("Switch", "typserif-mcp use <profile>");
        terminal.detail("", &terminal.dim("Restart your AI app after switching or logging in."));
    }
    println!("\n  {}", terminal.bold("Add it to your AI app"));
    terminal.detail("Claude Code", "claude mcp add --scope user typserif -- typserif-mcp");
    terminal.detail("Other apps", "Add an MCP server with the command typserif-mcp");
    terminal.detail("Guide", CLIENT_GUIDE);
    println!();
}

pub async fn log_in(address: Option<String>, profile: Option<String>) -> anyhow::Result<()> {
    if let Some(name) = &profile {
        check_name(name)?;
    }
    let terminal = Terminal::detect();
    terminal.banner("Connect your AI apps to Typserif");
    let folder = storage::folder()?;
    let known = Profiles::load(&folder)?;
    let server = choose_server(address, profile.as_deref().and_then(|name| known.get(name)))?;
    let profile = profile.unwrap_or_else(|| known.name_for(&server));
    if let Some(existing) = known.get(&profile).filter(|login| !is_same_server(&login.url, &server)) {
        bail!("The profile {profile} is for {}. Choose another name with --profile, or remove it first with typserif-mcp logout {profile}.", existing.url);
    }
    confirm_unsafe_server(&terminal, &server)?;

    terminal.step(1, "Open this page and choose what the agent may do");
    println!("     {}", terminal.accent(connect_page(&server)?.as_str()));
    terminal.step(2, "Enter the code from that page");
    let code = ask("     Code: ")?;
    let connection = exchange(&http_client(TIMEOUT)?, &server, &code).await.map_err(|problem| anyhow::anyhow!(problem.message))?;

    let login = SavedLogin { url: server, key: connection.key, name: connection.name, username: connection.username, expires_at: connection.expires_at };
    let mut profiles = Profiles::load(&folder)?;
    let replaced = profiles.add(&profile, login.clone());
    let path = profiles.save(&folder)?;
    terminal.success(&format!("Connected as {}", login.username));
    terminal.detail("Profile", &format!("{profile} (now in use)"));
    terminal.detail("Permissions", &connection.scopes.join(", "));
    if let Some(last_day) = login.last_day() {
        terminal.detail("Access ends", &format!("{last_day} (UTC)"));
    }
    terminal.detail("Key saved in", &path.display().to_string());
    terminal.detail("", &terminal.dim("Only your user account can read it."));
    if let Some(replaced) = replaced {
        terminal.warning(&format!("This replaces \"{}\". Delete that key in Typserif under Settings, API Keys if you no longer need it.", replaced.name));
    }
    show_next_steps(&terminal, profiles.len());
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
