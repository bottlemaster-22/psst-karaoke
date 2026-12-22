//! An artist: a wide banner, popular songs, the discography and similar artists.

use std::sync::Arc;

use egui::{pos2, vec2, Id, Rect, Sense, Ui};

use super::{actions, grid, shelf, Card};
use crate::{
    app::{
        library::{ArtistPage, Load},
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

/// The wide picture of an artist, or their portrait.
pub fn picture(page: &ArtistPage) -> Option<String> {
    let wide = page.overview.ready().map(|o| o.info.main_image.to_string());
    wide.filter(|url| !url.is_empty()).or_else(|| {
        let portrait = page.artist.ready()?.image(1000.0, 1000.0)?;
        Some(portrait.url.to_string())
    })
}

pub fn page(app: &mut App, ui: &mut Ui, link: &ArtistLink) {
    let page = app
        .lib
        .artist_pages
        .get(&link.id)
        .cloned()
        .unwrap_or_default();
    let artist = page.artist.ready().cloned();
    let overview = page.overview.ready().cloned();
    let image = picture(&page);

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
            40.0,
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
        if widgets::icon_button(ui, Icon::Link, 40.0, "Copy link").clicked() {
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
                        route,
                    }
                })
                .collect();
            grid(app, ui, &cards, 178.0);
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
                    route,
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
                ui.spacing_mut().item_spacing.x = 44.0;
                for (value, label) in [
                    (stats.monthly_listeners, "monthly listeners"),
                    (stats.followers, "followers"),
                ] {
                    if value > 0 {
                        ui.vertical(|ui| {
                            let value = widgets::count(value);
                            widgets::Poster::line(ui, &value, 48.0, 400.0).show(ui, app.accent);
                            ui.add_space(2.0);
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
                        let rank = format!("#{}", stats.world_rank);
                        widgets::Poster::line(ui, &rank, 48.0, 400.0).show(ui, app.accent);
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("in the world")
                                .font(theme::body(12.0))
                                .color(theme::TEXT_DIM),
                        );
                    });
                }
            });
            ui.add_space(16.0);
            ui.scope(|ui| {
                ui.set_max_width(720.0);
                ui.label(
                    egui::RichText::new(bio)
                        .font(theme::body(14.5))
                        .color(theme::TEXT_DIM),
                );
            });
        }
    }
}

/// The artist's picture across the window from its very top, dissolving into the room, with
/// the name over its foot as large as it goes.
fn banner(app: &mut App, ui: &mut Ui, name: &str, image: Option<&str>, listeners: Option<i64>) {
    let screen = ui.ctx().content_rect();
    let height = (screen.width() * 0.36).clamp(320.0, (screen.height() * 0.66).max(330.0));
    let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let rect = Rect::from_min_max(
        pos2(screen.left(), space.top()),
        pos2(screen.right(), space.bottom()),
    );
    if ui.is_rect_visible(rect) {
        if image.is_some() {
            widgets::paint_cover_focused(app, ui, rect, image, 0.0, 0.26);
            // The room comes in over it from the foot, and a little from the top for the tabs.
            let painter = ui.painter();
            let split = rect.top() + height * 0.38;
            app.room.veil(
                painter,
                Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 110.0)),
                [0.6, 0.0],
            );
            app.room.veil(
                painter,
                Rect::from_min_max(pos2(rect.left(), split), rect.max),
                [0.0, 1.0],
            );
        }
        let mut foot = space.bottom() - 10.0;
        if let Some(listeners) = listeners.filter(|l| *l > 0) {
            let text = format!("{} monthly listeners", widgets::count(listeners));
            ui.painter().text(
                pos2(space.left(), foot),
                egui::Align2::LEFT_BOTTOM,
                text,
                theme::medium(14.0),
                theme::TEXT,
            );
            foot -= 34.0;
        }
        let room = vec2(space.width(), height * 0.5);
        let name = widgets::Poster::fit(ui, name, room, 2, 48.0..=230.0);
        name.paint(
            ui.painter(),
            pos2(space.left(), foot - name.height),
            theme::TEXT,
        );
    }
    app.page.name(name);
    ui.add_space(26.0);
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
