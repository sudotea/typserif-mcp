pub mod commands;
pub mod storage;

use std::collections::BTreeMap;

use anyhow::{bail, Context};
use serde::{Deserialize, Serialize};
use url::Url;

const LONGEST_NAME: usize = 64;
const DATE_LENGTH: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedLogin {
    pub url: Url,
    pub key: String,
    pub name: String,
    pub username: String,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Profiles {
    active: Option<String>,
    logins: BTreeMap<String, SavedLogin>,
}

fn is_name_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_')
}

pub fn check_name(name: &str) -> anyhow::Result<()> {
    let has_good_length = (1..=LONGEST_NAME).contains(&name.len());
    if !has_good_length || name.starts_with('-') || !name.chars().all(is_name_character) {
        bail!("A profile name can have up to {LONGEST_NAME} letters, numbers, dots, dashes and underscores, and cannot start with a dash");
    }
    Ok(())
}

pub fn is_same_server(first: &Url, second: &Url) -> bool {
    first.as_str().trim_end_matches('/') == second.as_str().trim_end_matches('/')
}

fn default_name(server: &Url) -> String {
    let host = server.host_str().unwrap_or_default();
    let address = server.port().map_or_else(|| host.to_string(), |port| format!("{host}-{port}"));
    let name: String = address.chars().map(|character| if is_name_character(character) { character } else { '-' }).collect();
    name.trim_matches('-').chars().take(LONGEST_NAME).collect()
}

impl SavedLogin {
    pub fn last_day(&self) -> Option<&str> {
        self.expires_at.as_deref().map(|expires_at| expires_at.get(..DATE_LENGTH).unwrap_or(expires_at))
    }
}

impl Profiles {
    pub fn len(&self) -> usize {
        self.logins.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &SavedLogin)> {
        self.logins.iter()
    }

    pub fn active(&self) -> Option<&str> {
        self.active.as_deref()
    }

    pub fn get(&self, name: &str) -> Option<&SavedLogin> {
        self.logins.get(name)
    }

    pub fn name_for(&self, server: &Url) -> String {
        let active = self.active.as_ref().and_then(|name| self.logins.get_key_value(name));
        let mut candidates = active.into_iter().chain(&self.logins);
        candidates.find(|(_, login)| is_same_server(&login.url, server)).map_or_else(|| default_name(server), |(name, _)| name.clone())
    }

    pub fn chosen(&self, name: Option<&str>) -> anyhow::Result<&SavedLogin> {
        if let Some(name) = name {
            return self.get(name).with_context(|| self.missing(name));
        }
        if self.logins.is_empty() {
            bail!("Run typserif-mcp login first, or set TYPSERIF_URL and TYPSERIF_API_KEY");
        }
        self.active().and_then(|active| self.get(active)).context("No profile is in use. Choose one with typserif-mcp use <profile>.")
    }

    pub fn add(&mut self, name: &str, login: SavedLogin) -> Option<SavedLogin> {
        self.active = Some(name.to_string());
        self.logins.insert(name.to_string(), login)
    }

    pub fn switch_to(&mut self, name: &str) -> anyhow::Result<()> {
        if !self.logins.contains_key(name) {
            bail!(self.missing(name));
        }
        self.active = Some(name.to_string());
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> anyhow::Result<SavedLogin> {
        let removed = self.logins.remove(name).with_context(|| self.missing(name))?;
        if self.active() == Some(name) {
            self.active = None;
        }
        Ok(removed)
    }

    fn missing(&self, name: &str) -> String {
        if self.logins.is_empty() {
            return format!("There is no profile '{name}'. Add it with typserif-mcp login --profile {name}.");
        }
        let names: Vec<&str> = self.logins.keys().map(String::as_str).collect();
        format!("There is no profile '{name}'. Your profiles are: {}", names.join(", "))
    }
}

#[cfg(test)]
pub fn test_login(address: &str, key: &str) -> SavedLogin {
    SavedLogin {
        url: Url::parse(address).unwrap(),
        key: key.to_string(),
        name: "Agent".to_string(),
        username: "alice".to_string(),
        expires_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_profiles() -> Profiles {
        let mut profiles = Profiles::default();
        profiles.add("work", test_login("https://work.example.com", "td_work"));
        profiles.add("home", test_login("https://home.example.com", "td_home"));
        profiles
    }

    #[test]
    fn the_newest_profile_is_used_until_another_is_chosen() {
        let mut profiles = two_profiles();
        assert_eq!(profiles.chosen(None).unwrap().key, "td_home");
        assert_eq!(profiles.chosen(Some("work")).unwrap().key, "td_work");
        profiles.switch_to("work").unwrap();
        assert_eq!(profiles.chosen(None).unwrap().key, "td_work");
        assert!(profiles.switch_to("other").is_err() && profiles.chosen(Some("other")).is_err());
        assert_eq!(profiles.active(), Some("work"));
    }

    #[test]
    fn removing_the_used_profile_does_not_choose_another() {
        let mut profiles = two_profiles();
        profiles.remove("home").unwrap();
        assert!(profiles.chosen(None).is_err() && profiles.remove("home").is_err());
        assert_eq!(profiles.chosen(Some("work")).unwrap().key, "td_work");
    }

    #[test]
    fn servers_keep_their_profile_name() {
        let profiles = two_profiles();
        let name = |address: &str| profiles.name_for(&Url::parse(address).unwrap());
        assert_eq!(name("https://work.example.com/"), "work");
        assert_eq!(name("https://typst.example.com"), "typst.example.com");
        assert_eq!(name("http://localhost:3000"), "localhost-3000");
        assert!(check_name(&name("http://[::1]:3000")).is_ok());
    }

    #[test]
    fn names_are_checked() {
        assert!(check_name("work-2.example_com").is_ok());
        for name in ["", "-work", "two words", "a/b"] {
            assert!(check_name(name).is_err(), "{name}");
        }
    }
}
