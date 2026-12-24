//! The list of profiles: who uses this browser on this account.
//!
//! The list is a small plain file, `<config>/bitter-browser/profiles.json`.
//! It holds what is needed before any profile is unlocked: each profile's
//! id, name, color and how its key is protected. Everything else a profile
//! owns is inside its encrypted databases.

use crate::i18n::tr;
use crate::paths::{DEFAULT_PROFILE, valid_profile_id};
use crate::vault::Store;
use serde::{Deserialize, Serialize};
use std::io::{self, Read};
use std::path::Path;

const VERSION: u32 = 1;
const MAX_BYTES: usize = 256 * 1024;
/// The most profiles one installation keeps.
pub const MAX_PROFILES: usize = 16;
const MAX_NAME_CHARS: usize = 40;
/// How many accent colors profiles choose from.
pub const COLORS: u8 = 8;

/// How the key of a profile's databases is kept.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Protection {
    /// A random key in the system keyring (the Secret Service).
    Keyring,
    /// A password asked when the profile is opened. Nothing is stored.
    Password,
    /// A random key in a file readable only by this user, next to the
    /// databases. It protects nothing from another program of this user.
    KeyFile,
}

impl Protection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Keyring => "Key in the system keyring",
            Self::Password => "Password",
            Self::KeyFile => "Key in a file (not protected)",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ProfileEntry {
    pub id: String,
    pub name: String,
    /// `None` until the profile is opened for the first time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection: Option<Protection>,
    /// An index into the accent colors, below [`COLORS`].
    #[serde(default)]
    pub color: u8,
}

impl ProfileEntry {
    /// The letter shown on the profile's avatar.
    pub fn initial(&self) -> String {
        self.name
            .chars()
            .find(|ch| ch.is_alphanumeric())
            .map(|ch| ch.to_uppercase().collect())
            .unwrap_or_else(|| "?".to_owned())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{}", tr(.0))]
    Name(&'static str),
    #[error("{}", tr("This profile does not exist."))]
    Unknown,
    #[error("{}", tr("The default profile cannot be removed."))]
    Default,
    #[error("{}", tr("There can be at most 16 profiles."))]
    TooMany,
}

#[derive(Deserialize, Serialize)]
struct Document {
    version: u32,
    #[serde(default)]
    last_used: String,
    #[serde(default)]
    profiles: Vec<ProfileEntry>,
}

/// The list of profiles and which one was used last.
#[derive(Debug)]
pub struct Registry {
    store: Store,
    profiles: Vec<ProfileEntry>,
    last_used: String,
}

/// Checks a profile name: 1 to 40 characters, no control characters, and
/// not the name of another profile (ignoring case).
pub fn validate_name(
    name: &str,
    others: &[ProfileEntry],
    except: Option<&str>,
) -> Result<String, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the profile a name.");
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err("Use a name of up to 40 characters.");
    }
    if name.chars().any(char::is_control) {
        return Err("The name has a character that cannot be used.");
    }
    let lower = name.to_lowercase();
    if others
        .iter()
        .any(|other| Some(other.id.as_str()) != except && other.name.to_lowercase() == lower)
    {
        return Err("Another profile already has this name.");
    }
    Ok(name.to_owned())
}

fn random_id() -> io::Result<String> {
    let mut bytes = [0u8; 6];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("p-{hex}"))
}

impl Registry {
    /// Reads the list in `config_root` (`<config>/bitter-browser`). A
    /// missing list is one with the default profile only.
    pub fn open(config_root: &Path) -> io::Result<Self> {
        Self::open_in(Store::from(config_root.join("profiles.json")))
    }

