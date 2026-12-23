use std::time::Duration;

use anyhow::{bail, Context};
use url::Url;

use crate::api::Credentials;
use crate::profiles::{is_same_server, storage, Profiles};
use crate::scopes::Scope;
use crate::sign_in::clients::is_this_computer;
use crate::sign_in::SignInOptions;

const PROFILE_VARIABLE: &str = "TYPSERIF_PROFILE";
const DEFAULT_PORT: u16 = 8080;
const DEFAULT_TIMEOUT_SECONDS: u64 = 150;
const DEFAULT_MAX_BODY_MB: usize = 10;
const BYTES_PER_MB: usize = 1024 * 1024;
const SHORTEST_SECRET: usize = 32;
const LOCAL_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "::1"];
const KNOWN_APPS: [&str; 4] = ["chatgpt.com", "claude.ai", "claude.com", "oauth-redirect.googleusercontent.com"];

#[derive(Clone)]
pub struct HttpOptions {
    pub address: String,
    pub allowed_hosts: Vec<String>,
    pub allowed_origins: Vec<String>,
    pub max_body_bytes: usize,
    pub sign_in: Option<SignInOptions>,
}

#[derive(Clone)]
pub enum Transport {
    Stdio { credentials: Credentials },
    Http(Box<HttpOptions>),
}

pub struct Config {
    pub typserif_url: Url,
    pub timeout: Duration,
    pub scopes: Vec<Scope>,
    pub transport: Transport,
}

type Variables<'a> = &'a dyn Fn(&str) -> Option<String>;
type LoadProfiles<'a> = &'a dyn Fn() -> anyhow::Result<Profiles>;

fn list(variables: Variables, name: &str) -> Vec<String> {
    let value = variables(name).unwrap_or_default();
    value.split(',').map(str::trim).filter(|entry| !entry.is_empty()).map(str::to_string).collect()
}

fn number<T: std::str::FromStr>(variables: Variables, name: &str, fallback: T) -> anyhow::Result<T> {
    match variables(name) {
        Some(value) => value.trim().parse().ok().with_context(|| format!("{name} must be a number")),
        None => Ok(fallback),
    }
}

fn typserif_url(variables: Variables) -> anyhow::Result<Url> {
    let address = variables("TYPSERIF_URL").context("Set TYPSERIF_URL to the address of your Typserif server")?;
    let url = Url::parse(address.trim()).context("TYPSERIF_URL is not a valid address")?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        bail!("TYPSERIF_URL must start with http:// or https://");
    }
    Ok(url)
}

fn scopes(variables: Variables) -> anyhow::Result<Vec<Scope>> {
    let names = list(variables, "MCP_SCOPES");
    if names.is_empty() {
        return Ok(Scope::ALL.to_vec());
    }
    names.iter().map(|name| Scope::parse(name).with_context(|| format!("MCP_SCOPES has an unknown scope '{name}'"))).collect()
}

fn sign_in_options(variables: Variables, typserif: &Url) -> anyhow::Result<Option<SignInOptions>> {
    let (address, secret) = match (variables("MCP_PUBLIC_URL"), variables("MCP_SECRET")) {
        (None, None) => return Ok(None),
        (Some(address), Some(secret)) => (address, secret),
        _ => bail!("Set both MCP_PUBLIC_URL and MCP_SECRET to let people sign in, or neither"),
    };
    let public_url = Url::parse(address.trim()).context("MCP_PUBLIC_URL is not a valid address")?;
    let is_safe = public_url.scheme() == "https" || (public_url.scheme() == "http" && is_this_computer(&public_url));
    if !is_safe || public_url.path() != "/" || public_url.query().is_some() {
        bail!("MCP_PUBLIC_URL must be an https:// address without a path, such as https://mcp.example.com");
    }
    if secret.trim().len() < SHORTEST_SECRET {
        bail!("MCP_SECRET must have at least {SHORTEST_SECRET} characters. Create one with: openssl rand -hex 32");
    }
    let typserif_page = match variables("TYPSERIF_PUBLIC_URL") {
        Some(address) => Url::parse(address.trim()).ok().filter(|url| matches!(url.scheme(), "http" | "https")).context("TYPSERIF_PUBLIC_URL is not a valid address")?,
        None => typserif.clone(),
    };
    let hosts = KNOWN_APPS.iter().map(|host| host.to_string()).chain(list(variables, "MCP_SIGN_IN_HOSTS")).collect();
    Ok(Some(SignInOptions { public_url, typserif_page, secret: secret.trim().to_string(), hosts }))
}

