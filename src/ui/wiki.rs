//! Built-in game wiki assembled from the editor's knowledge of the save
//! format and the game's own language files: characters, skills, body stats,
//! limbs, status effects, world settings, presets, layers and items.

use std::collections::HashMap;

mod content;
mod effects;
#[cfg(test)]
use content::run_settings;
use content::{entries, intro};
#[cfg(test)]
use effects::effect_line;

use egui::text::LayoutJob;
use egui::{Color32, Key, KeyboardShortcut, Modifiers, RichText, TextFormat, Ui};
use serde_json::Value;

use super::spoilers::{self, EndingHints, SpoilerUi, Spoilers};
use super::{Names, colors, fmt_num, prettify_id, strip_rich_text};
use crate::catalog;
use crate::game_data::{Change, ContentsUse, Effect, GameEffects, ItemStats, Target};
use crate::player_prefs::GameProgress;
use crate::schema::{self, FieldSpec, Good, Kind, RunSettingKind};

/// Calories per unit of the body's `weightOffset`, as the game's `Body.Eat` counts them.
const CALORIES_PER_WEIGHT: f32 = 210.0;

const FOCUS_SEARCH: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);

/// Open/closed state, selected section and search text of the wiki window.
#[derive(Debug, Default)]
pub struct WikiState {
    /// Whether the window is shown.
    pub open: bool,
    section: Section,
    search: String,
    search_all_sections: bool,
    cache: WikiCache,
    hint_ending: Option<usize>,
    quality_filter: Option<QualityFilter>,
    recipe_filter: Option<RecipeFilter>,
    history: Vec<NavigationStep>,
    pending_scroll: Option<PendingScroll>,
    item_sort: ItemSort,
    item_sort_descending: bool,
}

#[derive(Debug, Default)]
struct WikiCache {
    sections: [Option<Vec<Entry>>; Section::ALL.len()],
    query: Option<Vec<String>>,
    search_scope: Option<Section>,
    results: Vec<(Section, Vec<usize>)>,
    width: f32,
    rendered: usize,
    progress: Option<GameProgress>,
    spoilers: Option<Spoilers>,
    hints: Option<EndingHints>,
}

#[derive(Debug, Clone, PartialEq)]
struct QualityFilter {
    id: String,
    label: String,
    amount: f32,
    is_liquid: bool,
    ignored_id: Option<String>,
    click_hint: String,
}

/// Limits the crafting section to the recipes of one element or to one recipe.
#[derive(Debug, Clone, PartialEq)]
struct RecipeFilter {
    target: RecipeTarget,
    label: String,
    click_hint: String,
}

#[derive(Debug, Clone, PartialEq)]
enum RecipeTarget {
    Produces {
        id: String,
        is_liquid: bool,
    },
    /// The game's recipe index.
    Recipe(usize),
}

impl RecipeFilter {
    fn text(&self, names: Names<'_>) -> String {
        match self.target {
            RecipeTarget::Produces { .. } => names
                .text("Recipes for: {name}")
                .replace("{name}", &self.label),
            RecipeTarget::Recipe(index) => names
                .text("Recipe #{number}: {name}")
                .replace("{number}", &(index + 1).to_string())
                .replace("{name}", &self.label),
        }
    }

    fn matches(&self, recipe: &crate::game_data::crafting::CraftingRecipe) -> bool {
        match &self.target {
            RecipeTarget::Produces { id, is_liquid } => {
                recipe.result_id == *id && recipe.result_is_liquid == *is_liquid
            }
            RecipeTarget::Recipe(index) => recipe.index == *index,
        }
    }
}

/// Where clicking a crafting-tree node leads.
#[derive(Debug, Clone, PartialEq)]
enum WikiLink {
    Quality(QualityFilter),
    Recipes(RecipeFilter),
}

impl WikiLink {
    fn click_hint(&self) -> &str {
        match self {
            Self::Quality(filter) => &filter.click_hint,
            Self::Recipes(filter) => &filter.click_hint,
        }
    }
}

/// The view to restore when going back from a followed link.
#[derive(Debug, Clone)]
struct NavigationStep {
    section: Section,
    search: String,
    quality_filter: Option<QualityFilter>,
    recipe_filter: Option<RecipeFilter>,
    origin: Option<EntryAnchor>,
}

