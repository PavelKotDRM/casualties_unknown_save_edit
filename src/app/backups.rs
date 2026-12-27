//! Application backups operations.

use super::*;

impl EditorApp {
    /// Save whose backups the browser shows: the open save (or, for an open
    /// backup, the save it was made from), else an unambiguous single slot.
    pub(in crate::app) fn backup_target(&self) -> Option<PathBuf> {
        match self.save.as_ref().map(|s| &s.path) {
            Some(path) if save::is_backup(path) => save::backup_source(path),
            Some(path) => Some(path.clone()),
            None => self.slots.single_path().map(Path::to_owned),
        }
    }

    pub(in crate::app) fn open_backups(&mut self) {
        let target = self.backup_target().or_else(|| {
            // A loaded run disappears from disk. Its backups must still be
            // reachable even if the game folder contains no active slots.
            let dir = self
                .slots
                .directory
                .clone()
                .or_else(save::default_save_dir)?;
            let fallback = dir.join(save::SAVE_FILE_NAME);
            save::list_backups(&fallback)
                .first()
                .and_then(|backup| save::backup_source(&backup.path))
                .or_else(|| self.slots.entries.first().map(|slot| slot.path.clone()))
                .or(Some(fallback))
        });
        self.backups.show_for(target);
    }

    pub(in crate::app) fn sync_backup_target(&mut self) {
        if self.backups.open {
            let target = self.backup_target();
            self.backups.refresh(target);
        }
    }

    pub(in crate::app) fn manual_backup(&mut self, path: PathBuf) {
        match save::create_backup(&path) {
            Ok(b) => {
                self.set_status(format!("Backup created: {}", b.display()), Level::Success);
                if self.backup_target().as_ref() == Some(&path) {
                    self.last_backup = Some(b.clone());
                }
                self.backups.refresh(Some(path));
                self.backups.select(&b);
            }
            Err(e) => self.error("Backup failed", e),
        }
    }

    pub(in crate::app) fn restore_backup(&mut self, backup: &Path, target: &Path) {
        match save::restore_backup(backup, target) {
            Ok((file, previous)) => {
                self.save = Some(file);
                self.reset_history();
                self.last_backup = previous;
                self.set_status(
                    format!("Restored {} to {}", backup.display(), target.display()),
                    Level::Success,
                );
            }
            Err(e) => self.error("Restore failed", e),
        }
    }

    pub(in crate::app) fn backup_action(&mut self, action: ui::backups::BackupAction) {
        use ui::backups::BackupAction;
        match action {
            BackupAction::Create(path) => self.manual_backup(path),
            BackupAction::Restore { backup, target } => {
                if self.raw.text_dirty {
                    self.error(
                        "Cannot restore backup",
                        "Apply or revert the unapplied raw text changes first.",
                    );
                    return;
                }
                self.request(Pending::RestoreBackup { backup, target });
            }
            BackupAction::Compare(path) => {
                if let Some(target) = self.backups.target().map(Path::to_owned) {
                    self.compare_backup(&path, &target);
                }
            }
            BackupAction::Open(path) => self.request(Pending::Open(path)),
            BackupAction::OpenFolder(dir) => {
                let _ = std::fs::create_dir_all(&dir);
                Self::open_folder(&dir);
            }
            BackupAction::Delete(paths) => {
                let mut deleted = 0;
                let mut errors = Vec::new();
                for path in &paths {
                    match save::delete_backup(path) {
                        Ok(()) => deleted += 1,
                        Err(e) => errors.push(e.to_string()),
                    }
                }
                let target = self.backups.target().map(Path::to_path_buf);
                self.backups.refresh(target);
                if errors.is_empty() {
                    self.set_status(format!("Deleted {deleted} backup(s)"), Level::Success);
                } else {
                    self.error(
                        &format!("Deleted {deleted} backup(s), could not delete the rest"),
                        errors.join("; "),
                    );
                }
            }
        }
    }
}
