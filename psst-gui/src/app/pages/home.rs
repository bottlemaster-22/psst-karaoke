//! Home: pinned things up top, then what Spotify suggests.

use egui::{pos2, vec2, Align2, CornerRadius, CursorIcon, Id, Rect, Sense, Stroke, StrokeKind, Ui};

use super::{shelf, Card, Target};
use crate::{
    app::{
        library::{Load, SHELVES},
        playback::Origin,
        widgets, App, LibraryTab, Route,
    },
    data::{config::PinKind, AlbumLink, ArtistLink, MixedView, PlaylistLink},
    icons::{self, Icon},
    theme,
};

pub fn page(app: &mut App, ui: &mut Ui) {
    ui.add_space(30.0);
    let name = app
        .lib
        .profile
        .ready()
        .map(|p| p.display_name.to_string())
        .unwrap_or_default();
    let mut job = egui::text::LayoutJob::default();
    let font = theme::display(34.0);
    job.append(
        greeting(),
        0.0,
        egui::TextFormat::simple(font.clone(), theme::TEXT),
    );
    if !name.is_empty() {
        job.append(
            &format!(", {name}"),
            0.0,
            egui::TextFormat::simple(font, theme::TEXT_FAINT),
        );
    }
    ui.label(job);
    ui.add_space(22.0);
    quick_grid(app, ui);
    ui.add_space(30.0);

    if let Some(top) = app.lib.top_tracks.ready().cloned() {
        let cards: Vec<Card> = top
            .iter()
            .take(20)
            .enumerate()
            .map(|(i, track)| Card {
                title: track.name.to_string(),
                subtitle: track.artist_names(),
                image: track
                    .album
                    .as_ref()
                    .and_then(|a| a.image(300.0, 300.0))
                    .map(|i| i.url.to_string()),
                round: false,
                target: Target::Tracks(top.clone(), i, Origin::None),
                play: Some(Target::Tracks(top.clone(), i, Origin::None)),
            })
            .collect();
        shelf(app, ui, "on-repeat", "On repeat", &cards);
    }

    if !app.config.home_shelves {
        return;
    }
    let shelves = app.lib.shelves.clone();
    let mut any = false;
    for (i, load) in shelves.iter().enumerate() {
        if let Load::Ready(view) = load {
            let cards = cards_for(view);
            if !cards.is_empty() {
                any = true;
                let title = if view.title.is_empty() {
                    SHELVES[i].0.to_string()
                } else {
                    view.title.to_string()
                };
                shelf(app, ui, SHELVES[i].1, &title, &cards);
            }
        }
    }
    if !any && shelves.iter().any(|s| s.is_loading()) {
        widgets::loading(ui);
    }
}

fn greeting() -> &'static str {
    let hour = local_hour();
    match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

fn local_hour() -> u8 {
    time::OffsetDateTime::now_local()
        .map(|t| t.hour())
        .unwrap_or_else(|_| time::OffsetDateTime::now_utc().hour())
}

fn cards_for(view: &MixedView) -> Vec<Card> {
    let mut cards = Vec::new();
    for playlist in view.playlists.iter() {
        let route = Route::Playlist(playlist.link());
        cards.push(Card {
            title: playlist.name.to_string(),
            subtitle: if playlist.description.is_empty() {
                playlist.owner.display_name.to_string()
            } else {
                playlist.description.to_string()
            },
            image: playlist.image(300.0, 300.0).map(|i| i.url.to_string()),
            round: false,
            target: Target::Route(route.clone()),
            play: Some(Target::Route(route)),
        });
    }
    for album in view.albums.iter() {
        let route = Route::Album(album.link());
        cards.push(Card {
            title: album.name.to_string(),
            subtitle: album
                .artists
                .iter()
                .map(|a| a.name.to_string())
                .collect::<Vec<_>>()
                .join(", "),
            image: album.image(300.0, 300.0).map(|i| i.url.to_string()),
            round: false,
            target: Target::Route(route.clone()),
            play: Some(Target::Route(route)),
        });
    }
    for artist in view.artists.iter() {
        let route = Route::Artist(artist.link());
        cards.push(Card {
            title: artist.name.to_string(),
            subtitle: "Artist".into(),
            image: artist.image(300.0, 300.0).map(|i| i.url.to_string()),
            round: true,
            target: Target::Route(route.clone()),
            play: Some(Target::Route(route)),
        });
    }
    cards
}

