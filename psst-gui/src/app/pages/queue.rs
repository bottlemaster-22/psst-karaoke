//! The queue: what plays, staying in view beside what you added and what comes next.

use std::sync::Arc;

use egui::{pos2, vec2, Color32, CursorIcon, Id, Rect, Sense, Ui};

use super::{page_title, section, TOP};
use crate::{
    app::{
        playback::Origin,
        tracks::{self, Columns, Jump},
        widgets, App,
    },
    data::Track,
    theme,
};

pub fn page(app: &mut App, ui: &mut Ui) {
    page_title(ui, "Queue");
    let Some(now) = app.player.now_track() else {
        widgets::empty(
            ui,
            "Nothing up next",
            "Play something, and what comes after it shows up here.",
        );
        return;
    };
    let width = ui.available_width();
    if width < 900.0 {
        section(ui, "Now playing");
        let current = cached(ui, "queue-now", vec![now]);
        let columns = Columns {
            jump: Some(Jump::Start),
            ..Columns::default()
        };
        tracks::table(app, ui, &current, &Origin::None, columns);
        ui.add_space(26.0);
        upcoming(app, ui, false);
        return;
    }
    // It keeps its place while the list beside it scrolls, and stays clear of the player.
    let clip = ui.clip_rect();
    let top = ui.cursor().top().max(clip.top() + TOP + 12.0);
    let below = 150.0 + theme::DOCK + theme::DOCK_GAP * 2.0;
    let side = (width * 0.29)
        .min(clip.height() - (ui.cursor().top() - ui.min_rect().top()) - below)
        .clamp(200.0, 380.0);
    let left = ui.cursor().left();
    playing(app, ui, Rect::from_min_size(pos2(left, top), vec2(side, side)), &now);
    ui.horizontal_top(|ui| {
        ui.add_space(side + 48.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            upcoming(app, ui, true);
            ui.set_min_height(side + 140.0);
        });
    });
}

/// The song that plays: its cover, name and artists.
fn playing(app: &mut App, ui: &mut Ui, cover: Rect, track: &Arc<Track>) {
    let response = ui
        .interact(cover, Id::unique("queue-cover"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Lyrics");
    ui.painter()
        .add(widgets::halo(cover, 14.0, 90, 22, app.look.glow(0.36)));
    ui.painter()
        .add(widgets::halo(cover, 14.0, 30, 12, Color32::from_black_alpha(110)));
    let url = track.album.as_ref().and_then(|a| a.image(640.0, 640.0));
    let url = url.map(|i| i.url.to_string());
    widgets::paint_cover(app, ui, cover, url.as_deref(), 14.0);
    response.context_menu(|ui| tracks::song_menu(app, ui, track));
    if response.clicked() {
        app.open_lyrics();
    }
    let name = widgets::Poster::fit(ui, &track.name, vec2(cover.width(), 82.0), 2, 30.0..=62.0);
    let at = cover.left_bottom() + vec2(0.0, 24.0);
    name.paint(ui.painter(), at, theme::TEXT);
    widgets::text_clipped(
        ui,
        at + vec2(0.0, name.height + 12.0),
        &track.artist_names(),
        theme::medium(14.0),
        theme::TEXT_DIM,
        cover.width(),
    );
}

/// What comes after the song that plays, counted through. `head` names the columns, where no
/// list above has.
fn upcoming(app: &mut App, ui: &mut Ui, head: bool) {
    let mut any = false;
    let ahead = app.player.added.len();
    if ahead > 0 {
        any = true;
        section(ui, "Added by you");
        let added = cached(ui, "queue-added", app.player.added.clone());
        let columns = Columns {
            jump: Some(Jump::Added),
            head,
            ..Columns::default()
        };
        tracks::table(app, ui, &added, &Origin::None, columns);
        ui.add_space(26.0);
    }

    let rest: Vec<Arc<Track>> = app
        .player
        .queue
        .iter()
        .skip(app.player.index + 1)
        .take(300)
        .cloned()
        .collect();
    if !rest.is_empty() {
        any = true;
        let title = match app.player.origin.label() {
            Some(label) => format!("Next from {label}"),
            None => "Next up".to_string(),
        };
        section(ui, &title);
        if app.player.shuffle {
            ui.label(
                egui::RichText::new("Shuffle is on, so Spotify picks the order.")
                    .font(theme::body(13.0))
                    .color(theme::TEXT_DIM),
            );
            ui.add_space(8.0);
        }
        let list = cached(ui, "queue-rest", rest);
        let origin = app.player.origin.clone();
        let columns = Columns {
            jump: Some(Jump::List(app.player.index + 1)),
            head: head && ahead == 0,
            after: ahead,
            ..Columns::default()
        };
        tracks::table(app, ui, &list, &origin, columns);
    }
    if !any {
        section(ui, "Next up");
        ui.label(
            egui::RichText::new("Nothing after this. Right-click any song to add it here.")
                .font(theme::body(14.0))
                .color(theme::TEXT_DIM),
        );
    }
}

fn cached(ui: &Ui, key: &str, fresh: Vec<Arc<Track>>) -> Arc<Vec<Arc<Track>>> {
    let id = Id::unique(("queue-list", key));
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
