//! An artist: a wide banner, popular songs, the discography and similar artists.

use std::sync::Arc;

use egui::{pos2, vec2, Color32, Id, Rect, Sense, Ui};

use super::{actions, grid, shelf, Card, Target};
use crate::{
    app::{
        library::Load,
        playback::Origin,
        tracks::{self, Columns},
        widgets, App, Route,
    },
    data::{
        config::{Pin, PinKind},
        Album, ArtistLink, Track,
    },
    icons::Icon,
    theme,
};

pub fn page(app: &mut App, ui: &mut Ui, link: &ArtistLink) {
    let page = app
        .lib
        .artist_pages
        .get(&link.id)
        .cloned()
        .unwrap_or_default();
    let artist = page.artist.ready().cloned();
    let overview = page.overview.ready().cloned();
    let image = overview
        .as_ref()
        .map(|o| o.info.main_image.to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            artist
                .as_ref()
                .and_then(|a| a.image(1000.0, 1000.0))
                .map(|i| i.url.to_string())
        });

    banner(
        app,
        ui,
        &link.name,
        image.as_deref(),
        overview.as_ref().map(|o| o.info.stats.monthly_listeners),
    );

    let top: Option<Arc<Vec<Arc<Track>>>> = overview
        .as_ref()
        .map(|o| Arc::new(o.top_tracks.iter().cloned().collect::<Vec<_>>()))
        .map(|list| cached(ui, &link.id, list));
    let origin = Origin::Artist(link.clone());
    let pin = Pin {
        kind: PinKind::Artist,
        id: link.id.to_string(),
        name: link.name.to_string(),
        image: artist
            .as_ref()
            .and_then(|a| a.image(300.0, 300.0))
            .map(|i| i.url.to_string()),
    };
    actions(app, ui, top.as_ref(), &origin, |app, ui| {
        let pinned = app.config.pinned.iter().any(|p| p.id == pin.id);
        if widgets::icon_button_tinted(
            ui,
            Icon::Pin,
            36.0,
            if pinned {
                "Unpin from Home"
            } else {
                "Pin to Home"
            },
            pinned.then_some(app.accent),
        )
        .clicked()
        {
            super::collection::toggle_pin(app, pin);
        }
        if widgets::icon_button(ui, Icon::Link, 36.0, "Copy link").clicked() {
            ui.ctx().copy_text(link.url());
            app.toast("Link copied");
        }
    });

    // Popular songs: five, or ten when opened up.
    match (&page.overview, top) {
        (Load::Ready(_), Some(list)) if !list.is_empty() => {
            super::section(ui, "Popular");
            let more_id = Id::unique(("artist-more", &link.id));
            let more: bool = ui.data(|d| d.get_temp(more_id)).unwrap_or(false);
            let shown = if more {
                list.len().min(10)
            } else {
                list.len().min(5)
            };
            let slice = cached(
                ui,
                &format!("{}-{shown}", link.id),
                Arc::new(list[..shown].to_vec()),
            );
            tracks::table(
                app,
                ui,
                &slice,
                &origin,
                Columns {
                    album: true,
                    cover: true,
                    track_numbers: false,
                    jump: None,
                },
            );
            if list.len() > 5 {
                ui.add_space(6.0);
                if widgets::link(
                    ui,
                    if more { "Show less" } else { "Show more" },
                    theme::TEXT_DIM,
                    12.5,
                )
                .clicked()
                {
                    ui.data_mut(|d| d.insert_temp(more_id, !more));
                }
            }
            ui.add_space(30.0);
        }
        (Load::Failed(err), _) => {
            if widgets::failed(ui, err) {
                app.lib.load_artist(&link.id, true, &app.jobs);
            }
        }
        (Load::Loading, _) => widgets::loading(ui),
        _ => {}
    }

    // Discography.
    if let Load::Ready(albums) = &page.albums {
        let tabs: Vec<(&str, &im::Vector<Arc<Album>>)> = [
            ("Albums", &albums.albums),
            ("Singles and EPs", &albums.singles),
            ("Compilations", &albums.compilations),
            ("Appears on", &albums.appears_on),
        ]
        .into_iter()
        .filter(|(_, list)| !list.is_empty())
        .collect();
        if !tabs.is_empty() {
            let tab_id = Id::unique(("artist-disco", &link.id));
            let mut current: usize = ui
                .data(|d| d.get_temp(tab_id))
                .unwrap_or(0)
                .min(tabs.len() - 1);
            super::section(ui, "Discography");
            let options: Vec<(usize, &str)> = tabs
                .iter()
                .enumerate()
                .map(|(i, (name, _))| (i, *name))
                .collect();
            if widgets::segmented(ui, &mut current, &options, app.accent).changed() {
                ui.data_mut(|d| d.insert_temp(tab_id, current));
            }
            ui.add_space(16.0);
            let cards: Vec<Card> = tabs[current]
                .1
                .iter()
                .map(|album| {
                    let route = Route::Album(album.link());
                    Card {
                        title: album.name.to_string(),
                        subtitle: {
                            let year = album.release_year();
                            let kind = match album.album_type {
                                crate::data::AlbumType::Single => "Single",
                                crate::data::AlbumType::Compilation => "Compilation",
                                crate::data::AlbumType::Album => "Album",
                            };
                            if year.is_empty() {
                                kind.to_string()
                            } else {
                                format!("{year} · {kind}")
                            }
                        },
                        image: album.image(300.0, 300.0).map(|i| i.url.to_string()),
                        round: false,
                        target: Target::Route(route.clone()),
                        play: Some(Target::Route(route)),
                    }
                })
                .collect();
            grid(app, ui, &cards, 168.0);
            ui.add_space(16.0);
        }
    }

    if let Some(overview) = &overview {
        let related: Vec<Card> = overview
            .related
            .iter()
            .map(|artist| {
                let route = Route::Artist(artist.link());
                Card {
                    title: artist.name.to_string(),
                    subtitle: "Artist".into(),
                    image: artist.image(300.0, 300.0).map(|i| i.url.to_string()),
                    round: true,
                    target: Target::Route(route.clone()),
                    play: Some(Target::Route(route)),
                }
            })
            .collect();
        shelf(
            app,
            ui,
            &format!("related-{}", link.id),
            "Fans also like",
            &related,
        );

        let bio = overview.info.bio.trim();
        if !bio.is_empty() {
            super::section(ui, "About");
            let stats = &overview.info.stats;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 36.0;
                for (value, label) in [
                    (stats.monthly_listeners, "monthly listeners"),
                    (stats.followers, "followers"),
                ] {
                    if value > 0 {
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(widgets::count(value))
                                    .font(theme::display(22.0))
                                    .color(theme::TEXT),
                            );
                            ui.label(
                                egui::RichText::new(label)
                                    .font(theme::body(12.0))
                                    .color(theme::TEXT_DIM),
                            );
                        });
                    }
                }
                if stats.world_rank > 0 {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(format!("#{}", stats.world_rank))
                                .font(theme::display(22.0))
                                .color(theme::TEXT),
                        );
                        ui.label(
                            egui::RichText::new("in the world")
                                .font(theme::body(12.0))
                                .color(theme::TEXT_DIM),
                        );
                    });
                }
            });
            ui.add_space(14.0);
            ui.scope(|ui| {
                ui.set_max_width(720.0);
                ui.label(
                    egui::RichText::new(bio)
                        .font(theme::body(13.5))
                        .color(theme::TEXT_DIM),
                );
            });
        }
    }
}