/// A wiki card and how far below the top of the visible area its top edge was.
#[derive(Debug, Clone, Copy, PartialEq)]
struct EntryAnchor {
    id: (usize, usize),
    offset: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PendingScroll {
    Top,
    Entry(EntryAnchor),
}

struct LinkRequest {
    link: WikiLink,
    origin: EntryAnchor,
}

impl QualityFilter {
    fn text(&self, names: Names<'_>) -> String {
        let template = if self.is_liquid {
            "Matching liquid crafting quality: {quality} ≥{amount}"
        } else {
            "Matching crafting quality: {quality} ≥{amount}"
        };
        names
            .text(template)
            .replace("{quality}", &self.label)
            .replace("{amount}", &fmt_num(f64::from(self.amount)))
    }

    fn matches_item(&self, effects: &GameEffects, item_id: &str) -> bool {
        !self.is_liquid
            && self.ignored_id.as_deref() != Some(item_id)
            && effects.items.get(item_id).is_some_and(|item| {
                item.qualities
                    .iter()
                    .any(|(id, amount)| id == &self.id && *amount >= self.amount)
            })
    }

    /// The game scales a liquid's qualities by its volume in millilitres and
    /// does not apply `ignoredId` to liquids, so any liquid that has the
    /// quality meets the requirement given enough of it.
    fn matches_liquid(&self, effects: &GameEffects, liquid_id: &str) -> bool {
        self.is_liquid && self.required_liquid_volume(effects, liquid_id).is_some()
    }

    fn required_liquid_volume(&self, effects: &GameEffects, liquid_id: &str) -> Option<f32> {
        effects
            .liquids
            .get(liquid_id)?
            .qualities
            .iter()
            .filter(|(id, amount)| id == &self.id && *amount > 0.0)
            .map(|(_, amount)| self.amount / amount)
            .reduce(f32::min)
    }
}

fn moodle_icon_id(id: &str) -> String {
    let id = id
        .strip_suffix("Amount")
        .unwrap_or(id)
        .trim_end_matches(|character: char| character.is_ascii_digit())
        .to_ascii_lowercase();
    let id = match id.as_str() {
        "adrenaline" => "fightorflight",
        "deaf" => "hearingloss",
        "fibrillation" => "arrythmia",
        "incapacitated" => "unconscious",
        "laststand" => "lastleg",
        "materialloss" => "severematerialloss",
        "prosthesis" => "prosthetic",
        "rippedeyes" => "rippedeye",
        "stimulated" => "stimulants",
        _ => id.as_str(),
    };
    format!("moodle:{id}")
}

fn search_scope(state: &WikiState, quality_filter: Option<&QualityFilter>) -> Option<Section> {
    if state.search_all_sections || quality_filter.is_some() {
        None
    } else {
        Some(state.section)
    }
}

fn sections_in_scope(scope: Option<Section>) -> impl Iterator<Item = Section> {
    Section::ALL
        .into_iter()
        .filter(move |section| scope.is_none_or(|selected| selected == *section))
}

impl WikiState {
    /// Call when game data, language, or progression changes.
    pub fn invalidate(&mut self) {
        self.cache = WikiCache::default();
    }

    fn follow_link(&mut self, link: WikiLink, origin: Option<EntryAnchor>) {
        self.history.push(NavigationStep {
            section: self.section,
            search: std::mem::take(&mut self.search),
            quality_filter: self.quality_filter.clone(),
            recipe_filter: self.recipe_filter.clone(),
            origin,
        });
        match link {
            WikiLink::Quality(filter) => {
                self.section = if filter.is_liquid {
                    Section::Liquids
                } else {
                    Section::Items
                };
                self.set_filters(Some(filter), None);
            }
            WikiLink::Recipes(filter) => {
                self.section = Section::Crafting;
                self.set_filters(None, Some(filter));
            }
        }
        self.pending_scroll = Some(PendingScroll::Top);
    }

    fn has_filter(&self) -> bool {
        self.quality_filter.is_some() || self.recipe_filter.is_some()
    }

    fn clear_filters(&mut self) {
        self.history.clear();
        self.set_filters(None, None);
    }

