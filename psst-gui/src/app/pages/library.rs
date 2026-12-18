//! The library: playlists, saved albums and artists, filtered and pinned from here.

use egui::{vec2, Id, Ui};

use super::{grid, Card, Target};
use crate::{
    app::{library::Load, widgets, App, LibraryTab, Route},
    data::config::{Pin, PinKind},
    theme,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Recent,
    Name,
}

pub fn page(app: &mut App, ui: &mut Ui, tab: LibraryTab) {
    ui.add_space(30.0);
    let filter_id = Id::unique("library-filter");
    let sort_id = Id::unique("library-sort");
    let mut filter: String = ui.data(|d| d.get_temp(filter_id)).unwrap_or_default();
    let mut sort: Sort = ui.data(|d| d.get_temp(sort_id)).unwrap_or(Sort::Recent);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Library")
                .font(theme::display(34.0))
                .color(theme::TEXT),
        );
    });
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        let mut current = tab;
        let changed = widgets::segmented(
            ui,
            &mut current,
            &[
                (LibraryTab::Playlists, "Playlists"),
                (LibraryTab::Albums, "Albums"),
                (LibraryTab::Artists, "Artists"),
            ],
            app.accent,
        )
        .changed();
        if changed {
            app.route = Route::Library(current);
            app.scroll_to_top = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::segmented(
                ui,
                &mut sort,
                &[(Sort::Name, "A–Z"), (Sort::Recent, "Recent")],
                app.accent,
            );
            ui.add_space(10.0);
            let w = 220.0_f32.min(ui.available_width() - 20.0).max(120.0);
            widgets::field(ui, &mut filter, "Filter", w, false);
        });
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
                            target: Target::Route(route.clone()),
                            play: Some(Target::Route(route)),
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
                            target: Target::Route(route.clone()),
                            play: Some(Target::Route(route)),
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
                let _ = widgets::failed(ui, &err);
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
                            target: Target::Route(route.clone()),
                            play: Some(Target::Route(route)),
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
                let _ = widgets::failed(ui, &err);
            }
            _ => widgets::loading(ui),
        },
    }
}

/// The grid, with a pin toggle on each card.
fn pin_grid(app: &mut App, ui: &mut Ui, cards: &[Card], pinned: &[String]) {
    let rects = grid(app, ui, cards, 168.0);
    for (card, rect) in cards.iter().zip(rects) {
        let Target::Route(route) = &card.target else {
            continue;
        };
        let Some(pin) = pin_of(route, card) else {
            continue;
        };
        let art = egui::Rect::from_min_size(rect.min, vec2(rect.width(), rect.width()));
        let button =
            egui::Rect::from_min_size(art.right_top() + vec2(-38.0, 8.0), vec2(30.0, 30.0));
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
            15.0,
            egui::Color32::from_black_alpha(if response.hovered() { 210 } else { 150 }),
        );
        crate::icons::paint(
            ui.painter(),
            button.shrink(8.0),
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

fn pin_of(route: &Route, card: &Card) -> Option<Pin> {
    let (kind, id, name) = match route {
        Route::Playlist(l) => (PinKind::Playlist, l.id.to_string(), l.name.to_string()),
        Route::Album(l) => (PinKind::Album, l.id.to_string(), l.name.to_string()),
        Route::Artist(l) => (PinKind::Artist, l.id.to_string(), l.name.to_string()),
        _ => return None,
    };
    Some(Pin {
        kind,
        id,
        name,
        image: card.image.clone(),
    })
}
