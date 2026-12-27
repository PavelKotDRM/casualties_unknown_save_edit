use super::*;
use serde_json::json;

pub(super) struct State {
    name: String,
    skills: bool,
    health: bool,
    equipment: bool,
    remove: Option<String>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            name: String::new(),
            skills: true,
            health: true,
            equipment: true,
            remove: None,
        }
    }
}
impl State {
    fn capture(&self, source: &Value) -> Result<Value, String> {
        let mut preset = json!({});
        if self.skills && source["body"]["skills"].is_object() {
            preset["skills"] = source["body"]["skills"].clone();
        }
        if self.health {
            let mut health = json!({});
            for spec in game_data::runtime::metadata()
                .body_groups
                .iter()
                .flat_map(|group| group.fields.iter())
            {
                if let Some(value) = source["body"].get(spec.key) {
                    health[spec.key] = value.clone();
                }
            }
            preset["health"] = health;
            for key in ["limbs", "limbComponents", "bodyComponents"] {
                if let Some(value) = source.get(key) {
                    preset[key] = value.clone();
                }
            }
        }
        if self.equipment {
            for key in ["items", "itemComponents"] {
                if let Some(value) = source.get(key) {
                    preset[key] = value.clone();
                }
            }
        }
        if preset == json!({}) {
            return Err("Select at least one available section".into());
        }
        Ok(preset)
    }
}

fn apply(doc: &Value, preset: &Value) -> Result<Value, String> {
    let mut output = doc.clone();
    if let Some(skills) = preset.get("skills").and_then(Value::as_object) {
        let target = output["body"]["skills"]
            .as_object_mut()
            .ok_or("Missing skills")?;
        target.extend(skills.clone());
    }
    if let Some(health) = preset.get("health").and_then(Value::as_object) {
        output["body"]
            .as_object_mut()
            .ok_or("Missing body")?
            .extend(health.clone());
        if let Some(components) = preset.get("bodyComponents") {
            output["bodyComponents"] = components.clone();
        }
    }
    for (key, components) in [("items", "itemComponents"), ("limbs", "limbComponents")] {
        if let Some(values) = preset.get(key) {
            let rows = values.as_array().ok_or("Invalid preset")?;
            if key == "limbs" && doc[key].as_array().is_none_or(|a| a.len() != rows.len()) {
                return Err("Incompatible limb count".into());
            }
            output[key] = values.clone();
            output[components] = preset
                .get(components)
                .cloned()
                .unwrap_or_else(|| json!(vec![json!({}); rows.len()]));
        }
    }
    save::validate(&output).map_err(|e| e.to_string())?;
    Ok(output)
}

impl EditorApp {
    pub(super) fn presets_ui(&mut self, ui: &mut Ui, lang: InterfaceLanguage) {
        let Some(file) = &self.save else {
            return;
        };
        let readonly = self.viewing_backup();
        let game_ready = self.game_ready();
        let state = &mut self.tools.presets;
        let mut to_apply = None;
        let mut to_remove = None;
        let mut store = false;
        ui.label(lang.text("Save selected sections locally. Applying a preset replaces those sections and can be undone.").into_owned());
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut state.skills, lang.text("Skills").into_owned());
            ui.checkbox(
                &mut state.health,
                lang.text("Health and limbs").into_owned(),
            );
            ui.checkbox(
                &mut state.equipment,
                lang.text("Equipment and contents").into_owned(),
            );
        });
        if state.health && !game_ready {
            ui.weak(
                lang.text("Game data unavailable. Select the game folder in Game data.")
                    .into_owned(),
            );
        }
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.name)
                    .hint_text(lang.text("Preset name").into_owned())
                    .char_limit(64),
            );
            let name = state.name.trim();
            let exists = self.config.presets.contains_key(name);
            if ui
                .add_enabled(
                    !exists
                        && (!state.health || game_ready)
                        && !name.is_empty()
                        && (state.skills || state.health || state.equipment),
                    egui::Button::new(lang.text("Save preset").into_owned()),
                )
                .clicked()
            {
                match state.capture(&file.data) {
                    Ok(preset) => {
                        self.config.presets.insert(name.to_owned(), preset);
                        state.name.clear();
                        store = true;
                    }
                    Err(e) => {
                        ui.colored_label(colors::BAD, lang.text(&e).into_owned());
                    }
                }
            }
            if exists {
                ui.weak(lang.text("This name is in use").into_owned());
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("saved_presets")
            .show(ui, |ui| {
                for (name, preset) in &self.config.presets {
                    ui.push_id(name, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(name);
                            for (key, title) in [
                                ("skills", "Skills"),
                                ("health", "Health and limbs"),
                                ("items", "Equipment and contents"),
                            ] {
                                if preset.get(key).is_some() {
                                    ui.weak(lang.text(title).into_owned());
                                }
                            }
                            if ui
                                .add_enabled(
                                    !readonly,
                                    egui::Button::new(lang.text("Apply").into_owned()),
                                )
                                .clicked()
                            {
                                to_apply = Some(apply(&file.data, preset));
                            }
                            if state.remove.as_ref() == Some(name) {
                                if ui
                                    .button(lang.text("Confirm delete").into_owned())
                                    .clicked()
                                {
                                    to_remove = Some(name.clone());
                                }
                                if ui.button(lang.text("Cancel").into_owned()).clicked() {
                                    state.remove = None;
                                }
                            } else if ui.button(lang.text("Delete").into_owned()).clicked() {
                                state.remove = Some(name.clone());
                            }
                        });
                        ui.separator();
                    });
                }
            });
        if let Some(name) = to_remove {
            self.config.presets.remove(&name);
            state.remove = None;
            store = true;
        }
        if store && let Err(e) = self.config.store() {
            self.error("Could not save editor settings", e);
        }
        if let Some(result) = to_apply {
            match result {
                Ok(updated) => {
                    self.apply_document(updated);
                    self.tools.show_changes();
                }
                Err(e) => self.error("Invalid preset", e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_keep_identity_progress_and_item_components() {
        let src = json!({"body":{"skills":{"INT":14}},"items":[{"id":"test"}],"itemComponents":[{"test":1}],"limbs":[],"character":1});
        let dst = json!({"body":{"skills":{"INT":4,"unknown":7}},"items":[],"itemComponents":[],"limbs":[],"character":2,"cId":10,"mod":true});
        let preset = State {
            health: false,
            ..Default::default()
        }
        .capture(&src)
        .unwrap();
        let out = apply(&dst, &preset).unwrap();
        assert_eq!(out["character"], 2);
        assert_eq!(out["cId"], 10);
        assert_eq!(out["mod"], true);
        assert_eq!(out["itemComponents"], src["itemComponents"]);
        assert_eq!(out["body"]["skills"], json!({"INT":14,"unknown":7}));
        assert!(apply(&dst, &json!({"limbs":[{}]})).is_err());
    }
}
