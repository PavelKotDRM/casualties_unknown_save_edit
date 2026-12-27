use super::sprites::{is_item_sprite_source, is_moodle_sprite};
use super::*;

#[test]
fn item_sprite_paths_exclude_moodles_and_note_drawings() {
    assert!(is_moodle_sprite(Some("Moodles/pain")));
    assert!(!is_moodle_sprite(Some("sprites/moodles/pain")));
    assert!(!is_item_sprite_source(Some("moodles/autopump")));
    assert!(!is_item_sprite_source(Some(
        "sprites/notedrawings/bloodbag"
    )));
    assert!(!is_item_sprite_source(Some("sprites/drawings/rope")));
    assert!(is_item_sprite_source(Some("sprites/bloodbag")));
    assert!(is_item_sprite_source(None));
}

#[test]
fn registered_item_catalogue_is_backed_by_resource_prefabs() {
    let Some(game_dir) = std::env::var_os("CU_GAME_DIR") else {
        eprintln!("skipped: CU_GAME_DIR is not set");
        return;
    };
    let data_dir = Path::new(&game_dir).join("CasualtiesUnknown_Data");
    let assembly = CilObject::from_path_with_validation(
        data_dir.join("Managed").join("Assembly-CSharp.dll"),
        dotscope::ValidationConfig::minimal(),
    )
    .unwrap();
    let studio = Studio::open(&data_dir).unwrap();
    let resource_ids: std::collections::BTreeSet<_> =
        resource_item_ids(&studio).unwrap().into_values().collect();
    let catalogue_ids: std::collections::BTreeSet<_> = super::super::il::items(&assembly)
        .unwrap()
        .into_keys()
        .collect();
    assert!(catalogue_ids.is_subset(&resource_ids));
    // This leftover prefab has no GlobalItems entry; Item.GetItem cannot load it.
    assert_eq!(
        resource_ids
            .difference(&catalogue_ids)
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["reinforcedrope"]
    );
}

#[test]
fn wiki_item_icons_skip_moodle_and_note_drawing_collisions() {
    let Some(game_dir) = std::env::var_os("CU_GAME_DIR") else {
        eprintln!("skipped: CU_GAME_DIR is not set");
        return;
    };
    let data_dir = Path::new(&game_dir).join("CasualtiesUnknown_Data");
    let studio = Studio::open(&data_dir).unwrap();
    let assembly = CilObject::from_path_with_validation(
        data_dir.join("Managed").join("Assembly-CSharp.dll"),
        dotscope::ValidationConfig::minimal(),
    )
    .unwrap();
    let mut item_ids: Vec<_> = crate::catalog::ITEMS
        .iter()
        .map(|item| item.id.to_owned())
        .chain(super::super::il::items(&assembly).unwrap().into_keys())
        .collect();
    item_ids.sort();
    item_ids.dedup();
    let recipes = super::super::crafting::parse(&assembly).unwrap();
    let (icons, error) = crafting_icons(&studio, &recipes, item_ids.iter().cloned());
    assert!(error.is_none(), "icon decode errors: {error:?}");
    let missing: Vec<_> = item_ids
        .iter()
        .filter(|id| !icons.contains_key(id.as_str()))
        .collect();
    assert!(missing.is_empty(), "Missing game item icons: {missing:?}");
    assert!(icons.contains_key("moodle:pain"));
    assert!(icons.contains_key("moodle:autopump"));
    assert!(icons.contains_key("moodle:hot"));
    assert!(icons.contains_key("moodle:cold"));
    assert!(icons.contains_key("moodle:irradiated"));
    assert_eq!(icons["bloodbaghuman"].rgba, icons["bloodbag"].rgba);
    assert!(icons.contains_key("aichip"));
    assert!(icons.contains_key("foliage"));

    let drawing = studio
        .objects()
        .find(|object| {
            object.class_id() == 213
                && object.name() == Some("bloodbag")
                && object
                    .container()
                    .is_some_and(|path| path.eq_ignore_ascii_case("sprites/notedrawings/bloodbag"))
        })
        .expect("bloodbag note drawing")
        .decode_sprite(Default::default(), Default::default())
        .unwrap();
    let icon = &icons["bloodbag"];
    assert_ne!(icon.rgba, drawing.pixels);
}

#[test]
fn building_entity_drop_sources_include_explicit_drops() {
    let Some(game_dir) = std::env::var_os("CU_GAME_DIR") else {
        eprintln!("skipped: CU_GAME_DIR is not set");
        return;
    };
    let assembly = CilObject::from_path_with_validation(
        Path::new(&game_dir)
            .join("CasualtiesUnknown_Data")
            .join("Managed")
            .join("Assembly-CSharp.dll"),
        dotscope::ValidationConfig::minimal(),
    )
    .unwrap();
    let data_dir = Path::new(&game_dir).join("CasualtiesUnknown_Data");
    let sources = drop_sources(&Studio::open(&data_dir).unwrap(), &assembly).unwrap();
    assert!(sources.iter().any(|source| {
        source.name == "medcrate" && (!source.drops.is_empty() || !source.always_drops.is_empty())
    }));
    assert!(
        sources
            .iter()
            .any(|source| !source.item_categories.is_empty())
    );
}

#[test]
fn string_array_reads_alignment_and_rejects_truncation() {
    let mut bytes = 2_i32.to_le_bytes().to_vec();
    bytes.extend_from_slice(&6_i32.to_le_bytes());
    bytes.extend_from_slice(b"bullet");
    bytes.extend_from_slice(&[0, 0]);
    bytes.extend_from_slice(&7_i32.to_le_bytes());
    bytes.extend_from_slice(b"battery");
    bytes.push(0);
    assert_eq!(
        Cursor {
            bytes: &bytes,
            offset: 0
        }
        .strings(),
        Some(vec!["bullet".into(), "battery".into()])
    );
    assert_eq!(
        Cursor {
            bytes: &bytes[..bytes.len() - 3],
            offset: 0
        }
        .strings(),
        None
    );
}

#[test]
fn mono_header_rejects_truncated_alignment() {
    let mut bytes = vec![0; 28];
    bytes.extend_from_slice(&3_i32.to_le_bytes());
    bytes.extend_from_slice(b"Bag");
    bytes.push(0);
    assert_eq!(mono_behaviour_data_offset(&bytes), Some(36));
    assert_eq!(mono_behaviour_data_offset(&bytes[..35]), None);
    assert_eq!(mono_behaviour_data_offset(&bytes[..34]), None);
}
