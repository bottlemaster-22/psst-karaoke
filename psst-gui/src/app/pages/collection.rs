//! Liked Songs, playlists and albums: a header, actions and the song list.

use std::sync::Arc;

use egui::Ui;

use super::{actions, header, Card, Header, Meta};
use crate::{
    app::{
        library::Load,
        playback::Origin,
        tracks::{self, Columns},
        widgets, App, Route,
    },
    data::{
        config::{Pin, PinKind},
        AlbumLink, PlaylistLink, Track,
    },
    icons::Icon,
    theme,
    webapi::WebApi,
};

pub fn liked(app: &mut App, ui: &mut Ui) {
    let tracks = app.lib.liked.clone();
    let count = tracks.ready().map_or(0, |t| t.len());
    let total = tracks
        .ready()
        .map(|t| t.iter().map(|t| t.duration).sum())
        .unwrap_or_default();
    let owner = app
        .lib
        .profile
        .ready()
        .map(|p| p.display_name.to_string())
        .unwrap_or_default();
    let mut meta = Vec::new();
    if !owner.is_empty() {
        meta.push(Meta::Text(owner));
    }
    meta.push(Meta::Text(songs(count)));
    if count > 0 {
        meta.push(Meta::Text(widgets::long_duration(total)));
    }
    header(
        app,
        ui,
        Header {
            kind: "Collection",
            title: "Liked Songs",
            description: None,
            meta,
            image: None,
            round: false,
            liked: true,
        },
    );
    let ready = tracks.ready().cloned();
    actions(app, ui, ready.as_ref(), &Origin::Liked, |app, ui| {
        if widgets::icon_button(ui, Icon::Refresh, 40.0, "Refresh").clicked() {
            app.lib.load_liked(&app.jobs);
        }
    });
    match tracks {
        Load::Ready(list) if list.is_empty() => widgets::empty(
            ui,
            "No liked songs yet",
            "Tap the heart on any song and it shows up here.",
        ),
        Load::Ready(list) => tracks::table(app, ui, &list, &Origin::Liked, Columns::default()),
        Load::Failed(err) => {
            if widgets::failed(ui, &err) {
                app.lib.load_liked(&app.jobs);
            }
        }
        _ => widgets::loading(ui),
    }
}

