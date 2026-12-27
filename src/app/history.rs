//! Bounded undo/redo history for the current save.

use serde_json::Value;

use super::EditorApp;

const MAX_UNDO: usize = 200;

use crate::save::{Change, changes};
use std::collections::VecDeque;
pub(super) struct UndoStack {
    committed: Value,
    undo: VecDeque<Vec<Change>>,
    redo: Vec<Vec<Change>>,
}

impl UndoStack {
    pub(super) fn new(committed: Value) -> Self {
        Self {
            committed,
            undo: Default::default(),
            redo: Vec::new(),
        }
    }
    fn reset(&mut self, committed: Value) {
        *self = Self::new(committed);
    }
    pub(in crate::app) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub(in crate::app) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub(in crate::app) fn has_uncommitted(&self, current: &Value) -> bool {
        current != &self.committed
    }
    fn commit(&mut self, current: &Value) -> bool {
        let delta = changes(&self.committed, current);
        if delta.is_empty() {
            return false;
        }
        if self.undo.len() == MAX_UNDO {
            self.undo.pop_front();
        }
        self.undo.push_back(delta);
        self.committed.clone_from(current);
        self.redo.clear();
        true
    }
    fn undo(&mut self, current: &Value) -> Option<Value> {
        self.commit(current);
        let step = self.undo.pop_back()?;
        for change in step.iter().rev() {
            change.apply(&mut self.committed, false);
        }
        self.redo.push(step);
        Some(self.committed.clone())
    }
    fn redo(&mut self, current: &Value) -> Option<Value> {
        if self.commit(current) {
            return None;
        }
        let step = self.redo.pop()?;
        for change in &step {
            change.apply(&mut self.committed, true);
        }
        self.undo.push_back(step);
        Some(self.committed.clone())
    }
}

impl EditorApp {
    /// Whether the current document differs from the file on disk.
    pub fn is_dirty(&self) -> bool {
        self.raw.text_dirty
            || self
                .save
                .as_ref()
                .is_some_and(|save| save.data != self.clean)
    }

    pub(in crate::app) fn reset_history(&mut self) {
        let data = self
            .save
            .as_ref()
            .map_or(Value::Null, |save| save.data.clone());
        self.clean = data.clone();
        self.history.reset(data);
        self.disk_seen = self
            .save
            .as_ref()
            .map(|file| Some(super::hash_bytes(&file.disk_bytes)));
        self.raw.text.clear();
        self.raw.text_dirty = false;
        self.raw.text_error = None;
        self.inventory = Default::default();
        self.tools.reset_document();
        self.recheck_document();
        self.sync_backup_target();
    }

    /// Records the current document in the undo history if it changed.
    pub(in crate::app) fn commit(&mut self) {
        let Some(save) = &self.save else {
            return;
        };
        if self.history.commit(&save.data) {
            if !self.raw.text_dirty {
                self.raw.text.clear();
            }
            self.recheck_document();
        }
    }

    pub(in crate::app) fn undo(&mut self) {
        if self.raw.text_dirty {
            return;
        }
        self.commit();
        let Some(save) = self.save.as_mut() else {
            return;
        };
        let Some(previous) = self.history.undo(&save.data) else {
            return;
        };
        save.data = previous;
        self.inventory = Default::default();
        self.raw.text.clear();
        self.recheck_document();
    }

