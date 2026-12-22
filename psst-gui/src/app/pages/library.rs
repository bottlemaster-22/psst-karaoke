//! The library: playlists, saved albums and artists, filtered and pinned from here.

use egui::{vec2, Id, Ui};

use super::{grid, Card, TOP};
use crate::{
    app::{library::Load, widgets, App, LibraryTab, Route},
    theme,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Recent,
    Name,
}

pub fn page(app: &mut App, ui: &mut Ui, tab: LibraryTab) {
    ui.add_space(TOP + 10.0);
    let filter_id = Id::unique("library-filter");
    let sort_id = Id::unique("library-sort");
    let mut filter: String = ui.data(|d| d.get_temp(filter_id)).unwrap_or_default();
    let mut sort: Sort = ui.data(|d| d.get_temp(sort_id)).unwrap_or(Sort::Recent);
    if let Some(chosen) = tabs(app, ui, tab) {
        app.route = Route::Library(chosen);
        app.scroll_to_top = true;
        ui.data_mut(|d| d.remove::<String>(filter_id));
        return;
    }
    ui.add_space(26.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let w = 280.0_f32.min(ui.available_width() - 180.0).max(120.0);
        widgets::field(ui, &mut filter, "Filter", w, false);
        widgets::segmented(
            ui,
            &mut sort,
            &[(Sort::Recent, "Recent"), (Sort::Name, "A–Z")],
            app.accent,
        );
    });
    ui.data_mut(|d| {
        d.insert_temp(filter_id, filter.clone());
        d.insert_temp(sort_id, sort);
    });
    ui.add_space(26.0);
    let needle = filter.trim().to_lowercase();
    let matches = |name: &str| needle.is_empty() || name.to_lowercase().contains(&needle);
    let pinned: Vec<String> = app.config.pinned.iter().map(|p| p.id.clone()).collect();

    match tab {
        LibraryTab::Playlists => match app.lib.playlists.clone() {
            Load::Ready(list) => {
                let mut items: Vec<_> = list.iter().filter(|p| matches(&p.name)).cloned().collect();
                if sort == Sort::Name {
                    items.sort_by_cached_key(|p| p.name.to_lowercase());
                }
                let cards: Vec<Card> = items
                    .iter()
                    .map(|p| {
                        let route = Route::Playlist(p.link());
                        Card {
                            title: p.name.to_string(),
                            subtitle: match p.track_count {
                                Some(n) => format!("{} · {n} songs", p.owner.display_name),
                                None => p.owner.display_name.to_string(),
                            },
                            image: p.image(300.0, 300.0).map(|i| i.url.to_string()),
                            round: false,
                            route,
                        }
                    })
                    .collect();
                if cards.is_empty() {
                    widgets::empty(ui, "No playlists match", "Try a different filter.");
                }
                pin_grid(app, ui, &cards, &pinned);
            }
            Load::Failed(err) => {
                if widgets::failed(ui, &err) {
                    app.lib.load_playlists(&app.jobs);
                }
            }
            _ => widgets::loading(ui),
        },
        LibraryTab::Albums => match app.lib.albums.clone() {
            Load::Ready(list) => {
                let mut items: Vec<_> = list
                    .iter()
                    .filter(|a| matches(&a.name) || a.artists.iter().any(|ar| matches(&ar.name)))
                    .cloned()
                    .collect();
                if sort == Sort::Name {
                    items.sort_by_cached_key(|a| a.name.to_lowercase());
                }
                let cards: Vec<Card> = items
                    .iter()
                    .map(|a| {
                        let route = Route::Album(a.link());
                        Card {
                            title: a.name.to_string(),
                            subtitle: a
                                .artists
                                .iter()
                                .map(|ar| ar.name.to_string())
                                .collect::<Vec<_>>()
                                .join(", "),
                            image: a.image(300.0, 300.0).map(|i| i.url.to_string()),
                            round: false,
                            route,
                        }
                    })
                    .collect();
                if cards.is_empty() {
                    widgets::empty(
                        ui,
                        "No saved albums here",
                        "Save albums with the + on their page.",
                    );
                }
                pin_grid(app, ui, &cards, &pinned);
            }
            Load::Failed(err) => {
                if widgets::failed(ui, &err) {
                    app.lib.load_albums(&app.jobs);
                }
            }
            _ => widgets::loading(ui),
        },
        LibraryTab::Artists => match app.lib.artists.clone() {
            Load::Ready(list) => {
                let mut items: Vec<_> = list.iter().filter(|a| matches(&a.name)).cloned().collect();
                if sort == Sort::Name {
                    items.sort_by_cached_key(|a| a.name.to_lowercase());
                }
                let cards: Vec<Card> = items
                    .iter()
                    .map(|a| {
                        let route = Route::Artist(a.link());
                        Card {
                            title: a.name.to_string(),
                            subtitle: "Artist".into(),
                            image: a.image(300.0, 300.0).map(|i| i.url.to_string()),
                            round: true,
                            route,
                        }
                    })
                    .collect();
                if cards.is_empty() {
                    widgets::empty(
                        ui,
                        "No artists yet",
                        "Your most played artists show up here.",
                    );
                }
                pin_grid(app, ui, &cards, &pinned);
            }
            Load::Failed(err) => {
                if widgets::failed(ui, &err) {
                    app.lib.load_artists(&app.jobs);
                }
            }
            _ => widgets::loading(ui),
        },
    }
}