    pub fn open_in(store: Store) -> io::Result<Self> {
        let document = match store.read(MAX_BYTES)? {
            Some(bytes) => {
                let document: Document = serde_json::from_slice(&bytes)?;
                if document.version != VERSION {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        tr("unsupported profile list version"),
                    ));
                }
                document
            }
            None => Document {
                version: VERSION,
                last_used: String::new(),
                profiles: Vec::new(),
            },
        };
        // Keep entries with a valid id and name, once each.
        let mut profiles: Vec<ProfileEntry> = Vec::new();
        for mut entry in document.profiles {
            if profiles.len() >= MAX_PROFILES
                || !valid_profile_id(&entry.id)
                || profiles.iter().any(|known| known.id == entry.id)
            {
                continue;
            }
            let Ok(name) = validate_name(&entry.name, &profiles, None) else {
                continue;
            };
            entry.name = name;
            entry.color %= COLORS;
            profiles.push(entry);
        }
        if !profiles.iter().any(|entry| entry.id == DEFAULT_PROFILE) {
            profiles.insert(
                0,
                ProfileEntry {
                    id: DEFAULT_PROFILE.to_owned(),
                    name: unused_name("Default", &profiles),
                    protection: None,
                    color: 0,
                },
            );
        }
        let last_used = if profiles.iter().any(|entry| entry.id == document.last_used) {
            document.last_used
        } else {
            DEFAULT_PROFILE.to_owned()
        };
        Ok(Self {
            store,
            profiles,
            last_used,
        })
    }

    pub fn profiles(&self) -> &[ProfileEntry] {
        &self.profiles
    }

    pub fn get(&self, id: &str) -> Option<&ProfileEntry> {
        self.profiles.iter().find(|entry| entry.id == id)
    }

    /// The profile with this name, ignoring case.
    pub fn find_by_name(&self, name: &str) -> Option<&ProfileEntry> {
        let lower = name.trim().to_lowercase();
        self.profiles
            .iter()
            .find(|entry| entry.name.to_lowercase() == lower)
    }

    /// The profile used last, which is the one opened at start.
    pub fn last_used(&self) -> &ProfileEntry {
        self.get(&self.last_used)
            .or_else(|| self.profiles.first())
            .expect("the list always has the default profile")
    }

    pub fn set_last_used(&mut self, id: &str) -> Result<(), RegistryError> {
        if self.get(id).is_none() {
            return Err(RegistryError::Unknown);
        }
        if self.last_used != id {
            self.last_used = id.to_owned();
            self.write()?;
        }
        Ok(())
    }

    /// Adds a profile with a new id and the next unused color.
    pub fn create(&mut self, name: &str) -> Result<ProfileEntry, RegistryError> {
        if self.profiles.len() >= MAX_PROFILES {
            return Err(RegistryError::TooMany);
        }
        let name = validate_name(name, &self.profiles, None).map_err(RegistryError::Name)?;
        let mut id = random_id()?;
        while self.get(&id).is_some() {
            id = random_id()?;
        }
        let color = (0..COLORS)
            .find(|color| !self.profiles.iter().any(|entry| entry.color == *color))
            .unwrap_or((self.profiles.len() % usize::from(COLORS)) as u8);
        let entry = ProfileEntry {
            id,
            name,
            protection: None,
            color,
        };
        self.profiles.push(entry.clone());
        if let Err(error) = self.write() {
            self.profiles.pop();
            return Err(error.into());
        }
        Ok(entry)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), RegistryError> {
        let name = validate_name(name, &self.profiles, Some(id)).map_err(RegistryError::Name)?;
        let entry = self.entry_mut(id)?;
        let previous = std::mem::replace(&mut entry.name, name);
        if let Err(error) = self.write() {
            self.entry_mut(id)?.name = previous;
            return Err(error.into());
        }
        Ok(())
    }

    pub fn set_protection(
        &mut self,
        id: &str,
        protection: Protection,
    ) -> Result<(), RegistryError> {
        let entry = self.entry_mut(id)?;
        let previous = entry.protection.replace(protection);
        if previous == Some(protection) {
            return Ok(());
        }
        if let Err(error) = self.write() {
            self.entry_mut(id)?.protection = previous;
            return Err(error.into());
        }
        Ok(())
    }

    /// Forgets a profile. Its data is removed separately, with
    /// [`crate::paths::Profile::remove_named`].
    pub fn remove(&mut self, id: &str) -> Result<ProfileEntry, RegistryError> {
        if id == DEFAULT_PROFILE {
            return Err(RegistryError::Default);
        }
        let index = self
            .profiles
            .iter()
            .position(|entry| entry.id == id)
            .ok_or(RegistryError::Unknown)?;
        let entry = self.profiles.remove(index);
        let previous = self.last_used.clone();
        if self.last_used == id {
            self.last_used = DEFAULT_PROFILE.to_owned();
        }
        if let Err(error) = self.write() {
            self.profiles.insert(index, entry);
            self.last_used = previous;
            return Err(error.into());
        }
        Ok(entry)
    }

    fn entry_mut(&mut self, id: &str) -> Result<&mut ProfileEntry, RegistryError> {
        self.profiles
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or(RegistryError::Unknown)
    }

    fn write(&self) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&Document {
            version: VERSION,
            last_used: self.last_used.clone(),
            profiles: self.profiles.clone(),
        })?;
        self.store.write_durably(&bytes)
    }
}

