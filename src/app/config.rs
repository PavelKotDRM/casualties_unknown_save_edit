//! Persistent editor settings.

use crate::save;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::path::PathBuf;

/// Persistent user settings (`cu_save_editor/config.json` in the OS configuration folder).
pub(super) struct Config {
    pub(super) slot_names: BTreeMap<String, String>,
    pub(super) favourites: BTreeSet<String>,
    pub(super) presets: BTreeMap<String, Value>,
    pub(super) game_dir: Option<PathBuf>,
    pub(super) language: Option<String>,
    pub(super) interface_language: String,
    /// Re-read the save, unlocks, achievements and game data periodically.
    pub(super) auto_refresh: bool,
    pub(super) spoilers: crate::ui::spoilers::Spoilers,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            slot_names: Default::default(),
            favourites: Default::default(),
            presets: Default::default(),
            game_dir: None,
            language: None,
            interface_language: "en".to_owned(),
            auto_refresh: true,
            spoilers: Default::default(),
        }
    }
}

impl Config {
    fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("cu_save_editor").join("config.json"))
    }

    pub(super) fn load() -> (Self, Option<String>) {
        Self::path().map_or_else(|| (Self::default(), None), |path| Self::load_from(&path))
    }

    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let v: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if !v.is_object() {
            return Err("Expected settings object".into());
        }
        if ["gameDir", "language"]
            .iter()
            .any(|k| v.get(*k).is_some_and(|x| !x.is_null() && !x.is_string()))
            || v.get("interfaceLanguage").is_some_and(|x| !x.is_string())
            || v.get("autoRefresh").is_some_and(|x| !x.is_boolean())
        {
            return Err("Invalid configuration field type".into());
        }
        let spoilers = v
            .get("spoilers")
            .cloned()
            .map(crate::ui::spoilers::Spoilers::from_json)
            .transpose()
            .map_err(|error| error.to_string())?
            .unwrap_or_default();
        let map_err = |e: serde_json::Error| e.to_string();
        Ok(Self {
            slot_names: serde_json::from_value(v.get("slotNames").cloned().unwrap_or(json!({})))
                .map_err(map_err)?,
            favourites: serde_json::from_value(v.get("favourites").cloned().unwrap_or(json!([])))
                .map_err(map_err)?,
            presets: serde_json::from_value(v.get("presets").cloned().unwrap_or(json!({})))
                .map_err(map_err)?,
            game_dir: v.get("gameDir").and_then(Value::as_str).map(PathBuf::from),
            language: v.get("language").and_then(Value::as_str).map(str::to_owned),
            interface_language: v
                .get("interfaceLanguage")
                .and_then(Value::as_str)
                .unwrap_or("en")
                .to_owned(),
            auto_refresh: v
                .get("autoRefresh")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            spoilers,
        })
    }

    fn load_from(path: &Path) -> (Self, Option<String>) {
        let read = |p: &Path| {
            std::fs::read(p)
                .map_err(|e| e.to_string())
                .and_then(|b| Self::parse(&b))
        };
        if !path.exists() && !path.with_extension("json.bak").exists() {
            return (Self::default(), None);
        }
        match read(path) {
            Ok(config) => (config, None),
            Err(error) => match read(&path.with_extension("json.bak")) {
                Ok(previous) => (
                    previous,
                    Some(format!("Recovered previous settings. {error}")),
                ),
                Err(_) => (Self::default(), Some(error)),
            },
        }
    }

    pub(super) fn store(&self) -> Result<(), String> {
        let path = Self::path().ok_or("Cannot determine the editor settings folder")?;
        self.store_to(&path)
    }

    fn store_to(&self, path: &Path) -> Result<(), String> {
        let v = json!({
            "slotNames":self.slot_names, "favourites":self.favourites, "presets":self.presets,
            "gameDir": self.game_dir.as_ref().map(|p| p.to_string_lossy()),
            "language": self.language,
            "interfaceLanguage": self.interface_language,
            "autoRefresh": self.auto_refresh,
            "spoilers": self.spoilers.to_json(),
        });
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let next = save::to_pretty_json(&v);
        if path.try_exists().map_err(|e| e.to_string())? {
            let old = std::fs::read(path).map_err(|e| e.to_string())?;
            if old == next.as_bytes() {
                return Ok(());
            }
            let backup = if Self::parse(&old).is_ok() {
                path.with_extension("json.bak")
            } else {
                path.with_extension(format!("invalid-{}.json", uuid::Uuid::new_v4()))
            };
            save::write_atomic(&backup, &old).map_err(|e| e.to_string())?;
        }
        save::write_atomic(path, next.as_bytes()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovers_settings_without_overwriting_corrupt_or_last_valid_versions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut config = Config {
            interface_language: "ru".into(),
            ..Config::default()
        };
        config.favourites.insert("file.sv".into());
        config.store_to(&path).unwrap();
        config.auto_refresh = false;
        config.store_to(&path).unwrap();
        std::fs::write(&path, b"{").unwrap();
        let (recovered, warning) = Config::load_from(&path);
        assert!(warning.is_some());
        assert_eq!(recovered.interface_language, "ru");
        assert!(recovered.favourites.contains("file.sv"));
        recovered.store_to(&path).unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
        assert!(Config::load_from(&path).1.is_none());
    }
}
