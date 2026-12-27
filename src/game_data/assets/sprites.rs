use super::*;

pub(in crate::game_data) fn moodle_palette(studio: &Studio) -> Result<Vec<[u8; 3]>, String> {
    use unity_rs_core::scene::{ObjectReference, resolve_object_reference};
    let manager = studio
        .objects()
        .find(|object| object.class_id() == 114 && object.name() == Some("MoodleManager"))
        .ok_or("Missing MoodleManager status palette")?;
    let bytes = manager
        .read_raw(1024 * 1024)
        .map_err(|error| error.to_string())?;
    let mut cursor = Cursor {
        bytes: &bytes,
        offset: mono_behaviour_data_offset(&bytes).ok_or("Invalid MoodleManager header")?,
    };
    cursor
        .reference()
        .ok_or("Invalid MoodleManager transform reference")?;
    let count = cursor
        .i32()
        .and_then(|count| usize::try_from(count).ok())
        .filter(|count| (1..=256).contains(count))
        .ok_or("Invalid MoodleManager background palette size")?;
    let mut palette = Vec::with_capacity(count);
    for _ in 0..count {
        let (file_id, path_id) = cursor
            .reference()
            .ok_or("Truncated MoodleManager palette")?;
        let target = resolve_object_reference(
            studio.collection(),
            manager.file_index(),
            ObjectReference { file_id, path_id },
        )
        .map_err(|error| error.to_string())?
        .ok_or("Null status background sprite")?;
        let sprite = studio
            .object_by_index(target.file_index, target.object_index)
            .ok_or("Missing status background sprite")?;
        let image = sprite
            .decode_sprite(Default::default(), Default::default())
            .map_err(|error| format!("Cannot decode status palette: {error}"))?;
        let mut totals = [0_u64; 4];
        for pixel in image.pixels.as_chunks::<4>().0 {
            for channel in 0..3 {
                totals[channel] += u64::from(pixel[channel]) * u64::from(pixel[3]);
            }
            totals[3] += u64::from(pixel[3]);
        }
        if totals[3] == 0 {
            return Err("Status background sprite is fully transparent".into());
        }
        palette.push([
            (totals[0] / totals[3]) as u8,
            (totals[1] / totals[3]) as u8,
            (totals[2] / totals[3]) as u8,
        ]);
    }
    Ok(palette)
}

pub(super) fn is_moodle_sprite(container: Option<&str>) -> bool {
    container
        .and_then(|path| path.split(['/', '\\']).next())
        .is_some_and(|directory| directory.eq_ignore_ascii_case("moodles"))
}

pub(super) fn is_item_sprite_source(container: Option<&str>) -> bool {
    !container.is_some_and(|path| {
        path.split(['/', '\\']).any(|directory| {
            directory.eq_ignore_ascii_case("moodles")
                || directory.eq_ignore_ascii_case("notedrawings")
                || directory.eq_ignore_ascii_case("drawings")
        })
    })
}

fn item_prefab_sprites(
    studio: &Studio,
    wanted: &HashSet<String>,
    errors: &mut Vec<String>,
) -> HashMap<(usize, usize), Vec<String>> {
    use unity_rs_core::scene::{
        ObjectReference, SceneReadLimits, read_game_object, resolve_object_reference,
    };

    let mut sprites = HashMap::<(usize, usize), Vec<String>>::new();
    let prefab_ids = match resource_item_ids(studio) {
        Ok(prefab_ids) => prefab_ids,
        Err(error) => {
            errors.push(format!("Cannot map item prefab sprites: {error}"));
            return sprites;
        }
    };
    let mut assigned = HashSet::new();
    for ((file_index, path_id), item_id) in prefab_ids {
        if !wanted.contains(&item_id) {
            continue;
        }
        let root = match resolve_object_reference(
            studio.collection(),
            file_index,
            ObjectReference {
                file_id: 0,
                path_id,
            },
        ) {
            Ok(Some(root)) if root.object.class_id == 1 => root,
            Ok(Some(root)) => {
                errors.push(format!(
                    "{item_id}: item prefab root has class ID {}, expected GameObject",
                    root.object.class_id
                ));
                continue;
            }
            Ok(None) => continue,
            Err(error) => {
                errors.push(format!("{item_id}: cannot resolve item prefab: {error}"));
                continue;
            }
        };
        let game_object =
            match read_game_object(root.file, root.object_index, SceneReadLimits::default()) {
                Ok(game_object) => game_object,
                Err(error) => {
                    errors.push(format!("{item_id}: cannot read item prefab: {error}"));
                    continue;
                }
            };
        for component in game_object.components {
            let renderer = match resolve_object_reference(
                studio.collection(),
                root.file_index,
                component.component,
            ) {
                Ok(Some(renderer)) if renderer.object.class_id == 212 => renderer,
                Ok(_) => continue,
                Err(error) => {
                    errors.push(format!(
                        "{item_id}: cannot resolve item sprite renderer: {error}"
                    ));
                    continue;
                }
            };
            let Some(renderer) = studio.object_by_index(renderer.file_index, renderer.object_index)
            else {
                errors.push(format!("{item_id}: missing item sprite renderer"));
                continue;
            };
            let bytes = match renderer.read_raw(1024 * 1024) {
                Ok(bytes) => bytes,
                Err(error) => {
                    errors.push(format!(
                        "{item_id}: cannot read item sprite renderer: {error}"
                    ));
                    continue;
                }
            };
            // SpriteRenderer.m_Sprite is at this offset in the game's Unity 2022.3 prefabs.
            let mut cursor = Cursor {
                bytes: &bytes,
                offset: 132,
            };
            let Some((file_id, path_id)) = cursor.reference() else {
                errors.push(format!("{item_id}: truncated item sprite renderer"));
                continue;
            };
            let sprite = match resolve_object_reference(
                studio.collection(),
                renderer.file_index(),
                ObjectReference { file_id, path_id },
            ) {
                Ok(Some(sprite)) if sprite.object.class_id == 213 => sprite,
                Ok(Some(sprite)) => {
                    errors.push(format!(
                        "{item_id}: item sprite has class ID {}, expected Sprite",
                        sprite.object.class_id
                    ));
                    continue;
                }
                Ok(None) => continue,
                Err(error) => {
                    errors.push(format!("{item_id}: cannot resolve item sprite: {error}"));
                    continue;
                }
            };
            let Some(sprite) = studio.object_by_index(sprite.file_index, sprite.object_index)
            else {
                errors.push(format!("{item_id}: missing item sprite"));
                continue;
            };
            if is_item_sprite_source(sprite.container()) && assigned.insert(item_id.clone()) {
                sprites
                    .entry((sprite.file_index(), sprite.object_index()))
                    .or_default()
                    .push(item_id.clone());
            }
        }
    }
    sprites
}