    fn go_back(&mut self) {
        let Some(previous) = self.history.pop() else {
            self.clear_filters();
            return;
        };
        self.section = previous.section;
        self.search = previous.search;
        self.set_filters(previous.quality_filter, previous.recipe_filter);
        self.pending_scroll = Some(
            previous
                .origin
                .map_or(PendingScroll::Top, PendingScroll::Entry),
        );
    }

    /// Rebuilds only the sections whose filter changed, so the others keep
    /// their measured card heights for returning to a card.
    fn set_filters(&mut self, quality: Option<QualityFilter>, recipe: Option<RecipeFilter>) {
        if self.quality_filter != quality {
            self.cache.sections[Section::Items as usize] = None;
            self.cache.sections[Section::Liquids as usize] = None;
        }
        if self.recipe_filter != recipe {
            self.cache.sections[Section::Crafting as usize] = None;
        }
        self.quality_filter = quality;
        self.recipe_filter = recipe;
        self.cache.query = None;
        self.cache.results.clear();
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Section {
    #[default]
    Characters,
    Endings,
    Skills,
    Body,
    Limbs,
    Conditions,
    RunSettings,
    Presets,
    Layers,
    Items,
    Crafting,
    Liquids,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum ItemSort {
    #[default]
    Name,
    Group,
    Category,
    Weight,
    Quality,
    DropChance,
}

impl ItemSort {
    const ALL: [Self; 6] = [
        Self::Name,
        Self::Group,
        Self::Category,
        Self::Weight,
        Self::Quality,
        Self::DropChance,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Group => "Wiki group",
            Self::Category => "Game category",
            Self::Weight => "Weight",
            Self::Quality => "Crafting quality",
            Self::DropChance => "Drop chance",
        }
    }
}

impl Section {
    const ALL: [Self; 12] = [
        Self::Characters,
        Self::Endings,
        Self::Skills,
        Self::Body,
        Self::Limbs,
        Self::Conditions,
        Self::RunSettings,
        Self::Presets,
        Self::Layers,
        Self::Items,
        Self::Crafting,
        Self::Liquids,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Characters => "👤 Characters",
            Self::Endings => "🏁 Endings",
            Self::Skills => "📈 Skills",
            Self::Body => "❤ Body stats",
            Self::Limbs => "🦴 Limbs",
            Self::Conditions => "🌡 Conditions",
            Self::RunSettings => "⚙ World settings",
            Self::Presets => "🎚 Presets",
            Self::Layers => "🗺 Layers",
            Self::Items => "🎒 Items",
            Self::Crafting => "🛠 Crafting",
            Self::Liquids => "🧪 Liquids",
        }
    }
}

/// Whether a listed effect helps or harms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Good,
    Bad,
    Neutral,
}

struct CachedTexture(egui::TextureHandle);

impl std::fmt::Debug for CachedTexture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CachedTexture")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TreeNodeKind {
    Item,
    Liquid,
    Recipe,
    Quality,
}

#[derive(Debug)]
struct TreeNode {
    kind: TreeNodeKind,
    title: String,
    detail: Option<String>,
    icon_id: Option<String>,
    icon: Option<CachedTexture>,
    link: Option<WikiLink>,
    children: Vec<TreeNode>,
}

impl TreeNode {
    fn new(
        kind: TreeNodeKind,
        title: impl Into<String>,
        detail: Option<String>,
        icon_id: Option<String>,
    ) -> Self {
        Self {
            kind,
            title: title.into(),
            detail,
            icon_id,
            icon: None,
            link: None,
            children: Vec::new(),
        }
    }

    fn collect_search_text(&self, output: &mut Vec<String>) {
        output.push(fold(&self.title));
        if let Some(id) = &self.icon_id {
            output.push(fold(id));
        }
        if let Some(detail) = &self.detail {
            output.push(fold(detail));
        }
        for child in &self.children {
            child.collect_search_text(output);
        }
    }

    fn contains_quality(&self, filter: &QualityFilter) -> bool {
        matches!(&self.link, Some(WikiLink::Quality(candidate))
            if candidate.id.eq_ignore_ascii_case(&filter.id)
                && candidate.is_liquid == filter.is_liquid
                && candidate.amount >= filter.amount)
            || self
                .children
                .iter()
                .any(|child| child.contains_quality(filter))
    }
}

#[derive(Debug)]
struct CraftingTree {
    title: String,
    root: TreeNode,
}

