use super::*;
use crate::game_data::crafting::{CraftingIngredient, CraftingRecipe, RecipeCategory};
use crate::game_data::metadata::Metadata;
use crate::game_data::runtime::scoped_for_test;
use crate::ui::InterfaceLanguage;

fn pain_field() -> FieldSpec {
    FieldSpec {
        key: "pain",
        label: "Pain",
        help: "",
        kind: Kind::Gauge,
        min: 0.0,
        max: 100.0,
        unit: "",
        good: Good::Low,
    }
}

fn sources_for<'a>(
    names: Names<'a>,
    stats: &'a HashMap<String, ItemStats>,
    effects: &'a GameEffects,
    unlocks: &'a GameProgress,
) -> Sources<'a> {
    Sources {
        names,
        item_stats: stats,
        effects,
        crafting: &[],
        crafting_icons: None,
        crafting_icons_error: None,
        drop_sources: &[],
        quality_filter: None,
        recipe_filter: None,
        item_sort: ItemSort::default(),
        item_sort_descending: false,
        unlocks,
        spoilers: Spoilers::default(),
        hints: EndingHints::new(names, None, "english"),
    }
}

#[test]
fn quality_filters_match_thresholds_exclusions_and_liquid_scope() {
    let mut effects = GameEffects::default();
    effects
        .items
        .entry("scissors".into())
        .or_default()
        .qualities
        .push(("Cutting".into(), 1.5));
    effects
        .liquids
        .entry("acid".into())
        .or_default()
        .qualities
        .push(("Cutting".into(), 2.0));

    let item_filter = QualityFilter {
        id: "Cutting".into(),
        label: "Cutting".into(),
        amount: 1.5,
        is_liquid: false,
        ignored_id: None,
        click_hint: String::new(),
    };
    assert!(item_filter.matches_item(&effects, "scissors"));
    assert!(!item_filter.matches_liquid(&effects, "acid"));
    assert!(
        !QualityFilter {
            amount: 1.6,
            ..item_filter.clone()
        }
        .matches_item(&effects, "scissors")
    );
    assert!(
        !QualityFilter {
            ignored_id: Some("scissors".into()),
            ..item_filter.clone()
        }
        .matches_item(&effects, "scissors")
    );

    let liquid_filter = QualityFilter {
        is_liquid: true,
        amount: 50.0,
        ignored_id: Some("acid".into()),
        ..item_filter
    };
    assert!(liquid_filter.matches_liquid(&effects, "acid"));
    assert_eq!(
        liquid_filter.required_liquid_volume(&effects, "acid"),
        Some(25.0)
    );
    assert!(!liquid_filter.matches_item(&effects, "scissors"));
    assert!(
        !QualityFilter {
            id: "Foliage".into(),
            ..liquid_filter
        }
        .matches_liquid(&effects, "acid")
    );
}

#[test]
fn wiki_search_can_be_scoped_and_quality_queries_still_search_all_sections() {
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::from_code(None, None),
    };
    let stats = HashMap::new();
    let unlocks = GameProgress::unknown("not installed".into());
    let mut effects = GameEffects::default();
    effects
        .items
        .entry("rope".into())
        .or_default()
        .qualities
        .push(("Foliage".into(), 1.0));
    let sources = sources_for(names, &stats, &effects, &unlocks);
    let state = WikiState {
        section: Section::Items,
        search: "rope".into(),
        ..Default::default()
    };
    assert_eq!(search_scope(&state, None), Some(Section::Items));
    assert_eq!(
        sections_in_scope(search_scope(&state, None)).collect::<Vec<_>>(),
        [Section::Items]
    );

    let all_sections = WikiState {
        search_all_sections: true,
        ..state
    };
    assert_eq!(search_scope(&all_sections, None), None);
    assert_eq!(
        sections_in_scope(search_scope(&all_sections, None)).count(),
        Section::ALL.len()
    );

    let quality_query = WikiState {
        section: Section::Characters,
        search: "Matching crafting quality: Foliage ≥1".into(),
        ..Default::default()
    };
    let quality_filter = quality_search_filter(&quality_query.search, &sources);
    assert_eq!(search_scope(&quality_query, quality_filter.as_ref()), None);
}

#[test]
fn quality_filter_labels_translate_and_keep_placeholders() {
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::from_code(Some("ru"), None),
    };
    let filter = QualityFilter {
        id: "Foliage".into(),
        label: "Foliage".into(),
        amount: 1.0,
        is_liquid: false,
        ignored_id: None,
        click_hint: String::new(),
    };
    assert_eq!(
        filter.text(names),
        "Требуемое качество для создания: Foliage ≥1"
    );
    assert_eq!(
        QualityFilter {
            is_liquid: true,
            ..filter
        }
        .text(names),
        "Требуемое качество жидкости для создания: Foliage ≥1"
    );
}

