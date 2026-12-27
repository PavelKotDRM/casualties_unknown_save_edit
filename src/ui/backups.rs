//! Backup browser: lists the backups of a save, previews what each one
//! contains next to the current save, and restores, opens or deletes them.
//! Several backups can be checked at once, and old ones can be picked by a
//! cleanup rule (keep the newest N, or older than N days).

use std::collections::BTreeSet;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use egui::{RichText, Ui};

use super::text::{file_name, modified_text, size_text};
use super::{Names, colors};
use crate::save::{self, BackupInfo, Cleanup, SaveSummary};

mod summary;
use summary::comparison;

/// What the user asked the browser to do; carried out by the application.
#[derive(Debug, Clone, PartialEq)]
pub enum BackupAction {
    Compare(PathBuf),
    /// Back up the target save now.
    Create(PathBuf),
    /// Replace the target save with this backup.
    Restore {
        backup: PathBuf,
        target: PathBuf,
    },
    /// Open the backup itself in the editor.
    Open(PathBuf),
    /// Delete these backups.
    Delete(Vec<PathBuf>),
    /// Show this folder in the file manager.
    OpenFolder(PathBuf),
}

/// State of the backup browser window.
#[derive(Default)]
pub struct BackupBrowser {
    /// Whether the window is shown.
    pub open: bool,
    state: BackupList,
    /// Area of the window in the last frame.
    rect: Option<egui::Rect>,
}

/// UI-independent list, selection, and preview state for a save's backups.
pub struct BackupList {
    /// Save whose backups are listed.
    target: Option<PathBuf>,
    /// Original slot names, including runs already consumed by the game.
    sources: BTreeSet<PathBuf>,
    /// Only backups of the selected slot, newest first.
    list: Vec<BackupInfo>,
    /// Selected backup.
    selected: Option<PathBuf>,
    /// Summary of the selected backup (cached).
    preview: Option<(PathBuf, Result<SaveSummary, String>)>,
    /// Summary of the target file on disk (cached).
    target_summary: Option<Result<SaveSummary, String>>,
    /// Backups checked for a bulk action.
    checked: BTreeSet<PathBuf>,
    /// Backups waiting for a delete confirmation.
    confirm_delete: Option<Vec<PathBuf>>,
    /// Backup and destination waiting for restore confirmation.
    confirm_restore: Option<(PathBuf, PathBuf)>,
    /// Cleanup rule being edited.
    cleanup: Cleanup,
    /// What the list was built from, to notice changes on disk.
    stamp: Vec<(PathBuf, Option<SystemTime>, u64)>,
}

impl Default for BackupList {
    fn default() -> Self {
        Self {
            target: None,
            sources: BTreeSet::new(),
            list: Vec::new(),
            selected: None,
            preview: None,
            target_summary: None,
            checked: BTreeSet::new(),
            confirm_delete: None,
            confirm_restore: None,
            cleanup: Cleanup::KeepNewest(10),
            stamp: Vec::new(),
        }
    }
}

impl Deref for BackupBrowser {
    type Target = BackupList;

    fn deref(&self) -> &Self::Target {
        &self.state
    }
}

impl DerefMut for BackupBrowser {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.state
    }
}

/// Paths, dates and sizes of the backups and of the target itself.
fn stamp_of(target: Option<&Path>, list: &[BackupInfo]) -> Vec<(PathBuf, Option<SystemTime>, u64)> {
    let target = target.map(|t| {
        let meta = std::fs::metadata(t).ok();
        (
            t.to_owned(),
            meta.as_ref().and_then(|m| m.modified().ok()),
            meta.map_or(u64::MAX, |m| m.len()),
        )
    });
    target
        .into_iter()
        .chain(list.iter().map(|b| (b.path.clone(), b.modified, b.size)))
        .collect()
}

impl BackupBrowser {
    /// Opens the window for the backups of `target`.
    pub fn show_for(&mut self, target: Option<PathBuf>) {
        self.open = true;
        self.state.refresh(target);
    }
}

impl BackupList {
    /// Re-reads the backup list only if the backups or the target changed on
    /// disk (or the target is another save), so a periodic refresh does not
    /// disturb the user.
    pub fn refresh_if_changed(&mut self, target: Option<PathBuf>) {
        let list = target
            .as_deref()
            .map(save::list_backups)
            .unwrap_or_default();
        if target != self.target || stamp_of(target.as_deref(), &list) != self.stamp {
            self.refresh(target);
        }
    }

