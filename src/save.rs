//! Reading, writing and backing up Casualties: Unknown save slots.
//!
//! The game writes gzip-compressed ASCII JSON and deletes the save after
//! loading a run. Plain JSON is also accepted and retains its encoding.

use std::fmt;
use std::path::PathBuf;

mod backup;
mod changes;
pub use changes::{Change, changes, revert_change};
mod file;
mod format;
mod inspect;
pub use inspect::{Issue, Repair, inspect, repair};
mod new_game;
mod slots;
mod summary;

pub use backup::*;
pub use file::SaveFile;
pub(crate) use file::write_atomic;
pub use format::{SaveFormat, decode, encode, to_pretty_json, validate};
pub use new_game::{
    can_create_new_game, missing_run_settings, new_game_data, recipe_defaults_from, roll_identity,
    try_new_game_data,
};
pub use slots::{SaveSlot, SaveSlots, duplicate_slot, new_slot_name};
pub use summary::SaveSummary;

/// Fixed filename used before the introduction of multiple save slots.
pub const SAVE_FILE_NAME: &str = "save.sv";
pub const BACKUP_DIR_NAME: &str = "SaveEditorBackups";

#[derive(Debug)]
pub enum SaveError {
    Conflict(Option<Vec<u8>>),
    ProtectedBackup,
    Io(PathBuf, std::io::Error),
    Decompress(std::io::Error),
    Json(serde_json::Error),
    NotASave(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict(_) => {
                write!(f, "The slot changed on disk. Choose which version to keep.")
            }
            Self::ProtectedBackup => write!(f, "Open backups are protected. Save a separate copy."),
            Self::Io(path, error) => write!(f, "{}: {error}", path.display()),
            Self::Decompress(error) => write!(f, "failed to decompress gzip data: {error}"),
            Self::Json(error) => write!(f, "invalid JSON: {error}"),
            Self::NotASave(why) => write!(f, "not a Casualties Unknown save: {why}"),
        }
    }
}

impl std::error::Error for SaveError {}

pub fn default_save_dir() -> Option<PathBuf> {
    crate::platform::save_dir()
}

/// There is no implicit choice when several runs exist.
pub fn default_save_path() -> Option<PathBuf> {
    SaveSlots::discover(default_save_dir())
        .single_path()
        .map(ToOwned::to_owned)
}

#[cfg(test)]
mod tests;