#[test]
fn quality_filters_limit_the_items_and_liquids_sections() {
    let _metadata = scoped_for_test(Metadata {
        items: vec![
            catalog::ItemDef {
                id: "scissors",
                category: "tools",
                group: "materials",
                wear_slot: "",
                capacity: 0.0,
            },
            catalog::ItemDef {
                id: "knife",
                category: "tools",
                group: "materials",
                wear_slot: "",
                capacity: 0.0,
            },
        ],
        ..Default::default()
    });
    let locale = crate::locale::Locale::from_json(r#"{"name":"English","other":{}}"#).unwrap();
    let names = Names {
        locale: Some(&locale),
        interface_language: InterfaceLanguage::from_code(None, None),
    };
    let stats = HashMap::new();
    let unlocks = GameProgress::unknown("not installed".into());
    let mut effects = GameEffects::default();
    effects
        .items
        .entry("scissors".into())
        .or_default()
        .qualities
        .push(("Foliage".into(), 1.0));
    effects
        .items
        .entry("knife".into())
        .or_default()
        .qualities
        .push(("Foliage".into(), 2.0));
    effects
        .liquids
        .entry("acid".into())
        .or_default()
        .qualities
        .push(("Foliage".into(), 1.0));
    effects
        .liquids
        .entry("water".into())
        .or_default()
        .qualities
        .push(("Foliage".into(), 2.0));
    let mut sources = sources_for(names, &stats, &effects, &unlocks);

    sources.quality_filter = Some(QualityFilter {
        id: "Foliage".into(),
        label: "Foliage".into(),
        amount: 1.5,
        is_liquid: false,
        ignored_id: None,
        click_hint: String::new(),
    });
    let items = entries(Section::Items, &sources);
    assert_eq!(items.len(), 1);
    assert!(items[0].title.ends_with("Knife"));
    assert!(items[0].matches("Matching crafting quality: Foliage ≥1.5"));

    sources.quality_filter = Some(QualityFilter {
        is_liquid: true,
        ..sources.quality_filter.take().unwrap()
    });
    let liquids = entries(Section::Liquids, &sources);
    assert_eq!(liquids.len(), 2);
    let water = liquids
        .iter()
        .find(|entry| entry.subtitle == "water")
        .unwrap();
    assert!(water.matches("Matching liquid crafting quality: Foliage ≥1.5"));
    assert!(
        water
            .facts
            .contains(&("Required volume".into(), "0.75 ml".into()))
    );
}

#[test]
fn quality_queries_show_matching_items_and_their_full_recipe_ingredients() {
    let _metadata = scoped_for_test(Metadata {
        items: vec![
            catalog::ItemDef {
                id: "fern",
                category: "materials",
                group: "materials",
                wear_slot: "",
                capacity: 0.0,
            },
            catalog::ItemDef {
                id: "leaf",
                category: "materials",
                group: "materials",
                wear_slot: "",
                capacity: 0.0,
            },
            catalog::ItemDef {
                id: "twig",
                category: "materials",
                group: "materials",
                wear_slot: "",
                capacity: 0.0,
            },
            catalog::ItemDef {
                id: "rope",
                category: "materials",
                group: "materials",
                wear_slot: "",
                capacity: 0.0,
            },
            catalog::ItemDef {
                id: "tool",
                category: "tools",
                group: "tools",
                wear_slot: "",
                capacity: 0.0,
            },
        ],
        ..Default::default()
    });
    let locale = crate::locale::Locale::from_json(
        r#"{"name":"English","main":{"fern":"Fern","leaf":"Leaf","rope":"Rope","tool":"Tool"},"other":{"cqfoliage":"Foliage"}}"#,
    )
    .unwrap();
    let names = Names {
        locale: Some(&locale),
        interface_language: InterfaceLanguage::from_code(Some("ru"), None),
    };
    let mut effects = GameEffects::default();
    for (id, amount) in [("fern", 1.0), ("leaf", 2.0), ("twig", 0.9)] {
        effects
            .items
            .entry(id.into())
            .or_default()
            .qualities
            .push(("foliage".into(), amount));
    }
    let unlocks = GameProgress::from_wins(Vec::new());
    let stats = HashMap::new();
    let recipe = CraftingRecipe {
        index: 0,
        intelligence: 1,
        category: RecipeCategory::Tools,
        special_known: false,
        is_repair: false,
        result_id: "tool".into(),
        result_is_liquid: false,
        result_amount: 1,
        result_condition: 1.0,
        dont_drain_result_liquid: false,
        ingredients: vec![
            CraftingIngredient {
                is_liquid: false,
                specific_id: None,
                quality_id: Some("foliage".into()),
                quality_amount: 1.0,
                minimum_condition: 0.0,
                destroy_item: true,
                ignored_id: None,
                no_max_condition: false,
            },
            CraftingIngredient {
                is_liquid: false,
                specific_id: Some("rope".into()),
                quality_id: None,
                quality_amount: 0.0,
                minimum_condition: 0.9,
                destroy_item: true,
                ignored_id: None,
                no_max_condition: false,
            },
            CraftingIngredient {
                is_liquid: true,
                specific_id: Some("water".into()),
                quality_id: None,
                quality_amount: 0.0,
                minimum_condition: 100.0,
                destroy_item: true,
                ignored_id: None,
                no_max_condition: false,
            },
        ],
    };
    effects.liquids.entry("water".into()).or_default();
    let mut sources = sources_for(names, &stats, &effects, &unlocks);
    sources.crafting = std::slice::from_ref(&recipe);

    let results = search(
        &sources,
        &search_terms("Matching crafting quality: Foliage ≥1"),
    );
    let items = &results
        .iter()
        .find(|(section, _)| *section == Section::Items)
        .unwrap()
        .1;
    assert_eq!(items.len(), 2);
    assert!(items.iter().any(|entry| entry.title.ends_with("Fern")));
    assert!(items.iter().any(|entry| entry.title.ends_with("Leaf")));
    assert!(!items.iter().any(|entry| entry.title.ends_with("Twig")));
    let localized_results = search(
        &sources,
        &search_terms("Требуемое качество для создания: Foliage ≥1"),
    );
    assert_eq!(
        localized_results
            .iter()
            .find(|(section, _)| *section == Section::Items)
            .unwrap()
            .1
            .len(),
        2
    );

    let recipe_entry = &results
        .iter()
        .find(|(section, _)| *section == Section::Crafting)
        .unwrap()
        .1[0];
    let mut tree_text = Vec::new();
    recipe_entry
        .crafting_tree
        .as_ref()
        .unwrap()
        .root
        .collect_search_text(&mut tree_text);
    let tree_text = tree_text.join(" ");
    assert!(tree_text.contains("rope"));
    assert!(tree_text.contains("water"));
}

#[test]
fn quality_filter_navigation_can_return_to_the_previous_section_and_search() {
    let filter = QualityFilter {
        id: "Cutting".into(),
        label: "Cutting".into(),
        amount: 1.0,
        is_liquid: true,
        ignored_id: None,
        click_hint: String::new(),
    };
    let mut state = WikiState {
        section: Section::Crafting,
        search: "acid".into(),
        ..Default::default()
    };
    state.cache.query = Some(vec!["acid".into()]);
    let origin = EntryAnchor {
        id: (Section::Crafting as usize, 7),
        offset: 42.0,
    };

    let recipes = RecipeFilter {
        target: RecipeTarget::Produces {
            id: "acid".into(),
            is_liquid: true,
        },
        label: "Acid".into(),
        click_hint: String::new(),
    };
    state.follow_link(WikiLink::Recipes(recipes.clone()), Some(origin));
    assert_eq!(state.section, Section::Crafting);
    assert!(state.search.is_empty());
    assert_eq!(state.recipe_filter, Some(recipes.clone()));
    assert_eq!(state.pending_scroll, Some(PendingScroll::Top));
    assert!(state.cache.query.is_none());

    let filtered_origin = EntryAnchor {
        id: (Section::Crafting as usize, 0),
        offset: 10.0,
    };
    state.follow_link(WikiLink::Quality(filter.clone()), Some(filtered_origin));
    assert_eq!(state.section, Section::Liquids);
    assert_eq!(state.quality_filter, Some(filter));
    assert!(state.recipe_filter.is_none());

    state.go_back();
    assert_eq!(state.section, Section::Crafting);
    assert_eq!(state.recipe_filter, Some(recipes));
    assert!(state.quality_filter.is_none());
    assert_eq!(
        state.pending_scroll,
        Some(PendingScroll::Entry(filtered_origin))
    );

    state.go_back();
    assert_eq!(state.section, Section::Crafting);
    assert_eq!(state.search, "acid");
    assert_eq!(state.pending_scroll, Some(PendingScroll::Entry(origin)));
    assert!(!state.has_filter());
    assert!(state.cache.query.is_none());
}

#[test]
fn recipe_filters_limit_the_crafting_section() {
    let recipe = |index, result_id: &str| crate::game_data::crafting::CraftingRecipe {
        index,
        intelligence: 0,
        category: crate::game_data::crafting::RecipeCategory::Materials,
        special_known: false,
        is_repair: false,
        result_id: result_id.into(),
        result_is_liquid: false,
        result_amount: 1,
        result_condition: 1.0,
        dont_drain_result_liquid: false,
        ingredients: Vec::new(),
    };
    let crafting = [recipe(0, "rope"), recipe(1, "cloth"), recipe(2, "rope")];
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::from_code(None, None),
    };
    let (stats, effects, unlocks) = (
        HashMap::new(),
        GameEffects::default(),
        GameProgress::default(),
    );
    let mut sources = sources_for(names, &stats, &effects, &unlocks);
    sources.crafting = &crafting;
    assert_eq!(
        entries(Section::Crafting, &sources).len(),
        4,
        "rules + recipes"
    );

    let filter = |target| RecipeFilter {
        target,
        label: "Rope".into(),
        click_hint: String::new(),
    };
    sources.recipe_filter = Some(filter(RecipeTarget::Produces {
        id: "rope".into(),
        is_liquid: false,
    }));
    let subtitles: Vec<_> = entries(Section::Crafting, &sources)
        .into_iter()
        .map(|entry| entry.subtitle)
        .collect();
    assert_eq!(subtitles.len(), 2);
    assert!(subtitles[0].ends_with("#1") && subtitles[1].ends_with("#3"));

    sources.recipe_filter = Some(filter(RecipeTarget::Recipe(2)));
    let found = entries(Section::Crafting, &sources);
    assert_eq!(found.len(), 1);
    assert!(found[0].subtitle.ends_with("#3"));
    assert_eq!(
        sources.recipe_filter.unwrap().text(names),
        "Recipe #3: Rope"
    );
}

