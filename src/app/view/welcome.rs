use super::*;

impl EditorApp {
    pub(in crate::app) fn welcome(&mut self, ui: &mut Ui) {
        let game_ready = self.game_ready();
        let pack = self.selected_interface_pack();
        let language =
            InterfaceLanguage::from_code(Some(&self.config.interface_language), pack.as_deref());
        let height = ui.available_height();
        egui::ScrollArea::vertical().id_salt("welcome").show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((height * 0.08).min(60.0));
                ui.set_max_width(ui.available_width().min(660.0));
                ui.label(
                    RichText::new(language.text("Casualties Unknown — Save Editor").to_string())
                        .size(28.0)
                        .strong(),
                );
                ui.weak(format!(
                    "{} v{}",
                    language.text("Editor"),
                    env!("CARGO_PKG_VERSION")
                ));
                ui::about::game_version_label(
                    ui,
                    Names {
                        locale: self.locale.as_ref(),
                        interface_language: language,
                    },
                    self.game_info.as_ref(),
                );
                ui.add_space(10.0);
                if !game_ready && self.loading.is_none() {
                    ui.colored_label(colors::WARN, language.text("Game data unavailable. Select the game folder in Game data.").to_string());
                }
                ui.heading(language.text("Save slots").to_string());
                self.slot_list(ui, language, (height - 385.0).clamp(110.0, 360.0));
                ui.add_space(6.0);
                if ui.button(format!("📂 {}", language.text("Open another file…"))).clicked() {
                    self.open_dialog();
                }
                ui.add_space(6.0);
                if ui.add_enabled(game_ready && save::can_create_new_game(), egui::Button::new(format!("🆕 {}", language.text("Create new save…")))).on_disabled_hover_text(language.text(if game_ready {
                    "New-run generation is unavailable: start a run in the game and open its save instead"
                } else {
                    "Game data unavailable. Select the game folder in Game data."
                }).to_string()).clicked() {
                    self.request(Pending::NewSave);
                }
                ui.add_space(6.0);
                if ui.button(format!("📖 {}", language.text("Game wiki"))).clicked() {
                    self.wiki.open = true;
                }
                ui.add_space(6.0);
                if ui.button(format!("🗄 {}", language.text("Backups…"))).clicked() {
                    self.open_backups();
                }
                ui.add_space(6.0);
                if ui.button(format!("🏆 {}", language.text("Achievements"))).clicked() {
                    self.achievements_ui.open = true;
                }
                ui.add_space(6.0);
                ui.weak(language.text("A timestamped backup is created in SaveEditorBackups every time a save is opened.").to_string());
            });
        });
    }
}
