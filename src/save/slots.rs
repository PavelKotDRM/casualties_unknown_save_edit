use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{SaveError, SaveSummary};

/// The game writes a fresh GUID on each Save & Quit.
pub fn new_slot_name() -> String {
    format!("{}.sv", uuid::Uuid::new_v4())
}

/// Copy exactly what is on disk to a fresh game slot without changing the source.
pub fn duplicate_slot(source: &Path) -> Result<PathBuf, SaveError> {
    use std::io::Write;
    let file = super::SaveFile::load(source)?;
    super::validate(&file.data)?;
    let target = source.with_file_name(new_slot_name());
    let io = |e| SaveError::Io(target.clone(), e);
    let mut out = fs::File::create_new(&target).map_err(io)?;
    if let Err(e) = out.write_all(&file.disk_bytes).and_then(|_| out.sync_all()) {
        drop(out);
        let _ = fs::remove_file(&target);
        return Err(io(e));
    }
    Ok(target)
}

#[derive(Debug)]
pub struct SaveSlot {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    size: u64,
    pub summary: Result<SaveSummary, String>,
}

/// Snapshot for the welcome screen and the in-editor slot picker. Reading
/// previews never creates backups or changes the active document.
#[derive(Debug, Default)]
pub struct SaveSlots {
    pub directory: Option<PathBuf>,
    pub entries: Vec<SaveSlot>,
    pub error: Option<SaveError>,
}

impl SaveSlots {
    pub fn discover(directory: Option<PathBuf>) -> Self {
        let mut slots = Self {
            directory,
            ..Self::default()
        };
        slots.refresh();
        slots
    }

    /// Periodic refresh only decompresses new or changed files. Retry an
    /// unreadable preview as the game may have been in the middle of a write.
    pub fn refresh(&mut self) {
        let Some(dir) = &self.directory else { return };
        let cached = self
            .entries
            .drain(..)
            .filter(|slot| slot.modified.is_some() && slot.summary.is_ok())
            .map(|slot| (slot.path.clone(), slot))
            .collect();
        match read_slots(dir, cached) {
            Ok(entries) => {
                self.entries = entries;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    pub fn single_path(&self) -> Option<&Path> {
        match self.entries.as_slice() {
            [slot] if slot.summary.is_ok() => Some(&slot.path),
            _ => None,
        }
    }
}

/// Match the game's non-recursive *.sv search, including legacy save.sv.
fn read_slots(
    dir: &Path,
    mut cached: HashMap<PathBuf, SaveSlot>,
) -> Result<Vec<SaveSlot>, SaveError> {
    let io = |error| SaveError::Io(dir.to_owned(), error);
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io(error)),
    };
    let mut slots = Vec::new();
    for entry in entries {
        let entry = entry.map_err(io)?;
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sv"))
        {
            continue;
        }
        let metadata = match entry.metadata() {
            Ok(meta) if meta.is_file() => meta,
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                slots.push(SaveSlot {
                    path,
                    modified: None,
                    size: 0,
                    summary: Err(error.to_string()),
                });
                continue;
            }
        };
        let modified = metadata.modified().ok();
        if let Some(slot) = cached.remove(&path)
            && slot.modified == modified
            && slot.size == metadata.len()
        {
            slots.push(slot);
            continue;
        }
        slots.push(SaveSlot {
            modified,
            size: metadata.len(),
            summary: SaveSummary::load(&path).map_err(|error| error.to_string()),
            path,
        });
    }
    slots.sort_by(|a, b| (Reverse(a.modified), &a.path).cmp(&(Reverse(b.modified), &b.path)));
    Ok(slots)
}