#[test]
fn search_finds_entries_across_sections_without_game_files() {
    let character = |name| schema::CharacterDef {
        name,
        base_skills: [0; 3],
        gain_multipliers: [1.0; 3],
        height_multiplier: None,
    };
    let ending = |name, how| schema::EndingDef {
        pref_key: name,
        achievement: "",
        name,
        status_key: "",
        status: "",
        how,
    };
    let _metadata = scoped_for_test(Metadata {
        characters: vec![character("Anise"), character("Birch"), character("Cedar")],
        layers: vec!["Surface", "Blue gravel", "Hidden desert"],
        endings: vec![
            ending("Retrieved", "Safe passage"),
            ending("Secret escape", "Secret meeting"),
            ending("Third ending", "Mercenary scarf"),
        ],
        ..Default::default()
    });
    let locale = crate::locale::Locale::from_json(
        r#"{"name":"English","other":{"char1name":"Birch localized"}}"#,
    )
    .unwrap();
    let names = Names {
        locale: Some(&locale),
        interface_language: InterfaceLanguage::from_code(None, None),
    };
    let stats = HashMap::new();
    let unlocks = GameProgress::from_wins(vec![true, false])
        .with_deepest_layer(1)
        .with_endings(vec![true, false, false]);
    let effects = GameEffects::default();
    let sources = sources_for(names, &stats, &effects, &unlocks);
    let search = |needle: &str| -> Vec<_> {
        Section::ALL
            .into_iter()
            .flat_map(|s| entries(s, &sources))
            .filter(|e| e.matches(needle))
            .map(|e| (e.title, e.subtitle))
            .collect()
    };
    let found = search("birch localized");
    // The localized character and the locked character requiring it.
    assert_eq!(found.len(), 2);
    assert!(found[0].0.contains("Birch localized") && found[0].1.contains("Unlocked"));
    assert_eq!(found[1].0, "🔒 Character #2");
    // Locked characters and unreached layers reveal nothing.
    assert!(search("cedar").is_empty());
    assert!(search("hidden desert").is_empty());
    assert_eq!(search("blue gravel").len(), 1);
    // Only the discovered ending shows its name and how it is reached.
    assert_eq!(search("retrieved").len(), 1);
    assert!(search("secret meeting").is_empty());
    assert!(search("mercenary scarf").is_empty());
    assert!(search("ending #3").is_empty());
    assert_eq!(entries(Section::Endings, &sources).len(), 1);
    assert_eq!(entries(Section::Layers, &sources).len(), 2);
}

