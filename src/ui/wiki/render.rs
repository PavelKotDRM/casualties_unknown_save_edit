use super::*;

pub(super) fn article(ui: &mut Ui, state: &mut WikiState, sources: &Sources, terms: &[String]) {
    let names = sources.names;
    if state.cache.progress.as_ref() != Some(sources.unlocks)
        || state.cache.spoilers.as_ref() != Some(&sources.spoilers)
        || state.cache.hints.as_ref() != Some(&sources.hints)
    {
        state.invalidate();
        state.cache.progress = Some(sources.unlocks.clone());
        state.cache.spoilers = Some(sources.spoilers.clone());
        state.cache.hints = Some(sources.hints.clone());
    }
    let quality_filter = quality_search_filter(&state.search, sources);
    let scoped_section = search_scope(state, quality_filter.as_ref());
    let scroll_target = match state.pending_scroll.take() {
        Some(PendingScroll::Entry(anchor)) => Some(anchor),
        _ => None,
    };
    let cache = &mut state.cache;
    cache.rendered = 0;
    if (cache.width - ui.available_width()).abs() > 0.5 {
        cache.width = ui.available_width();
        for entry in cache.sections.iter_mut().flatten().flatten() {
            entry.height = None;
        }
    }
    if terms.is_empty() {
        let entries = cache.sections[state.section as usize]
            .get_or_insert_with(|| entries(state.section, sources));
        let mut requested_filter = None;
        ui.heading(names.text(state.section.title()).to_string());
        if let Some(intro) = intro(state.section) {
            ui.label(names.text(intro).to_string());
        }
        ui.add_space(4.0);
        for (index, entry) in entries.iter_mut().enumerate() {
            cache.rendered += virtual_entry(
                ui,
                (state.section as usize, index),
                entry,
                terms,
                sources.crafting_icons,
                &mut requested_filter,
                scroll_target,
            );
        }
        if let Some(request) = requested_filter {
            state.follow_link(request.link, Some(request.origin));
        }
        return;
    }
    let mut requested_filter = None;
    if cache.query.as_deref() != Some(terms) || cache.search_scope != scoped_section {
        let mut groups = Vec::new();
        for section in sections_in_scope(scoped_section) {
            let entries =
                cache.sections[section as usize].get_or_insert_with(|| entries(section, sources));
            let mut found: Vec<_> = entries
                .iter()
                .enumerate()
                .filter_map(|(index, entry)| {
                    Some((
                        search_entry_score(
                            section,
                            entry,
                            terms,
                            quality_filter.as_ref(),
                            sources,
                        )?,
                        index,
                    ))
                })
                .collect();
            found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
            if let Some(&(best, _)) = found.first() {
                groups.push((
                    best,
                    section,
                    found.into_iter().map(|(_, index)| index).collect(),
                ));
            }
        }
        groups.sort_by_key(|(score, _, _)| std::cmp::Reverse(*score));
        cache.results = groups
            .into_iter()
            .map(|(_, section, indices)| (section, indices))
            .collect();
        cache.query = Some(terms.to_vec());
        cache.search_scope = scoped_section;
        for entry in cache.sections.iter_mut().flatten().flatten() {
            entry.height = None;
        }
    }
    let found: usize = cache.results.iter().map(|(_, entries)| entries.len()).sum();
    if found == 0 {
        ui.weak(names.text("Nothing found.").to_string());
        return;
    }
    ui.weak(
        names
            .text("{count} results")
            .replace("{count}", &found.to_string()),
    );
    for (section, indices) in &cache.results {
        ui.heading(names.text(section.title()).to_string());
        if let Some(entries) = &mut cache.sections[*section as usize] {
            for &index in indices {
                cache.rendered += virtual_entry(
                    ui,
                    (*section as usize, index),
                    &mut entries[index],
                    terms,
                    sources.crafting_icons,
                    &mut requested_filter,
                    scroll_target,
                );
            }
        }
        ui.add_space(6.0);
    }
    if let Some(request) = requested_filter {
        state.follow_link(request.link, Some(request.origin));
    }
}