pub fn playlist(app: &mut App, ui: &mut Ui, link: &PlaylistLink) {
    let page = app
        .lib
        .playlist_pages
        .get(&link.id)
        .cloned()
        .unwrap_or_default();
    let info = page.info.ready().cloned();
    let fallback = app.lib.find_playlist(&link.id);
    let image = info
        .as_ref()
        .and_then(|p| p.image(320.0, 320.0))
        .or_else(|| fallback.as_ref().and_then(|p| p.image(320.0, 320.0)))
        .map(|i| i.url.to_string());
    let description = info.as_ref().map(|p| p.description.to_string());
    let owner = info
        .as_ref()
        .map(|p| p.owner.display_name.to_string())
        .or_else(|| fallback.as_ref().map(|p| p.owner.display_name.to_string()));
    let tracks = page.tracks.clone();
    let mut meta = Vec::new();
    if let Some(owner) = owner.filter(|o| !o.is_empty()) {
        meta.push(Meta::Text(owner));
    }
    if let Some(list) = tracks.ready() {
        meta.push(Meta::Text(songs(list.len())));
        let total = list.iter().map(|t| t.duration).sum();
        meta.push(Meta::Text(widgets::long_duration(total)));
    }
    header(
        app,
        ui,
        Header {
            kind: "Playlist",
            title: &link.name,
            description: description.as_deref(),
            meta,
            image: image.clone(),
            round: false,
            liked: false,
        },
    );
    let origin = Origin::Playlist(link.clone());
    let ready = tracks.ready().cloned();
    let pin = Pin {
        kind: PinKind::Playlist,
        id: link.id.to_string(),
        name: link.name.to_string(),
        image,
    };
    let spotify_made = info
        .as_ref()
        .map(|p| p.owner.id.as_ref() == "spotify")
        .or_else(|| fallback.as_ref().map(|p| p.owner.id.as_ref() == "spotify"))
        .unwrap_or(false);
    let playlist = info.as_deref().cloned().or(fallback);
    actions(app, ui, ready.as_ref(), &origin, |app, ui| {
        if let Some(playlist) = playlist.filter(|p| !app.lib.is_mine(p)) {
            let saved = app.lib.is_playlist_saved(&playlist.id);
            let tip = if saved {
                "Remove from your library"
            } else {
                "Save to your library"
            };
            let icon = if saved { Icon::Check } else { Icon::Plus };
            if widgets::icon_button_tinted(ui, icon, 40.0, tip, saved.then_some(app.accent))
                .clicked()
            {
                app.lib.toggle_playlist(&playlist, &app.jobs);
            }
        }
        pin_button(app, ui, pin);
        if widgets::icon_button(ui, Icon::Link, 40.0, "Copy link").clicked() {
            ui.ctx()
                .copy_text(format!("https://open.spotify.com/playlist/{}", link.id));
            app.toast("Link copied");
        }
        if widgets::icon_button(ui, Icon::Refresh, 40.0, "Refresh").clicked() {
            app.lib.load_playlist(&link.id, true, &app.jobs);
        }
    });
    match tracks {
        Load::Ready(list) if list.is_empty() && spotify_made => widgets::empty(
            ui,
            "Spotify picks these as it plays",
            "Press play to start it.",
        ),
        Load::Ready(list) if list.is_empty() => widgets::empty(
            ui,
            "This playlist is empty",
            "Songs added to it show up here.",
        ),
        Load::Ready(list) => tracks::table(app, ui, &list, &origin, Columns::default()),
        Load::Failed(err) => {
            if widgets::failed(ui, &err) {
                app.lib.load_playlist(&link.id, true, &app.jobs);
            }
        }
        _ => widgets::loading(ui),
    }
}