/// The three parts of the library as the page's title, each with how much is in it. Gives the
/// one that was clicked.
fn tabs(app: &mut App, ui: &mut Ui, tab: LibraryTab) -> Option<LibraryTab> {
    let parts = [
        (LibraryTab::Playlists, "Playlists", app.lib.playlists.ready().map(|l| l.len())),
        (LibraryTab::Albums, "Albums", app.lib.albums.ready().map(|l| l.len())),
        (LibraryTab::Artists, "Artists", app.lib.artists.ready().map(|l| l.len())),
    ];
    const REF: f32 = 48.0;
    const GAP: f32 = 46.0;
    let width = ui.available_width();
    let wide = |ui: &Ui, word: &str| {
        widgets::measure(ui, &word.to_uppercase(), theme::poster(REF)).x / REF
    };
    let total: f32 = parts.iter().map(|(_, word, _)| wide(ui, word)).sum();
    let size = ((width - GAP * 3.0) / total).clamp(44.0, 108.0);
    let size = (size * 0.5).floor() * 2.0;
    let (row, _) = ui.allocate_exact_size(vec2(width, size * 0.66), egui::Sense::hover());
    let mut x = row.left();
    let mut chosen = None;
    for (part, word, count) in parts {
        let rect = egui::Rect::from_min_size(
            egui::pos2(x, row.top()),
            vec2(widgets::measure(ui, &word.to_uppercase(), theme::poster(size)).x, row.height()),
        );
        let id = Id::unique(("library-tab", word));
        let response = ui
            .interact(rect.expand(8.0), id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = ui.ctx().animate_bool(id.with("on"), part == tab);
        let hover = ui.ctx().animate_bool(id.with("h"), response.hovered());
        let color = theme::mix(
            theme::mix(theme::fade(theme::TEXT, 0.3), theme::TEXT_DIM, hover),
            theme::TEXT,
            on,
        );
        widgets::Poster::line(ui, word, size, rect.width() + 8.0).paint(ui.painter(), rect.min, color);
        if let Some(count) = count.filter(|n| *n > 0) {
            ui.painter().text(
                rect.right_top() + vec2(5.0, -3.0),
                egui::Align2::LEFT_TOP,
                widgets::count(count as i64),
                theme::semibold(13.0),
                theme::mix(color, app.accent, on),
            );
        }
        if response.clicked() && part != tab {
            chosen = Some(part);
        }
        x = rect.right() + GAP;
    }
    chosen
}

/// The grid, with a pin toggle on each card.
fn pin_grid(app: &mut App, ui: &mut Ui, cards: &[Card], pinned: &[String]) {
    let rects = grid(app, ui, cards, 178.0);
    for (card, rect) in cards.iter().zip(rects) {
        let Some(pin) = super::collection::pin_for(&card.route, card) else {
            continue;
        };
        let art = egui::Rect::from_min_size(rect.min, vec2(rect.width(), rect.width()));
        let button =
            egui::Rect::from_min_size(art.right_top() + vec2(-42.0, 8.0), vec2(34.0, 34.0));
        if !ui.is_rect_visible(button) {
            continue;
        }
        let is_pinned = pinned.contains(&pin.id);
        if !(is_pinned || ui.rect_contains_pointer(art)) {
            continue;
        }
        let response = ui.interact(button, Id::unique(("pin", &pin.id)), egui::Sense::click());
        ui.painter().circle_filled(
            button.center(),
            17.0,
            egui::Color32::from_black_alpha(if response.hovered() { 210 } else { 150 }),
        );
        crate::icons::paint(
            ui.painter(),
            button.shrink(9.0),
            crate::icons::Icon::Pin,
            if is_pinned { app.accent } else { theme::TEXT },
        );
        if response
            .on_hover_text(if is_pinned {
                "Unpin from Home"
            } else {
                "Pin to Home"
            })
            .clicked()
        {
            super::collection::toggle_pin(app, pin);
        }
    }
}