fn virtual_entry(
    ui: &mut Ui,
    id: (usize, usize),
    entry: &mut Entry,
    terms: &[String],
    icons: Option<&HashMap<String, crate::game_data::crafting::CraftingIcon>>,
    requested: &mut Option<LinkRequest>,
    scroll_target: Option<EntryAnchor>,
) -> usize {
    let height = entry.height.unwrap_or(160.0);
    let rect = egui::Rect::from_min_size(
        ui.next_widget_position(),
        egui::vec2(ui.available_width(), height),
    );
    let target = scroll_target.filter(|anchor| anchor.id == id);
    if target.is_none() && !ui.clip_rect().intersects(rect) {
        ui.add_space(height);
        return 0;
    }
    let start = ui.next_widget_position().y;
    let mut requested_filter = None;
    ui.push_id(id, |ui| {
        entry_card(ui, entry, terms, icons, &mut requested_filter)
    });
    let end = ui.next_widget_position().y;
    entry.height = Some(end - start);
    if let Some(anchor) = target {
        // Put the card back at the same distance from the top of the view.
        let top = start - anchor.offset;
        ui.scroll_to_rect_animation(
            egui::Rect::from_min_max(
                egui::pos2(rect.left(), top),
                egui::pos2(rect.right(), top + 1.0),
            ),
            Some(egui::Align::TOP),
            egui::style::ScrollAnimation::none(),
        );
    }
    if let Some(link) = requested_filter {
        *requested = Some(LinkRequest {
            link,
            origin: EntryAnchor {
                id,
                offset: start - ui.clip_rect().top(),
            },
        });
    }
    1
}

/// Text with every occurrence of the search terms highlighted.
fn highlighted(ui: &Ui, text: &str, terms: &[String], color: Color32) -> LayoutJob {
    highlighted_with_style(ui, text, terms, color, egui::TextStyle::Body)
}

fn highlighted_title(ui: &Ui, text: &str, terms: &[String], color: Color32) -> LayoutJob {
    highlighted_with_style(ui, text, terms, color, egui::TextStyle::Heading)
}

fn highlighted_with_style(
    ui: &Ui,
    text: &str,
    terms: &[String],
    color: Color32,
    text_style: egui::TextStyle,
) -> LayoutJob {
    let format = TextFormat {
        font_id: text_style.resolve(ui.style()),
        color,
        ..Default::default()
    };
    let chars: Vec<(usize, char)> = text
        .char_indices()
        .map(|(i, c)| (i, fold_char(c)))
        .collect();
    let mut marked = vec![false; chars.len()];
    for term in terms {
        let term: Vec<char> = term.chars().collect();
        if term.is_empty() || term.len() > chars.len() {
            continue;
        }
        for start in 0..=chars.len() - term.len() {
            if chars[start..start + term.len()]
                .iter()
                .zip(&term)
                .all(|((_, c), t)| c == t)
            {
                marked[start..start + term.len()].fill(true);
            }
        }
    }
    let mut job = LayoutJob::default();
    let mut start = 0;
    while start < chars.len() {
        let mark = marked[start];
        let end = (start..chars.len())
            .find(|&i| marked[i] != mark)
            .unwrap_or(chars.len());
        let from = chars[start].0;
        let to = chars.get(end).map_or(text.len(), |(i, _)| *i);
        let mut format = format.clone();
        if mark {
            format.background = colors::ACCENT.gamma_multiply(0.35);
        }
        job.append(&text[from..to], 0.0, format);
        start = end;
    }
    job
}

