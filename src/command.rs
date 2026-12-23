use anyhow::{bail, Context};

pub const HELP: &str = "Lets AI agents work with Typserif.

  typserif-mcp                  Start the server
  typserif-mcp login [address]  Connect to a Typserif server with a code
  typserif-mcp profiles         Show the saved profiles
  typserif-mcp use <profile>    Switch to another profile
  typserif-mcp logout [profile] Remove a profile, or the one in use
  typserif-mcp --version        Show the version

Add --profile <name> to login to choose the name of the profile.
Add it when starting the server to use that profile without switching.";

const PROFILE_OPTION: &str = "--profile";

#[derive(Debug, PartialEq)]
pub enum Command {
    Start { profile: Option<String> },
    LogIn { address: Option<String>, profile: Option<String> },
    LogOut { profile: Option<String> },
    ListProfiles,
    UseProfile { profile: String },
    ShowVersion,
    ShowHelp,
}

fn split_profile(mut arguments: impl Iterator<Item = String>) -> anyhow::Result<(Vec<String>, Option<String>)> {
    let (mut words, mut profile) = (Vec::new(), None);
    while let Some(argument) = arguments.next() {
        let name = if argument == PROFILE_OPTION {
            arguments.next().context("Add the name of a profile after --profile")?
        } else if let Some(name) = argument.strip_prefix("--profile=") {
            name.to_string()
        } else {
            words.push(argument);
            continue;
        };
        if profile.replace(name).is_some() {
            bail!("Use --profile only once");
        }
    }
    Ok((words, profile))
}

impl Command {
    pub fn parse(arguments: impl Iterator<Item = String>) -> anyhow::Result<Self> {
        let (words, profile) = split_profile(arguments)?;
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        Ok(match (words.as_slice(), profile) {
            ([], profile) => Self::Start { profile },
            (["login"], profile) => Self::LogIn { address: None, profile },
            (["login", address], profile) => Self::LogIn { address: Some(address.to_string()), profile },
            (["logout"], profile) => Self::LogOut { profile },
            (["logout", name], None) => Self::LogOut { profile: Some(name.to_string()) },
            (["profiles"], None) => Self::ListProfiles,
            (["use", name], None) => Self::UseProfile { profile: name.to_string() },
            (["--version" | "-V"], None) => Self::ShowVersion,
            (["--help" | "-h" | "help"], None) => Self::ShowHelp,
            _ => bail!("Unknown command\n\n{HELP}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> anyhow::Result<Command> {
        Command::parse(line.split_whitespace().map(str::to_string))
    }

    #[test]
    fn profiles_can_be_chosen_in_every_position() {
        let work = || Some("work".to_string());
        assert_eq!(parse("").unwrap(), Command::Start { profile: None });
        assert_eq!(parse("--profile work").unwrap(), Command::Start { profile: work() });
        let login = Command::LogIn { address: Some("example.com".to_string()), profile: work() };
        assert_eq!(parse("login example.com --profile work").unwrap(), login);
        assert_eq!(parse("--profile=work login example.com").unwrap(), login);
        assert_eq!(parse("logout work").unwrap(), parse("logout --profile work").unwrap());
        assert_eq!(parse("use work").unwrap(), Command::UseProfile { profile: "work".to_string() });
    }

    #[test]
    fn mistakes_are_refused() {
        for line in ["use", "unknown", "login --profile", "--profile one --profile two", "logout one --profile two"] {
            assert!(parse(line).is_err(), "{line}");
        }
    }
}
