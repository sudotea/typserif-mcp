use anyhow::Context;

use super::{storage, Profiles};
use crate::terminal::Terminal;

const NO_PROFILES: &str = "There are no profiles. Add one with typserif-mcp login.";

pub fn list() -> anyhow::Result<()> {
    let profiles = Profiles::load(&storage::folder()?)?;
    if profiles.len() == 0 {
        println!("{NO_PROFILES}");
        return Ok(());
    }
    let terminal = Terminal::detect();
    let name_width = profiles.iter().map(|(name, _)| name.len()).max().unwrap_or_default();
    for (name, login) in profiles.iter() {
        let marker = if profiles.active() == Some(name.as_str()) { "*" } else { " " };
        let last_day = login.last_day().map(|day| format!(", access ends {day} (UTC)")).unwrap_or_default();
        println!("{} {}  {} on {}{}", terminal.accent(marker), terminal.bold(&format!("{name:<name_width$}")), login.username, login.url, terminal.dim(&last_day));
    }
    if profiles.active().is_none() {
        println!("\nNo profile is in use. Choose one with typserif-mcp use <profile>.");
    }
    Ok(())
}

pub fn switch_to(name: &str) -> anyhow::Result<()> {
    let folder = storage::folder()?;
    let mut profiles = Profiles::load(&folder)?;
    profiles.switch_to(name)?;
    profiles.save(&folder)?;
    let login = profiles.chosen(None)?;
    println!("Now using {name}: {} on {}\nRestart your AI app, or reconnect the MCP server in it, to apply this.", login.username, login.url);
    Ok(())
}

pub fn log_out(profile: Option<String>) -> anyhow::Result<()> {
    let folder = storage::folder()?;
    let mut profiles = Profiles::load(&folder)?;
    if profiles.len() == 0 {
        println!("{NO_PROFILES}");
        return Ok(());
    }
    let name = profile.or_else(|| profiles.active().map(str::to_string)).context("No profile is in use. Choose one to remove with typserif-mcp logout <profile>.")?;
    let removed = profiles.remove(&name)?;
    profiles.save(&folder)?;
    println!("The profile {name} was removed from this computer.\nAlso delete \"{}\" on {} under Settings, API Keys, so it stops working everywhere.", removed.name, removed.url);
    if profiles.active().is_none() && profiles.len() > 0 {
        println!("Choose another profile with typserif-mcp use <profile>.");
    }
    Ok(())
}
