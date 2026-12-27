use super::{BACKUP_DIR_NAME, SaveError};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub fn backup_dir(save_path: &Path) -> PathBuf {
    save_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(BACKUP_DIR_NAME)
}

pub fn create_backup(save_path: &Path) -> Result<PathBuf, SaveError> {
    let bytes = fs::read(save_path).map_err(|error| SaveError::Io(save_path.to_owned(), error))?;
    store_bytes(save_path, &bytes)
}

/// Keep exactly the version that was checked by the writer, even if the
/// game modifies the slot again while the backup is being created.
pub(super) fn store_bytes(save_path: &Path, bytes: &[u8]) -> Result<PathBuf, SaveError> {
    let directory = backup_dir(save_path);
    fs::create_dir_all(&directory).map_err(|error| SaveError::Io(directory.clone(), error))?;
    let stem = save_path
        .file_stem()
        .map_or_else(|| "save".into(), |stem| stem.to_string_lossy().into_owned());
    let extension = save_path
        .extension()
        .map_or_else(String::new, |ext| format!(".{}", ext.to_string_lossy()));
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let mut count = 0;
    loop {
        let suffix = if count == 0 {
            String::new()
        } else {
            format!("_{count}")
        };
        let target = directory.join(format!("{stem}_{stamp}{suffix}{extension}"));
        count += 1;
        let mut file = match fs::File::create_new(&target) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(SaveError::Io(target, error)),
        };
        if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&target);
            return Err(SaveError::Io(target, error));
        }
        return Ok(target);
    }
}

#[derive(Debug, Clone)]
pub struct BackupInfo {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    pub size: u64,
}

/// Editor-created backups for all slots in the same folder, newest first.
pub fn list_backups(save_path: &Path) -> Vec<BackupInfo> {
    let Ok(entries) = fs::read_dir(backup_dir(save_path)) else {
        return Vec::new();
    };
    let mut list: Vec<_> = entries
        .flatten()
        .filter(|entry| {
            entry.file_type().is_ok_and(|ty| ty.is_file()) && backup_source(&entry.path()).is_some()
        })
        .map(|entry| {
            let metadata = entry.metadata().ok();
            BackupInfo {
                path: entry.path(),
                modified: metadata
                    .as_ref()
                    .and_then(|metadata| metadata.modified().ok()),
                size: metadata.map_or(0, |metadata| metadata.len()),
            }
        })
        .collect();
    list.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| b.path.cmp(&a.path))
    });
    list
}

/// Restores a validated backup, preserving the existing target before replacing it.
pub fn restore_backup(
    backup: &Path,
    target: &Path,
) -> Result<(super::SaveFile, Option<PathBuf>), SaveError> {
    if backup.parent() != Some(backup_dir(target).as_path()) || backup_source(backup).is_none() {
        return Err(SaveError::Io(
            backup.to_owned(),
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "backup is not in the target save's backup folder",
            ),
        ));
    }
    let mut file = super::SaveFile::load(backup)?;
    // Save As already validates the data, backs up an existing destination,
    // preserves the original bytes and rechecks the target before replacing it.
    let previous = file.write_as(target, file.format)?;
    Ok((file, previous))
}

pub fn is_backup(path: &Path) -> bool {
    path.parent().and_then(Path::file_name).is_some_and(|name| {
        name == BACKUP_DIR_NAME || (cfg!(windows) && name.eq_ignore_ascii_case(BACKUP_DIR_NAME))
    })
}

/// Reconstructs the original name from the editor's timestamped backup name.
pub fn backup_source(backup: &Path) -> Option<PathBuf> {
    if !is_backup(backup) {
        return None;
    }
    let folder = backup.parent()?.parent()?;
    let stem = backup.file_stem()?.to_str()?;
    let (stem, last) = stem.rsplit_once('_')?;
    let (stem, time) = if !last.is_empty() && last.bytes().all(|c| c.is_ascii_digit()) {
        stem.rsplit_once('_')?
    } else {
        (stem, last)
    };
    let (original, date) = stem.rsplit_once('_')?;
    if original.is_empty()
        || original == "."
        || original == ".."
        || date.len() != 10
        || time.len() != 8
    {
        return None;
    }
    chrono::NaiveDateTime::parse_from_str(&format!("{date}_{time}"), "%Y-%m-%d_%H-%M-%S").ok()?;
    let name = match backup.extension() {
        Some(extension) => format!("{original}.{}", extension.to_string_lossy()),
        None => original.to_owned(),
    };
    Some(folder.join(name))
}

pub fn delete_backup(backup: &Path) -> Result<(), SaveError> {
    if backup_source(backup).is_none() {
        return Err(SaveError::Io(
            backup.to_owned(),
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a backup"),
        ));
    }
    fs::remove_file(backup).map_err(|error| SaveError::Io(backup.to_owned(), error))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cleanup {
    KeepNewest(usize),
    OlderThanDays(u32),
}

pub fn old_backups(list: &[BackupInfo], rule: Cleanup, now: SystemTime) -> Vec<PathBuf> {
    match rule {
        Cleanup::KeepNewest(count) => list
            .iter()
            .skip(count)
            .map(|backup| backup.path.clone())
            .collect(),
        Cleanup::OlderThanDays(days) => {
            let age = std::time::Duration::from_secs(u64::from(days) * 24 * 60 * 60);
            list.iter()
                .filter(|backup| {
                    backup
                        .modified
                        .and_then(|modified| now.duration_since(modified).ok())
                        .is_some_and(|elapsed| elapsed > age)
                })
                .map(|backup| backup.path.clone())
                .collect()
        }
    }
}