/// Liked Songs and the pins, as compact tiles in a grid.
fn quick_grid(app: &mut App, ui: &mut Ui) {
    struct Tile {
        name: String,
        image: Option<String>,
        route: Route,
        liked: bool,
        round: bool,
    }
    let mut tiles = vec![Tile {
        name: "Liked Songs".into(),
        image: None,
        route: Route::Liked,
        liked: true,
        round: false,
    }];
    for pin in &app.config.pinned {
        let route = match pin.kind {
            PinKind::Playlist => Route::Playlist(PlaylistLink {
                id: pin.id.as_str().into(),
                name: pin.name.as_str().into(),
            }),
            PinKind::Album => Route::Album(AlbumLink {
                id: pin.id.as_str().into(),
                name: pin.name.as_str().into(),
                images: Default::default(),
            }),
            PinKind::Artist => Route::Artist(ArtistLink {
                id: pin.id.as_str().into(),
                name: pin.name.as_str().into(),
            }),
        };
        tiles.push(Tile {
            name: pin.name.clone(),
            image: pin.image.clone(),
            route,
            liked: false,
            round: pin.kind == PinKind::Artist,
        });
    }

    let width = ui.available_width();
    let gap = 12.0;
    let columns = if width > 1100.0 {
        4
    } else if width > 760.0 {
        3
    } else {
        2
    };
    let tile_w = (width - gap * (columns as f32 - 1.0)) / columns as f32;
    let tile_h = 60.0;
    let hint = app.config.pinned.len() < 3;
    let count = tiles.len() + usize::from(hint);
    let rows = count.div_ceil(columns);
    let (area, _) = ui.allocate_exact_size(
        vec2(width, rows as f32 * tile_h + (rows as f32 - 1.0) * gap),
        Sense::hover(),
    );
    let mut unpin = None;
    for (i, tile) in tiles.iter().enumerate() {
        let (row, col) = (i / columns, i % columns);
        let rect = Rect::from_min_size(
            pos2(
                area.left() + col as f32 * (tile_w + gap),
                area.top() + row as f32 * (tile_h + gap),
            ),
            vec2(tile_w, tile_h),
        );
        let response = ui
            .interact(rect, Id::unique(("quick", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let hover = ui
            .ctx()
            .animate_bool(response.id.with("h"), response.hovered());
        let fill = theme::mix(theme::SURFACE, theme::SURFACE_HI, hover);
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
        let art = Rect::from_min_size(rect.min, vec2(tile_h, tile_h));
        if tile.liked {
            super::liked_tile(ui, art, app.accent);
        } else {
            let radius = if tile.round { tile_h * 0.5 } else { 6.0 };
            widgets::paint_cover(
                app,
                ui,
                art.shrink(if tile.round { 6.0 } else { 0.0 }),
                tile.image.as_deref(),
                radius,
            );
        }
        widgets::text_clipped(
            ui,
            pos2(art.right() + 14.0, rect.center().y - 9.0),
            &tile.name,
            theme::semibold(13.5),
            theme::TEXT,
            rect.right() - art.right() - 64.0,
        );
        // Play on hover.
        if hover > 0.01 {
            let button = Rect::from_center_size(
                pos2(rect.right() - 28.0, rect.center().y),
                vec2(34.0, 34.0),
            );
            let hit = ui.interact(button, response.id.with("play"), Sense::click());
            ui.painter()
                .circle_filled(button.center(), 17.0, app.accent.gamma_multiply(hover));
            icons::paint(
                ui.painter(),
                Rect::from_center_size(button.center() + vec2(1.0, 0.0), vec2(14.0, 14.0)),
                Icon::Play,
                theme::on(app.accent).gamma_multiply(hover),
            );
            if hit.clicked() {
                super::collection::play_route(app, &tile.route);
                continue;
            }
        }
        if response.clicked() {
            app.navigate(tile.route.clone());
            return;
        }
        if !tile.liked {
            response.context_menu(|ui| {
                ui.set_min_width(180.0);
                if crate::app::tracks::menu_item(ui, Icon::Pin, "Unpin from Home") {
                    unpin = Some(i - 1);
                    ui.close();
                }
            });
        }
    }
    if hint {
        let i = tiles.len();
        let (row, col) = (i / columns, i % columns);
        let rect = Rect::from_min_size(
            pos2(
                area.left() + col as f32 * (tile_w + gap),
                area.top() + row as f32 * (tile_h + gap),
            ),
            vec2(tile_w, tile_h),
        );
        let response = ui
            .interact(rect, Id::unique("quick-hint"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let color = if response.hovered() {
            theme::TEXT_DIM
        } else {
            theme::TEXT_FAINT
        };
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(6),
            Stroke::new(1.0, theme::BORDER),
            StrokeKind::Inside,
        );
        icons::paint(
            ui.painter(),
            Rect::from_center_size(pos2(rect.left() + 30.0, rect.center().y), vec2(16.0, 16.0)),
            Icon::Pin,
            color,
        );
        ui.painter().text(
            pos2(rect.left() + 54.0, rect.center().y),
            Align2::LEFT_CENTER,
            "Pin playlists from your Library",
            theme::body(12.5),
            color,
        );
        if response.clicked() {
            app.navigate(Route::Library(LibraryTab::Playlists));
        }
    }
    if let Some(i) = unpin {
        if i < app.config.pinned.len() {
            let pin = app.config.pinned.remove(i);
            app.toast(format!("Unpinned {}", pin.name));
            app.save_soon();
        }
    }
}
