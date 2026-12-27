use super::*;

fn short(v: Option<&Value>) -> String {
    let Some(value) = v else {
        return "—".into();
    };
    let text = value.to_string();
    if text.chars().count() > 68 {
        format!("{}…", text.chars().take(65).collect::<String>())
    } else {
        text
    }
}
impl EditorApp {
    pub(in crate::app) fn compare_backup(&mut self, path: &Path, target: &Path) {
        let other = if self.save.as_ref().is_some_and(|s| s.path == target) {
            None
        } else {
            match SaveFile::load(target) {
                Ok(file) => Some(file),
                Err(e) => {
                    self.error("Cannot compare", e);
                    return;
                }
            }
        };
        if let Ok(reference) = SaveFile::load(path).map_err(|e| self.error("Cannot compare", e)) {
            self.tools.reference = Some(reference);
            self.tools.compare_target = other;
            self.tools.filter.clear();
            self.tools.panel = Some(Panel::Changes);
        }
    }

    pub(in crate::app) fn compare_to(&mut self, path: &Path) {
        match SaveFile::load(path) {
            Ok(file) => {
                self.tools.compare_target = None;
                self.tools.reference = Some(file);
                self.tools.panel = Some(Panel::Changes);
                self.tools.filter.clear();
            }
            Err(error) => self.error("Cannot compare", error),
        }
    }

    pub(super) fn review_changes(&mut self, ui: &mut Ui, lang: InterfaceLanguage) {
        let readonly = self.viewing_backup();
        ui.horizontal_wrapped(|ui| {
            if self.save.is_some()
                && ui
                    .selectable_label(
                        self.tools.reference.is_none(),
                        lang.text("Since last save").into_owned(),
                    )
                    .clicked()
            {
                self.tools.reference = None;
                self.tools.compare_target = None;
            }
            if self.save.is_some()
                && ui
                    .button(lang.text("Compare with file…").into_owned())
                    .clicked()
            {
                let mut dialog = rfd::FileDialog::new().add_filter("Save", &["sv", "json"]);
                if let Some(dir) = self.current_dir() {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(path) = dialog.pick_file() {
                    self.compare_to(&path);
                }
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.tools.filter)
                    .hint_text(lang.text("Search fields or values").into_owned())
                    .desired_width(200.0),
            );
        });
        let Some(file) = self.tools.compare_target.as_ref().or(self.save.as_ref()) else {
            return;
        };
        let reference = self.tools.reference.as_ref();
        if let Some(other) = reference {
            ui.weak(format!(
                "{} → {}",
                other.path.display(),
                file.path.display()
            ));
        }
        let before = reference.map_or(&self.clean, |other| &other.data);
        let changes = save::changes(before, &file.data);
        if changes.is_empty() {
            ui.label(lang.text("No differences").into_owned());
            return;
        }
        let query = self.tools.filter.to_lowercase();
        let mut revert = None;
        ui.label(format!(
            "{} • {} → {}",
            changes.len(),
            lang.text("Original").as_ref(),
            lang.text("Current save")
        ));
        ui.weak(
            lang.text(
                "Structural edits to inventory and limbs are reverted with their components.",
            )
            .into_owned(),
        );
        egui::ScrollArea::vertical()
            .id_salt("doc_changes")
            .show(ui, |ui| {
                for (i, c) in changes.iter().enumerate() {
                    let path = c.label();
                    if !query.is_empty()
                        && !path.to_lowercase().contains(&query)
                        && ![&c.before, &c.after]
                            .into_iter()
                            .flatten()
                            .any(|v| v.to_string().to_lowercase().contains(&query))
                    {
                        continue;
                    }
                    ui.push_id(i, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if !readonly
                                && reference.is_none()
                                && ui
                                    .small_button(lang.text("Revert field").into_owned())
                                    .clicked()
                            {
                                revert = Some(i);
                            }
                            ui.monospace(path);
                        });
                        ui.horizontal_wrapped(|ui| {
                            for (k, v) in [&c.before, &c.after].into_iter().enumerate() {
                                if k == 1 {
                                    ui.weak("→");
                                }
                                let color = if k == 0 { colors::WARN } else { colors::GOOD };
                                let response = ui.colored_label(color, short(v.as_ref()));
                                if let Some(value) = v {
                                    response.on_hover_text(save::to_pretty_json(value));
                                }
                            }
                        });
                        ui.separator();
                    });
                }
            });
        if let Some(i) = revert {
            let mut data = file.data.clone();
            save::revert_change(&mut data, &changes, i);
            self.apply_document(data);
        }
    }

    pub(super) fn apply_document(&mut self, data: Value) {
        if self.viewing_backup() || self.raw.text_dirty {
            return;
        }
        if let Err(e) = save::validate(&data) {
            self.error("Edit failed", e);
            return;
        }
        self.commit();
        if let Some(save) = self.save.as_mut() {
            save.data = data;
        }
        self.inventory = Default::default();
        self.commit();
    }

    pub(super) fn checks(&mut self, ui: &mut Ui, lang: InterfaceLanguage) {
        let Some(file) = &self.save else {
            return;
        };
        let issues = save::inspect(&file.data);
        if issues.is_empty() {
            ui.colored_label(colors::GOOD, lang.text("No issues found").into_owned());
        }
        if !self.game_ready() {
            ui.weak(
                lang.text("Game data unavailable. Select the game folder in Game data.")
                    .into_owned(),
            );
        }
        let mut repair = None;
        let mut field = None;
        egui::ScrollArea::vertical()
            .id_salt("save_checks")
            .show(ui, |ui| {
                for issue in issues {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            if issue.blocking {
                                colors::BAD
                            } else {
                                colors::WARN
                            },
                            lang.text(issue.message).into_owned(),
                        );
                        if ui.link(&issue.field).clicked() {
                            field = Some(issue.field.clone());
                        }
                        if !self.viewing_backup()
                            && let Some(fix) = issue.repair
                        {
                            let label = match fix {
                                save::Repair::Settings | save::Repair::Recipes => "Add defaults",
                                save::Repair::ClampCondition(_) => "Clamp to 0–100%",
                                save::Repair::DuplicateSetting(_) => "Remove duplicate",
                            };
                            if ui.small_button(lang.text(label).into_owned()).clicked() {
                                repair = Some(fix);
                            }
                        }
                    });
                    ui.separator();
                }
            });
        if let Some(fix) = repair {
            self.commit();
            if let Some(file) = self.save.as_mut() {
                save::repair(&mut file.data, fix);
            }
            self.commit();
        }
        if let Some(path) = field {
            self.select_tab(Tab::Raw);
            self.raw.text_mode = false;
            self.raw.search = path
                .split(['[', ' ', '•'])
                .next()
                .unwrap_or("")
                .split('.')
                .next()
                .unwrap_or("")
                .to_string();
            self.tools.panel = None;
        }
    }
}