    pub(in crate::app) fn redo(&mut self) {
        if self.raw.text_dirty {
            return;
        }
        let Some(save) = self.save.as_mut() else {
            return;
        };
        let Some(next) = self.history.redo(&save.data) else {
            return;
        };
        save.data = next;
        self.inventory = Default::default();
        self.raw.text.clear();
        self.recheck_document();
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::UndoStack;
    use serde_json::json;

    fn app() -> EditorApp {
        EditorApp {
            tools: Default::default(),
            save: None,
            slots: Default::default(),
            slot_picker_open: false,
            clean: Value::Null,
            history: UndoStack::new(Value::Null),
            tab: Tab::Overview,
            status: None,
            last_backup: None,
            config: Config {
                auto_refresh: false,
                ..Default::default()
            },
            languages: Vec::new(),
            interface_packs: Vec::new(),
            locale: None,
            item_stats: HashMap::new(),
            item_effects: Default::default(),
            crafting: Vec::new(),
            crafting_icons: HashMap::new(),
            crafting_icons_error: None,
            drop_sources: Vec::new(),
            game_info: None,
            limbs: Default::default(),
            inventory: Default::default(),
            raw: Default::default(),
            backups: Default::default(),
            about_open: false,
            pending: None,
            new_save_wizard: None,
            progress: GameProgress::unknown("Test game data unavailable".into()),
            achievements: None,
            achievements_stamp: None,
            achievements_ui: Default::default(),
            last_refresh: Instant::now(),
            loading: None,
            game_stamp: Vec::new(),
            disk_seen: None,
            wiki: Default::default(),
            allow_close: false,
            title: String::new(),
            ctx: egui::Context::default(),
            cjk_font: false,
            error_log: Default::default(),
            item_sync_error: None,
            crash: None,
            report: Default::default(),
        }
    }

    #[test]
    fn startup_respects_explicit_paths_and_only_auto_opens_a_single_slot() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join(save::new_slot_name());
        let second = dir.path().join("save.sv");
        let bytes = save::encode(
            &json!({"body": {}, "limbs": [], "items": [], "character": 0, "cId": 321, "biome": 3, "runTime": 75}),
            SaveFormat::Gzip,
        );
        std::fs::write(&first, &bytes).unwrap();
        let folder = Some(dir.path().to_owned());
        let mut single = app();
        single.open_startup(None, folder.clone());
        assert_eq!(single.save.as_ref().unwrap().path, first);
        assert_eq!(save::list_backups(&first).len(), 1);

        std::fs::write(&second, &bytes).unwrap();
        let mut multiple = app();
        multiple.open_startup(None, folder.clone());
        assert!(multiple.save.is_none());
        assert_eq!(multiple.slots.entries.len(), 2);
        let ctx = multiple.ctx.clone();
        let mut frame = ctx.run_ui(Default::default(), |ui| multiple.welcome(ui));
        frame.textures_delta.clear();
        let previews = frame
            .shapes
            .iter()
            .filter(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text)
                if text.galley.text().contains("#321") && text.galley.text().contains("Layer 4")
                    && text.galley.text().contains("0:01:15"))
            })
            .count();
        assert_eq!(previews, 2);
        assert_eq!(save::list_backups(&first).len(), 1);
        multiple.open_startup(Some(second.clone()), folder);
        assert_eq!(multiple.save.as_ref().unwrap().path, second);
        multiple.open_backups();
        multiple.request(Pending::Open(first.clone()));
        assert_eq!(multiple.backups.target(), Some(first.as_path()));
        assert_eq!(multiple.backups.len(), 2);
    }

    #[test]
    fn raw_draft_survives_slot_switch_requests_disk_writes_and_failures() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("slot.sv");
        let mut data = json!({"body": {}, "limbs": [], "items": [], "runTime": 12});
        std::fs::write(&path, save::encode(&data, SaveFormat::Gzip)).unwrap();
        let mut app = app();
        app.open(&path);
        app.raw.text = "unfinished JSON".into();
        app.raw.text_dirty = true;
        assert!(app.is_dirty());
        app.tab = Tab::Raw;
        app.select_tab(Tab::Inventory);
        assert_eq!(app.tab, Tab::Raw);
        assert!(app.raw.text_mode && app.raw.text_dirty);
        app.request(Pending::Open(dir.path().join("missing.sv")));
        assert!(matches!(app.pending, Some(Pending::Open(_))));
        let pending = app.pending.take().unwrap();
        app.perform(pending);
        data["runTime"] = json!(20);
        std::fs::write(&path, save::encode(&data, SaveFormat::Gzip)).unwrap();
        app.check_open_save();
        app.save();
        assert_eq!(app.tab, Tab::Raw);
        assert!(app.raw.text_mode && app.raw.text_dirty);
        assert_eq!(app.raw.text, "unfinished JSON");
        assert_eq!(app.save.as_ref().unwrap().data["runTime"], 12);
        assert_eq!(SaveFile::load(&path).unwrap().data, data);
        app.request(Pending::Close);
        assert!(matches!(app.pending, Some(Pending::Close)));
    }

    #[test]
    fn a_bad_external_save_cannot_report_success_or_replace_the_document() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("slot.sv");
        let data = json!({"body": {}, "limbs": [], "items": []});
        std::fs::write(&path, save::encode(&data, SaveFormat::Gzip)).unwrap();
        let mut app = app();
        app.open(&path);
        std::fs::write(&path, b"incomplete").unwrap();
        app.check_open_save();
        assert!(matches!(app.status, Some((_, Level::Error, _))));
        assert_eq!(app.save.as_ref().unwrap().data, data);
        std::fs::remove_file(&path).unwrap();
        app.check_open_save();
        assert_eq!(app.disk_seen, Some(None));
        assert!(!path.exists());
        app.save();
        assert!(app.tools.conflict.is_some());
        assert!(!path.exists());
        app.accept_overwrite();
        assert_eq!(SaveFile::load(&path).unwrap().data, data);
        assert!(matches!(app.disk_seen, Some(Some(_))));
    }

    #[test]
    #[allow(deprecated)]
    fn opening_and_reloading_are_clean_but_real_edits_need_confirmation() {
        for format in [SaveFormat::Gzip, SaveFormat::PlainJson] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("first.sv");
            let document = json!({"body": {}, "limbs": [], "items": [], "runTime": 12.5});
            let bytes = save::encode(&document, format);
            std::fs::write(&path, &bytes).unwrap();
            let mut app = app();
            app.open(&path);
            assert!(
                !app.is_dirty(),
                "opening a save must establish its clean baseline"
            );
            assert!(!app.history.can_undo());
            assert!(!app.history.can_redo());

            let context = app.ctx.clone();
            let mut output = context.run_ui(Default::default(), |ui| app.central(ui));
            output.textures_delta.clear();
            app.commit();
            assert!(!app.is_dirty());
            assert!(!app.history.can_undo());
            assert_eq!(app.save.as_ref().unwrap().data, document);
            assert_eq!(std::fs::read(&path).unwrap(), bytes);

            app.save.as_mut().unwrap().data["runTime"] = json!(20.0);
            app.commit();
            assert!(app.is_dirty());
            app.request(Pending::Close);
            assert!(matches!(app.pending, Some(Pending::Close)));
            assert!(!app.allow_close);
            app.pending = None;
            app.undo();
            assert!(
                !app.is_dirty(),
                "undoing to the loaded document must be clean"
            );
            app.redo();
            assert!(app.is_dirty());

            app.perform(Pending::Reload);
            assert!(!app.is_dirty());
            assert!(!app.history.can_undo());
            assert!(!app.history.can_redo());
            assert_eq!(app.save.as_ref().unwrap().data, document);

            let other = directory.path().join("second.sv");
            let other_document = json!({"body": {}, "limbs": [], "items": [], "runTime": 99.0});
            std::fs::write(&other, save::encode(&other_document, format)).unwrap();
            app.request(Pending::Open(other.clone()));
            assert!(
                app.pending.is_none(),
                "switching an unedited save needs no prompt"
            );
            assert_eq!(app.save.as_ref().unwrap().path, other);
            assert_eq!(app.save.as_ref().unwrap().data, other_document);
            assert!(!app.is_dirty());
            app.request(Pending::Close);
            assert!(app.pending.is_none());
            assert!(app.allow_close);
        }
    }

    #[test]
    fn edits_are_grouped_and_new_commits_discard_redo() {
        let mut history = UndoStack::new(json!(0));
        assert!(history.commit(&json!(1)));
        assert!(history.commit(&json!(2)));
        assert_eq!(history.undo(&json!(2)), Some(json!(1)));
        assert_eq!(history.redo(&json!(1)), Some(json!(2)));
        assert!(history.commit(&json!(3)));
        assert!(!history.can_redo());
        assert_eq!(history.undo(&json!(3)), Some(json!(2)));
    }

    #[test]
    fn restore_waits_for_unsaved_changes_and_preserves_them_on_error() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("save.sv");
        let document = json!({"body": {}, "limbs": [], "items": [], "runTime": 12});
        std::fs::write(&path, save::encode(&document, SaveFormat::Gzip)).unwrap();
        let backup = save::create_backup(&path).unwrap();
        let mut app = app();
        app.load(&path, false);
        app.save.as_mut().unwrap().data["runTime"] = json!(20);
        app.backup_action(ui::backups::BackupAction::Restore {
            backup: backup.clone(),
            target: path.clone(),
        });
        assert!(matches!(app.pending, Some(Pending::RestoreBackup { .. })));
        assert_eq!(app.save.as_ref().unwrap().data["runTime"], json!(20));

        std::fs::write(&backup, b"corrupted").unwrap();
        let pending = app.pending.take().unwrap();
        app.perform(pending);
        assert!(app.is_dirty());
        assert_eq!(app.save.as_ref().unwrap().data["runTime"], json!(20));
        assert_eq!(save::SaveFile::load(&path).unwrap().data, document);
    }

    #[test]
    fn restore_refuses_unapplied_raw_text() {
        let mut app = app();
        app.raw.text_dirty = true;
        app.backup_action(ui::backups::BackupAction::Restore {
            backup: PathBuf::from("backup"),
            target: PathBuf::from("save"),
        });
        assert!(app.pending.is_none());
        assert!(matches!(app.status, Some((_, Level::Error, _))));
        assert!(app.raw.text_dirty);
    }

    #[test]
    fn successful_restore_opens_a_clean_document_and_resets_history() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("save.sv");
        let document = json!({"body": {}, "limbs": [], "items": [], "runTime": 12});
        std::fs::write(&path, save::encode(&document, SaveFormat::Gzip)).unwrap();
        let backup = save::create_backup(&path).unwrap();
        let mut app = app();
        app.load(&path, false);
        app.save.as_mut().unwrap().data["runTime"] = json!(20);
        app.commit();

        app.restore_backup(&backup, &path);
        assert_eq!(app.save.as_ref().unwrap().data, document);
        assert!(!app.is_dirty());
        assert!(!app.history.can_undo());
        assert!(app.last_backup.as_ref().unwrap().is_file());
    }

    #[test]
    fn tool_windows_render_in_russian_without_touching_the_document() {
        use crate::app::tools::Panel;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.sv");
        let data = json!({"body":{"skills":{"INT":10}},"limbs":[],"items":[],"character":0});
        std::fs::write(&path, save::encode(&data, SaveFormat::Gzip)).unwrap();
        let mut app = app();
        app.load(&path, false);
        app.config.interface_language = "ru".into();
        let ctx = app.ctx.clone();
        for panel in [
            Panel::Changes,
            Panel::Checks,
            Panel::Presets,
            Panel::Planner,
            Panel::Updates,
        ] {
            app.tools.panel = Some(panel);
            for _ in 0..2 {
                let mut output = ctx.run_ui(Default::default(), |ui| app.tool_windows(ui.ctx()));
                output.textures_delta.clear();
                assert!(!output.shapes.is_empty());
            }
        }
        assert!(!app.is_dirty());
        assert_eq!(app.save.unwrap().data, data);
    }

    #[test]
    fn delta_history_keeps_only_the_changed_leaf_and_invalidates_redo_on_new_edits() {
        let mut source = json!({"body":{"health":80},"huge":vec![42;10000]});
        let mut history = UndoStack::new(source.clone());
        source["body"]["health"] = 91.into();
        history.commit(&source);
        let step = history.undo.back().unwrap();
        assert_eq!(step.len(), 1);
        assert_eq!(step[0].label(), "$.body.health");
        let mut restored = history.undo(&source).unwrap();
        restored["body"]["health"] = 95.into();
        assert!(history.redo(&restored).is_none());
        assert_eq!(history.undo(&restored).unwrap()["body"]["health"], 80);
    }

    #[test]
    fn undo_history_is_bounded() {
        let mut history = UndoStack::new(json!(0));
        for value in 1..=201 {
            history.commit(&json!(value));
        }

        assert_eq!(history.undo(&json!(201)), Some(json!(200)));
        for value in (1..=199).rev() {
            assert_eq!(history.undo(&json!((value + 1))), Some(json!(value)));
        }
        assert!(!history.can_undo());
    }
}
