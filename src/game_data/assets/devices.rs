use super::*;

pub(in crate::game_data) fn ammunition(
    studio: &Studio,
    assembly: &CilObject,
) -> Result<crate::game_data::ammunition::AmmunitionData, String> {
    use crate::game_data::ammunition::{AmmoDef, AmmunitionData, ChamberValues, GunDef};
    use std::collections::BTreeMap;

    let constant = |owner, name| {
        enum_constant(assembly, owner, name)
            .ok_or_else(|| format!("Game ammunition enum {owner}.{name} is unavailable"))
    };
    let magazine_kind = constant("AmmoItemType", "Magazine")?;
    let round_kind = constant("AmmoItemType", "Round")?;
    let magazine_feed = constant("FeedType", "Mag")?;
    let direct_feed = constant("FeedType", "Direct")?;
    let chamber = ChamberValues {
        round: constant("RoundInChamber", "Round")?,
        casing: constant("RoundInChamber", "Casing")?,
        empty: constant("RoundInChamber", "None")?,
    };
    let ids = resource_item_ids(studio)?;
    let reader = crate::game_data::metadata::Reader::new(assembly);
    let magazine_resources: HashSet<_> = reader
        .method("AmmoScript", "AmmoTypeToMagazine")
        .ok_or("Missing AmmoScript.AmmoTypeToMagazine")?
        .instructions()
        .filter(|instruction| instruction.mnemonic == "ldstr")
        .filter_map(|instruction| {
            crate::game_data::instruction_string(instruction, assembly.userstrings())
        })
        .collect();
    let mut items = BTreeMap::new();
    let mut guns = BTreeMap::new();
    for owner in ["AmmoScript", "GunScript"] {
        let fields = prefab_fields(assembly, owner)?;
        let saved = saved_fields(assembly, owner);
        let constructor = crate::game_data::metadata::constructor_defaults(&reader, owner);
        for object in studio
            .objects()
            .filter(|o| o.class_id() == 114 && o.name() == Some(owner))
        {
            let bytes = object.read_raw(1024 * 1024).map_err(|e| e.to_string())?;
            let mut cursor = Cursor {
                bytes: &bytes,
                offset: 0,
            };
            let (file, path) = cursor
                .reference()
                .ok_or("Truncated ammunition component reference")?;
            let Some(id) = (file == 0)
                .then(|| ids.get(&(object.file_index(), path)))
                .flatten()
            else {
                continue;
            };
            cursor.offset =
                mono_behaviour_data_offset(&bytes).ok_or("Invalid ammunition component header")?;
            let mut values: serde_json::Map<_, _> = constructor.clone().into_iter().collect();
            for (name, ty) in &fields {
                let Some(value) = cursor.value(assembly, ty) else {
                    break;
                };
                values.insert(name.clone(), value);
            }
            let integer = |key| {
                values
                    .get(key)
                    .and_then(serde_json::Value::as_i64)
                    .ok_or_else(|| format!("Missing ammunition field {owner}.{key} for {id}"))
            };
            let ammo_type = integer("ammoType")?;
            let kind = if owner == "AmmoScript" {
                integer("itemType")?
            } else {
                integer("feedType")?
            };
            let defaults = values
                .into_iter()
                .filter(|(key, _)| saved.contains(key))
                .collect();
            if owner == "AmmoScript" {
                if kind != magazine_kind && kind != round_kind {
                    return Err(format!("Unsupported ammunition kind for {id}"));
                }
                let def = AmmoDef {
                    ammo_type,
                    magazine: kind == magazine_kind,
                    insertable: kind == magazine_kind && magazine_resources.contains(id),
                    defaults,
                };
                if items.get(id).is_some_and(|previous| previous != &def) {
                    return Err(format!("Conflicting ammunition prefabs for {id}"));
                }
                items.insert(id.clone(), def);
            } else {
                if kind != magazine_feed && kind != direct_feed {
                    return Err(format!("Unsupported weapon feed type for {id}"));
                }
                let def = GunDef {
                    ammo_type,
                    magazine_fed: kind == magazine_feed,
                    defaults,
                };
                if guns.get(id).is_some_and(|previous| previous != &def) {
                    return Err(format!("Conflicting weapon prefabs for {id}"));
                }
                guns.insert(id.clone(), def);
            }
        }
    }
    Ok(AmmunitionData {
        items,
        guns,
        chamber,
    })
}

