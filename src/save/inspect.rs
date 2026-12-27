//! Offline checks deliberately separate unreadable fields from optional upgrades.
use super::{SaveError, missing_run_settings, recipe_defaults_from};
use crate::{game_data::runtime, schema::RunSettingKind};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repair {
    Settings,
    Recipes,
    ClampCondition(usize),
    DuplicateSetting(usize),
}
#[derive(Debug)]
pub struct Issue {
    pub field: String,
    pub message: &'static str,
    pub blocking: bool,
    pub repair: Option<Repair>,
}

pub fn inspect(doc: &Value) -> Vec<Issue> {
    let mut list = Vec::new();
    let mut push = |field: String, message, blocking, repair| {
        list.push(Issue {
            field,
            message,
            blocking,
            repair,
        })
    };
    let meta = runtime::metadata();
    for key in [
        "biome",
        "character",
        "cId",
        "cVer",
        "cHeight",
        "cAge",
        "totalTraveled",
        "endlessLoops",
    ] {
        if let Some(value) = doc.get(key)
            && value.as_i64().is_none()
        {
            push(key.into(), "Expected an integer", true, None);
        }
    }
    for key in ["runTime", "lootRarity", "trapRarity", "caloriesConsumed"] {
        if doc.get(key).is_some_and(|v| !v.is_number()) {
            push(key.into(), "Expected a number", true, None);
        }
    }
    for key in ["cheatedSave", "isMercRun"] {
        if doc.get(key).is_some_and(|v| !v.is_boolean()) {
            push(key.into(), "Expected a boolean", true, None);
        }
    }
    if let Some(skills) = doc["body"].get("skills") {
        if let Some(values) = skills.as_object() {
            for skill in &meta.skills {
                if values.get(skill.key).is_some_and(|v| v.as_i64().is_none()) {
                    push(
                        format!("body.skills.{}", skill.key),
                        "Expected an integer",
                        true,
                        None,
                    );
                }
                for key in [
                    format!("exp{}", skill.key),
                    format!("min{}", skill.key),
                    format!("max{}", skill.key),
                    format!("{}GainMult", skill.key),
                    format!("{}From10", skill.key),
                ] {
                    if values.get(&key).is_some_and(|v| !v.is_number()) {
                        push(
                            format!("body.skills.{key}"),
                            "Expected a number",
                            true,
                            None,
                        );
                    }
                }
            }
        } else {
            push("body.skills".into(), "Expected an object", true, None);
        }
    }
    for (key, n) in [
        ("character", meta.characters.len()),
        ("biome", meta.layers.len()),
    ] {
        if let Some(i) = doc[key].as_i64()
            && (i < 0 || (n > 0 && i as usize >= n))
        {
            push(key.into(), "Index outside installed game data", false, None);
        }
    }
    for key in [
        "character",
        "biome",
        "runSettings",
        "savedRecipeData",
        "itemComponents",
        "limbComponents",
        "runTime",
    ] {
        if doc.get(key).is_none() {
            push(key.into(), "Missing game field", false, None);
        }
    }
    for key in ["items", "limbs", "itemComponents", "limbComponents"] {
        if let Some(a) = doc[key].as_array() {
            if key == "limbs" && !meta.limbs.is_empty() && meta.limbs.len() != a.len() {
                push(key.into(), "Limb count differs from the game", false, None);
            }
            for (i, item) in a.iter().enumerate() {
                if !item.is_object() {
                    push(format!("{key}[{i}]"), "Expected an object", true, None);
                    continue;
                }
                if key != "items" {
                    continue;
                }
                match item["id"].as_str() {
                    Some(id) if !id.trim().is_empty() => {
                        if !meta.items.is_empty() && !meta.items.iter().any(|d| d.id == id) {
                            push(
                                format!("items[{i}].id • {id}"),
                                "Unknown item in this installation",
                                false,
                                None,
                            );
                        }
                    }
                    _ => push(format!("items[{i}].id"), "Missing item ID", true, None),
                }
                if let Some(v) = item.get("condition") {
                    match v.as_f64() {
                        None => push(
                            format!("items[{i}].condition"),
                            "Expected a number",
                            true,
                            None,
                        ),
                        Some(c) if !(0.0..=1.0).contains(&c) => push(
                            format!("items[{i}].condition"),
                            "Condition outside 0–100%",
                            false,
                            Some(Repair::ClampCondition(i)),
                        ),
                        _ => {}
                    }
                }
                if item
                    .get("slot")
                    .is_some_and(|v| !v.is_null() && v.as_i64().is_none())
                {
                    push(
                        format!("items[{i}].slot"),
                        "Expected an integer",
                        true,
                        None,
                    );
                }
            }
        }
    }
    if let Some(value) = doc.get("runSettings") {
        if let Some(settings) = value.as_array() {
            let mut keys = HashSet::new();
            for (i, s) in settings.iter().enumerate() {
                let Some(id) = s["Item1"].as_str() else {
                    push(format!("runSettings[{i}]"), "Invalid setting", true, None);
                    continue;
                };
                if !keys.insert(id) {
                    push(
                        format!("runSettings[{i}] • {id}"),
                        "Duplicate setting",
                        false,
                        Some(Repair::DuplicateSetting(i)),
                    );
                }
                let v = &s["Item2"];
                if s.get("Item2").is_none() {
                    push(id.into(), "Missing setting value", true, None);
                    continue;
                }
                if let Some(def) = meta.run_settings.iter().find(|def| def.id == id) {
                    let number = v.as_f64().or_else(|| v.as_str()?.parse().ok());
                    let valid = match def.kind {
                        RunSettingKind::Bool => {
                            v.is_boolean()
                                || v.as_str().is_some_and(|s| {
                                    s.eq_ignore_ascii_case("true")
                                        || s.eq_ignore_ascii_case("false")
                                })
                        }
                        RunSettingKind::Float { min, max, whole } => number.is_some_and(|x| {
                            x >= min as f64 && x <= max as f64 && (!whole || x.fract() == 0.0)
                        }),
                        RunSettingKind::Dropdown(ref options) => number.is_some_and(|x| {
                            x >= 0.0 && x.fract() == 0.0 && x < options.len() as f64
                        }),
                    };
                    if !valid {
                        push(id.into(), "Check setting type or range", false, None);
                    }
                }
            }
            if !missing_run_settings(settings).is_empty() {
                push(
                    "runSettings".into(),
                    "Missing settings",
                    false,
                    Some(Repair::Settings),
                );
            }
        } else {
            push("runSettings".into(), "Expected an array", true, None);
        }
    }
    if let Some(value) = doc.get("savedRecipeData") {
        if let Some(saved) = value["saved"].as_array() {
            if saved.len() < meta.recipe_intelligence.len() {
                push(
                    "savedRecipeData.saved".into(),
                    "Missing recipes",
                    false,
                    Some(Repair::Recipes),
                );
            }
            for (i, r) in saved.iter().enumerate() {
                if !r["Item1"].is_boolean() || r["Item2"].as_i64().is_none() {
                    push(
                        format!("savedRecipeData.saved[{i}]"),
                        "Invalid recipe entry",
                        true,
                        None,
                    );
                }
            }
        } else {
            push(
                "savedRecipeData.saved".into(),
                "Expected an array",
                true,
                None,
            );
        }
    }
    list
}