    /// Re-reads the backup list of `target`, keeping the selection, checks
    /// and a pending confirmation for backups that still exist.
    pub fn refresh(&mut self, target: Option<PathBuf>) {
        if self.target != target {
            self.confirm_restore = None;
        }
        let list = target
            .as_deref()
            .map(save::list_backups)
            .unwrap_or_default();
        self.stamp = stamp_of(target.as_deref(), &list);
        self.sources = target.iter().cloned().collect();
        self.list = list
            .into_iter()
            .filter(|backup| {
                let Some(source) = save::backup_source(&backup.path) else {
                    return false;
                };
                let matches = Some(&source) == target.as_ref();
                self.sources.insert(source);
                matches
            })
            .collect();
        self.target_summary = target
            .as_deref()
            .filter(|t| t.is_file())
            .map(|t| SaveSummary::load(t).map_err(|e| e.to_string()));
        self.target = target;
        if !self
            .selected
            .as_ref()
            .is_some_and(|s| self.list.iter().any(|b| &b.path == s))
        {
            self.selected = self.list.first().map(|b| b.path.clone());
        }
        let exists = |p: &PathBuf| self.list.iter().any(|b| &b.path == p);
        self.checked.retain(|p| exists(p));
        if self
            .confirm_delete
            .as_ref()
            .is_some_and(|paths| !paths.iter().all(exists))
        {
            self.confirm_delete = None;
        }
        if self
            .confirm_restore
            .as_ref()
            .is_some_and(|(path, _)| !exists(path))
        {
            self.confirm_restore = None;
        }
        self.preview = None;
    }

    /// Backups checked for a bulk action.
    pub fn checked(&self) -> impl Iterator<Item = &Path> {
        self.checked.iter().map(PathBuf::as_path)
    }

    /// The save whose backups are listed.
    pub fn target(&self) -> Option<&Path> {
        self.target.as_deref()
    }

    /// Number of listed backups.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether there are no backups.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Selects a backup by path.
    pub fn select(&mut self, backup: &Path) {
        self.selected = Some(backup.to_owned());
    }

    /// Backups matched by the currently selected cleanup rule.
    pub fn cleanup_candidates(&self, now: SystemTime) -> Vec<PathBuf> {
        save::old_backups(&self.list, self.cleanup, now)
    }

    /// Selects every backup matched by the currently selected cleanup rule.
    pub fn select_cleanup_candidates(&mut self, now: SystemTime) -> usize {
        let paths = self.cleanup_candidates(now);
        let count = paths.len();
        self.checked = paths.into_iter().collect();
        count
    }
}