#[test]
fn item_articles_show_effective_drop_odds_and_guaranteed_drops() {
    let locale = crate::locale::Locale::from_json(
        r#"{"name":"English","main":{"rope":"Climbing Cord","containercrate":"Container crate"},"other":{}}"#,
    )
    .unwrap();
    let names = Names {
        locale: Some(&locale),
        interface_language: InterfaceLanguage::from_code(None, None),
    };
    let _metadata = scoped_for_test(Metadata {
        items: vec![
            catalog::ItemDef {
                id: "rope",
                category: "custom",
                group: "materials",
                wear_slot: "",
                capacity: 0.0,
            },
            catalog::ItemDef {
                id: "sisal",
                category: "custom",
                group: "materials",
                wear_slot: "",
                capacity: 0.0,
            },
        ],
        presets: vec![crate::schema::RunPreset {
            id: "normal",
            name: "Normal",
            overrides: std::sync::Arc::from([(
                "traderitemamount",
                crate::schema::PresetValue::Float(1.0),
            )]),
        }],
        ..Default::default()
    });
    let stats = HashMap::from([
        ("rope".into(), stock_item_stats("custom")),
        ("sisal".into(), stock_item_stats("custom")),
    ]);
    let effects = GameEffects::default();
    let unlocks = GameProgress::unknown("not installed".into());
    let mut sources = sources_for(names, &stats, &effects, &unlocks);
    let drop_sources = vec![
        crate::game_data::drops::DropSource {
            name: "Containercrate".into(),
            drops: vec![
                crate::game_data::drops::ItemDrop {
                    id: "rope".into(),
                    chance: 0.25,
                    condition_min: 0.1,
                    condition_max: 0.5,
                },
                crate::game_data::drops::ItemDrop {
                    id: "rope".into(),
                    chance: 0.25,
                    condition_min: 0.1,
                    condition_max: 0.5,
                },
            ],
            always_drops: vec![crate::game_data::drops::ItemDrop {
                id: "rope".into(),
                chance: 1.0,
                condition_min: 1.0,
                condition_max: 1.0,
            }],
            item_categories: vec!["custom".into()],
            guaranteed_drop_amount: 2,
            drop_chance_multiplier: 2.0,
        },
        crate::game_data::drops::DropSource {
            name: "trader1".into(),
            drops: vec![crate::game_data::drops::ItemDrop {
                id: "rope".into(),
                chance: 1.0,
                condition_min: 1.0,
                condition_max: 1.0,
            }],
            always_drops: Vec::new(),
            item_categories: Vec::new(),
            guaranteed_drop_amount: 0,
            drop_chance_multiplier: 1.0,
        },
    ];
    sources.drop_sources = &drop_sources;

    let article = entries(Section::Items, &sources)
        .into_iter()
        .find(|entry| entry.title.ends_with("Climbing Cord"))
        .expect("rope wiki article");
    assert_eq!(article.title, "🔩 Climbing Cord");
    assert!(!article.subtitle.contains("rope"));
    let drops = article
        .lists
        .iter()
        .find(|(heading, _)| heading == "Drop sources")
        .expect("drop source list");
    assert!(
        drops
            .1
            .iter()
            .any(|(line, _)| line.starts_with("Container crate: "))
    );
    assert!(
        drops
            .1
            .iter()
            .any(|(line, _)| line.contains("at least one 75%"))
    );
    assert!(drops.1.iter().any(|(line, _)| line.contains("guaranteed")));
    assert!(drops.1.iter().any(|(line, _)| line.contains("10–50%")));
    assert!(
        drops
            .1
            .iter()
            .any(|(line, _)| line.contains("overall chance") && line.contains("100%"))
    );
    assert!(
        drops
            .1
            .iter()
            .any(|(line, _)| line.contains("Random category pool: 75%"))
    );
    assert!(
        drops
            .1
            .iter()
            .any(|(line, _)| line.starts_with("Trader 1 (if destroyed): "))
    );
    let merchant_stock = article
        .lists
        .iter()
        .find(|(heading, _)| heading == "Merchant stock (Normal preset)")
        .expect("merchant stock list");
    assert!(
        merchant_stock
            .1
            .iter()
            .any(|(line, _)| line.starts_with("Trader 1: ") && !line.contains("100%"))
    );
}

fn stock_item_stats(category: &str) -> crate::game_data::ItemStats {
    crate::game_data::ItemStats {
        category: category.into(),
        weight: 1.0,
        trade_value: 1.0,
        untradeable: false,
        scale_weight_with_condition: false,
        wearable: false,
        wear_slot: None,
        armor: None,
        insulation: None,
        item_tags: Default::default(),
        container_capacity: None,
        container_max_item_weight: None,
        container_encumbrance: None,
        container_tag_restriction: None,
        liquid_capacity: None,
        only_hold_in_hands: false,
        wearable_can_be_held: false,
        desired_wear_limb: None,
        destroy_at_zero_condition: false,
    }
}

#[test]
fn crafting_articles_include_recipe_requirements_and_outputs() {
    let locale = crate::locale::Locale::from_json(
        r#"{"name":"English","main":{"rope":"Rope"},"other":{"cqfoliage":"Foliage"}}"#,
    )
    .unwrap();
    let names = Names {
        locale: Some(&locale),
        interface_language: InterfaceLanguage::from_code(None, None),
    };
    let stats = HashMap::new();
    let effects = GameEffects::default();
    let unlocks = GameProgress::from_wins(Vec::new());
    let recipe = CraftingRecipe {
        index: 0,
        intelligence: 1,
        category: RecipeCategory::Materials,
        special_known: false,
        is_repair: false,
        result_id: "rope".into(),
        result_is_liquid: false,
        result_amount: 1,
        result_condition: 1.0,
        dont_drain_result_liquid: false,
        ingredients: vec![CraftingIngredient {
            is_liquid: false,
            specific_id: None,
            quality_id: Some("foliage".into()),
            quality_amount: 1.0,
            minimum_condition: 0.0,
            destroy_item: true,
            ignored_id: Some("rope".into()),
            no_max_condition: false,
        }],
    };
    let mut sources = sources_for(names, &stats, &effects, &unlocks);
    sources.crafting = std::slice::from_ref(&recipe);

    let entries = entries(Section::Crafting, &sources);
    let entry = entries
        .iter()
        .find(|entry| entry.title == "🛠 Rope")
        .unwrap();
    assert_eq!(entry.search_alias.as_deref(), Some("rope foliage"));
    assert_eq!(entry.title, "🛠 Rope");
    assert!(entry.subtitle.contains("INT 1"));
    assert!(
        entry
            .facts
            .iter()
            .any(|(label, value)| { label == "Produces" && value == "Rope · 100% condition" })
    );
    assert!(entry.lists[0].1[0].0.contains("Foliage"));
    assert!(entry.lists[0].1[0].0.contains("quality amount · 1"));
    assert!(entry.lists[0].1[0].0.contains("consumed"));
    assert!(entry.lists[0].1[0].0.contains("not Rope"));
}

#[test]
fn crafting_articles_render_available_game_icons() {
    let icon = crate::game_data::crafting::CraftingIcon {
        width: 1,
        height: 1,
        rgba: vec![255; 4],
    };
    let icons = HashMap::from([("rope".to_owned(), icon.clone()), ("leaf".to_owned(), icon)]);
    let mut entry = Entry::new("🛠 Rope");
    entry.icon_id = Some("rope".into());
    let mut root = TreeNode::new(TreeNodeKind::Item, "Rope", None, Some("rope".into()));
    root.children.push(TreeNode::new(
        TreeNodeKind::Item,
        "Leaf",
        None,
        Some("leaf".into()),
    ));
    entry.crafting_tree = Some(CraftingTree {
        title: "Crafting tree".into(),
        root,
    });
    let context = egui::Context::default();
    let mut output = context.run_ui(Default::default(), |ui| {
        entry_card(ui, &mut entry, &[], Some(&icons), &mut None);
    });
    output.textures_delta.clear();
    assert!(entry.icon.is_some());
    let tree = &entry.crafting_tree.as_ref().unwrap().root;
    assert!(tree.icon.is_some());
    assert!(tree.children[0].icon.is_some());
}

