use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::de::DeserializeOwned;

use super::{default_name, Profiles, SavedLogin};

const FOLDER: &str = "typserif-mcp";
const FILE: &str = "profiles.json";
const NEW_FILE: &str = "profiles.json.new";
const SINGLE_LOGIN_FILE: &str = "login.json";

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

fn read<T: DeserializeOwned>(path: &Path) -> anyhow::Result<Option<T>> {
    match fs::read(path) {
        Ok(content) => Ok(Some(serde_json::from_slice(&content).with_context(|| format!("{} is damaged. Repair or delete it, then run typserif-mcp login again.", path.display()))?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("{} could not be read", path.display())),
    }
}

impl Profiles {
    pub fn load(folder: &Path) -> anyhow::Result<Self> {
        if let Some(profiles) = read(&folder.join(FILE))? {
            return Ok(profiles);
        }
        let mut profiles = Self::default();
        if let Some(login) = read::<SavedLogin>(&folder.join(SINGLE_LOGIN_FILE))? {
            profiles.add(&default_name(&login.url), login);
        }
        Ok(profiles)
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
        let old_path = folder.join(SINGLE_LOGIN_FILE);
        remove_if_present(&old_path).with_context(|| format!("{} is no longer needed, but could not be removed", old_path.display()))?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::test_login;

    #[test]
    fn profiles_are_saved_and_loaded() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("settings");
        let mut profiles = Profiles::load(&folder).unwrap();
        assert_eq!(profiles, Profiles::default());
        profiles.add("work", test_login("https://work.example.com", "td_work"));
        profiles.save(&folder).unwrap();
        profiles.add("home", test_login("https://home.example.com", "td_home"));
        let path = profiles.save(&folder).unwrap();
        assert_eq!(Profiles::load(&folder).unwrap(), profiles);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(fs::metadata(&folder).unwrap().permissions().mode() & 0o777, 0o700);
        }
        fs::write(&path, "broken").unwrap();
        assert!(Profiles::load(&folder).is_err());
    }

    #[test]
    fn a_login_from_an_older_version_becomes_a_profile() {
        let place = tempfile::tempdir().unwrap();
        let old_path = place.path().join(SINGLE_LOGIN_FILE);
        let login = test_login("https://typst.example.com", "td_old");
        fs::write(&old_path, serde_json::to_vec(&login).unwrap()).unwrap();
        let mut profiles = Profiles::load(place.path()).unwrap();
        assert_eq!(profiles.active(), Some("typst.example.com"));
        assert_eq!(profiles.chosen(None).unwrap(), &login);
        profiles.remove("typst.example.com").unwrap();
        profiles.save(place.path()).unwrap();
        assert!(!old_path.exists());
        assert_eq!(Profiles::load(place.path()).unwrap(), Profiles::default());
    }
}
