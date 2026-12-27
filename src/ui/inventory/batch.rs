use super::*;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Batch {
    pub query: String,
    pub checked: BTreeSet<usize>,
}

pub(super) fn matches(item: &Value, names: Names, query: &str) -> bool {
    let id = item["id"].as_str().unwrap_or_default();
    query.is_empty()
        || id.to_lowercase().contains(query)
        || names.item(id).to_lowercase().contains(query)
        || item["label"]
            .as_str()
            .unwrap_or_default()
            .to_lowercase()
            .contains(query)
}
impl Batch {
    pub fn show(&mut self, ui: &mut Ui, data: &mut Value, names: Names) -> bool {
        let mut changed = false;
        self.checked.retain(|i| *i < items(data).len());
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text(names.text("Search inventory").into_owned())
                        .desired_width(175.0),
                )
                .changed()
            {
                self.checked.clear();
            }
            if ui
                .small_button(names.text("Select visible").into_owned())
                .clicked()
            {
                let query = self.query.trim().to_lowercase();
                self.checked = items(data)
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| matches(v, names, &query))
                    .map(|(i, _)| i)
                    .collect();
            }
            if self.checked.is_empty() {
                return;
            }
            if ui
                .small_button(format!(
                    "{} ({})",
                    names.text("Clear selection"),
                    self.checked.len()
                ))
                .clicked()
            {
                self.checked.clear();
                return;
            }
            for (favourite, label) in [(true, "Favourite"), (false, "Unfavourite")] {
                if ui.button(names.text(label).into_owned()).clicked() {
                    for &i in &self.checked {
                        if let Some(item) = data["items"][i].as_object_mut() {
                            json::set_bool(item, "favourited", favourite);
                            changed = true;
                        }
                    }
                }
            }
            if ui
                .button(names.text("Repair selected").into_owned())
                .clicked()
            {
                match model::repair_selected(data, |i| self.checked.contains(&i)) {
                    Ok(n) => changed |= n > 0,
                    Err(e) => {
                        super::super::operation_result(ui, Err(e));
                    }
                }
            }
        });
        changed
    }
}
pub(super) struct Drag(pub usize);
pub(super) fn drop_here(
    r: &egui::Response,
    data: &Value,
    to: &Location,
    names: Names,
    stats: &HashMap<String, ItemStats>,
) -> Option<RowAction> {
    if !r.enabled() {
        return None;
    }
    let drag = r.dnd_hover_payload::<Drag>()?;
    let (text, color, valid) = add::destination_status_for_move(data, to, drag.0, stats, names);
    r.ctx.layer_painter(r.layer_id).rect_stroke(
        r.rect,
        3.0,
        egui::Stroke::new(1.5, color),
        egui::StrokeKind::Inside,
    );
    r.clone().on_hover_text(text.clone());
    if let Some(source) = r.dnd_release_payload::<Drag>() {
        if !valid {
            super::super::operation_result_from_ctx(&r.ctx, Err(text));
            return None;
        }
        if items(data)
            .get(source.0)
            .is_some_and(|item| Location::of(item) != *to)
        {
            return Some(RowAction::Move(source.0, to.clone()));
        }
    }
    None
}
pub(super) fn drop_targets(
    ui: &mut Ui,
    data: &Value,
    names: Names,
    stats: &HashMap<String, ItemStats>,
) -> Option<RowAction> {
    let drag = egui::DragAndDrop::payload::<Drag>(ui.ctx())?;
    let item = items(data).get(drag.0)?;
    let rules = holder_rules(item["id"].as_str()?, stats);
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        for to in location_choices(data, rules, &Location::of(item), false) {
            let (desc, color, _) =
                add::destination_status_for_move(data, &to, drag.0, stats, names);
            let r = ui
                .button(RichText::new(location_name(&to, names)).color(color))
                .on_hover_text(desc);
            if let Some(a) = drop_here(&r, data, &to, names, stats) {
                action = Some(a);
            }
        }
    });
    action
}
