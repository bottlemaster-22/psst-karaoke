//! Search results: the best match large, songs beside it, then artists, albums, playlists.

use std::sync::Arc;

use egui::{pos2, vec2, Color32, CursorIcon, Id, Rect, Sense, Ui, Vec2};

use super::{shelf, Card, TOP};
use crate::{
    app::{
        library::Load,
        playback::Origin,
        room,
        tracks::{self, Columns},
        widgets, App, Route,
    },
    data::Track,
    theme,
};

pub fn page(app: &mut App, ui: &mut Ui, query: &str) {
    ui.add_space(TOP + 6.0);
    let results = app.lib.searches.get(query.trim()).cloned();
    let results = match results {
        Some(Load::Ready(results)) => results,
        Some(Load::Failed(err)) => {
            if widgets::failed(ui, &err) {
                app.lib.searches.remove(query.trim());
                app.lib.search(query, &app.jobs);
            }
            return;
        }
        None => {
            app.lib.search(query, &app.jobs);
            widgets::loading(ui);
            return;
        }
        _ => {
            widgets::loading(ui);
            return;
        }
    };
    if results.is_empty() {
        widgets::empty(
            ui,
            &format!("Nothing found for “{query}”"),
            "Check the spelling, or try fewer words.",
        );
        return;
    }
    let origin = Origin::Search(query.to_string());
    let first: Vec<Arc<Track>> = results.tracks.iter().cloned().collect();
    let more = app
        .lib
        .more_songs
        .get(query.trim())
        .cloned()
        .unwrap_or_default();
    // Spotify gives ten of each at a time; a full first page may have more behind it.
    let may_have_more = first.len() >= 5 && !more.done;
    let mut all = first.clone();
    all.extend(more.tracks.iter().cloned());
    let songs: Arc<Vec<Arc<Track>>> = cached(ui, query, all);

    // The best match and the first songs side by side when there's room.
    let wide = ui.available_width() > 900.0;
    if wide {
        let width = ui.available_width();
        let left_w = (width * 0.36).min(460.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 34.0;
            ui.vertical(|ui| {
                ui.set_width(left_w);
                super::section(ui, "Top result");
                // As tall as the songs beside it.
                let row = if app.config.compact_rows { 42.0 } else { 62.0 };
                let height = (38.0 + row * songs.len().clamp(3, 5) as f32).max(268.0);
                top_result(app, ui, &results, &songs, &origin, vec2(left_w, height));
            });
            ui.vertical(|ui| {
                super::section(ui, "Songs");
                let first: Arc<Vec<Arc<Track>>> = cached(
                    ui,
                    &format!("{query}-top"),
                    songs.iter().take(5).cloned().collect(),
                );
                tracks::table(
                    app,
                    ui,
                    &first,
                    &origin,
                    Columns {
                        album: false,
                        cover: true,
                        track_numbers: false,
                        jump: None,
                    },
                );
            });
        });
        ui.add_space(30.0);
    } else {
        super::section(ui, "Top result");
        let size = vec2(ui.available_width(), 152.0);
        top_result(app, ui, &results, &songs, &origin, size);
        ui.add_space(30.0);
        super::section(ui, "Songs");
        tracks::table(app, ui, &songs, &origin, Columns::default());
        if may_have_more {
            more_songs_button(app, ui, query, &first, &more);
        }
        ui.add_space(30.0);
    }

    let artists: Vec<Card> = results
        .artists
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
    shelf(app, ui, &format!("s-artists-{query}"), "Artists", &artists);
    let albums: Vec<Card> = results
        .albums
        .iter()
        .map(|album| {
            let route = Route::Album(album.link());
            Card {
                title: album.name.to_string(),
                subtitle: format!(
                    "{} · {}",
                    album.release_year(),
                    album
                        .artists
                        .iter()
                        .map(|a| a.name.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                image: album.image(300.0, 300.0).map(|i| i.url.to_string()),
                round: false,
                route,
            }
        })
        .collect();
    shelf(app, ui, &format!("s-albums-{query}"), "Albums", &albums);
    let playlists: Vec<Card> = results
        .playlists
        .iter()
        .map(|playlist| {
            let route = Route::Playlist(playlist.link());
            Card {
                title: playlist.name.to_string(),
                subtitle: playlist.owner.display_name.to_string(),
                image: playlist.image(300.0, 300.0).map(|i| i.url.to_string()),
                round: false,
                route,
            }
        })
        .collect();
    shelf(
        app,
        ui,
        &format!("s-playlists-{query}"),
        "Playlists",
        &playlists,
    );
    if wide && (songs.len() > 5 || may_have_more) {
        super::section(ui, "More songs");
        if songs.len() > 5 {
            let rest: Arc<Vec<Arc<Track>>> = cached(
                ui,
                &format!("{query}-rest"),
                songs.iter().skip(5).cloned().collect(),
            );
            tracks::table(app, ui, &rest, &origin, Columns::default());
        }
        if may_have_more {
            more_songs_button(app, ui, query, &first, &more);
        }
    }
}

/// Asks Spotify for the next page of songs, or says why the last ask failed.
fn more_songs_button(
    app: &mut App,
    ui: &mut Ui,
    query: &str,
    first: &[Arc<Track>],
    more: &crate::app::library::MoreSongs,
) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        if more.loading {
            ui.label(
                egui::RichText::new("Loading more songs…")
                    .font(theme::medium(12.5))
                    .color(theme::TEXT_FAINT),
            );
            return;
        }
        let label = if more.error.is_some() {
            "Try again"
        } else {
            "Show more songs"
        };
        if widgets::button(ui, label, false, app.accent).clicked() {
            app.lib.more_songs(query, first, &app.jobs);
        }
        if let Some(err) = &more.error {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(err)
                    .font(theme::body(12.5))
                    .color(theme::TEXT_DIM),
            );
        }
    });
    ui.add_space(20.0);
}