/// One article of the wiki.
#[derive(Debug)]
struct Entry {
    title: String,
    title_colour: Option<Color32>,
    search_alias: Option<String>,
    icon_id: Option<String>,
    icon: Option<CachedTexture>,
    subtitle: String,
    text: Option<String>,
    facts: Vec<(String, String)>,
    /// Titled lists of coloured lines, such as the effects of using an item.
    lists: Vec<(String, Vec<(String, Tone)>)>,
    line_icon_ids: HashMap<String, String>,
    line_icons: HashMap<String, CachedTexture>,
    crafting_tree: Option<CraftingTree>,
    height: Option<f32>,
}

impl Entry {
    fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            title_colour: None,
            search_alias: None,
            icon_id: None,
            icon: None,
            subtitle: String::new(),
            text: None,
            facts: Vec::new(),
            lists: Vec::new(),
            line_icon_ids: HashMap::new(),
            line_icons: HashMap::new(),
            crafting_tree: None,
            height: None,
        }
    }

    /// Relevance of the entry when it contains every search term (`None`
    /// otherwise): matches in the title count most, then the subtitle, then
    /// the rest of the article.
    fn score(&self, terms: &[String]) -> Option<u32> {
        let title = fold(&self.title);
        let subtitle = fold(&self.subtitle);
        let mut body: Vec<String> = self
            .text
            .iter()
            .map(|text| fold(text))
            .chain(self.search_alias.iter().map(|text| fold(text)))
            .chain(self.facts.iter().map(|(k, v)| fold(&format!("{k} {v}"))))
            .chain(self.lists.iter().flat_map(|(heading, lines)| {
                std::iter::once(fold(heading)).chain(lines.iter().map(|(line, _)| fold(line)))
            }))
            .collect();
        if let Some(tree) = &self.crafting_tree {
            tree.root.collect_search_text(&mut body);
        }
        let words: Vec<&str> = title
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        let mut total = 0;
        // The whole query naming the article, ignoring icons and punctuation.
        if !terms.is_empty() && words == terms {
            total += 100;
        }
        for term in terms {
            let term = term.as_str();
            total += if words.contains(&term) {
                100
            } else if words.iter().any(|word| word.starts_with(term)) {
                80
            } else if title.contains(term) {
                60
            } else if subtitle.contains(term) {
                30
            } else if body.iter().any(|text| text.contains(term)) {
                10
            } else {
                return None;
            };
        }
        Some(total)
    }

    #[cfg(test)]
    fn matches(&self, query: &str) -> bool {
        self.score(&search_terms(query)).is_some()
    }
}

/// Lowercases a character and folds `ё` into `е`, so searches ignore case
/// and that spelling difference.
fn fold_char(c: char) -> char {
    let lower = c.to_lowercase().next().unwrap_or(c);
    if lower == 'ё' { 'е' } else { lower }
}

fn fold(text: &str) -> String {
    text.chars().map(fold_char).collect()
}

/// Search terms of a query; an entry must contain all of them.
fn search_terms(query: &str) -> Vec<String> {
    query.split_whitespace().map(fold).collect()
}

fn quality_search_filter(query: &str, sources: &Sources<'_>) -> Option<QualityFilter> {
    for is_liquid in [false, true] {
        let template = if is_liquid {
            "Matching liquid crafting quality: {quality} ≥{amount}"
        } else {
            "Matching crafting quality: {quality} ≥{amount}"
        };
        let translated = sources.names.text(template);
        let Some((label, amount)) = parse_quality_template(&translated, query)
            .or_else(|| parse_quality_template(template, query))
        else {
            continue;
        };
        let amount = amount.parse::<f32>().ok()?;
        if !amount.is_finite() || amount < 0.0 {
            return None;
        }
        let label = label.trim();
        let mut ids: Vec<String> = sources
            .effects
            .items
            .values()
            .flat_map(|item| item.qualities.iter().map(|(id, _)| id.clone()))
            .chain(
                sources
                    .effects
                    .liquids
                    .values()
                    .flat_map(|liquid| liquid.qualities.iter().map(|(id, _)| id.clone())),
            )
            .chain(sources.crafting.iter().flat_map(|recipe| {
                recipe
                    .ingredients
                    .iter()
                    .filter_map(|ingredient| ingredient.quality_id.clone())
            }))
            .collect();
        ids.sort();
        ids.dedup();
        let id = ids.into_iter().find(|id| {
            fold(id) == fold(label)
                || sources
                    .names
                    .locale
                    .and_then(|locale| locale.other(&format!("cq{id}")))
                    .map(strip_rich_text)
                    .map_or_else(|| fold(&prettify_id(id)), |name| fold(&name))
                    == fold(label)
        })?;
        let display_label = sources
            .names
            .locale
            .and_then(|locale| locale.other(&format!("cq{id}")))
            .map(strip_rich_text)
            .unwrap_or_else(|| prettify_id(&id));
        return Some(QualityFilter {
            id,
            label: display_label,
            amount,
            is_liquid,
            ignored_id: None,
            click_hint: sources
                .names
                .text("Show matching items or liquids")
                .into_owned(),
        });
    }
    None
}

