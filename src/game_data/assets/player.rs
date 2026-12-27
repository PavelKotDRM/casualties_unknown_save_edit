use super::*;

pub(in crate::game_data) fn player(
    studio: &Studio,
    assembly: &CilObject,
    metadata: &mut Metadata,
    locale: Option<&crate::locale::Locale>,
) -> Result<(), String> {
    let fields = assembly
        .types()
        .iter()
        .find_map(|entry| {
            let ty = entry.value();
            (ty.name == "Body").then(|| {
                ty.fields()
                    .filter(|field| {
                        !field.flags.is_static()
                            && !field.flags.is_not_serialized()
                            && field.flags.access() == FieldAttributes::PUBLIC
                    })
                    .map(|field| (field.name.to_string(), field.signature.base.clone()))
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default();
    let constructor_defaults = metadata.body_defaults.clone();
    let mut body_defaults_from_prefab = false;
    for object in studio
        .objects()
        .filter(|object| object.class_id() == 114 && object.name() == Some("Body"))
    {
        let bytes = object
            .read_raw(4 * 1024 * 1024)
            .map_err(|error| error.to_string())?;
        let Some(offset) = mono_behaviour_data_offset(&bytes) else {
            continue;
        };
        let mut cursor = Cursor {
            bytes: &bytes,
            offset,
        };
        let mut limbs = Vec::new();
        let mut slots = Vec::new();
        let mut defaults = constructor_defaults.clone();
        let mut character = None;
        let mut height_multiplier = None;
        for (field, ty) in &fields {
            let Some(value) = cursor.value(assembly, ty) else {
                break;
            };
            match field.as_str() {
                "charType" => character = value.as_u64().and_then(|c| usize::try_from(c).ok()),
                "heightMultiplier" => {
                    height_multiplier = value
                        .as_f64()
                        .filter(|value| value.is_finite() && *value > 0.0)
                }
                _ => {}
            }
            if field == "limbs" || field == "slots" {
                let Some(values) = value.as_array() else {
                    break;
                };
                let mut names = Vec::new();
                for reference in values {
                    let Some(file) = reference[0].as_i64() else {
                        break;
                    };
                    let Some(path) = reference[1].as_i64() else {
                        break;
                    };
                    if file != 0 {
                        break;
                    }
                    let Some(name) = component_name(studio, object.file_index(), path) else {
                        break;
                    };
                    names.push(name);
                }

                if names.len() != values.len() {
                    break;
                }
                if field == "limbs" {
                    limbs = names;
                } else {
                    slots = names;
                }
            } else if defaults.contains_key(field) && !value.is_null() {
                defaults.insert(field.clone(), value);
            }
        }
        if limbs.is_empty() || slots.is_empty() {
            continue;
        }
        let limb_defs: Vec<_> = limbs
            .iter()
            .map(|name| LimbDef {
                object: intern(name),
                name: intern(locale.and_then(|locale| locale.other(name)).unwrap_or(name)),
            })
            .collect();
        let slot_defs: Vec<_> = slots
            .iter()
            .enumerate()
            .map(|(index, _)| {
                // Body.slots uses this order; its GameObjects are all named InvSlot.
                let (name, key) = match index {
                    0 => ("Right hand", "HandF"),
                    1 => ("Left hand", "HandB"),
                    2 => ("Mouth", "mouth"),
                    3 => ("Upper back", "upperback"),
                    4 => ("Middle back", "middleback"),
                    5 => ("Lower back", "lowerback"),
                    _ => (intern(format!("Unknown slot {index}")), ""),
                };
                HoldSlotDef {
                    name,
                    locale_key: key,
                    icon: "",
                }
            })
            .collect();
        if !metadata.limbs.is_empty()
            && (metadata.limbs != limb_defs || metadata.hold_slots != slot_defs)
        {
            return Err(
                "Player prefab candidates have conflicting limb or inventory slot order".into(),
            );
        }
        metadata.limbs = limb_defs;
        metadata.hold_slots = slot_defs;
        if let (Some(index), Some(multiplier)) = (character, height_multiplier)
            && let Some(def) = metadata.characters.get_mut(index)
        {
            def.height_multiplier = Some(multiplier as f32);
        }
        // Saved body defaults differ slightly between character prefabs; use
        // the first character's so the template does not depend on asset order.
        if character == Some(0) || !body_defaults_from_prefab {
            metadata.body_defaults = defaults;
            body_defaults_from_prefab = true;
        }
    }
    if metadata.limbs.is_empty() {
        return Err("Cannot decode player prefab limb and inventory slot order".into());
    }
    Ok(())
}

pub(in crate::game_data) struct ProtectionPrefabs {
    pub secondary_limbs: HashMap<String, Vec<String>>,
    pub character_bonus: HashMap<usize, f32>,
}

pub(in crate::game_data) fn protection_prefabs(
    studio: &Studio,
    assembly: &CilObject,
    wearable_ids: &HashSet<String>,
) -> Result<ProtectionPrefabs, String> {
    let ids = resource_item_ids(studio)?;
    let mut coverage: HashMap<String, Vec<String>> = ids
        .values()
        .filter(|id| wearable_ids.contains(*id))
        .map(|id| (id.clone(), Vec::new()))
        .collect();
    if coverage.len() != wearable_ids.len() {
        return Err("Some wearable resource prefabs are unavailable".into());
    }
    let mut seen = HashSet::new();
    let fields = prefab_fields(assembly, "Wearable")?;
    for object in studio
        .objects()
        .filter(|o| o.class_id() == 114 && o.name() == Some("Wearable"))
    {
        let bytes = object
            .read_raw(1024 * 1024)
            .map_err(|error| error.to_string())?;
        let mut cursor = Cursor {
            bytes: &bytes,
            offset: 0,
        };
        let (file, path) = cursor.reference().ok_or("Invalid wearable reference")?;
        let Some(id) = (file == 0)
            .then(|| ids.get(&(object.file_index(), path)))
            .flatten()
        else {
            continue;
        };
        if !wearable_ids.contains(id) {
            continue;
        }
        cursor.offset = mono_behaviour_data_offset(&bytes).ok_or("Invalid wearable header")?;
        let mut limbs = None;
        for (name, ty) in &fields {
            let value = cursor
                .value(assembly, ty)
                .ok_or_else(|| format!("Cannot decode wearable field {name} for {id}"))?;
            if name == "secondaryLimbs" {
                limbs = Some(
                    value
                        .as_array()
                        .ok_or("Invalid secondary limb list")?
                        .iter()
                        .map(|value| {
                            value
                                .as_str()
                                .map(str::to_owned)
                                .ok_or("Invalid secondary limb")
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                );
                break;
            }
        }
        let limbs = limbs.ok_or("Missing wearable secondary limbs")?;
        if !seen.insert(id.clone()) && coverage.get(id) != Some(&limbs) {
            return Err(format!("Conflicting wearable coverage for {id}"));
        }
        coverage.insert(id.clone(), limbs);
    }
    let fields = prefab_fields(assembly, "Body")?;
    let mut bonuses = HashMap::new();
    for object in studio
        .objects()
        .filter(|o| o.class_id() == 114 && o.name() == Some("Body"))
    {
        let bytes = object
            .read_raw(4 * 1024 * 1024)
            .map_err(|error| error.to_string())?;
        let Some(offset) = mono_behaviour_data_offset(&bytes) else {
            continue;
        };
        let mut cursor = Cursor {
            bytes: &bytes,
            offset,
        };
        let mut character = None;
        let mut bonus = None;
        for (name, ty) in &fields {
            let Some(value) = cursor.value(assembly, ty) else {
                break;
            };
            if name == "charType" {
                character = value.as_u64().and_then(|value| usize::try_from(value).ok());
            }
            if name == "bonusLimbProtection" {
                bonus = value
                    .as_f64()
                    .filter(|value| value.is_finite())
                    .map(|value| value as f32);
            }
        }
        if let (Some(character), Some(bonus)) = (character, bonus) {
            if bonuses
                .get(&character)
                .is_some_and(|previous| *previous != bonus)
            {
                return Err(format!("Conflicting protection for character {character}"));
            }
            bonuses.insert(character, bonus);
        }
    }
    if bonuses.is_empty() {
        return Err("Character protection bonuses are unavailable".into());
    }
    Ok(ProtectionPrefabs {
        secondary_limbs: coverage,
        character_bonus: bonuses,
    })
}