#[test]
fn long_articles_wrap_instead_of_widening_the_window() {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::from_code(None, None),
    };
    let stats = HashMap::new();
    let effects = GameEffects::default();
    let progress = GameProgress::from_wins(Vec::new());
    let mut state = WikiState {
        open: true,
        section: Section::Body,
        search: String::new(),
        ..Default::default()
    };
    let mut rect = None;
    let mut spoilers = Spoilers::default();
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            rect = show(
                ui.ctx(),
                &mut state,
                WikiData {
                    names,
                    item_stats: &stats,
                    effects: &effects,
                    crafting: &[],
                    crafting_icons: None,
                    crafting_icons_error: None,
                    drop_sources: &[],
                    unlocks: &progress,
                },
                &mut SpoilerUi::new(names, &mut spoilers, None, "english"),
            );
        });
        output.textures_delta.clear();
    }
    let rect = rect.expect("wiki window shown");
    assert!(rect.width() <= 900.0, "wiki window grew to {rect:?}");
}

#[test]
fn cached_search_tracks_explicit_reveals_and_hiding_without_leaking_totals() {
    let _metadata = scoped_for_test(Metadata {
        layers: vec!["Surface", "Secret depths"],
        endings: vec![schema::EndingDef {
            pref_key: "secret",
            achievement: "HIDDEN",
            name: "Secret name",
            status_key: "",
            status: "Secret outcome",
            how: "Classified instructions",
        }],
        ..Default::default()
    });
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::English,
    };
    let stats = HashMap::new();
    let effects = GameEffects::default();
    let progress = GameProgress::from_wins(vec![])
        .with_deepest_layer(0)
        .with_endings(vec![false]);
    let mut sources = sources_for(names, &stats, &effects, &progress);
    let ctx = egui::Context::default();
    let mut state = WikiState {
        search_all_sections: true,
        ..Default::default()
    };
    let mut check = |sources: &Sources, expected| {
        let mut output = ctx.run_ui(Default::default(), |ui| {
            article(ui, &mut state, sources, &search_terms("classified"));
        });
        output.textures_delta.clear();
        assert_eq!(
            state
                .cache
                .results
                .iter()
                .map(|(_, rows)| rows.len())
                .sum::<usize>(),
            expected
        );
    };
    check(&sources, 0);
    sources.spoilers = Spoilers::from_json(serde_json::json!({
        "endingHints": {"secret": ["name"]},
    }))
    .unwrap();
    check(&sources, 0);
    sources.spoilers = Spoilers::from_json(serde_json::json!({
        "endingHints": {"secret": ["name", "status", "how"]},
    }))
    .unwrap();
    check(&sources, 1);
    sources.spoilers = Spoilers::default();
    check(&sources, 0);
    assert!(entries(Section::Endings, &sources).is_empty());
    assert_eq!(entries(Section::Layers, &sources).len(), 1);
    sources.spoilers.ending_total = true;
    sources.spoilers.layer_total = true;
    assert_eq!(entries(Section::Endings, &sources).len(), 1);
    assert_eq!(entries(Section::Layers, &sources).len(), 2);
    check(&sources, 0);
    assert!(search(&sources, &search_terms("secret")).is_empty());
}

#[test]
fn large_cached_sections_only_render_visible_cards() {
    let ctx = egui::Context::default();
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::English,
    };
    let stats = HashMap::new();
    let effects = GameEffects::default();
    let progress = GameProgress::from_wins(Vec::new());
    let sources = sources_for(names, &stats, &effects, &progress);
    let mut state = WikiState {
        section: Section::Items,
        ..Default::default()
    };
    state.cache.progress = Some(progress.clone());
    state.cache.spoilers = Some(sources.spoilers.clone());
    state.cache.hints = Some(sources.hints.clone());
    state.cache.sections[Section::Items as usize] = Some(
        (0..10_000)
            .map(|index| {
                let mut entry = Entry::new(format!("Item {index}"));
                entry.text = Some("Long description. ".repeat(20));
                entry
            })
            .collect(),
    );
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| article(ui, &mut state, &sources, &[]));
        });
        output.textures_delta.clear();
        assert!(
            state.cache.rendered < 20,
            "rendered {} cards",
            state.cache.rendered
        );
        assert_eq!(
            state.cache.sections[Section::Items as usize]
                .as_ref()
                .unwrap()
                .len(),
            10_000
        );
    }
    state.invalidate();
    assert!(state.cache.sections.iter().all(Option::is_none));
}

#[test]
fn returning_from_quality_matches_restores_the_originating_card_position() {
    let ctx = egui::Context::default();
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::English,
    };
    let stats = HashMap::new();
    let effects = GameEffects::default();
    let progress = GameProgress::from_wins(Vec::new());
    let sources = sources_for(names, &stats, &effects, &progress);
    let mut state = WikiState {
        section: Section::Crafting,
        ..Default::default()
    };
    state.cache.progress = Some(progress.clone());
    state.cache.spoilers = Some(sources.spoilers.clone());
    state.cache.hints = Some(sources.hints.clone());
    state.cache.sections[Section::Crafting as usize] = Some(
        (0..1_000)
            .map(|index| {
                let mut entry = Entry::new(format!("Recipe {index}"));
                entry.text = Some("Long description. ".repeat(20));
                entry
            })
            .collect(),
    );
    let target = 500;
    state.pending_scroll = Some(PendingScroll::Entry(EntryAnchor {
        id: (Section::Crafting as usize, target),
        offset: 30.0,
    }));
    let mut offset = 0.0;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let scroll = egui::ScrollArea::vertical().show(ui, |ui| {
                let content_top = ui.max_rect().top();
                article(ui, &mut state, &sources, &[]);
                content_top
            });
            offset = scroll.inner_rect.top() - scroll.inner;
        });
        output.textures_delta.clear();
    }
    let above: f32 = state.cache.sections[Section::Crafting as usize]
        .as_ref()
        .unwrap()[..target]
        .iter()
        .map(|entry| entry.height.unwrap_or(160.0))
        .sum();
    // The section heading sits above the cards; the card itself is 30 px below the top.
    let card_offset = above - 30.0;
    assert!(
        (card_offset..card_offset + 120.0).contains(&offset),
        "scroll offset {offset}, card starts at {above}"
    );
    assert!(state.pending_scroll.is_none());
}