/// `name`, or `name 2`, `name 3`… when it is taken.
fn unused_name(name: &str, profiles: &[ProfileEntry]) -> String {
    let taken = |candidate: &str| {
        profiles
            .iter()
            .any(|entry| entry.name.eq_ignore_ascii_case(candidate))
    };
    if !taken(name) {
        return name.to_owned();
    }
    (2..)
        .map(|number| format!("{name} {number}"))
        .find(|candidate| !taken(candidate))
        .expect("an unused name exists")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_installation_has_the_default_profile() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(dir.path()).unwrap();
        assert_eq!(registry.profiles().len(), 1);
        let default = registry.last_used();
        assert_eq!(default.id, DEFAULT_PROFILE);
        assert_eq!(default.name, "Default");
        assert_eq!(default.protection, None);
        assert_eq!(default.initial(), "D");
        // Nothing is written until something changes.
        assert!(!dir.path().join("profiles.json").exists());
    }

    #[test]
    fn profiles_are_created_renamed_protected_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let mut registry = Registry::open(dir.path()).unwrap();
        let work = registry.create("  Work  ").unwrap();
        assert_eq!(work.name, "Work");
        assert!(valid_profile_id(&work.id) && work.id.starts_with("p-"));
        assert_eq!(work.color, 1, "the default profile has color 0");
        let family = registry.create("Família").unwrap();
        assert_ne!(family.id, work.id);
        assert_eq!(family.color, 2);
        assert_eq!(family.initial(), "F");

        for (name, reason) in [
            ("", "Give the profile a name."),
            ("   ", "Give the profile a name."),
            ("work", "Another profile already has this name."),
            ("DEFAULT", "Another profile already has this name."),
            (
                "line\nbreak",
                "The name has a character that cannot be used.",
            ),
        ] {
            let error = registry.create(name).unwrap_err();
            assert_eq!(error.to_string(), reason, "{name:?}");
        }
        assert!(registry.create(&"n".repeat(41)).is_err());
        assert!(registry.create(&"n".repeat(40)).is_ok());

        registry.rename(&work.id, "Office").unwrap();
        // A profile may keep its own name, in another case.
        registry.rename(&work.id, "office").unwrap();
        assert!(registry.rename(&work.id, "Família").is_err());
        assert!(matches!(
            registry.rename("p-missing", "x"),
            Err(RegistryError::Unknown)
        ));
        assert_eq!(registry.find_by_name(" OFFICE ").unwrap().id, work.id);
        assert!(registry.find_by_name("Work").is_none());

        registry
            .set_protection(&work.id, Protection::Password)
            .unwrap();
        registry
            .set_protection(&work.id, Protection::Password)
            .unwrap();
        registry.set_last_used(&work.id).unwrap();
        assert!(matches!(
            registry.set_last_used("p-missing"),
            Err(RegistryError::Unknown)
        ));
        assert!(matches!(
            registry.set_protection("p-missing", Protection::Keyring),
            Err(RegistryError::Unknown)
        ));

        // The list survives a restart.
        let mut registry = Registry::open(dir.path()).unwrap();
        assert_eq!(registry.profiles().len(), 4);
        assert_eq!(registry.last_used().id, work.id);
        assert_eq!(registry.get(&work.id).unwrap().name, "office");
        assert_eq!(
            registry.get(&work.id).unwrap().protection,
            Some(Protection::Password)
        );
        assert_eq!(registry.get(&family.id).unwrap().protection, None);

        // Removing the profile in use falls back to the default one.
        assert_eq!(registry.remove(&work.id).unwrap().name, "office");
        assert_eq!(registry.last_used().id, DEFAULT_PROFILE);
        assert!(matches!(
            registry.remove(&work.id),
            Err(RegistryError::Unknown)
        ));
        assert!(matches!(
            registry.remove(DEFAULT_PROFILE),
            Err(RegistryError::Default)
        ));
        assert_eq!(Registry::open(dir.path()).unwrap().profiles().len(), 3);
    }

    #[test]
    fn a_damaged_or_hostile_list_is_cleaned_or_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        std::fs::write(
            &path,
            br#"{"version":1,"last_used":"p-gone","profiles":[
                {"id":"p-a","name":"Default","color":200},
                {"id":"p-a","name":"Duplicate id"},
                {"id":"../../etc","name":"Escape"},
                {"id":"p-b","name":"default"},
                {"id":"p-c","name":""},
                {"id":"p-d","name":"Kept","protection":"key_file"}]}"#,
        )
        .unwrap();
        let registry = Registry::open(dir.path()).unwrap();
        let rows: Vec<_> = registry
            .profiles()
            .iter()
            .map(|entry| (entry.id.as_str(), entry.name.as_str(), entry.color))
            .collect();
        // The default profile is added under a name that is free.
        assert_eq!(
            rows,
            [
                ("default", "Default 2", 0),
                ("p-a", "Default", 0),
                ("p-d", "Kept", 0)
            ]
        );
        assert_eq!(
            registry.get("p-d").unwrap().protection,
            Some(Protection::KeyFile)
        );
        assert_eq!(registry.last_used().id, DEFAULT_PROFILE);

        std::fs::write(&path, br#"{"version":2,"profiles":[]}"#).unwrap();
        assert!(Registry::open(dir.path()).is_err());
        std::fs::write(&path, b"{ not json").unwrap();
        assert!(Registry::open(dir.path()).is_err());
        std::fs::write(&path, vec![b' '; MAX_BYTES + 1]).unwrap();
        assert!(Registry::open(dir.path()).is_err());
    }

    #[test]
    fn the_list_has_a_limit_and_failed_writes_change_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut registry = Registry::open(dir.path()).unwrap();
        for index in 1..MAX_PROFILES {
            registry.create(&format!("Profile {index}")).unwrap();
        }
        assert!(matches!(
            registry.create("One more"),
            Err(RegistryError::TooMany)
        ));
        // Colors repeat once every one is taken.
        assert!(registry.profiles().iter().all(|entry| entry.color < COLORS));

        let mut broken = Registry::open(&dir.path().join("missing")).unwrap();
        assert!(matches!(broken.create("Work"), Err(RegistryError::Io(_))));
        assert_eq!(broken.profiles().len(), 1);
        assert!(broken.rename(DEFAULT_PROFILE, "Mine").is_err());
        assert_eq!(broken.last_used().name, "Default");
        assert!(
            broken
                .set_protection(DEFAULT_PROFILE, Protection::Keyring)
                .is_err()
        );
        assert_eq!(broken.last_used().protection, None);
        for protection in [
            Protection::Keyring,
            Protection::Password,
            Protection::KeyFile,
        ] {
            assert!(!protection.label().is_empty());
        }
    }
}