fn parse_quality_template(template: &str, query: &str) -> Option<(String, String)> {
    const QUALITY: char = '\u{1}';
    const AMOUNT: char = '\u{2}';

    let marked = template
        .replace("{quality}", &QUALITY.to_string())
        .replace("{amount}", &AMOUNT.to_string());
    let quality_position = marked.find(QUALITY)?;
    let amount_position = marked.find(AMOUNT)?;
    let query = fold(query.trim());
    let (first_position, second_position, quality_first) = if quality_position < amount_position {
        (quality_position, amount_position, true)
    } else {
        (amount_position, quality_position, false)
    };
    let prefix = fold(&marked[..first_position]);
    let separator = fold(&marked[first_position + 1..second_position]);
    let suffix = fold(&marked[second_position + 1..]);
    if separator.is_empty() {
        return None;
    }
    let remainder = query.strip_prefix(&prefix)?;
    let (first, remainder) = remainder.split_once(&separator)?;
    let second = remainder.strip_suffix(&suffix)?;
    if quality_first {
        Some((first.to_owned(), second.to_owned()))
    } else {
        Some((second.to_owned(), first.to_owned()))
    }
}

fn search_entry_score(
    section: Section,
    entry: &Entry,
    terms: &[String],
    quality_filter: Option<&QualityFilter>,
    sources: &Sources<'_>,
) -> Option<u32> {
    entry.score(terms).or_else(|| {
        let filter = quality_filter?;
        let matches = match section {
            Section::Items => entry
                .icon_id
                .as_deref()
                .is_some_and(|id| filter.matches_item(sources.effects, id)),
            Section::Liquids => filter.matches_liquid(sources.effects, &entry.subtitle),
            Section::Crafting => entry
                .crafting_tree
                .as_ref()
                .is_some_and(|tree| tree.root.contains_quality(filter)),
            _ => false,
        };
        matches.then_some(100)
    })
}

/// Data the wiki is built from.
struct Sources<'a> {
    names: Names<'a>,
    item_stats: &'a HashMap<String, ItemStats>,
    effects: &'a GameEffects,
    crafting: &'a [crate::game_data::crafting::CraftingRecipe],
    crafting_icons: Option<&'a HashMap<String, crate::game_data::crafting::CraftingIcon>>,
    crafting_icons_error: Option<&'a str>,
    drop_sources: &'a [crate::game_data::drops::DropSource],
    quality_filter: Option<QualityFilter>,
    recipe_filter: Option<RecipeFilter>,
    item_sort: ItemSort,
    item_sort_descending: bool,
    unlocks: &'a GameProgress,
    spoilers: Spoilers,
    hints: EndingHints,
}

pub(crate) struct WikiData<'a> {
    pub names: Names<'a>,
    pub item_stats: &'a HashMap<String, ItemStats>,
    pub effects: &'a GameEffects,
    pub crafting: &'a [crate::game_data::crafting::CraftingRecipe],
    pub crafting_icons: Option<&'a HashMap<String, crate::game_data::crafting::CraftingIcon>>,
    pub crafting_icons_error: Option<&'a str>,
    pub drop_sources: &'a [crate::game_data::drops::DropSource],
    pub unlocks: &'a GameProgress,
}

