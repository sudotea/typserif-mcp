use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use url::Url;

const FOLDER: &str = "typserif-mcp";
const FILE: &str = "login.json";
const NEW_FILE: &str = "login.json.new";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedLogin {
    pub url: Url,
    pub key: String,
    pub name: String,
    pub username: String,
    pub expires_at: Option<String>,
}

pub fn folder() -> anyhow::Result<PathBuf> {
    let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let settings = variable("XDG_CONFIG_HOME").or_else(|| variable("APPDATA")).or_else(|| variable("HOME").map(|home| home.join(".config")));
    Ok(settings.context("No settings folder was found. Set HOME, or use TYPSERIF_API_KEY.")?.join(FOLDER))
}

#[cfg(unix)]
fn create_private_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

#[cfg(not(unix))]
fn create_private_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)
}

fn create_private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn remove_if_present(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

impl SavedLogin {
    pub fn load(folder: &Path) -> anyhow::Result<Option<Self>> {
        let path = folder.join(FILE);
        match fs::read(&path) {
            Ok(content) => Ok(Some(serde_json::from_slice(&content).with_context(|| format!("{} is damaged. Run typserif-mcp login again.", path.display()))?)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| format!("{} could not be read", path.display())),
        }
    }

    pub fn save(&self, folder: &Path) -> anyhow::Result<PathBuf> {
        let (path, new_path) = (folder.join(FILE), folder.join(NEW_FILE));
        let write = || -> io::Result<()> {
            create_private_folder(folder)?;
            remove_if_present(&new_path)?;
            let mut file = create_private_file(&new_path)?;
            file.write_all(&serde_json::to_vec_pretty(self)?)?;
            file.sync_all()?;
            fs::rename(&new_path, &path)
        };
        write().with_context(|| format!("{} could not be saved", path.display()))?;
        Ok(path)
    }

    pub fn remove(folder: &Path) -> anyhow::Result<bool> {
        remove_if_present(&folder.join(FILE)).context("The saved login could not be removed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(key: &str) -> SavedLogin {
        SavedLogin {
            url: Url::parse("https://typst.example.com").unwrap(),
            key: key.to_string(),
            name: "Agent".to_string(),
            username: "alice".to_string(),
            expires_at: None,
        }
    }

    #[test]
    fn logins_are_saved_replaced_and_removed() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("settings");
        assert_eq!(SavedLogin::load(&folder).unwrap(), None);
        login("td_one").save(&folder).unwrap();
        let path = login("td_two").save(&folder).unwrap();
        assert_eq!(SavedLogin::load(&folder).unwrap(), Some(login("td_two")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(fs::metadata(&folder).unwrap().permissions().mode() & 0o777, 0o700);
        }
        fs::write(&path, "broken").unwrap();
        assert!(SavedLogin::load(&folder).is_err());
        assert!(SavedLogin::remove(&folder).unwrap() && !SavedLogin::remove(&folder).unwrap());
    }
}