impl BackupBrowser {
    /// Shows the window. `current` summarises the save open in the editor
    /// when it is the target (so unsaved edits are compared), otherwise the
    /// target file on disk is used.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        names: Names,
        current: Option<SaveSummary>,
    ) -> Option<BackupAction> {
        if !self.open {
            return None;
        }
        if let Some(selected) = self.selected.clone()
            && self.preview.as_ref().is_none_or(|(p, _)| *p != selected)
        {
            let summary = SaveSummary::load(&selected).map_err(|e| e.to_string());
            self.preview = Some((selected, summary));
        }
        let initial_target = self.target.clone();
        let mut action = None;
        let mut open = true;
        self.rect = super::bounded_window(
            ctx,
            format!("🗄 {}", names.text("Backups")),
            egui::vec2(640.0, 600.0),
            420.0,
        )
        .open(&mut open)
        .show(ctx, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            self.header(ui, names, &mut action);
            let current = current
                .filter(|_| initial_target == self.target)
                .map(Ok)
                .or_else(|| self.target_summary.clone());
            ui.separator();
            if self.list.is_empty() {
                ui.weak(names.text("No backups yet.").to_string());
                return;
            }
            self.bulk_ui(ui, names, &mut action);
            self.list_ui(ui, names);
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("backup_details")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    self.details(ui, names, current.as_ref(), &mut action)
                });
        })
        .map(|shown| shown.response.rect);
        self.open = open;
        if !open {
            self.confirm_restore = None;
        }
        if let Some((backup, target)) = self.confirm_restore.clone() {
            egui::Modal::new(egui::Id::unique("confirm_restore_backup")).show(ctx, |ui| {
                ui.heading(names.text("Restore backup?").to_string());
                ui.label(names.text("Backup:").to_string());
                ui.label(RichText::new(backup.display().to_string()).monospace());
                ui.label(names.text("Restore to:").to_string());
                ui.label(RichText::new(target.display().to_string()).monospace());
                ui.label(
                    names
                        .text("The existing save will be backed up first.")
                        .to_string(),
                );
                ui.horizontal(|ui| {
                    if ui.button(names.text("Restore").to_string()).clicked() {
                        action = Some(BackupAction::Restore { backup, target });
                        self.confirm_restore = None;
                    }
                    if ui.button(names.text("Cancel").to_string()).clicked() {
                        self.confirm_restore = None;
                    }
                });
            });
        }
        action
    }

    fn header(&mut self, ui: &mut Ui, names: Names, action: &mut Option<BackupAction>) {
        let Some(mut target) = self.target.clone() else {
            ui.weak(names.text("The save folder was not found.").to_string());
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(names.text("Restore target:").to_string());
            egui::ComboBox::from_id_salt("backup_slot")
                .selected_text(file_name(&target))
                .show_ui(ui, |ui| {
                    for source in &self.sources {
                        ui.selectable_value(&mut target, source.clone(), file_name(source));
                    }
                });
        });
        if self.target.as_ref() != Some(&target) {
            self.refresh(Some(target.clone()));
        }
        ui.weak(target.display().to_string());
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    target.is_file(),
                    egui::Button::new(format!("➕ {}", names.text("Backup now"))),
                )
                .clicked()
            {
                *action = Some(BackupAction::Create(target.clone()));
            }
            if ui
                .button(format!("📁 {}", names.text("Open folder")))
                .clicked()
            {
                *action = Some(BackupAction::OpenFolder(save::backup_dir(&target)));
            }
            ui.weak(
                names
                    .text("{count} backups")
                    .replace("{count}", &self.list.len().to_string()),
            );
        });
    }

    fn list_ui(&mut self, ui: &mut Ui, names: Names) {
        let height = (ui.available_height() * 0.4).clamp(90.0, 260.0);
        egui::ScrollArea::vertical()
            .id_salt("backup_list")
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let mut clicked = None;
                for backup in &self.state.list {
                    let selected = self.state.selected.as_ref() == Some(&backup.path);
                    let text = format!(
                        "{}   ·   {}",
                        modified_text(backup, names),
                        size_text(backup.size)
                    );
                    ui.horizontal(|ui| {
                        let mut checked = self.state.checked.contains(&backup.path);
                        if ui.checkbox(&mut checked, "").changed() {
                            if checked {
                                self.state.checked.insert(backup.path.clone());
                            } else {
                                self.state.checked.remove(&backup.path);
                            }
                        }
                        let response = ui
                            .selectable_label(selected, text)
                            .on_hover_text(file_name(&backup.path));
                        if response.clicked() {
                            // Ctrl/Cmd+click toggles the check like in file managers.
                            if ui.input(|i| i.modifiers.command)
                                && !self.state.checked.remove(&backup.path)
                            {
                                self.state.checked.insert(backup.path.clone());
                            }
                            clicked = Some(backup.path.clone());
                        }
                    });
                }
                if let Some(path) = clicked {
                    self.select(&path);
                }
            });
    }

    /// Check-all/none, bulk delete, the cleanup rule and the confirmation.
    fn bulk_ui(&mut self, ui: &mut Ui, names: Names, action: &mut Option<BackupAction>) {
        if let Some(paths) = self.confirm_delete.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    colors::BAD,
                    names
                        .text("Delete {count} backups permanently?")
                        .replace("{count}", &paths.len().to_string()),
                );
                if ui
                    .button(
                        RichText::new(format!("🗑 {}", names.text("Delete permanently")))
                            .color(colors::BAD),
                    )
                    .clicked()
                {
                    for path in &paths {
                        self.checked.remove(path);
                    }
                    *action = Some(BackupAction::Delete(paths));
                    self.confirm_delete = None;
                }
                if ui.button(names.text("Cancel").to_string()).clicked() {
                    self.confirm_delete = None;
                }
            });
            ui.separator();
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(names.text("Select all").to_string()).clicked() {
                self.checked = self.list.iter().map(|b| b.path.clone()).collect();
            }
            if ui
                .add_enabled(
                    !self.checked.is_empty(),
                    egui::Button::new(names.text("Select none").to_string()),
                )
                .clicked()
            {
                self.checked.clear();
            }
            let label = names
                .text("Delete selected ({count})")
                .replace("{count}", &self.checked.len().to_string());
            if ui
                .add_enabled(
                    !self.checked.is_empty(),
                    egui::Button::new(format!("🗑 {label}")),
                )
                .clicked()
            {
                // Keep the list order (newest first) for the confirmation.
                self.confirm_delete = Some(
                    self.list
                        .iter()
                        .filter(|b| self.checked.contains(&b.path))
                        .map(|b| b.path.clone())
                        .collect(),
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(names.text("Old backups:").to_string());
            let keep = names.text("Keep the newest").into_owned();
            let older = names.text("Older than (days)").into_owned();
            let mut by_age = matches!(self.cleanup, Cleanup::OlderThanDays(_));
            egui::ComboBox::from_id_salt("backup_cleanup_rule")
                .selected_text(if by_age { &older } else { &keep })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut by_age, false, &keep);
                    ui.selectable_value(&mut by_age, true, &older);
                });
            self.cleanup = match (self.cleanup, by_age) {
                (Cleanup::KeepNewest(_), true) => Cleanup::OlderThanDays(30),
                (Cleanup::OlderThanDays(_), false) => Cleanup::KeepNewest(10),
                (rule, _) => rule,
            };
            match &mut self.cleanup {
                Cleanup::KeepNewest(n) => ui.add(egui::DragValue::new(n).range(0..=1000)),
                Cleanup::OlderThanDays(d) => ui.add(egui::DragValue::new(d).range(0..=3650)),
            };
            let now = SystemTime::now();
            let old = self.cleanup_candidates(now);
            if ui
                .add_enabled(
                    !old.is_empty(),
                    egui::Button::new(
                        names
                            .text("Select {count}")
                            .replace("{count}", &old.len().to_string()),
                    ),
                )
                .on_hover_text(
                    names
                        .text("Check the backups matched by the rule (then delete them)")
                        .to_string(),
                )
                .clicked()
            {
                self.select_cleanup_candidates(now);
            }
        });
    }
    fn details(
        &mut self,
        ui: &mut Ui,
        names: Names,
        current: Option<&Result<SaveSummary, String>>,
        action: &mut Option<BackupAction>,
    ) {
        let Some((path, preview)) = &self.preview else {
            ui.weak(
                names
                    .text("Select a backup to see what it contains.")
                    .to_string(),
            );
            return;
        };
        let path = path.clone();
        ui.label(RichText::new(file_name(&path)).monospace().strong());
        let backup = match preview {
            Ok(summary) => Some(summary.clone()),
            Err(error) => {
                ui.colored_label(
                    colors::BAD,
                    format!("⚠ {}: {error}", names.text("The backup cannot be read")),
                );
                None
            }
        };
        if let Some(backup) = &backup {
            let current = match current {
                Some(Ok(summary)) => Some(summary),
                Some(Err(error)) => {
                    ui.colored_label(
                        colors::WARN,
                        format!(
                            "⚠ {}: {error}",
                            names.text("The current save cannot be read")
                        ),
                    );
                    None
                }
                None => None,
            };
            comparison(ui, names, backup, current);
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    backup.is_some() && self.target.is_some(),
                    egui::Button::new(format!("⟲ {}", names.text("Restore"))),
                )
                .on_hover_text(
                    names
                        .text("Replace the current save with this backup (the current file is backed up first)")
                        .to_string(),
                )
                .clicked()
                && let Some(target) = self.target.clone()
            {
                self.confirm_restore = Some((path.clone(), target));
            }
            if ui
                .add_enabled(
                    backup.is_some(),
                    egui::Button::new(format!("📂 {}", names.text("Open"))),
                )
                .on_hover_text(names.text("Read-only backup").to_string())
                .clicked()
            {
                *action = Some(BackupAction::Open(path.clone()));
            }
            if ui.add_enabled(backup.is_some() && current.is_some(),egui::Button::new(names.text("Compare all fields").into_owned())).clicked(){
                *action=Some(BackupAction::Compare(path.clone()));
            }
            if ui
                .button(format!("🗑 {}", names.text("Delete")))
                .clicked()
            {
                self.confirm_delete = Some(vec![path.clone()]);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::interface_language::InterfaceLanguage;

    #[test]
    fn backup_selection_cleanup_and_restore_are_scoped_to_one_slot() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("run.sv");
        let b = dir.path().join("run_2.sv");
        for path in [&a, &b] {
            std::fs::write(path, b"example").unwrap();
        }
        let first = save::create_backup(&a).unwrap();
        let other = save::create_backup(&b).unwrap();
        std::fs::remove_file(&b).unwrap();

        let mut browser = BackupBrowser::default();
        browser.show_for(Some(a.clone()));
        assert_eq!(browser.sources, BTreeSet::from([a.clone(), b.clone()]));
        assert_eq!(browser.selected.as_ref(), Some(&first));
        browser.cleanup = Cleanup::KeepNewest(0);
        assert_eq!(browser.select_cleanup_candidates(SystemTime::now()), 1);
        assert_eq!(browser.checked().collect::<Vec<_>>(), [first.as_path()]);
        browser.confirm_delete = Some(vec![first.clone()]);
        browser.confirm_restore = Some((first, a));
        browser.refresh(Some(b));
        assert_eq!(browser.selected, Some(other));
        assert!(browser.checked.is_empty());
        assert!(browser.confirm_delete.is_none());
        assert!(browser.confirm_restore.is_none());
    }

    #[test]
    fn browser_previews_the_newest_backup_and_fits_the_screen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(save::SAVE_FILE_NAME);
        let mut data = serde_json::json!({"body": {}, "limbs": [], "items": [], "biome": 0});
        std::fs::write(&path, save::encode(&data, save::SaveFormat::Gzip)).unwrap();
        save::create_backup(&path).unwrap();
        data["biome"] = 3.into();

        let mut browser = BackupBrowser::default();
        browser.show_for(Some(path.clone()));
        assert_eq!(browser.len(), 1);

        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 500.0));
        let names = Names {
            locale: None,
            interface_language: InterfaceLanguage::from_code(None, None),
        };
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let current = Some(SaveSummary::of(&data));
                browser.show(ui.ctx(), names, current);
            });
            output.textures_delta.clear();
        }
        let (_, preview) = browser.preview.as_ref().expect("newest backup previewed");
        assert_eq!(preview.as_ref().unwrap().biome, Some(0));
        let rect = browser.rect.expect("backup window shown");
        assert!(
            screen.contains_rect(rect),
            "backup window {rect:?} leaves the screen"
        );
    }
    #[test]
    fn checks_survive_a_periodic_refresh_and_cleanup_picks_old_backups() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(save::SAVE_FILE_NAME);
        std::fs::write(&path, b"x").unwrap();
        let first = save::create_backup(&path).unwrap();
        let second = save::create_backup(&path).unwrap();

        let mut browser = BackupBrowser::default();
        browser.show_for(Some(path.clone()));
        browser.checked.insert(first.clone());
        browser.confirm_delete = Some(vec![first.clone()]);
        browser.confirm_restore = Some((first.clone(), path.clone()));

        // Nothing changed: the state is kept as is.
        browser.refresh_if_changed(Some(path.clone()));
        assert_eq!(browser.confirm_delete, Some(vec![first.clone()]));
        assert_eq!(browser.confirm_restore, Some((first.clone(), path.clone())));

        // A new backup appears: the list grows, checks stay.
        let third = save::create_backup(&path).unwrap();
        browser.refresh_if_changed(Some(path.clone()));
        assert_eq!(browser.len(), 3);
        assert_eq!(browser.checked().collect::<Vec<_>>(), [first.as_path()]);

        // The checked backup disappears: its check and confirmation go too.
        save::delete_backup(&first).unwrap();
        browser.refresh_if_changed(Some(path.clone()));
        assert_eq!(browser.checked().count(), 0);
        assert_eq!(browser.confirm_delete, None);
        assert_eq!(browser.confirm_restore, None);

        let old = save::old_backups(&browser.list, Cleanup::KeepNewest(1), SystemTime::now());
        assert_eq!(old.len(), 1);
        assert!(old[0] == second || old[0] == third);
    }
}