/// Shows the wiki window when it is open. Works without a loaded save.
pub(crate) fn show(
    ctx: &egui::Context,
    state: &mut WikiState,
    data: WikiData<'_>,
    spoilers: &mut SpoilerUi<'_>,
) -> Option<egui::Rect> {
    if !state.open {
        return None;
    }
    let WikiData {
        names,
        item_stats,
        effects,
        crafting,
        crafting_icons,
        crafting_icons_error,
        drop_sources,
        unlocks,
    } = data;
    let mut sources = Sources {
        names,
        item_stats,
        effects,
        crafting,
        crafting_icons,
        crafting_icons_error,
        drop_sources,
        quality_filter: state.quality_filter.clone(),
        recipe_filter: state.recipe_filter.clone(),
        item_sort: state.item_sort,
        item_sort_descending: state.item_sort_descending,
        unlocks,
        spoilers: spoilers.state.clone(),
        hints: spoilers.hints.clone(),
    };
    let mut open = state.open;
    let shown = super::bounded_window(
        ctx,
        format!("📖 {}", names.text("Game wiki")),
        egui::vec2(860.0, 640.0),
        420.0,
    )
    .open(&mut open)
    .show(ctx, |ui| {
        if item_stats.is_empty() {
            ui.colored_label(
                colors::WARN,
                names
                    .text("Game data unavailable. Select the game folder in Game data.")
                    .to_string(),
            );
        } else {
            contents(ui, state, &mut sources);
        }
    });
    state.open = open;
    *spoilers.state = sources.spoilers;
    shown.map(|shown| shown.response.rect)
}