#[test]
fn unavailable_game_keeps_wiki_empty_and_progress_unknown() {
    let _metadata = scoped_for_test(Metadata::default());
    let ctx = egui::Context::default();
    let progress = GameProgress::unknown("Game is not installed".into());
    let mut state = WikiState {
        open: true,
        ..Default::default()
    };
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::English,
    };
    let mut output = ctx.run_ui(Default::default(), |ui| {
        show(
            ui.ctx(),
            &mut state,
            WikiData {
                names,
                item_stats: &HashMap::new(),
                effects: &GameEffects::default(),
                crafting: &[],
                crafting_icons: None,
                crafting_icons_error: None,
                drop_sources: &[],
                unlocks: &progress,
            },
            &mut SpoilerUi::new(names, &mut Spoilers::default(), None, "english"),
        );
    });
    output.textures_delta.clear();
    assert!(state.cache.sections.iter().all(Option::is_none));
    assert!(!progress.is_known());
}

#[test]
fn search_needs_every_term_and_ranks_title_matches_first() {
    let _metadata = scoped_for_test(Metadata {
        limb_fields: vec![pain_field()],
        items: vec![catalog::ItemDef {
            id: "bandage",
            category: "medical",
            group: "medical",
            wear_slot: "",
            capacity: 0.0,
        }],
        ..Default::default()
    });
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::from_code(None, None),
    };
    let stats = HashMap::new();
    let unlocks = GameProgress::from_wins(Vec::new());
    let mut effects = GameEffects::default();
    effects.items.insert(
        "bandage".into(),
        crate::game_data::ItemProfile {
            uses: vec![crate::game_data::ItemUse {
                on_limb: true,
                effects: vec![Effect {
                    target: Target::TreatedLimb,
                    stat: "pain".into(),
                    change: Change::Add(-60.0),
                    seconds: None,
                    whole_item: true,
                    conditional: false,
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let sources = sources_for(names, &stats, &effects, &unlocks);
    let titles = |query: &str| -> Vec<(Section, String)> {
        search(&sources, &search_terms(query))
            .into_iter()
            .flat_map(|(section, entries)| entries.into_iter().map(move |e| (section, e.title)))
            .collect()
    };

    // The limb stat named "Pain" outranks items that only mention it.
    let pain = titles("PAIN");
    assert_eq!(pain[0], (Section::Limbs, "Pain".to_owned()));
    assert!(pain.iter().any(|(_, title)| title.ends_with("Bandage")));
    // Every word must match, in any order.
    let both = titles("pain bandage");
    assert_eq!(both.len(), 1, "{both:?}");
    assert_eq!(both[0].0, Section::Items);
    assert!(titles("bandage zzz").is_empty());
    assert_eq!(fold("ЁЛКА"), "елка");
}

#[test]
fn effect_lines_are_signed_and_coloured_by_benefit() {
    static BODY_FIELDS: &[FieldSpec] = &[FieldSpec {
        key: "weightOffset",
        label: "Weight",
        help: "",
        kind: Kind::Number,
        min: 0.0,
        max: 100.0,
        unit: " kg",
        good: Good::Neutral,
    }];
    let _metadata = scoped_for_test(Metadata {
        limb_fields: vec![pain_field()],
        limbs: vec![schema::LimbDef {
            object: "Head",
            name: "Head",
        }],
        body_groups: vec![schema::FieldGroup {
            title: "Body",
            icon: "",
            fields: BODY_FIELDS.into(),
        }],
        ..Default::default()
    });
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::from_code(None, None),
    };
    let effect = |target, stat: &str, change, seconds| Effect {
        target,
        stat: stat.into(),
        change,
        seconds,
        whole_item: false,
        conditional: false,
    };
    assert_eq!(
        effect_line(
            names,
            &effect(Target::TreatedLimb, "pain", Change::Add(-60.0), None)
        ),
        ("Pain −60".to_owned(), Tone::Good)
    );
    let pain_effect = effect(Target::TreatedLimb, "pain", Change::Add(-60.0), None);
    let mut entry = Entry::new("Bandage");
    effects::item_use_lists(&mut entry, names, "When used", Vec::new(), &[pain_effect]);
    assert_eq!(
        entry.line_icon_ids.get("Pain −60").map(String::as_str),
        Some("moodle:pain")
    );
    let (line, tone) = effect_line(
        names,
        &effect(Target::Limb(0), "pain", Change::Add(10.0), Some(300.0)),
    );
    assert_eq!(line, format!("{}: Pain +10 over 5 min", names.limb(0)));
    assert_eq!(tone, Tone::Bad);
    let mut timed = effect(Target::Body, "temperature", Change::Add(0.2), Some(25.0));
    timed.conditional = true;
    assert!(
        effect_line(names, &timed)
            .0
            .ends_with("per second for 25 s")
    );
    let (line, _) = effect_line(
        names,
        &effect(Target::Body, "weightOffset", Change::Add(0.5), None),
    );
    assert!(line.ends_with("+0.5 kg (≈105 kcal)"), "{line}");
    let (line, _) = effect_line(
        names,
        &effect(
            Target::Component("Painkillers".into()),
            "opiateAmount",
            Change::Add(140.0),
            None,
        ),
    );
    assert_eq!(line, "Opioids +140");
}

#[test]
fn effect_icons_use_the_game_moodle_names_for_temperature_and_radiation() {
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::from_code(None, None),
    };
    let effect = |stat: &str, change| Effect {
        target: Target::Body,
        stat: stat.into(),
        change,
        seconds: None,
        whole_item: false,
        conditional: false,
    };
    let effects = [
        effect("temperature", Change::Add(1.0)),
        effect("temperature", Change::Add(-1.0)),
        effect("radiationSickness", Change::Add(1.0)),
    ];
    let mut entry = Entry::new("Test item");
    effects::item_use_lists(&mut entry, names, "When used", Vec::new(), &effects);
    let icon_for = |effect: &Effect| {
        let line = effect_line(names, effect).0;
        entry.line_icon_ids.get(&line).map(String::as_str)
    };
    assert_eq!(icon_for(&effects[0]), Some("moodle:hot"));
    assert_eq!(icon_for(&effects[1]), Some("moodle:cold"));
    assert_eq!(icon_for(&effects[2]), Some("moodle:irradiated"));
}

#[test]
fn status_cards_use_localized_names_and_native_colours_including_search() {
    let native = [
        ("pain2", [180, 99, 99]),
        ("energized", [126, 166, 126]),
        ("focused", [110, 129, 177]),
    ];
    let _metadata = scoped_for_test(Metadata {
        moodles: crate::game_data::moodles::MoodleData {
            colours: native
                .into_iter()
                .map(|(key, colour)| (key.to_owned(), colour))
                .collect(),
            neutral_colour: Some([94, 94, 94]),
            ..Default::default()
        },
        ..Default::default()
    });
    let locale = crate::locale::Locale::from_json(
        r#"{"moodles":{"pain2":"<b>Localized pain</b>","pain2dsc":"Pain description","energized":"Localized energy","focused":"Localized focus","focuseddscalt":"Alternate description","unknown":"Unknown intensity"}}"#,
    ).unwrap();
    let names = Names {
        locale: Some(&locale),
        interface_language: InterfaceLanguage::English,
    };
    let stats = HashMap::new();
    let effects = GameEffects::default();
    let progress = GameProgress::from_wins(vec![]);
    let sources = sources_for(names, &stats, &effects, &progress);
    let mut list = entries(Section::Conditions, &sources);
    assert_eq!(list.len(), 4);
    assert_eq!(list[0].title, "Localized pain");
    assert_eq!(list[0].icon_id.as_deref(), Some("moodle:pain"));
    assert!(list.iter().all(|entry| entry.subtitle.is_empty()));
    assert!(list[0].matches("pain2"));
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        for entry in &mut list {
            entry_card(ui, entry, &[], None, &mut None);
        }
    });
    output.textures_delta.clear();
    for (index, native_colour) in native
        .into_iter()
        .map(|(_, colour)| colour)
        .chain(std::iter::once([94, 94, 94]))
        .enumerate()
    {
        let title = &list[index].title;
        let text = output
            .shapes
            .iter()
            .find_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape
                    && text.galley.text() == title
                {
                    Some(text)
                } else {
                    None
                }
            })
            .expect("visible status name");
        let colour = list[index].title_colour.expect("status accent colour");
        let actual = [colour.r(), colour.g(), colour.b()];
        let native_max = *native_colour.iter().max().unwrap();
        let native_min = *native_colour.iter().min().unwrap();
        let actual_max = *actual.iter().max().unwrap();
        let actual_min = *actual.iter().min().unwrap();
        assert!(
            actual_max
                >= if native_max - native_min < 8 {
                    190
                } else {
                    230
                }
        );
        let native_saturation = f32::from(native_max - native_min) / f32::from(native_max.max(1));
        let actual_saturation = f32::from(actual_max - actual_min) / f32::from(actual_max.max(1));
        assert!(actual_saturation >= native_saturation);
        assert_eq!(text.galley.job.sections[0].format.color, colour);
    }
}