pub(super) fn entry_card(
    ui: &mut Ui,
    entry: &mut Entry,
    terms: &[String],
    icons: Option<&HashMap<String, crate::game_data::crafting::CraftingIcon>>,
    requested_filter: &mut Option<WikiLink>,
) {
    if entry.icon.is_none()
        && let (Some(id), Some(icon)) = (
            entry.icon_id.as_deref(),
            entry.icon_id.as_ref().and_then(|id| icons?.get(id)),
        )
    {
        entry.icon = Some(CachedTexture(ui.ctx().load_texture(
            format!("wiki-item-{id}"),
            egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            ),
            egui::TextureOptions::NEAREST,
        )));
    }
    for (line, id) in &entry.line_icon_ids {
        if entry.line_icons.contains_key(line) {
            continue;
        }
        if let Some(icon) = icons.and_then(|icons| icons.get(id)) {
            entry.line_icons.insert(
                line.clone(),
                CachedTexture(ui.ctx().load_texture(
                    format!("wiki-effect-{id}"),
                    egui::ColorImage::from_rgba_unmultiplied(
                        [icon.width as usize, icon.height as usize],
                        &icon.rgba,
                    ),
                    egui::TextureOptions::NEAREST,
                )),
            );
        }
    }
    let text_color = ui.visuals().text_color();
    let weak_color = ui.visuals().weak_text_color();
    let title_color = entry.title_colour.unwrap_or(colors::ACCENT);
    let title = highlighted_title(ui, &entry.title, terms, title_color);
    let subtitle =
        (!entry.subtitle.is_empty()).then(|| highlighted(ui, &entry.subtitle, terms, weak_color));
    crate::ui::card(ui, |ui| {
        ui.set_width(ui.available_width());
        if let Some(icon) = &entry.icon {
            ui.horizontal_top(|ui| {
                ui.add(egui::Image::new(&icon.0).fit_to_exact_size(egui::vec2(48.0, 48.0)));
                ui.vertical(|ui| {
                    if let Some(colour) = entry.title_colour {
                        ui.label(RichText::new("●").color(colour));
                    }
                    ui.add(egui::Label::new(title));
                    if let Some(subtitle) = subtitle {
                        ui.add(egui::Label::new(subtitle).wrap());
                    }
                });
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                if let Some(colour) = entry.title_colour {
                    ui.label(RichText::new("●").color(colour));
                }
                ui.add(egui::Label::new(title));
                if let Some(subtitle) = subtitle {
                    ui.add(egui::Label::new(subtitle).wrap());
                }
            });
        }
        ui.add_space(3.0);
        if let Some(text) = &entry.text {
            ui.add(egui::Label::new(highlighted(ui, text, terms, text_color)).wrap());
        }
        if !entry.facts.is_empty() {
            ui.add_space(3.0);
        }
        let key_width = (ui.available_width() * 0.35).clamp(80.0, 190.0);
        for (key, value) in &entry.facts {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(key_width, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(key_width);
                        ui.add(egui::Label::new(RichText::new(key).weak()).wrap());
                    },
                );
                ui.add(egui::Label::new(highlighted(ui, value, terms, text_color)).wrap());
            });
        }
        for (heading, lines) in &entry.lists {
            ui.add_space(4.0);
            ui.label(RichText::new(heading).strong());
            for (line, tone) in lines {
                let color = match tone {
                    Tone::Good => colors::GOOD,
                    Tone::Bad => colors::BAD,
                    Tone::Neutral => text_color,
                };
                ui.horizontal_top(|ui| {
                    ui.add_space(8.0);
                    if let Some(icon) = entry.line_icons.get(line) {
                        ui.add(egui::Image::new(&icon.0).fit_to_exact_size(egui::vec2(18.0, 18.0)));
                    }
                    ui.add(egui::Label::new(highlighted(ui, line, terms, color)).wrap());
                });
            }
        }
        if let Some(tree) = &mut entry.crafting_tree {
            ui.add_space(6.0);
            ui.label(RichText::new(&tree.title).strong());
            egui::ScrollArea::horizontal()
                .id_salt(("wiki_crafting_tree", entry.title.clone()))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    render_tree_node(
                        ui,
                        &mut tree.root,
                        terms,
                        icons,
                        requested_filter,
                        &mut Vec::new(),
                    );
                });
        }
    });
    ui.add_space(4.0);
}

