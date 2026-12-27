//! Recipe.GetItemsForRecipe for the inventory present in the save.
use super::*;
use crate::{
    game_data::{
        GameEffects,
        crafting::{CraftingIngredient, CraftingRecipe},
    },
    model,
};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct State {
    query: String,
    ready_only: bool,
    missing_first: bool,
}
struct Backpack<'a> {
    items: &'a [Value],
    components: &'a Value,
    full: HashSet<usize>,
    liquid_key: String,
    stats: &'a HashMap<String, ItemStats>,
    effects: &'a GameEffects,
}
impl<'a> Backpack<'a> {
    fn new(
        data: &'a Value,
        stats: &'a HashMap<String, ItemStats>,
        effects: &'a GameEffects,
    ) -> Self {
        Self {
            items: data["items"].as_array().map_or(&[], Vec::as_slice),
            components: &data["itemComponents"],
            full: model::group_items(data)
                .into_iter()
                .filter(|g| g.indices.len() > 1)
                .map(|g| g.indices[0])
                .collect(),
            liquid_key: game_data::component_key("WaterContainerItem"),
            stats,
            effects,
        }
    }

    fn matches(&self, i: usize, req: &CraftingIngredient) -> bool {
        let item = &self.items[i];
        let Some(id) = item["id"].as_str() else {
            return false;
        };
        if item["favourited"] == true {
            return false;
        }
        if req.is_liquid {
            let Some(stack) = self.components[i][&self.liquid_key]["stack"].as_array() else {
                return false;
            };
            if let Some(liquid) = &req.specific_id {
                let ml: f32 = stack
                    .iter()
                    .filter(|v| v["liquidId"].as_str() == Some(liquid))
                    .filter_map(|v| v["amount"].as_f64())
                    .map(|x| x as f32)
                    .sum();
                return ml > 0.0 && ml >= req.minimum_condition;
            }
            return stack.iter().any(|v| {
                let ml = v["amount"].as_f64().unwrap_or_default() as f32;
                self.effects
                    .liquids
                    .get(v["liquidId"].as_str().unwrap_or_default())
                    .is_some_and(|p| {
                        p.qualities.iter().any(|(q, n)| {
                            Some(q) == req.quality_id.as_ref() && ml * n >= req.quality_amount
                        })
                    })
            });
        }
        let Some(condition) = item["condition"].as_f64().map(|n| n as f32) else {
            return false;
        };
        if self.full.contains(&i)
            || req.ignored_id.as_deref() == Some(id)
            || condition < req.minimum_condition
            || (req.no_max_condition && condition >= 0.991)
            || (condition <= 0.0
                && self
                    .stats
                    .get(id)
                    .is_some_and(|s| s.destroy_at_zero_condition))
        {
            return false;
        }
        if let Some(exact) = &req.specific_id {
            return id == exact;
        }
        self.effects.items.get(id).is_some_and(|p| {
            p.qualities
                .iter()
                .any(|(q, n)| Some(q) == req.quality_id.as_ref() && *n >= req.quality_amount)
        })
    }
    fn plan(&self, recipe: &CraftingRecipe) -> Vec<Option<usize>> {
        let mut used = HashSet::new();
        recipe
            .ingredients
            .iter()
            .map(|req| {
                let index =
                    (0..self.items.len()).find(|i| !used.contains(i) && self.matches(*i, req));
                if req.destroy_item
                    && !req.is_liquid
                    && let Some(i) = index
                {
                    used.insert(i);
                }
                index
            })
            .collect()
    }
}
fn ingredient(req: &CraftingIngredient, names: Names) -> String {
    let mut label = if let Some(id) = &req.specific_id {
        if req.is_liquid {
            format!("{} · {} ml", names.liquid(id), req.minimum_condition)
        } else {
            names.item(id)
        }
    } else {
        let q = req.quality_id.as_deref().unwrap_or("?");
        let label = names
            .locale
            .and_then(|l| l.other(&format!("cq{q}")))
            .map(ui::strip_rich_text)
            .unwrap_or_else(|| q.to_owned());
        format!("{label} × {}", req.quality_amount)
    };
    if !req.is_liquid {
        if req.minimum_condition > 0.0 {
            label.push_str(&format!(" ≥ {:.1}%", req.minimum_condition * 100.0));
        }
        if req.no_max_condition {
            label.push_str(" < 99.1%");
        }
    }
    label
}
impl EditorApp {
    pub(super) fn planner_ui(&mut self, ui: &mut Ui, lang: InterfaceLanguage) {
        let Some(file) = &self.save else {
            return;
        };
        let state = &mut self.tools.planner;
        let names = Names {
            locale: self.locale.as_ref(),
            interface_language: lang,
        };
        let inv = Backpack::new(&file.data, &self.item_stats, &self.item_effects);
        let int = file.data["body"]["skills"]["INT"].as_i64();
        ui.weak(lang.text("Uses the current inventory, including unsaved edits. Favourites and items on the ground are excluded.").into_owned());
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.query)
                    .hint_text(lang.text("Search recipes").into_owned())
                    .desired_width(185.0),
            );
            ui.checkbox(
                &mut state.ready_only,
                lang.text("Available now").into_owned(),
            );
            ui.checkbox(
                &mut state.missing_first,
                lang.text("Missing ingredients first").into_owned(),
            );
        });
        let query = state.query.trim().to_lowercase();
        let mut rows = Vec::new();
        for r in &self.crafting {
            let title = if r.result_is_liquid {
                names.liquid(&r.result_id)
            } else {
                names.item(&r.result_id)
            };
            if !query.is_empty()
                && !title.to_lowercase().contains(&query)
                && !r.result_id.contains(&query)
            {
                continue;
            }
            let used = inv.plan(r);
            let required = file.data["savedRecipeData"]["saved"][r.index]["Item2"]
                .as_i64()
                .unwrap_or(i64::from(r.intelligence));
            let visible = r.special_known || int.is_some_and(|x| x >= required.saturating_sub(3));
            let missing = used.iter().filter(|x| x.is_none()).count();
            let ready = missing == 0 && visible;
            if state.ready_only && !ready {
                continue;
            }
            rows.push((!ready, missing, title, r, used, required, visible));
        }
        rows.sort_by_key(|row| (row.0, row.1));
        if rows.is_empty() {
            ui.weak(lang.text("No matches").into_owned());
        }
        egui::ScrollArea::vertical()
            .id_salt("inventory_recipes")
            .show(ui, |ui| {
                for (_, missing, title, r, used, required, visible) in rows {
                    let (color, status) = if !visible {
                        (colors::BAD, "Recipe hidden by INT")
                    } else if missing > 0 {
                        (colors::WARN, "Missing ingredients")
                    } else if int.is_none_or(|x| x < required) {
                        (colors::WARN, "Available with risk")
                    } else {
                        (colors::GOOD, "Available now")
                    };
                    let title = format!(
                        "{} · {}   {}/{}   · INT {required}",
                        title,
                        lang.text(status),
                        used.len() - missing,
                        used.len()
                    );
                    egui::CollapsingHeader::new(RichText::new(title).color(color))
                        .id_salt(r.index)
                        .show(ui, |ui| {
                            let mut ingredients: Vec<_> = r.ingredients.iter().zip(used).collect();
                            if state.missing_first {
                                ingredients.sort_by_key(|i| i.1.is_some());
                            }
                            for (req, idx) in ingredients {
                                let text = ingredient(req, names);
                                if let Some(i) = idx {
                                    let item =
                                        names.item(inv.items[i]["id"].as_str().unwrap_or_default());
                                    ui.label(format!("✓ {text}  →  {item} #{}", i + 1));
                                } else {
                                    ui.colored_label(colors::WARN, format!("− {text}"));
                                }
                            }
                        });
                }
            });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn recipe_consumes_distinct_non_favourites_and_checks_volume_and_condition() {
        let req = CraftingIngredient {
            is_liquid: false,
            specific_id: Some("a".into()),
            quality_id: None,
            quality_amount: 0.0,
            minimum_condition: 0.8,
            destroy_item: true,
            ignored_id: None,
            no_max_condition: false,
        };
        let recipe = CraftingRecipe {
            index: 0,
            intelligence: 1,
            category: game_data::crafting::RecipeCategory::Tools,
            special_known: false,
            is_repair: false,
            result_id: "x".into(),
            result_is_liquid: false,
            result_amount: 1,
            result_condition: 1.0,
            dont_drain_result_liquid: false,
            ingredients: vec![req.clone(), req.clone()],
        };
        let src = json!({"items":[{"id":"a","condition":1.0,"slot":0,"favourited":true},{"id":"a","condition":0.2,"slot":1},{"id":"a","condition":1.0,"slot":2}],
            "itemComponents":[{},{},{game_data::component_key("WaterContainerItem"):{"stack":[{"liquidId":"water","amount":50}]}}]});
        let stats = HashMap::new();
        let effects = GameEffects::default();
        let inv = Backpack::new(&src, &stats, &effects);
        assert_eq!(inv.plan(&recipe), vec![Some(2), None]);
        let mut liquid = CraftingIngredient {
            is_liquid: true,
            specific_id: Some("water".into()),
            minimum_condition: 50.0,
            ..req
        };
        assert!(inv.matches(2, &liquid));
        liquid.minimum_condition = 51.0;
        assert!(!inv.matches(2, &liquid));
    }
}
