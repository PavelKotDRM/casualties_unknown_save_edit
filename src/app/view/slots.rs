use super::*;
#[derive(Default)]
pub(in crate::app) struct Browser {
    query: String,
    favourites_only: bool,
    order: usize,
    rename: Option<(String, String)>,
}
enum Action {
    Open(PathBuf),
    Compare(PathBuf),
    Duplicate(PathBuf),
    Favourite(String),
    Rename(String, String),
}

impl EditorApp {
    pub(super) fn slot_picker(&mut self, ctx: &egui::Context) {
        if !self.slot_picker_open {
            return;
        }
        let pack = self.selected_interface_pack();
        let language =
            InterfaceLanguage::from_code(Some(&self.config.interface_language), pack.as_deref());
        let mut open = true;
        ui::bounded_window(
            ctx,
            format!("📂 {}", language.text("Save slots")),
            egui::vec2(765.0, 525.0),
            380.0,
        )
        .open(&mut open)
        .show(ctx, |ui| {
            if self.slot_list(ui, language, ui.available_height()) {
                self.slot_picker_open = false;
            }
        });
        self.slot_picker_open &= open;
    }

    /// Returns true when the user has chosen a run.
    pub(super) fn slot_list(
        &mut self,
        ui: &mut Ui,
        language: InterfaceLanguage,
        height: f32,
    ) -> bool {
        let Some(dir) = &self.slots.directory else {
            ui.weak(
                language
                    .text("Cannot determine the save folder.")
                    .to_string(),
            );
            return false;
        };
        ui.weak(dir.display().to_string());
        if let Some(error) = &self.slots.error {
            ui.colored_label(colors::BAD, error.to_string());
            return false;
        }
        if self.slots.entries.is_empty() {
            ui.label(language.text("No saved runs found.").to_string());
            ui.weak(
                language
                    .text(
                        "Save & Quit creates a new .sv file. Loading a run removes only its slot.",
                    )
                    .to_string(),
            );
            return false;
        }
        let names = Names {
            locale: self.locale.as_ref(),
            interface_language: language,
        };
        let browser = &mut self.tools.slots;
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut browser.query)
                    .hint_text(language.text("Search slots").into_owned())
                    .desired_width(163.0),
            );
            ui.checkbox(
                &mut browser.favourites_only,
                language.text("Favourites only").into_owned(),
            );
            let sorts = ["Newest first", "Oldest first", "Name", "Layer", "Run time"];
            egui::ComboBox::from_id_salt("slot_order")
                .selected_text(language.text(sorts[browser.order]))
                .show_ui(ui, |ui| {
                    for (i, key) in sorts.iter().enumerate() {
                        ui.selectable_value(&mut browser.order, i, language.text(key).into_owned());
                    }
                });
        });
        if let Some((key, title)) = &mut browser.rename {
            let mut end = false;
            ui.weak(language.text("The display name stays in the editor. The game filename and backups stay linked.").into_owned());
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(title)
                        .char_limit(64)
                        .hint_text(language.text("Slot name").into_owned()),
                );
                if ui.button(language.text("Apply").into_owned()).clicked() {
                    action = Some(Action::Rename(key.clone(), title.trim().to_owned()));
                    end = true;
                }
                if ui.button(language.text("Cancel").into_owned()).clicked() {
                    end = true;
                }
            });
            if end {
                browser.rename = None;
            }
        }
        let query = browser.query.trim().to_lowercase();
        let mut rows = Vec::with_capacity(self.slots.entries.len());
        for slot in &self.slots.entries {
            let key = slot.path.to_string_lossy().to_string();
            let fav = self.config.favourites.contains(&key);
            if browser.favourites_only && !fav {
                continue;
            }
            let filename = slot.path.file_name().unwrap_or_default().to_string_lossy();
            let label = self
                .config
                .slot_names
                .get(&key)
                .cloned()
                .unwrap_or_default();
            let mut title = match &slot.summary {
                Ok(summary) => slot_title(summary, names),
                Err(_) => language.text("Cannot read save").into_owned(),
            };
            if !label.is_empty() {
                title = format!("{label}  ·  {title}");
            }
            if !format!("{title} {filename}")
                .to_lowercase()
                .contains(&query)
            {
                continue;
            }
            rows.push((slot, key, title, label, fav));
        }
        use std::cmp::Reverse;
        match browser.order {
            1 => rows.reverse(),
            2 => rows.sort_by_key(|r| r.2.to_lowercase()),
            3 => rows.sort_by_key(|r| Reverse(r.0.summary.as_ref().ok().and_then(|s| s.biome))),
            4 => rows.sort_by_key(|r| {
                Reverse(
                    r.0.summary
                        .as_ref()
                        .ok()
                        .and_then(|s| s.run_time)
                        .map(|t| t as u64),
                )
            }),
            _ => {}
        }
        if rows.is_empty() {
            ui.weak(language.text("No matches").into_owned());
        }
        egui::ScrollArea::vertical()
            .id_salt("save_slots")
            .auto_shrink([false, true])
            .max_height(height.min(ui.available_height()).max(85.0))
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    for (slot, key, title, label, fav) in rows {
                        let current = self.save.as_ref().is_some_and(|s| s.path == slot.path);
                        let filename = slot.path.file_name().unwrap_or_default().to_string_lossy();
                        let modified = slot.modified.map_or_else(
                            || language.text("unknown date").into_owned(),
                            |t| {
                                chrono::DateTime::<chrono::Local>::from(t)
                                    .format("%Y-%m-%d %H:%M")
                                    .to_string()
                            },
                        );
                        ui.push_id(&slot.path, |ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(fav, if fav { "★" } else { "☆" })
                                    .on_hover_text(language.text("Favourite").into_owned())
                                    .clicked()
                                {
                                    action = Some(Action::Favourite(key.clone()));
                                }
                                let width = (ui.available_width() - 54.0).max(100.0);
                                let button = egui::Button::selectable(
                                    current,
                                    format!("{title}\n{modified}  ·  {filename}"),
                                )
                                .min_size(egui::vec2(width, 47.0))
                                .wrap();
                                let result = ui
                                    .add_enabled_ui(!current && slot.summary.is_ok(), |ui| {
                                        ui.add_sized([width, 47.0], button)
                                    })
                                    .inner;
                                if let Err(error) = &slot.summary {
                                    result.on_disabled_hover_text(error);
                                } else if result.clicked() {
                                    action = Some(Action::Open(slot.path.clone()));
                                }
                                ui.menu_button("•••", |ui| {
                                    if ui
                                        .button(language.text("Rename slot").into_owned())
                                        .clicked()
                                    {
                                        browser.rename = Some((key, label));
                                        ui.close();
                                    }
                                    if ui
                                        .add_enabled(
                                            slot.summary.is_ok(),
                                            egui::Button::new(
                                                language
                                                    .text("Duplicate disk version")
                                                    .into_owned(),
                                            ),
                                        )
                                        .clicked()
                                    {
                                        action = Some(Action::Duplicate(slot.path.clone()));
                                        ui.close();
                                    }
                                    if self.save.is_some()
                                        && slot.summary.is_ok()
                                        && ui
                                            .button(
                                                language.text("Compare all fields").into_owned(),
                                            )
                                            .clicked()
                                    {
                                        action = Some(Action::Compare(slot.path.clone()));
                                        ui.close();
                                    }
                                });
                            });
                        });
                    }
                });
            });
        match action {
            None => return false,
            Some(Action::Open(path)) => {
                self.request(Pending::Open(path));
                return true;
            }
            Some(Action::Compare(path)) => {
                self.compare_to(&path);
                return true;
            }
            Some(Action::Duplicate(path)) => {
                match save::duplicate_slot(&path) {
                    Ok(copy) => {
                        self.slots.refresh();
                        browser.query.clear();
                        browser.favourites_only = false;
                        browser.order = 0;
                        self.set_status(
                            format!("{} · {}", language.text("Slot duplicated"), copy.display()),
                            Level::Success,
                        );
                    }
                    Err(e) => self.error("Cannot duplicate slot", e),
                }
                return false;
            }
            Some(Action::Favourite(key)) => {
                if !self.config.favourites.remove(&key) {
                    self.config.favourites.insert(key);
                }
            }
            Some(Action::Rename(key, title)) => {
                if title.is_empty() {
                    self.config.slot_names.remove(&key);
                } else {
                    self.config.slot_names.insert(key, title);
                }
            }
        }
        if let Err(e) = self.config.store() {
            self.error("Could not save editor settings", e);
        }
        false
    }
}

fn slot_title(summary: &save::SaveSummary, names: Names) -> String {
    let mut parts = Vec::new();
    if let Some(character) = summary.character {
        let mut label = names
            .locale
            .and_then(|locale| locale.other(&format!("char{character}short")))
            .map(ui::strip_rich_text)
            .unwrap_or_else(|| names.character(character));
        if let Some(id) = summary.character_id {
            label.push_str(&format!(" #{id}"));
        }
        parts.push(label);
    }
    if let Some(layer) = summary.biome.and_then(|index| index.checked_add(1)) {
        parts.push(
            names
                .text("Layer {number}")
                .replace("{number}", &layer.to_string()),
        );
    }
    if let Some(seconds) = summary.run_time {
        parts.push(ui::run::format_duration(seconds));
    }
    if summary.cheated {
        parts.push(names.text("Cheated save").into_owned());
    }
    if parts.is_empty() {
        return names.text("Open game save").into_owned();
    }
    parts.join("  ·  ")
}