/// Read saved device state from resource prefabs. FlareScript was added in
/// 1.1 and does not have the BatteryItem.Awake initialization step.
pub(in crate::game_data) fn device_components(
    studio: &Studio,
    assembly: &CilObject,
    metadata: &mut Metadata,
) -> Result<(), String> {
    let ids = resource_item_ids(studio)?;
    let reader = crate::game_data::metadata::Reader::new(assembly);
    let awake = reader
        .method("BatteryItem", "Awake")
        .ok_or("Missing BatteryItem.Awake")?;
    for owner in ["BatteryItem", "FlareScript"] {
        if owner == "FlareScript"
            && !assembly
                .types()
                .iter()
                .any(|entry| entry.value().name == owner)
        {
            continue;
        }
        let fields = prefab_fields(assembly, owner)?;
        let saved = saved_fields(assembly, owner);
        let constructor = crate::game_data::metadata::constructor_defaults(&reader, owner);
        let key = crate::game_data::component_key(owner);
        for object in studio
            .objects()
            .filter(|o| o.class_id() == 114 && o.name() == Some(owner))
        {
            let bytes = object.read_raw(1024 * 1024).map_err(|e| e.to_string())?;
            let mut cursor = Cursor {
                bytes: &bytes,
                offset: 0,
            };
            let (file, path) = cursor
                .reference()
                .ok_or("Truncated device component reference")?;
            let Some(id) = (file == 0)
                .then(|| ids.get(&(object.file_index(), path)))
                .flatten()
            else {
                continue;
            };
            cursor.offset =
                mono_behaviour_data_offset(&bytes).ok_or("Invalid device component header")?;
            let mut values: serde_json::Map<_, _> = constructor.clone().into_iter().collect();
            for (name, ty) in &fields {
                let value = cursor
                    .value(assembly, ty)
                    .ok_or_else(|| format!("Cannot decode {owner}.{name} for {id}"))?;
                values.insert(name.clone(), value);
            }
            if owner == "BatteryItem" {
                initialize_battery(&reader, &awake, &mut values)
                    .ok_or_else(|| format!("Cannot evaluate BatteryItem.Awake for {id}"))?;
                let max_allowed_charge = values
                    .get("maxAllowedCharge")
                    .and_then(serde_json::Value::as_f64)
                    .filter(|charge| charge.is_finite() && *charge > 0.0)
                    .ok_or_else(|| format!("Invalid battery capacity for {id}"))?
                    as f32;
                if metadata
                    .battery_limits
                    .insert(id.clone(), max_allowed_charge)
                    .is_some_and(|previous| previous != max_allowed_charge)
                {
                    return Err(format!("Conflicting battery capacities for {id}"));
                }
            }
            let defaults: serde_json::Map<_, _> = values
                .into_iter()
                .filter(|(key, _)| saved.contains(key))
                .collect();
            let components = metadata
                .item_components
                .entry(id.clone())
                .or_insert_with(|| serde_json::json!({}));
            let defaults = serde_json::Value::Object(defaults);
            if components
                .get(&key)
                .is_some_and(|previous| previous != &defaults)
            {
                return Err(format!("Conflicting {owner} prefabs for {id}"));
            }
            components[&key] = defaults;
        }
    }
    Ok(())
}

fn initialize_battery(
    reader: &crate::game_data::metadata::Reader<'_>,
    method: &dotscope::metadata::method::MethodRc,
    values: &mut serde_json::Map<String, serde_json::Value>,
) -> Option<()> {
    use serde_json::{Value, json};
    let code: Vec<_> = method.instructions().collect();
    // The initial GetComponent assignment is a runtime reference, not saved state.
    let mut pc = code.windows(2).position(|pair| {
        pair[0].mnemonic == "ldarg.0"
            && pair[1].mnemonic == "ldfld"
            && reader.field(&pair[1].operand) == Some(("BatteryItem".into(), "preset".into()))
    })?;
    let mut stack = Vec::<Value>::new();
    let mut locals = HashMap::new();
    let local = |instruction: &dotscope::assembly::Instruction| {
        instruction
            .mnemonic
            .rsplit('.')
            .next()?
            .parse::<usize>()
            .ok()
    };
    for _ in 0..1024 {
        let instruction = code.get(pc)?;
        pc += 1;
        match instruction.mnemonic {
            "ldarg.0" => stack.push(Value::Null),
            "ldfld" => {
                if !stack.pop()?.is_null() {
                    return None;
                }
                let (owner, name) = reader.field(&instruction.operand)?;
                if owner != "BatteryItem" {
                    return None;
                }
                stack.push(values.get(&name)?.clone());
            }
            "stfld" => {
                let value = stack.pop()?;
                if !stack.pop()?.is_null() {
                    return None;
                }
                let (owner, name) = reader.field(&instruction.operand)?;
                if owner != "BatteryItem" {
                    return None;
                }
                values.insert(name, value);
            }
            op if op.starts_with("ldc.") || op == "ldstr" => {
                stack.push(
                    match crate::game_data::instruction_value(
                        instruction,
                        reader.assembly.userstrings(),
                    )? {
                        crate::game_data::StaticValue::Number(value) => json!(value),
                        crate::game_data::StaticValue::String(value) => value.into(),
                    },
                );
            }
            op if op.starts_with("stloc.") => {
                locals.insert(local(instruction)?, stack.pop()?);
            }
            op if op.starts_with("ldloc.") => {
                stack.push(locals.get(&local(instruction)?)?.clone());
            }
            "switch" => {
                let index = stack.pop()?.as_f64()?;
                if index < 0.0 || index.fract() != 0.0 {
                    return None;
                }
                let target = instruction.branch_targets.get(index as usize)?;
                pc = code
                    .iter()
                    .position(|instruction| instruction.rva == *target)?;
            }
            "brfalse" | "brfalse.s" | "brtrue" | "brtrue.s" => {
                let value = stack.pop()?;
                let truth = value
                    .as_bool()
                    .or_else(|| value.as_f64().map(|value| value != 0.0))?;
                if truth == instruction.mnemonic.starts_with("brtrue") {
                    let target = instruction.branch_targets.first()?;
                    pc = code
                        .iter()
                        .position(|instruction| instruction.rva == *target)?;
                }
            }
            "br" | "br.s" => {
                let target = instruction.branch_targets.first()?;
                pc = code
                    .iter()
                    .position(|instruction| instruction.rva == *target)?;
            }
            "nop" => {}
            "ret" => return stack.is_empty().then_some(()),
            _ => return None,
        }
    }
    None
}
