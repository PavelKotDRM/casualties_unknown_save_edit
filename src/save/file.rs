use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::{SaveError, SaveFormat, backup, decode, encode, validate};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct SaveFile {
    pub path: PathBuf,
    pub format: SaveFormat,
    pub data: Value,
    /// Bytes last observed on disk, used to detect external writes.
    pub disk_bytes: Vec<u8>,
}

impl SaveFile {
    pub fn load(path: &Path) -> Result<Self, SaveError> {
        let bytes = fs::read(path).map_err(|error| SaveError::Io(path.to_owned(), error))?;
        let (data, format) = decode(&bytes)?;
        Ok(Self {
            path: path.to_owned(),
            format,
            data,
            disk_bytes: bytes,
        })
    }

    pub fn changed_on_disk(&self) -> bool {
        fs::read(&self.path).map_or(true, |bytes| bytes != self.disk_bytes)
    }

    /// Export a readable copy without changing the open document or replacing
    /// a game slot with plaintext, even if the dialog's filter was bypassed.
    pub fn export_json(&self, path: &Path) -> Result<(), SaveError> {
        let is_slot = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sv"));
        let is_current = path == self.path
            || matches!((fs::canonicalize(path), fs::canonicalize(&self.path)),
                (Ok(a), Ok(b)) if a == b);
        if backup::is_backup(path)
            || fs::canonicalize(path).is_ok_and(|p| backup::is_backup(&p))
            || is_slot
            || is_current
        {
            return Err(SaveError::Io(
                path.to_owned(),
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Choose a separate .json file for the exported copy.",
                ),
            ));
        }
        write_atomic(path, super::to_pretty_json(&self.data).as_bytes())
    }

    /// Saves atomically, preserving a concurrent game write in a backup.
    pub fn write(&mut self) -> Result<Option<PathBuf>, SaveError> {
        self.write_as(&self.path.clone(), self.format)
    }

    /// Keep the exact original bytes for an unedited document, including
    /// gzip headers, JSON whitespace and a possible BOM. An unchanged save
    /// must not jump to the top of the game's list just because Ctrl+S was hit.
    pub fn write_as(
        &mut self,
        path: &Path,
        format: SaveFormat,
    ) -> Result<Option<PathBuf>, SaveError> {
        self.write_checked(path, format, None)
    }

    /// The caller has reviewed this exact version in the conflict dialog.
    /// A second external edit requires another decision.
    pub fn replace_reviewed(
        &mut self,
        reviewed: Option<&[u8]>,
    ) -> Result<Option<PathBuf>, SaveError> {
        self.write_checked(&self.path.clone(), self.format, Some(reviewed))
    }

    fn write_checked(
        &mut self,
        path: &Path,
        format: SaveFormat,
        reviewed: Option<Option<&[u8]>>,
    ) -> Result<Option<PathBuf>, SaveError> {
        if super::is_backup(path) || fs::canonicalize(path).is_ok_and(|p| super::is_backup(&p)) {
            return Err(SaveError::ProtectedBackup);
        }
        validate(&self.data)?;
        let same = path == self.path
            || matches!(
            (fs::canonicalize(path), fs::canonicalize(&self.path)), (Ok(a), Ok(b)) if a == b);
        let io = |error| SaveError::Io(path.to_owned(), error);
        let read = || match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io(e)),
        };
        let observed = read()?;
        if same
            && !self.disk_bytes.is_empty()
            && observed.as_deref() != reviewed.unwrap_or(Some(&self.disk_bytes))
        {
            return Err(SaveError::Conflict(observed));
        }
        let unchanged = format == self.format
            && !self.disk_bytes.is_empty()
            && decode(&self.disk_bytes).is_ok_and(|(data, _)| data == self.data);
        let replacing =
            observed.is_some() && (!same || observed.as_ref() != Some(&self.disk_bytes));
        if unchanged && observed.is_some() && !replacing {
            return Ok(None);
        }
        let backup = observed
            .as_deref()
            .filter(|_| replacing)
            .map(|bytes| backup::store_bytes(path, bytes))
            .transpose()?;
        let bytes = if unchanged {
            self.disk_bytes.clone()
        } else {
            encode(&self.data, format)
        };
        write_verified(path, &bytes, || {
            let latest = read()?;
            if latest == observed {
                Ok(())
            } else {
                Err(SaveError::Conflict(latest))
            }
        })?;
        self.path = path.to_owned();
        self.format = format;
        self.disk_bytes = bytes;
        Ok(backup)
    }
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), SaveError> {
    write_verified(path, bytes, || Ok(()))
}

fn write_verified(
    path: &Path,
    bytes: &[u8],
    verify: impl FnOnce() -> Result<(), SaveError>,
) -> Result<(), SaveError> {
    let io = |error| SaveError::Io(path.to_owned(), error);
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let mut file = fs::File::create_new(&temporary)
        .map_err(|error| SaveError::Io(temporary.clone(), error))?;
    let result = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = result
        .map_err(io)
        .and_then(|()| verify())
        .and_then(|()| fs::rename(&temporary, path).map_err(io));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