/// A wide crop of the artist's picture, darkening toward the page, with the name over it.
fn banner(app: &mut App, ui: &mut Ui, name: &str, image: Option<&str>, listeners: Option<i64>) {
    let full = ui.max_rect();
    let pad = theme::PAGE_PAD;
    let height = (full.width() * 0.3).clamp(240.0, 360.0);
    let (space, _) = ui.allocate_exact_size(vec2(full.width(), height), Sense::hover());
    let rect = Rect::from_min_max(
        pos2(full.left() - pad, space.top()),
        pos2(full.right() + pad, space.bottom()),
    );
    widgets::paint_cover_focused(app, ui, rect, image, 0.0, 0.28);
    ui.painter().add(super::gradient(
        Rect::from_min_max(
            pos2(rect.left(), rect.top()),
            pos2(rect.right(), rect.center().y),
        ),
        Color32::from_black_alpha(90),
        Color32::from_black_alpha(20),
    ));
    ui.painter().add(super::gradient(
        Rect::from_min_max(pos2(rect.left(), rect.center().y - 40.0), rect.max),
        Color32::from_black_alpha(0),
        theme::BG,
    ));
    let size = if widgets::measure(ui, name, theme::display(72.0)).x < space.width() {
        72.0
    } else if widgets::measure(ui, name, theme::display(52.0)).x < space.width() {
        52.0
    } else {
        38.0
    };
    let text_bottom = space.bottom() - 26.0;
    if let Some(listeners) = listeners.filter(|l| *l > 0) {
        ui.painter().text(
            pos2(space.left(), text_bottom),
            egui::Align2::LEFT_BOTTOM,
            format!("{} monthly listeners", widgets::count(listeners)),
            theme::body(13.0),
            theme::TEXT_DIM,
        );
    }
    ui.painter().text(
        pos2(space.left() - 3.0, text_bottom - 22.0),
        egui::Align2::LEFT_BOTTOM,
        name,
        theme::display(size),
        theme::TEXT,
    );
    ui.add_space(20.0);
}

fn cached(ui: &Ui, key: &str, fresh: Arc<Vec<Arc<Track>>>) -> Arc<Vec<Arc<Track>>> {
    let id = Id::unique(("artist-list", key));
    let existing: Option<Arc<Vec<Arc<Track>>>> = ui.data(|d| d.get_temp(id));
    match existing {
        Some(list) if list.len() == fresh.len() => list,
        _ => {
            ui.data_mut(|d| d.insert_temp(id, fresh.clone()));
            fresh
        }
    }
}