pub fn repair(doc: &mut Value, fix: Repair) -> bool {
    match fix {
        Repair::Settings => {
            if let Some(settings) = doc.get_mut("runSettings").and_then(Value::as_array_mut) {
                let defaults = missing_run_settings(settings);
                if !defaults.is_empty() {
                    settings.extend(defaults);
                    return true;
                }
            }
        }
        Repair::Recipes => {
            if let Some(a) = doc
                .pointer_mut("/savedRecipeData/saved")
                .and_then(Value::as_array_mut)
            {
                let n = a.len();
                a.extend(recipe_defaults_from(n));
                return a.len() != n;
            }
        }
        Repair::ClampCondition(i) => {
            if let Some(v) = doc.pointer_mut(&format!("/items/{i}/condition"))
                && let Some(n) = v.as_f64()
            {
                *v = crate::json::f32_number(n.clamp(0.0, 1.0)).into();
                return true;
            }
        }
        Repair::DuplicateSetting(i) => {
            if let Some(a) = doc.get_mut("runSettings").and_then(Value::as_array_mut)
                && i < a.len()
                && a[..i].iter().any(|v| v["Item1"] == a[i]["Item1"])
            {
                a.remove(i);
                return true;
            }
        }
    }
    false
}

pub(super) fn check_types(doc: &Value) -> Result<(), SaveError> {
    if let Some(issue) = inspect(doc).into_iter().find(|issue| issue.blocking) {
        return Err(SaveError::NotASave(format!(
            "{} — {}",
            issue.field, issue.message
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn malformed_skills_are_reported_but_modded_entries_are_preserved() {
        let mut v = json!({"body":{"skills":false},"items":[],"limbs":[]});
        assert!(
            inspect(&v)
                .iter()
                .any(|e| e.field == "body.skills" && e.blocking)
        );
        assert!(super::super::validate(&v).is_err());
        v["body"]["skills"] = json!({"modSkill":{"attribute":"custom"}});
        assert!(super::super::validate(&v).is_ok());
    }
    #[test]
    fn synthetic_save_diagnosis_keeps_mod_data_and_only_repairs_selected_fields() {
        let mut v = json!({"body":{},"limbs":[],"character":"bad","runSettings":42,
            "items":[{"id":"mod","condition":1.8,"extra":33}]});
        assert!(super::super::validate(&v).is_err());
        let issues = inspect(&v);
        assert!(issues.iter().filter(|i| i.blocking).count() >= 2);
        assert!(repair(&mut v, Repair::ClampCondition(0)));
        assert_eq!(v["items"][0]["condition"], 1.0);
        assert_eq!(v["items"][0]["extra"], 33);
        v["character"] = 0.into();
        v["runSettings"] = json!([{"Item1":"a","Item2":1},{"Item1":"a","Item2":0}]);
        assert!(repair(&mut v, Repair::DuplicateSetting(1)));
        assert_eq!(v["runSettings"].as_array().unwrap().len(), 1);
        assert!(super::super::validate(&v).is_ok());
    }
}
