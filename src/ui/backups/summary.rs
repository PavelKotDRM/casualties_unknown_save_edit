//! Save summary comparison shown in the backup browser.

use super::*;
use crate::schema;

/// Table of the backup's contents next to the current save; values that
/// differ are highlighted.
pub(super) fn comparison(
    ui: &mut Ui,
    names: Names,
    backup: &SaveSummary,
    current: Option<&SaveSummary>,
) {
    let rows = summary_rows(names, backup);
    let current_rows: std::collections::HashMap<_, _> = current
        .into_iter()
        .flat_map(|doc| summary_rows(names, doc))
        .map(|(key, _, value)| (key, value))
        .collect();
    egui::Grid::new("backup_comparison")
        .striped(true)
        .num_columns(3)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            ui.label("");
            ui.label(RichText::new(names.text("Backup").to_string()).strong());
            ui.label(RichText::new(names.text("Current save").to_string()).strong());
            ui.end_row();
            for (key, label, value) in &rows {
                let other = current_rows.get(key);
                let differs = other.is_some_and(|v| v != value);
                ui.label(label);
                let text = RichText::new(value);
                ui.label(if differs {
                    text.color(colors::ACCENT).strong()
                } else {
                    text
                });
                ui.label(other.map_or_else(|| "—".to_owned(), Clone::clone));
                ui.end_row();
            }
        });
}

/// Match stable field keys, including when a translation uses the same label twice.
fn summary_rows(names: Names, summary: &SaveSummary) -> Vec<(&'static str, String, String)> {
    let unknown = || "—".to_owned();
    let mut rows = vec![
        (
            "character",
            names.text("Character").into_owned(),
            summary
                .character
                .map_or_else(unknown, |c| names.character(c)),
        ),
        (
            "biome",
            names.text("Layer").into_owned(),
            summary.biome.map_or_else(unknown, |b| names.layer(b)),
        ),
        (
            "runTime",
            names.text("Run time").into_owned(),
            summary
                .run_time
                .map_or_else(unknown, super::super::run::format_duration),
        ),
        (
            "totalTraveled",
            names.text("Distance").into_owned(),
            summary
                .traveled
                .map_or_else(unknown, |d| format!("{d} {}", names.text("m"))),
        ),
        (
            "items",
            names.text("Items").into_owned(),
            summary.items.to_string(),
        ),
        (
            "body.bloodVolume",
            names.text("Blood").into_owned(),
            summary.blood.map_or_else(unknown, |b| format!("{b:.0}%")),
        ),
    ];
    rows.push((
        "cId",
        names.text("Character ID").into_owned(),
        summary
            .character_id
            .map_or_else(unknown, |id| id.to_string()),
    ));
    for (index, def) in schema::SKILLS.iter().enumerate() {
        rows.push((
            def.key,
            names.skill(&def),
            summary
                .skills
                .get(index)
                .map_or_else(unknown, ToString::to_string),
        ));
    }
    rows.push((
        "cheatedSave",
        names.text("Cheated save").into_owned(),
        names
            .text(if summary.cheated { "yes" } else { "no" })
            .into_owned(),
    ));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comparison_always_includes_the_cheat_flag_and_character_id() {
        let names = Names {
            locale: None,
            interface_language: crate::ui::InterfaceLanguage::English,
        };
        for cheated in [false, true] {
            let summary = SaveSummary {
                cheated,
                character_id: Some(102),
                ..Default::default()
            };
            let rows = summary_rows(names, &summary);
            assert!(
                rows.iter()
                    .any(|r| r.0 == "cheatedSave" && r.2 == if cheated { "yes" } else { "no" })
            );
            assert!(rows.iter().any(|r| r.0 == "cId" && r.2 == "102"));
        }
    }
}