pub fn album(app: &mut App, ui: &mut Ui, link: &AlbumLink) {
    let album = app
        .lib
        .album_pages
        .get(&link.id)
        .cloned()
        .unwrap_or_default();
    let ready = album.ready().cloned();
    let image = ready
        .as_ref()
        .and_then(|a| a.image(320.0, 320.0))
        .or_else(|| link.image(320.0, 320.0))
        .map(|i| i.url.to_string());
    let mut meta = Vec::new();
    if let Some(album) = &ready {
        for artist in album.artists.iter().take(3) {
            meta.push(Meta::Link(
                artist.name.to_string(),
                Route::Artist(artist.clone()),
            ));
        }
        let year = album.release_year();
        if !year.is_empty() {
            meta.push(Meta::Text(year));
        }
        meta.push(Meta::Text(songs(album.tracks.len())));
        let total = album.tracks.iter().map(|t| t.duration).sum();
        meta.push(Meta::Text(widgets::long_duration(total)));
    }
    let kind = match ready.as_ref().map(|a| a.album_type.clone()) {
        Some(crate::data::AlbumType::Single) => "Single",
        Some(crate::data::AlbumType::Compilation) => "Compilation",
        _ => "Album",
    };
    header(
        app,
        ui,
        Header {
            kind,
            title: &link.name,
            description: None,
            meta,
            image: image.clone(),
            round: false,
            liked: false,
        },
    );
    let origin = Origin::Album(link.clone());
    let tracks: Option<Arc<Vec<Arc<Track>>>> = ready
        .as_ref()
        .map(|a| Arc::new(a.clone().into_tracks_with_context().into_iter().collect()));
    let pin = Pin {
        kind: PinKind::Album,
        id: link.id.to_string(),
        name: link.name.to_string(),
        image,
    };
    actions(app, ui, tracks.as_ref(), &origin, |app, ui| {
        if let Some(album) = &ready {
            let saved = app.lib.is_album_saved(&album.id);
            let tip = if saved {
                "Remove from your library"
            } else {
                "Save to your library"
            };
            let icon = if saved { Icon::Check } else { Icon::Plus };
            if widgets::icon_button_tinted(ui, icon, 40.0, tip, saved.then_some(app.accent))
                .clicked()
            {
                app.lib.toggle_album(album, &app.jobs);
            }
        }
        pin_button(app, ui, pin);
        if widgets::icon_button(ui, Icon::Link, 40.0, "Copy link").clicked() {
            ui.ctx()
                .copy_text(format!("https://open.spotify.com/album/{}", link.id));
            app.toast("Link copied");
        }
    });
    match (&album, tracks) {
        (Load::Ready(_), Some(list)) => {
            // Cache the list per album so selection survives frames.
            let list = cached_list(ui, &link.id, list);
            tracks::table(
                app,
                ui,
                &list,
                &origin,
                Columns {
                    album: false,
                    cover: false,
                    track_numbers: true,
                    ..Columns::default()
                },
            );
            if let Some(album) = &ready {
                let copyright = album
                    .copyrights
                    .iter()
                    .map(|c| c.text.to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                if !copyright.is_empty() || !album.release().is_empty() {
                    ui.add_space(24.0);
                    ui.label(
                        egui::RichText::new(album.release())
                            .font(theme::body(12.5))
                            .color(theme::TEXT_DIM),
                    );
                    ui.label(
                        egui::RichText::new(copyright)
                            .font(theme::body(11.0))
                            .color(theme::TEXT_FAINT),
                    );
                }
            }
        }
        (Load::Failed(err), _) => {
            if widgets::failed(ui, err) {
                app.lib.load_album(&link.id, true, &app.jobs);
            }
        }
        _ => widgets::loading(ui),
    }
}

/// Keeps one `Arc` per album's list, so the table sees the same list every frame.
fn cached_list(ui: &Ui, id: &str, fresh: Arc<Vec<Arc<Track>>>) -> Arc<Vec<Arc<Track>>> {
    let key = egui::Id::unique(("album-list", id));
    let existing: Option<Arc<Vec<Arc<Track>>>> = ui.data(|d| d.get_temp(key));
    match existing {
        Some(list) if list.len() == fresh.len() => list,
        _ => {
            ui.data_mut(|d| d.insert_temp(key, fresh.clone()));
            fresh
        }
    }
}

fn songs(n: usize) -> String {
    if n == 1 {
        "1 song".into()
    } else {
        format!("{} songs", widgets::count(n as i64))
    }
}

fn pin_button(app: &mut App, ui: &mut Ui, pin: Pin) {
    let pinned = app.config.pinned.iter().any(|p| p.id == pin.id);
    let tip = if pinned {
        "Unpin from Home"
    } else {
        "Pin to Home"
    };
    if widgets::icon_button_tinted(ui, Icon::Pin, 40.0, tip, pinned.then_some(app.accent)).clicked()
    {
        toggle_pin(app, pin);
    }
}

pub fn toggle_pin(app: &mut App, pin: Pin) {
    if let Some(i) = app.config.pinned.iter().position(|p| p.id == pin.id) {
        app.config.pinned.remove(i);
        app.toast(format!("Unpinned {}", pin.name));
    } else {
        app.toast(format!("Pinned {} to Home", pin.name));
        app.config.pinned.push(pin);
    }
    app.save_soon();
}

pub fn pin_for(route: &Route, card: &Card) -> Option<Pin> {
    let (kind, id, name) = match route {
        Route::Playlist(link) => (
            PinKind::Playlist,
            link.id.to_string(),
            link.name.to_string(),
        ),
        Route::Album(link) => (PinKind::Album, link.id.to_string(), link.name.to_string()),
        Route::Artist(link) => (PinKind::Artist, link.id.to_string(), link.name.to_string()),
        _ => return None,
    };
    Some(Pin {
        kind,
        id,
        name,
        image: card.image.clone(),
    })
}

/// Plays a page's songs from a card, loading them first when they aren't here yet.
pub fn play_route(app: &mut App, route: &Route) {
    match route {
        Route::Liked => {
            if let Some(list) = app.lib.liked.ready().cloned() {
                app.player
                    .play(list.as_ref().clone(), 0, Origin::Liked, &app.config);
            }
        }
        Route::Playlist(link) => {
            if let Some(list) = app.lib.playlist_tracks(&link.id) {
                if list.is_empty() {
                    app.player.play_context(Origin::Playlist(link.clone()));
                    return;
                }
                app.player.play(
                    list.as_ref().clone(),
                    0,
                    Origin::Playlist(link.clone()),
                    &app.config,
                );
                return;
            }
            let link = link.clone();
            app.jobs.spawn(move || {
                let result = WebApi::global().get_playlist_tracks(&link.id);
                Box::new(move |app: &mut App| match result {
                    Ok(list) => {
                        let list: Vec<Arc<Track>> = list.into_iter().collect();
                        app.lib
                            .playlist_pages
                            .entry(link.id.clone())
                            .or_default()
                            .tracks = Load::Ready(Arc::new(list.clone()));
                        if list.is_empty() {
                            // Filled by Spotify as it plays, as the DJ is.
                            app.player.play_context(Origin::Playlist(link));
                        } else {
                            app.player
                                .play(list, 0, Origin::Playlist(link), &app.config);
                        }
                    }
                    // Spotify won't list the songs of some of its own, such as the DJ, but
                    // will play them.
                    Err(_) if app.player.has_engine() => app.player.play_context(Origin::Playlist(link)),
                    Err(err) => app.toast_error(crate::app::library::describe(&err)),
                })
            });
        }
        Route::Album(link) => {
            let link = link.clone();
            app.jobs.spawn(move || {
                let result = WebApi::global().get_album(&link.id);
                Box::new(move |app: &mut App| match result {
                    Ok(album) => {
                        let list: Vec<Arc<Track>> = album
                            .data
                            .clone()
                            .into_tracks_with_context()
                            .into_iter()
                            .collect();
                        app.lib
                            .album_pages
                            .insert(link.id.clone(), Load::Ready(album.data));
                        app.player.play(list, 0, Origin::Album(link), &app.config);
                    }
                    Err(err) => app.toast_error(crate::app::library::describe(&err)),
                })
            });
        }
        Route::Artist(link) => {
            let link = link.clone();
            app.jobs.spawn(move || {
                let result = WebApi::global().get_artist_overview(&link.id);
                Box::new(move |app: &mut App| match result {
                    Ok(overview) => {
                        let list: Vec<Arc<Track>> =
                            overview.data.top_tracks.iter().cloned().collect();
                        if list.is_empty() {
                            app.toast_error("No songs to play for this artist.");
                        } else {
                            app.player.play(list, 0, Origin::Artist(link), &app.config);
                        }
                    }
                    Err(err) => app.toast_error(crate::app::library::describe(&err)),
                })
            });
        }
        other => app.navigate(other.clone()),
    }
}

/// Queues a whole playlist or album for Dynamic Lyrics from a card.
pub fn process_route(app: &mut App, route: &Route) {
    let route = route.clone();
    app.jobs.spawn(move || {
        let tracks: Result<Vec<Arc<Track>>, _> = match &route {
            Route::Playlist(link) => WebApi::global()
                .get_playlist_tracks(&link.id)
                .map(|l| l.into_iter().collect()),
            Route::Album(link) => WebApi::global().get_album(&link.id).map(|a| {
                a.data
                    .clone()
                    .into_tracks_with_context()
                    .into_iter()
                    .collect()
            }),
            _ => Ok(Vec::new()),
        };
        Box::new(move |app: &mut App| match tracks {
            Ok(list) => {
                let list: Vec<Arc<Track>> = list
                    .into_iter()
                    .filter(|t| !t.is_local && !app.dynamic.has(&t.id))
                    .collect();
                let count = list.len();
                if count == 0 {
                    app.toast("Everything here already has Dynamic Lyrics");
                } else {
                    app.dynamic.enqueue(list, &app.jobs, &app.config);
                    app.toast(format!("Processing {count} songs for Dynamic Lyrics"));
                }
            }
            Err(err) => app.toast_error(crate::app::library::describe(&err)),
        })
    });
}
