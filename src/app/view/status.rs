use super::*;

impl EditorApp {
    pub(in crate::app) fn status_bar(&mut self, ui: &mut Ui) {
        let pack = self.selected_interface_pack();
        let language =
            InterfaceLanguage::from_code(Some(&self.config.interface_language), pack.as_deref());
        ui.horizontal(|ui| {
            if self.loading.is_some() {
                ui.spinner();
                ui.weak(language.text("Reading game data…").into_owned());
            }
            let mut choose_slot = false;
            if let Some(file) = &self.save {
                if self.disk_seen == Some(None) {
                    choose_slot = ui
                        .button(RichText::new(language.text("File missing")).color(colors::WARN))
                        .on_hover_text(language.text("Save slots…").to_string())
                        .clicked();
                } else if self.is_dirty() {
                    if ui
                        .button(
                            RichText::new(format!("● {}", language.text("modified")))
                                .color(colors::WARN),
                        )
                        .on_hover_text(language.text("Changes and comparison").into_owned())
                        .clicked()
                    {
                        self.tools.show_changes();
                    }
                } else {
                    ui.colored_label(colors::GOOD, format!("✔ {}", language.text("saved")));
                }
                if !self.tools.issues.is_empty() {
                    let color = if self.tools.issues.iter().any(|issue| issue.blocking) {
                        colors::BAD
                    } else {
                        colors::WARN
                    };
                    if ui
                        .small_button(
                            RichText::new(format!("⚠ {}", self.tools.issues.len())).color(color),
                        )
                        .on_hover_text(language.text("Save diagnostics").into_owned())
                        .clicked()
                    {
                        self.tools.panel = Some(tools::Panel::Checks);
                    }
                }
                ui.separator();
                let filename = file.path.file_name().unwrap_or_default().to_string_lossy();
                let label = self
                    .config
                    .slot_names
                    .get(file.path.to_string_lossy().as_ref())
                    .map_or(filename.as_ref(), String::as_str);
                ui.add(egui::Label::new(RichText::new(label).monospace()).truncate())
                    .on_hover_text(format!(
                        "{}\n{}",
                        language.text("Current file"),
                        file.path.display()
                    ));
                ui.weak(match file.format {
                    SaveFormat::Gzip => "gzip",
                    SaveFormat::PlainJson => "plain JSON",
                });
                if let Some(b) = &self.last_backup {
                    ui.separator();
                    ui.weak(format!("🗄 {}", language.text("Backup")))
                        .on_hover_text(b.display().to_string());
                }
            }
            if choose_slot {
                self.refresh_slots();
                self.slot_picker_open = true;
            }
            let mut report = None;
            if let Some((text, level, at)) = &self.status {
                let color = match level {
                    Level::Info => ui.visuals().text_color(),
                    Level::Success => colors::GOOD,
                    Level::Error => colors::BAD,
                };
                if *level == Level::Error || at.elapsed() < Duration::from_secs(12) {
                    ui.separator();
                    if *level == Level::Error
                        && ui
                            .small_button("🐞")
                            .on_hover_text(language.text("Report this problem…").to_string())
                            .clicked()
                    {
                        report = Some(text.clone());
                    }
                    let width = (ui.available_width() - 175.0).max(40.0);
                    ui.add_sized(
                        [width, ui.spacing().interact_size.y],
                        egui::Label::new(RichText::new(text).color(color)).truncate(),
                    )
                    .on_hover_text(text);
                }
            }
            if let Some(title) = report {
                self.report.open_with(title);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.weak(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .on_hover_text(language.text("Editor version").to_string());
                ui::about::game_version_label(
                    ui,
                    Names {
                        locale: self.locale.as_ref(),
                        interface_language: language,
                    },
                    self.game_info.as_ref(),
                );
            });
        });
    }
}