/// The first artist when the query names one, otherwise the first song: its artwork above its
/// name, or beside it when the space is wide and low.
fn top_result(
    app: &mut App,
    ui: &mut Ui,
    results: &crate::data::SearchResults,
    songs: &Arc<Vec<Arc<Track>>>,
    origin: &Origin,
    size: egui::Vec2,
) {
    let query = results.query.to_lowercase();
    let artist = results
        .artists
        .iter()
        .find(|a| a.name.to_lowercase() == query.trim())
        .or_else(|| results.artists.front().filter(|_| songs.is_empty()));
    let (title, subtitle, image, round, target): (
        String,
        String,
        Option<String>,
        bool,
        Option<Route>,
    ) = if let Some(artist) = artist {
        (
            artist.name.to_string(),
            "Artist".into(),
            artist.image(300.0, 300.0).map(|i| i.url.to_string()),
            true,
            Some(Route::Artist(artist.link())),
        )
    } else if let Some(track) = songs.first() {
        (
            track.name.to_string(),
            format!("Song · {}", track.artist_names()),
            track
                .album
                .as_ref()
                .and_then(|a| a.image(300.0, 300.0))
                .map(|i| i.url.to_string()),
            false,
            None,
        )
    } else {
        return;
    };
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let look = image
        .as_deref()
        .and_then(|url| app.images.impression(url))
        .map_or(app.look, |i| i.look);
    let light = 0.03 * hover;
    ui.painter().add(super::blend_rounded(
        rect,
        16.0,
        room::shade(look.accent, 0.5 + light, 0.85),
        room::shade(look.second, 0.27 + light, 0.7),
    ));
    let low = size.y < size.x * 0.5;
    let edge = if low { 18.0 } else { 22.0 };
    let side = if low { size.y - edge * 2.0 } else { size.min_elem() * 0.5 };
    let art = Rect::from_min_size(rect.min + Vec2::splat(edge), Vec2::splat(side.round()));
    let radius = if round { side * 0.5 } else { 10.0 };
    ui.painter()
        .add(widgets::halo(art, radius, 28, 9, Color32::from_black_alpha(110)));
    widgets::paint_cover(app, ui, art, image.as_deref(), radius);

    // Its name stands on what it is, at the foot of the space.
    let space = if low {
        Rect::from_min_max(art.right_top() + vec2(24.0, 6.0), rect.max - vec2(96.0, edge + 6.0))
    } else {
        Rect::from_min_max(art.left_bottom() + vec2(0.0, 18.0), rect.max - Vec2::splat(edge))
    };
    widgets::text_clipped(
        ui,
        pos2(space.left(), space.bottom() - 17.0),
        &subtitle,
        theme::medium(13.5),
        theme::fade(theme::TEXT, 0.8),
        space.width() - if low { 0.0 } else { 70.0 },
    );
    let room = vec2(space.width(), space.height() - 30.0);
    let name = widgets::Poster::fit(ui, &title, room, 2, 30.0..=84.0);
    name.paint(
        ui.painter(),
        pos2(space.left(), space.bottom() - 30.0 - name.height),
        theme::TEXT,
    );
    let centre = rect.right_bottom() - vec2(46.0, 46.0 - 8.0 * (1.0 - hover));
    let play = Rect::from_center_size(centre, vec2(52.0, 52.0));
    let hit = ui.interact(play, Id::unique("top-result-play"), Sense::click());
    if hover > 0.01 {
        let size = 52.0 * if hit.hovered() { 1.07 } else { 1.0 };
        widgets::play_disc(ui, centre, size, false, theme::TEXT, hover);
    }
    if hit.clicked() {
        match &target {
            Some(route) => super::collection::play_route(app, route),
            None => app
                .player
                .play(songs.as_ref().clone(), 0, origin.clone(), &app.config),
        }
    } else if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        match target {
            Some(route) => app.navigate(route),
            None => {
                if let Some(album) = songs.first().and_then(|t| t.album.clone()) {
                    app.navigate(Route::Album(album));
                }
            }
        }
    }
}

fn cached(ui: &Ui, key: &str, fresh: Vec<Arc<Track>>) -> Arc<Vec<Arc<Track>>> {
    let id = Id::unique(("search-list", key));
    let existing: Option<Arc<Vec<Arc<Track>>>> = ui.data(|d| d.get_temp(id));
    match existing {
        Some(list)
            if list.len() == fresh.len() && list.iter().zip(&fresh).all(|(a, b)| a.id == b.id) =>
        {
            list
        }
        _ => {
            let list = Arc::new(fresh);
            ui.data_mut(|d| d.insert_temp(id, list.clone()));
            list
        }
    }
}