#[test]
fn every_installed_quality_ingredient_has_matching_items_or_liquids() {
    let Some(game_dir) = std::env::var_os("CU_GAME_DIR") else {
        eprintln!("skipped: CU_GAME_DIR is not set");
        return;
    };
    let data = crate::game_data::load_game_data(std::path::Path::new(&game_dir)).unwrap();
    let mut empty = Vec::new();
    for recipe in &data.crafting {
        for ingredient in &recipe.ingredients {
            let Some(id) = &ingredient.quality_id else {
                continue;
            };
            let filter = QualityFilter {
                id: id.clone(),
                label: id.clone(),
                amount: ingredient.quality_amount,
                is_liquid: ingredient.is_liquid,
                ignored_id: ingredient.ignored_id.clone(),
                click_hint: String::new(),
            };
            let found = if ingredient.is_liquid {
                data.effects
                    .liquids
                    .keys()
                    .any(|liquid| filter.matches_liquid(&data.effects, liquid))
            } else {
                data.effects
                    .items
                    .keys()
                    .any(|item| filter.matches_item(&data.effects, item))
            };
            if !found {
                empty.push((recipe.result_id.clone(), id.clone(), ingredient.is_liquid));
            }
        }
    }
    assert!(
        empty.is_empty(),
        "Quality ingredients without matches: {empty:?}"
    );
}

#[test]
fn installed_statuses_and_status_changing_effects_have_game_sprites() {
    let Some(game_dir) = std::env::var_os("CU_GAME_DIR") else {
        eprintln!("skipped: CU_GAME_DIR is not set");
        return;
    };
    let data = crate::game_data::load_game_data(std::path::Path::new(&game_dir)).unwrap();
    let _metadata = scoped_for_test(data.metadata.clone());
    let missing_statuses: Vec<_> = data
        .metadata
        .moodles
        .colours
        .keys()
        .filter_map(|status| {
            let icon = moodle_icon_id(status);
            (!data.crafting_icons.contains_key(&icon)).then_some((status, icon))
        })
        .collect();
    assert!(
        missing_statuses.is_empty(),
        "Statuses without icons: {missing_statuses:?}"
    );

    let explicit_status_effects = [
        "adrenaline",
        "antibioticimmunitytime",
        "antagonistamount",
        "bleedamount",
        "bloodpressurechangefrommedicine",
        "bothEyesGone",
        "disinfect",
        "dislocationtimer",
        "eyegone",
        "infectionamount",
        "internalbleeding",
        "opiateamount",
        "opiatetolerance",
        "sicknessamount",
        "snowamount",
        "stimulantmultiplier",
        "usedneuralbooster",
        "usingSleepingBag",
        "venomtotal",
        "vomit",
    ];
    let effects = data
        .effects
        .items
        .values()
        .flat_map(|profile| profile.uses.iter().flat_map(|item_use| &item_use.effects))
        .chain(
            data.effects
                .liquids
                .values()
                .flat_map(|liquid| liquid.drink.iter().chain(&liquid.inject)),
        );
    let missing_effects: Vec<_> = effects
        .filter_map(|effect| {
            let field = effects::effect_moodle_field(effect);
            let has_game_status = field
                .as_deref()
                .is_some_and(|field| data.metadata.moodles.field_moodles.contains_key(field));
            (has_game_status
                || explicit_status_effects
                    .iter()
                    .any(|stat| effect.stat.eq_ignore_ascii_case(stat)))
            .then(|| effects::effect_moodle_icon_id(effect))
            .filter(|icon| !data.crafting_icons.contains_key(icon))
            .map(|icon| (effect.stat.as_str(), icon))
        })
        .collect();
    assert!(
        missing_effects.is_empty(),
        "Status-changing effects without icons: {missing_effects:?}"
    );
}

