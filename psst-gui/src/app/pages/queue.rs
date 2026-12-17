//! The queue: what's playing, what you added, and what comes next from the list.

use std::sync::Arc;

use egui::{Id, Ui};

use crate::{
    app::{
        playback::Origin,
        tracks::{self, Columns},
        widgets, App,
    },
    data::Track,
    theme,
};

pub fn page(app: &mut App, ui: &mut Ui) {
    ui.add_space(30.0);
    ui.label(
        egui::RichText::new("Queue")
            .font(theme::display(34.0))
            .color(theme::TEXT),
    );
    ui.add_space(24.0);
    let Some(now) = app.player.now_track() else {
        widgets::empty(
            ui,
            "Nothing in the queue",
            "Play something and what comes next shows up here.",
        );
        return;
    };
    sub(ui, "Now playing");
    let current = cached(ui, "queue-now", vec![now]);
    tracks::table(app, ui, &current, &Origin::None, Columns::default());
    ui.add_space(26.0);

    if !app.player.added.is_empty() {
        sub(ui, "Added by you");
        let added = cached(ui, "queue-added", app.player.added.clone());
        tracks::table(app, ui, &added, &Origin::None, Columns::default());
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
        let title = match app.player.origin.label() {
            Some(label) => format!("Next from {label}"),
            None => "Next up".to_string(),
        };
        sub(ui, &title);
        if app.player.shuffle {
            ui.label(
                egui::RichText::new("Shuffle is on, so Spotify picks the order.")
                    .font(theme::body(12.0))
                    .color(theme::TEXT_FAINT),
            );
            ui.add_space(8.0);
        }
        let list = cached(ui, "queue-rest", rest);
        let origin = app.player.origin.clone();
        let columns = Columns {
            jump: Some(app.player.index + 1),
            ..Columns::default()
        };
        tracks::table(app, ui, &list, &origin, columns);
    }
}

fn sub(ui: &mut Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(theme::semibold(15.0))
            .color(theme::TEXT_DIM),
    );
    ui.add_space(8.0);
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