pub(in crate::game_data) fn crafting_icons(
    studio: &Studio,
    recipes: &[crate::game_data::crafting::CraftingRecipe],
    item_ids: impl IntoIterator<Item = String>,
) -> (
    HashMap<String, crate::game_data::crafting::CraftingIcon>,
    Option<String>,
) {
    let mut wanted: HashSet<String> = item_ids.into_iter().collect();
    wanted.extend(
        recipes
            .iter()
            .filter(|recipe| !recipe.result_is_liquid)
            .map(|recipe| recipe.result_id.clone()),
    );
    if wanted.is_empty() {
        return (HashMap::new(), None);
    }

    let mut icons = HashMap::new();
    let mut errors = Vec::new();
    let item_sprite_aliases = item_prefab_sprites(studio, &wanted, &mut errors);
    for sprite in studio.objects().filter(|object| object.class_id() == 213) {
        let name = sprite.name();
        let moodle_icon = name.is_some() && is_moodle_sprite(sprite.container());
        let aliases = item_sprite_aliases.get(&(sprite.file_index(), sprite.object_index()));
        let direct_item = name
            .is_some_and(|name| wanted.contains(name) && is_item_sprite_source(sprite.container()));
        if !moodle_icon && !direct_item && aliases.is_none() {
            continue;
        }
        let key = if moodle_icon {
            format!("moodle:{}", name.unwrap_or_default().to_ascii_lowercase())
        } else {
            name.unwrap_or_default().to_owned()
        };
        if (moodle_icon || direct_item) && icons.contains_key(&key) && aliases.is_none() {
            continue;
        }
        let image = match sprite.decode_sprite(Default::default(), Default::default()) {
            Ok(image) => image,
            Err(error) => {
                let label = aliases.map_or_else(|| key.clone(), |aliases| aliases.join(", "));
                errors.push(format!("{label}: {error}"));
                continue;
            }
        };
        let valid_dimensions = image.width > 0
            && image.height > 0
            && image.width <= 512
            && image.height <= 512
            && image
                .width
                .checked_mul(image.height)
                .and_then(|pixels| pixels.checked_mul(4))
                .and_then(|bytes| usize::try_from(bytes).ok())
                == Some(image.pixels.len());
        if !valid_dimensions {
            errors.push(format!("{key}: invalid sprite dimensions"));
            continue;
        }
        let icon = crate::game_data::crafting::CraftingIcon {
            width: image.width,
            height: image.height,
            rgba: image.pixels,
        };
        if moodle_icon || direct_item {
            icons.entry(key).or_insert_with(|| icon.clone());
        }
        if let Some(aliases) = aliases {
            for alias in aliases {
                icons.insert(alias.clone(), icon.clone());
            }
        }
    }

    let error = (!errors.is_empty()).then(|| {
        let shown = errors
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        if errors.len() > 3 {
            format!("{shown}; and {} more", errors.len() - 3)
        } else {
            shown
        }
    });
    (icons, error)
}