#[test]
fn raw_stat_names_and_runtime_healthy_targets_format_and_colour_effects() {
    let field = |key, min, max, good| FieldSpec {
        key,
        label: key,
        help: "",
        kind: Kind::Gauge,
        min,
        max,
        unit: "",
        good,
    };
    let fields = std::sync::Arc::from(
        vec![
            field("pain", 0.0, 100.0, Good::Near(0.0)),
            field("brainHealth", 0.0, 100.0, Good::Near(100.0)),
            field("temperature", 20.0, 50.0, Good::Near(37.0)),
            field("stamina", f32::NEG_INFINITY, f32::INFINITY, Good::Neutral),
            field("caffeinated", 0.0, 100.0, Good::Near(0.0)),
            field("focusedLevel", 0.0, 100.0, Good::Near(0.0)),
            field(
                "strokeAmount",
                f32::NEG_INFINITY,
                f32::INFINITY,
                Good::Neutral,
            ),
        ]
        .into_boxed_slice(),
    );
    let _metadata = scoped_for_test(Metadata {
        body_groups: vec![schema::FieldGroup {
            title: "Body",
            icon: "",
            fields,
        }],
        moodles: crate::game_data::moodles::MoodleData {
            directions: [
                ("Body.stamina".to_owned(), Good::High),
                ("Body.caffeinated".to_owned(), Good::High),
                ("Body.focusedLevel".to_owned(), Good::Neutral),
            ]
            .into(),
            ..Default::default()
        },
        ..Default::default()
    });
    let locale =
        crate::locale::Locale::from_json(r#"{"moodles":{"stroke":"Localized stroke"}}"#).unwrap();
    let names = Names {
        locale: Some(&locale),
        interface_language: InterfaceLanguage::English,
    };
    let effect = |stat: &str, change| Effect {
        target: Target::Body,
        stat: stat.into(),
        change,
        seconds: None,
        whole_item: false,
        conditional: false,
    };
    for (stat, change, expected, tone) in [
        ("pain", Change::Add(-5.0), "Pain −5", Tone::Good),
        ("pain", Change::Add(5.0), "Pain +5", Tone::Bad),
        (
            "brainHealth",
            Change::Add(5.0),
            "Brain health +5",
            Tone::Good,
        ),
        (
            "brainHealth",
            Change::Multiply(0.5),
            "Brain health ×0.5",
            Tone::Bad,
        ),
        (
            "temperature",
            Change::Add(1.0),
            "Temperature +1",
            Tone::Neutral,
        ),
        ("stamina", Change::Add(10.0), "Stamina +10", Tone::Good),
        (
            "caffeinated",
            Change::Add(5.0),
            "Caffeinated +5",
            Tone::Good,
        ),
        (
            "strokeAmount",
            Change::Add(-5.0),
            "Localized stroke −5",
            Tone::Neutral,
        ),
        ("pain", Change::Add(0.0), "Pain +0", Tone::Neutral),
        (
            "focusedLevel",
            Change::Add(5.0),
            "Focused +5",
            Tone::Neutral,
        ),
        ("pain", Change::Multiply(1.0), "Pain ×1", Tone::Neutral),
    ] {
        assert_eq!(
            effect_line(names, &effect(stat, change)),
            (expected.to_owned(), tone)
        );
    }
}

#[test]
fn effect_labels_fall_back_to_the_selected_interface_language() {
    let _metadata = scoped_for_test(Metadata {
        body_groups: vec![schema::FieldGroup {
            title: "Body",
            icon: "",
            fields: std::sync::Arc::from([FieldSpec {
                key: "happiness",
                label: "happiness",
                help: "",
                kind: Kind::Gauge,
                min: 0.0,
                max: 100.0,
                unit: "",
                good: Good::High,
            }]),
        }],
        ..Default::default()
    });
    let locale =
        crate::locale::Locale::from_json(r#"{"moodles":{"pain":"Боль из игры"}}"#).unwrap();
    let names = Names {
        locale: Some(&locale),
        interface_language: InterfaceLanguage::Russian,
    };
    for (target, stat, amount, english, russian) in [
        (
            Target::Body,
            "happiness",
            -5.0,
            "Happiness −5",
            "Настроение −5",
        ),
        (
            Target::Body,
            "septicShock",
            -25.0,
            "Septic shock −25",
            "Септический шок −25",
        ),
        (
            Target::Body,
            "antibioticImmunityTime",
            2500.0,
            "Antibiotic immunity time +2500",
            "Время защиты антибиотиками +2500",
        ),
        (
            Target::TreatedLimb,
            "muscleHealth",
            5.0,
            "Muscle health +5",
            "Состояние мышц +5",
        ),
    ] {
        let effect = Effect {
            target,
            stat: stat.into(),
            change: Change::Add(amount),
            seconds: None,
            whole_item: false,
            conditional: false,
        };
        assert_eq!(effect_line(names, &effect).0, russian);
        assert_eq!(
            effect_line(
                Names {
                    interface_language: InterfaceLanguage::English,
                    ..names
                },
                &effect,
            )
            .0,
            english,
        );
    }
    let effect = Effect {
        target: Target::TreatedLimb,
        stat: "pain".into(),
        change: Change::Add(-5.0),
        seconds: None,
        whole_item: false,
        conditional: false,
    };
    assert_eq!(effect_line(names, &effect).0, "Боль из игры −5");
}

#[test]
fn normal_preset_defaults_are_formatted_with_units() {
    let _metadata = scoped_for_test(Metadata {
        run_settings: vec![schema::RunSettingDef {
            id: "timelimit",
            label: "Time limit",
            kind: RunSettingKind::Float {
                min: 0.0,
                max: 120.0,
                whole: true,
            },
            postfix: "m",
            section: "World",
        }],
        presets: vec![schema::RunPreset {
            id: "normal",
            name: "Normal",
            overrides: std::sync::Arc::from([("timelimit", schema::PresetValue::Float(60.0))]),
        }],
        ..Default::default()
    });
    let names = Names {
        locale: None,
        interface_language: InterfaceLanguage::from_code(None, None),
    };
    let time_limit = run_settings(names)
        .into_iter()
        .find(|e| e.subtitle.ends_with("timelimit"))
        .unwrap();
    assert!(
        time_limit
            .facts
            .iter()
            .any(|(k, v)| k == "Default" && v == "60m")
    );
}