fn allowed_hosts(variables: Variables, sign_in: Option<&SignInOptions>) -> Vec<String> {
    let mut hosts = list(variables, "MCP_ALLOWED_HOSTS");
    let Some(public_host) = sign_in.and_then(|sign_in| sign_in.public_url.host_str()) else {
        return hosts;
    };
    if hosts.is_empty() {
        hosts = LOCAL_HOSTS.map(str::to_string).to_vec();
    }
    hosts.push(public_host.to_string());
    hosts
}

fn http_options(variables: Variables, typserif: &Url) -> anyhow::Result<HttpOptions> {
    let sign_in = sign_in_options(variables, typserif)?;
    let host = variables("MCP_HOST").unwrap_or_else(|| "127.0.0.1".to_string());
    let port = number(variables, "MCP_PORT", DEFAULT_PORT)?;
    Ok(HttpOptions {
        address: format!("{}:{port}", host.trim()),
        allowed_hosts: allowed_hosts(variables, sign_in.as_ref()),
        allowed_origins: list(variables, "MCP_ALLOWED_ORIGINS"),
        max_body_bytes: number(variables, "MCP_MAX_BODY_MB", DEFAULT_MAX_BODY_MB)?.saturating_mul(BYTES_PER_MB),
        sign_in,
    })
}

fn stdio_connection(variables: Variables, load_profiles: LoadProfiles) -> anyhow::Result<(Url, Credentials)> {
    let (url, key) = match (variables("TYPSERIF_API_KEY"), variables(PROFILE_VARIABLE)) {
        (Some(_), Some(_)) => bail!("Use a profile or TYPSERIF_API_KEY, not both"),
        (Some(key), None) => (typserif_url(variables)?, key),
        (None, profile) => {
            let profiles = load_profiles()?;
            let login = profiles.chosen(profile.as_deref().map(str::trim))?;
            if variables("TYPSERIF_URL").is_some() && !is_same_server(&typserif_url(variables)?, &login.url) {
                bail!("The chosen profile is for {}, but TYPSERIF_URL is another server. Remove TYPSERIF_URL or choose another profile.", login.url);
            }
            (login.url.clone(), login.key.clone())
        }
    };
    let credentials = Credentials::new(&key, variables("TYPSERIF_WORKSPACE").as_deref());
    Ok((url, credentials.context("The API key or TYPSERIF_WORKSPACE has characters that are not allowed")?))
}

impl Config {
    pub fn from_environment(profile: Option<String>) -> anyhow::Result<Self> {
        let variables = |name: &str| {
            let from_command = if name == PROFILE_VARIABLE { profile.clone() } else { None };
            from_command.or_else(|| std::env::var(name).ok().filter(|value| !value.trim().is_empty()))
        };
        Self::from_variables(&variables, &|| Profiles::load(&storage::folder()?))
    }

