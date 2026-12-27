use super::*;

pub(in crate::game_data) fn drop_sources(
    studio: &Studio,
    assembly: &CilObject,
) -> Result<Vec<crate::game_data::drops::DropSource>, String> {
    use unity_rs_core::scene::{ObjectReference, resolve_object_reference};

    let fields = prefab_fields(assembly, "BuildingEntity")?;
    let drop_fields = prefab_fields(assembly, "ItemDrop")?;
    let mut sources = Vec::new();
    for object in studio
        .objects()
        .filter(|object| object.class_id() == 114 && object.name() == Some("BuildingEntity"))
    {
        let bytes = object
            .read_raw(4 * 1024 * 1024)
            .map_err(|error| error.to_string())?;
        let mut header = Cursor {
            bytes: &bytes,
            offset: 0,
        };
        let (file, path) = header
            .reference()
            .ok_or("BuildingEntity has a truncated GameObject reference")?;
        let target = resolve_object_reference(
            studio.collection(),
            object.file_index(),
            ObjectReference {
                file_id: file,
                path_id: path,
            },
        )
        .map_err(|error| error.to_string())?
        .ok_or("BuildingEntity has a null GameObject reference")?;
        let name = studio
            .object_by_index(target.file_index, target.object_index)
            .and_then(object_name)
            .ok_or("BuildingEntity has no readable GameObject name")?;
        let mut cursor = Cursor {
            bytes: &bytes,
            offset: mono_behaviour_data_offset(&bytes)
                .ok_or_else(|| format!("Invalid BuildingEntity header for {name}"))?,
        };
        let mut values = serde_json::Map::new();
        let mut drops = None;
        let mut always_drops = None;
        for (field, ty) in &fields {
            match field.as_str() {
                "itemsDropOnDestroy" => {
                    drops = Some(
                        read_item_drops(&mut cursor, assembly, &drop_fields)
                            .ok_or_else(|| format!("Cannot read {name}.{field}"))?,
                    );
                }
                "alwaysDrop" => {
                    always_drops = Some(
                        read_item_drops(&mut cursor, assembly, &drop_fields)
                            .ok_or_else(|| format!("Cannot read {name}.{field}"))?,
                    );
                }
                _ => {
                    let value = cursor
                        .value(assembly, ty)
                        .ok_or_else(|| format!("Cannot read {name}.{field}"))?;
                    values.insert(field.clone(), value);
                }
            }
        }
        let drops = drops.ok_or_else(|| format!("Missing {name}.itemsDropOnDestroy"))?;
        let always_drops = always_drops.ok_or_else(|| format!("Missing {name}.alwaysDrop"))?;
        let item_categories = values
            .get("itemCategoriesToAdd")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("Invalid {name}.itemCategoriesToAdd"))?
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("Invalid category in {name}.itemCategoriesToAdd"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let guaranteed_drop_amount = values
            .get("guaranteedDropAmount")
            .and_then(serde_json::Value::as_i64)
            .and_then(|amount| i32::try_from(amount).ok())
            .filter(|amount| *amount >= 0)
            .ok_or_else(|| format!("Invalid {name}.guaranteedDropAmount"))?;
        let drop_chance_multiplier = values
            .get("dropChanceMultiplier")
            .and_then(serde_json::Value::as_f64)
            .filter(|multiplier| multiplier.is_finite() && *multiplier >= 0.0)
            .map(|multiplier| multiplier as f32)
            .filter(|multiplier| multiplier.is_finite())
            .ok_or_else(|| format!("Invalid {name}.dropChanceMultiplier"))?;
        if drops.is_empty()
            && always_drops.is_empty()
            && item_categories.is_empty()
            && guaranteed_drop_amount == 0
        {
            continue;
        }
        let source = crate::game_data::drops::DropSource {
            name: normalize_drop_source_name(&name),
            drops,
            always_drops,
            item_categories,
            guaranteed_drop_amount,
            drop_chance_multiplier,
        };
        if !sources.contains(&source) {
            sources.push(source);
        }
    }
    sources.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(sources)
}

fn read_item_drops(
    cursor: &mut Cursor<'_>,
    assembly: &CilObject,
    fields: &[(String, TypeSignature)],
) -> Option<Vec<crate::game_data::drops::ItemDrop>> {
    let count = usize::try_from(cursor.i32()?)
        .ok()
        .filter(|count| *count <= 4096)?;
    (0..count)
        .map(|_| {
            let values = fields
                .iter()
                .map(|(name, ty)| Some((name.as_str(), cursor.value(assembly, ty)?)))
                .collect::<Option<HashMap<_, _>>>()?;
            let id = values
                .get("id")?
                .as_str()
                .filter(|id| !id.is_empty())?
                .to_owned();
            let chance = values
                .get("chance")?
                .as_f64()
                .filter(|chance| chance.is_finite() && (0.0..=1.0).contains(chance))?
                as f32;
            let condition_min = values.get("conditionMin")?.as_f64()? as f32;
            let condition_max = values.get("conditionMax")?.as_f64()? as f32;
            (condition_min.is_finite() && condition_max.is_finite()).then_some(
                crate::game_data::drops::ItemDrop {
                    id,
                    chance,
                    condition_min,
                    condition_max,
                },
            )
        })
        .collect()
}

fn normalize_drop_source_name(name: &str) -> String {
    name.rsplit_once(" (")
        .filter(|(_, suffix)| {
            suffix
                .strip_suffix(')')
                .is_some_and(|number| number.parse::<u32>().is_ok())
        })
        .map_or_else(|| name.to_owned(), |(name, _)| name.to_owned())
}