fn contents(ui: &mut Ui, state: &mut WikiState, sources: &mut Sources) {
    let names = sources.names;
    let auto_all_sections = quality_search_filter(&state.search, sources).is_some();
    let search_id = egui::Id::unique("wiki_search");
    if ui.input_mut(|i| i.consume_shortcut(&FOCUS_SEARCH)) {
        ui.memory_mut(|memory| memory.request_focus(search_id));
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("🔍");
        let search_response = ui
            .add(
                egui::TextEdit::singleline(&mut state.search)
                    .id(search_id)
                    .hint_text(
                        names
                            .text(if state.search_all_sections || auto_all_sections {
                                "Search all sections…"
                            } else {
                                "Search this section…"
                            })
                            .to_string(),
                    )
                    .desired_width(260.0),
            )
            .on_hover_text(
                names
                    .text("Ctrl+F to search, Esc to clear. Every word must match. Search is limited to the selected section unless Search all sections is enabled. Crafting-quality queries include matching results from all sections.")
                    .to_string(),
            );
        let mut search_all_sections = state.search_all_sections || auto_all_sections;
        let scope_response = ui.add_enabled(
            !auto_all_sections,
            egui::Checkbox::new(
                &mut search_all_sections,
                names.text("Search all sections"),
            ),
        );
        if scope_response.changed() {
            state.search_all_sections = search_all_sections;
        }
        if (search_response.has_focus() || search_response.lost_focus())
            && ui.input(|i| i.key_pressed(Key::Escape))
        {
            state.search.clear();
        }
        if !state.search.is_empty() && ui.button("✖").clicked() {
            state.search.clear();
        }
        if names.locale.is_none() {
            ui.colored_label(
                colors::WARN,
                names
                    .text("Game language files not found: descriptions are limited.")
                    .to_string(),
            );
        }
    });
    ui.separator();
    let terms = search_terms(&state.search);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(170.0);
            for section in Section::ALL {
                let selected = state.section == section;
                if ui
                    .add_sized(
                        [170.0, ui.spacing().interact_size.y],
                        egui::Button::selectable(selected, names.text(section.title()).to_string()),
                    )
                    .clicked()
                {
                    state.section = section;
                    state.search.clear();
                    if state.has_filter() {
                        state.clear_filters();
                        sources.quality_filter = None;
                        sources.recipe_filter = None;
                    }
                }
            }
        });
        ui.separator();
        // A top-down column: content placed directly in the horizontal row
        // would be laid out left to right without wrapping.
        ui.vertical(|ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            if matches!(
                state.section,
                Section::Conditions | Section::Items | Section::Liquids
            ) && let Some(error) = &crate::game_data::runtime::metadata().moodles_error
            {
                ui.colored_label(
                    colors::WARN,
                    format!("{} {error}", names.text("Status colours unavailable:")),
                );
            }
            if matches!(state.section, Section::Crafting | Section::Items)
                && let Some(error) = sources.crafting_icons_error
            {
                ui.colored_label(
                    colors::WARN,
                    names
                        .text("Some game item images could not be loaded.")
                        .to_string(),
                )
                .on_hover_text(error);
            }
            let filter_text = state
                .quality_filter
                .as_ref()
                .map(|filter| filter.text(names))
                .or_else(|| state.recipe_filter.as_ref().map(|filter| filter.text(names)));
            if let Some(filter_text) = filter_text {
                ui.horizontal_wrapped(|ui| {
                    let mut changed = false;
                    if ui.button(names.text("Back")).clicked() {
                        state.go_back();
                        changed = true;
                    }
                    ui.label(filter_text);
                    if ui.button(names.text("Clear filter")).clicked() {
                        state.clear_filters();
                        changed = true;
                    }
                    if changed {
                        // `sources` was built before this frame's navigation.
                        sources.quality_filter = state.quality_filter.clone();
                        sources.recipe_filter = state.recipe_filter.clone();
                    }
                });
                ui.separator();
            }
            if state.section == Section::Items {
                ui.horizontal_wrapped(|ui| {
                    ui.label(names.text("Sort by"));
                    let old_sort = state.item_sort;
                    egui::ComboBox::from_id_salt("wiki_item_sort")
                        .selected_text(names.text(state.item_sort.label()).to_string())
                        .show_ui(ui, |ui| {
                            for sort in ItemSort::ALL {
                                ui.selectable_value(
                                    &mut state.item_sort,
                                    sort,
                                    names.text(sort.label()).to_string(),
                                );
                            }
                        });
                    if state.item_sort != old_sort {
                        state.invalidate();
                        sources.item_sort = state.item_sort;
                    }
                    let direction = if state.item_sort_descending {
                        "Descending"
                    } else {
                        "Ascending"
                    };
                    let response = ui.button(names.text(direction));
                    let response = if state.item_sort == ItemSort::DropChance {
                        response.on_hover_text(names.text(
                            "Drop chance sort uses the highest per-source probability, including calculated random category-pool odds.",
                        ))
                    } else {
                        response
                    };
                    if response.clicked() {
                        state.item_sort_descending = !state.item_sort_descending;
                        state.invalidate();
                        sources.item_sort_descending = state.item_sort_descending;
                    }
                });
                ui.separator();
            }
            if terms.is_empty() {
                ui.horizontal_wrapped(|ui| match state.section {
                    Section::Endings => {
                        spoilers::ending_total(ui, names, &mut sources.spoilers);
                        spoilers::ending_picker(
                            ui,
                            names,
                            sources.unlocks,
                            &mut sources.spoilers,
                            &sources.hints,
                            &mut state.hint_ending,
                        );
                    }
                    Section::Layers => spoilers::layer_total(ui, names, &mut sources.spoilers),
                    _ => {}
                });
            }
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt("wiki_scroll")
                .auto_shrink(false);
            if state.pending_scroll == Some(PendingScroll::Top) {
                state.pending_scroll = None;
                scroll = scroll.vertical_scroll_offset(0.0);
            }
            scroll.show(ui, |ui| article(ui, state, sources, &terms));
        });
    });
}

/// Search results grouped by section, best matches first.
#[cfg(test)]
fn search(sources: &Sources, terms: &[String]) -> Vec<(Section, Vec<Entry>)> {
    let quality_filter = quality_search_filter(&terms.join(" "), sources);
    let mut groups: Vec<(u32, Section, Vec<Entry>)> = Section::ALL
        .into_iter()
        .filter_map(|section| {
            let mut found: Vec<(u32, Entry)> = entries(section, sources)
                .into_iter()
                .filter_map(|entry| {
                    Some((
                        search_entry_score(
                            section,
                            &entry,
                            terms,
                            quality_filter.as_ref(),
                            sources,
                        )?,
                        entry,
                    ))
                })
                .collect();
            // Stable: equally relevant entries keep the section's order.
            found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
            let best = found.first()?.0;
            Some((best, section, found.into_iter().map(|(_, e)| e).collect()))
        })
        .collect();
    groups.sort_by_key(|(score, _, _)| std::cmp::Reverse(*score));
    groups
        .into_iter()
        .map(|(_, section, entries)| (section, entries))
        .collect()
}

mod render;
use render::article;

#[cfg(test)]
use render::entry_card;
#[cfg(test)]
mod tests;