    fn from_variables(variables: Variables, load_profiles: LoadProfiles) -> anyhow::Result<Self> {
        let (typserif_url, transport) = match variables("MCP_TRANSPORT").as_deref().map(str::trim) {
            None | Some("stdio") => {
                let (url, credentials) = stdio_connection(variables, load_profiles)?;
                (url, Transport::Stdio { credentials })
            }
            Some("http") => {
                let url = typserif_url(variables)?;
                let options = http_options(variables, &url)?;
                (url, Transport::Http(Box::new(options)))
            }
            Some(other) => bail!("MCP_TRANSPORT must be stdio or http, not '{other}'"),
        };
        Ok(Self {
            typserif_url,
            timeout: Duration::from_secs(number(variables, "TYPSERIF_TIMEOUT_SECONDS", DEFAULT_TIMEOUT_SECONDS)?),
            scopes: scopes(variables)?,
            transport,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::test_login;

    fn config(entries: &[(&str, &str)]) -> anyhow::Result<Config> {
        let find = |name: &str| entries.iter().find(|(key, _)| *key == name).map(|(_, value)| value.to_string());
        Config::from_variables(&find, &|| Ok(Profiles::default()))
    }

    fn with_profiles(entries: &[(&str, &str)]) -> anyhow::Result<Config> {
        let find = |name: &str| entries.iter().find(|(key, _)| *key == name).map(|(_, value)| value.to_string());
        let mut profiles = Profiles::default();
        profiles.add("work", test_login("https://work.example.com", "td_work"));
        profiles.add("saved", test_login("https://saved.example.com", "td_saved"));
        Config::from_variables(&find, &|| Ok(profiles.clone()))
    }

    #[test]
    fn a_profile_can_be_chosen_without_switching() {
        assert_eq!(with_profiles(&[(PROFILE_VARIABLE, "work")]).unwrap().typserif_url.as_str(), "https://work.example.com/");
        assert!(with_profiles(&[(PROFILE_VARIABLE, "other")]).is_err());
        assert!(with_profiles(&[(PROFILE_VARIABLE, "work"), ("TYPSERIF_URL", "https://work.example.com"), ("TYPSERIF_API_KEY", "td_key")]).is_err());
    }

    #[test]
    fn a_saved_login_only_goes_to_its_own_server() {
        assert_eq!(with_profiles(&[]).unwrap().typserif_url.as_str(), "https://saved.example.com/");
        assert!(with_profiles(&[("TYPSERIF_URL", "https://saved.example.com")]).is_ok());
        assert!(with_profiles(&[("TYPSERIF_URL", "https://other.example.com")]).is_err());
        let chosen = with_profiles(&[("TYPSERIF_URL", "https://other.example.com"), ("TYPSERIF_API_KEY", "td_key")]).unwrap();
        assert_eq!(chosen.typserif_url.as_str(), "https://other.example.com/");
    }

    #[test]
    fn a_shared_server_never_uses_a_saved_login() {
        assert!(with_profiles(&[("MCP_TRANSPORT", "http")]).is_err());
    }

    #[test]
    fn stdio_needs_a_key() {
        assert!(config(&[("TYPSERIF_URL", "https://typst.example.com")]).is_err());
        assert!(config(&[("TYPSERIF_URL", "https://typst.example.com"), ("TYPSERIF_API_KEY", "td_key")]).is_ok());
    }

    #[test]
    fn http_listens_locally_unless_told_otherwise() {
        let found = config(&[("TYPSERIF_URL", "http://app:3000"), ("MCP_TRANSPORT", "http")]).unwrap();
        let Transport::Http(options) = found.transport else { panic!("expected http") };
        assert_eq!(options.address, "127.0.0.1:8080");
    }

    #[test]
    fn signing_in_needs_a_public_address_and_a_secret() {
        let start = [("TYPSERIF_URL", "http://app:3000"), ("MCP_TRANSPORT", "http")];
        let with = |more: &[(&str, &str)]| config(&[&start[..], more].concat());
        let secret = ("MCP_SECRET", "0123456789abcdef0123456789abcdef");
        let found = with(&[("MCP_PUBLIC_URL", "https://mcp.example.com"), secret]).unwrap();
        let Transport::Http(options) = found.transport else { panic!("expected http") };
        assert!(options.allowed_hosts.contains(&"mcp.example.com".to_string()) && options.sign_in.is_some());
        assert!(with(&[secret]).is_err() && with(&[("MCP_PUBLIC_URL", "https://mcp.example.com")]).is_err());
        assert!(with(&[("MCP_PUBLIC_URL", "http://mcp.example.com"), secret]).is_err());
        assert!(with(&[("MCP_PUBLIC_URL", "https://mcp.example.com/mcp"), secret]).is_err());
        assert!(with(&[("MCP_PUBLIC_URL", "https://mcp.example.com"), ("MCP_SECRET", "short")]).is_err());
    }

    #[test]
    fn mistakes_are_reported() {
        let key = ("TYPSERIF_API_KEY", "td_key");
        assert!(config(&[key, ("TYPSERIF_URL", "ftp://example.com")]).is_err());
        assert!(config(&[key, ("TYPSERIF_URL", "http://app"), ("MCP_SCOPES", "read,admin")]).is_err());
        assert!(config(&[key, ("TYPSERIF_URL", "http://app"), ("MCP_TRANSPORT", "carrier pigeon")]).is_err());
    }
}
