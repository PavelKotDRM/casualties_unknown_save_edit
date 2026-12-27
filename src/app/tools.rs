//! Editing tools, shared by the welcome screen and the document views.
use super::*;
mod planner;
mod presets;
mod review;
mod updates;

enum ConflictChoice {
    Reload,
    SaveAs,
    Overwrite,
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum Panel {
    Changes,
    Checks,
    Presets,
    Planner,
    Updates,
}
impl Panel {
    fn title(self) -> &'static str {
        match self {
            Self::Changes => "Changes and comparison",
            Self::Checks => "Save diagnostics",
            Self::Presets => "Character presets",
            Self::Planner => "Crafting planner",
            Self::Updates => "Check for updates",
        }
    }
}

#[derive(Default)]
pub(super) struct Tools {
    pub(in crate::app) panel: Option<Panel>,
    pub(in crate::app) slots: super::view::slots::Browser,
    reference: Option<SaveFile>,
    compare_target: Option<SaveFile>,
    pub(in crate::app) issues: Vec<save::Issue>,
    filter: String,
    presets: presets::State,
    updates: updates::State,
    planner: planner::State,
    pub(super) conflict: Option<Option<Vec<u8>>>,
    pub(super) after_save: Option<Pending>,
}
impl Tools {
    pub(in crate::app) fn show_changes(&mut self) {
        self.panel = Some(Panel::Changes);
        self.reference = None;
        self.compare_target = None;
        self.filter.clear();
    }
    pub(super) fn reset_document(&mut self) {
        self.reference = None;
        self.compare_target = None;
        self.filter.clear();
        self.panel = None;
        self.conflict = None;
        self.after_save = None;
    }
}
impl EditorApp {
    pub(in crate::app) fn recheck_document(&mut self) {
        self.tools.issues = self
            .save
            .as_ref()
            .map(|file| save::inspect(&file.data))
            .unwrap_or_default();
    }
    pub(super) fn viewing_backup(&self) -> bool {
        self.save
            .as_ref()
            .is_some_and(|file| save::is_backup(&file.path))
    }
    pub(super) fn accept_overwrite(&mut self) {
        if let Some(expected) = self.tools.conflict.take() {
            self.save_checked(Some(expected.as_deref()));
        }
    }
    pub(in crate::app) fn tools_menu(&mut self, ui: &mut Ui, lang: InterfaceLanguage) {
        ui.menu_button(lang.text("Tools").into_owned(), |ui| {
            for panel in [
                Panel::Changes,
                Panel::Checks,
                Panel::Presets,
                Panel::Planner,
                Panel::Updates,
            ] {
                let enabled = match panel {
                    Panel::Updates => true,
                    Panel::Planner => self.game_ready() && self.save.is_some(),
                    _ => self.save.is_some(),
                };
                if ui
                    .add_enabled(
                        enabled,
                        egui::Button::new(lang.text(panel.title()).into_owned()),
                    )
                    .clicked()
                {
                    if panel == Panel::Changes {
                        self.tools.show_changes();
                    }
                    self.tools.panel = Some(panel);
                    ui.close();
                }
            }
        });
    }
    pub(super) fn tool_windows(&mut self, ctx: &egui::Context) {
        let pack = self.selected_interface_pack();
        let language =
            InterfaceLanguage::from_code(Some(&self.config.interface_language), pack.as_deref());
        if let Some(panel) = self.tools.panel {
            let mut open = true;
            ui::bounded_window(
                ctx,
                language.text(panel.title()).into_owned(),
                egui::vec2(740.0, 530.0),
                395.0,
            )
            .open(&mut open)
            .show(ctx, |ui| {
                if self.raw.text_dirty && panel != Panel::Updates {
                    ui.colored_label(
                        colors::WARN,
                        language
                            .text("Apply or revert the unapplied raw text changes first.")
                            .into_owned(),
                    );
                    return;
                }
                match panel {
                    Panel::Changes => self.review_changes(ui, language),
                    Panel::Checks => self.checks(ui, language),
                    Panel::Presets => self.presets_ui(ui, language),
                    Panel::Planner => self.planner_ui(ui, language),
                    Panel::Updates => self.tools.updates.show(ui, language),
                }
            });
            if !open {
                self.tools.panel = None;
            }
        }
        if let Some(disk) = &self.tools.conflict {
            let exists = disk.is_some();
            let mut action = None;
            let message = if exists {
                "The file changed on disk. Overwriting it will back up the disk version."
            } else {
                "This slot is missing. Saving here will recreate it."
            };
            let replace = if exists {
                "Overwrite with my version"
            } else {
                "Recreate slot"
            };
            egui::Modal::new(egui::Id::unique("save_version_conflict")).show(ctx, |ui| {
                ui.set_width(440.0);
                ui.heading(language.text("Choose a save version").into_owned());
                if let Some(file) = &self.save {
                    ui.monospace(file.path.display().to_string());
                }
                ui.label(language.text(message).into_owned());
                ui.horizontal_wrapped(|ui| {
                    if exists
                        && ui
                            .button(
                                language
                                    .text("Load disk version and discard edits")
                                    .into_owned(),
                            )
                            .clicked()
                    {
                        action = Some(ConflictChoice::Reload);
                    }
                    if ui.button(language.text("Save as…").into_owned()).clicked() {
                        action = Some(ConflictChoice::SaveAs);
                    }
                    if ui
                        .button(RichText::new(language.text(replace)).color(colors::WARN))
                        .clicked()
                    {
                        action = Some(ConflictChoice::Overwrite);
                    }
                    if ui.button(language.text("Cancel").into_owned()).clicked() {
                        action = Some(ConflictChoice::Cancel);
                    }
                });
            });
            if let Some(choice) = action {
                let pending = self.tools.after_save.take();
                match choice {
                    ConflictChoice::Reload => {
                        self.tools.conflict = None;
                        self.perform(Pending::Reload);
                    }
                    ConflictChoice::SaveAs => {
                        self.tools.conflict = None;
                        self.save_as();
                    }
                    ConflictChoice::Overwrite => self.accept_overwrite(),
                    ConflictChoice::Cancel => {
                        self.tools.conflict = None;
                        return;
                    }
                }
                if self.tools.conflict.is_some() {
                    self.tools.after_save = pending;
                } else if !self.is_dirty()
                    && let Some(next) = pending
                {
                    let close = matches!(next, Pending::Close);
                    self.perform(next);
                    if close {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }
    }
}