fn render_tree_node(
    ui: &mut Ui,
    node: &mut TreeNode,
    terms: &[String],
    icons: Option<&HashMap<String, crate::game_data::crafting::CraftingIcon>>,
    requested_filter: &mut Option<WikiLink>,
    path: &mut Vec<usize>,
) -> egui::Rect {
    if node.icon.is_none()
        && let (Some(id), Some(icon)) = (
            node.icon_id.as_deref(),
            node.icon_id.as_ref().and_then(|id| icons?.get(id)),
        )
    {
        node.icon = Some(CachedTexture(ui.ctx().load_texture(
            format!("wiki-tree-item-{id}"),
            egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            ),
            egui::TextureOptions::NEAREST,
        )));
    }

    ui.vertical(|ui| {
        let edge = match node.kind {
            TreeNodeKind::Item | TreeNodeKind::Liquid => colors::ACCENT,
            TreeNodeKind::Recipe => colors::GOOD,
            TreeNodeKind::Quality => colors::WARN,
        };
        let response = egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(1.0, edge.gamma_multiply(0.75)))
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                ui.set_width(154.0);
                ui.horizontal_top(|ui| {
                    if let Some(icon) = &node.icon {
                        ui.add(egui::Image::new(&icon.0).fit_to_exact_size(egui::vec2(40.0, 40.0)));
                    } else {
                        ui.add_sized(
                            [40.0, 40.0],
                            egui::Label::new(
                                RichText::new(match node.kind {
                                    TreeNodeKind::Item => "📦",
                                    TreeNodeKind::Liquid => "🧪",
                                    TreeNodeKind::Recipe => "🛠",
                                    TreeNodeKind::Quality => "✧",
                                })
                                .size(26.0),
                            ),
                        );
                    }
                    ui.vertical(|ui| {
                        ui.set_width(100.0);
                        ui.add(egui::Label::new(highlighted(ui, &node.title, terms, edge)).wrap());
                        if let Some(detail) = &node.detail {
                            ui.add(
                                egui::Label::new(highlighted(
                                    ui,
                                    detail,
                                    terms,
                                    ui.visuals().weak_text_color(),
                                ))
                                .wrap(),
                            );
                        }
                    });
                });
            })
            .response;
        if let Some(link) = &node.link {
            let response = ui
                .interact(
                    response.rect,
                    ui.scope_id().with(("wiki_tree_link", path.clone())),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(link.click_hint());
            if response.clicked() {
                *requested_filter = Some(link.clone());
            }
        }
        let parent_rect = response.rect;
        if !node.children.is_empty() {
            ui.add_space(10.0);
            let child_rects = ui
                .horizontal(|ui| {
                    let mut rects = Vec::with_capacity(node.children.len());
                    for (index, child) in node.children.iter_mut().enumerate() {
                        path.push(index);
                        rects.push(render_tree_node(
                            ui,
                            child,
                            terms,
                            icons,
                            requested_filter,
                            path,
                        ));
                        path.pop();
                        ui.add_space(8.0);
                    }
                    rects
                })
                .inner;
            if let (Some(first), Some(last)) = (child_rects.first(), child_rects.last()) {
                let center_x = parent_rect.center().x;
                let branch_y = (parent_rect.bottom() + first.top()) * 0.5;
                let left = first.center().x.min(center_x);
                let right = last.center().x.max(center_x);
                let stroke = egui::Stroke::new(1.5, edge.gamma_multiply(0.55));
                let painter = ui.painter();
                painter.line_segment(
                    [parent_rect.center_bottom(), egui::pos2(center_x, branch_y)],
                    stroke,
                );
                painter.line_segment(
                    [egui::pos2(left, branch_y), egui::pos2(right, branch_y)],
                    stroke,
                );
                for child in &child_rects {
                    painter.line_segment(
                        [egui::pos2(child.center().x, branch_y), child.center_top()],
                        stroke,
                    );
                }
            }
        }
        parent_rect
    })
    .inner
}
