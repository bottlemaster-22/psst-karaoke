//! The player along the bottom of the window.

use std::time::Duration;

use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Rect, Sense, Stroke, Ui};

use super::{widgets, App, Route};
use crate::{
    engine::Repeat,
    icons::{self, Icon},
    theme,
};

pub fn bar(app: &mut App, ui: &mut Ui) {
    let rect = ui.max_rect();
    ui.painter().line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0, theme::HAIRLINE),
    );
    let side = (rect.width() * 0.3).clamp(220.0, 420.0);
    let left = Rect::from_min_max(rect.min, pos2(rect.left() + side, rect.bottom()));
    let right = Rect::from_min_max(pos2(rect.right() - side, rect.top()), rect.max);
    let centre = Rect::from_min_max(
        pos2(left.right(), rect.top()),
        pos2(right.left(), rect.bottom()),
    );
    now_playing(app, ui, left);
    transport(app, ui, centre);
    extras(app, ui, right);
}

fn now_playing(app: &mut App, ui: &mut Ui, rect: Rect) {
    let Some(track) = app.player.now_track() else {
        ui.painter().text(
            pos2(rect.left() + 20.0, rect.center().y),
            Align2::LEFT_CENTER,
            "Nothing playing",
            theme::body(12.5),
            theme::TEXT_FAINT,
        );
        return;
    };
    let size = 52.0;
    let cover = Rect::from_min_size(
        pos2(rect.left() + 16.0, rect.center().y - size * 0.5),
        vec2(size, size),
    );
    let url = track
        .album
        .as_ref()
        .and_then(|a| a.image(128.0, 128.0))
        .map(|i| i.url.to_string());
    widgets::paint_cover(app, ui, cover, url.as_deref(), 5.0);
    let cover_response = ui
        .interact(cover, Id::unique("bar-cover"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Lyrics");
    if cover_response.clicked() {
        app.open_lyrics();
    }

    let text_left = cover.right() + 12.0;
    let heart_w = 34.0;
    let width = (rect.right() - text_left - heart_w - 12.0).max(40.0);

    let title_rect = widgets::text_clipped(
        ui,
        pos2(text_left, rect.center().y - 18.0),
        &track.name,
        theme::semibold(13.5),
        theme::TEXT,
        width,
    );
    let title = ui
        .interact(title_rect, Id::unique("bar-title"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if title.hovered() {
        ui.painter().line_segment(
            [
                pos2(title_rect.left(), title_rect.bottom()),
                pos2(title_rect.right(), title_rect.bottom()),
            ],
            Stroke::new(1.0, theme::TEXT_DIM),
        );
    }
    if title.clicked() {
        if let Some(album) = track.album.clone() {
            app.navigate(Route::Album(album));
        }
    }

    // Each artist is its own link.
    let mut x = text_left;
    let y = rect.center().y + 3.0;
    let end = text_left + width;
    let count = track.artists.len();
    for (i, artist) in track.artists.iter().enumerate() {
        if x >= end - 10.0 {
            break;
        }
        let name = if i + 1 < count {
            format!("{},", artist.name)
        } else {
            artist.name.to_string()
        };
        let r = widgets::text_clipped(
            ui,
            pos2(x, y),
            &name,
            theme::body(12.0),
            theme::TEXT_DIM,
            end - x,
        );
        let response = ui
            .interact(r, Id::unique(("bar-artist", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.hovered() {
            ui.painter().text(
                r.min,
                Align2::LEFT_TOP,
                &name,
                theme::body(12.0),
                theme::TEXT,
            );
        }
        if response.clicked() {
            app.navigate(Route::Artist(artist.clone()));
        }
        x = r.right() + 4.0;
    }

    let liked = app.lib.is_liked(&track.id);
    let heart = Rect::from_center_size(
        pos2(text_left + width + 12.0 + heart_w * 0.5, rect.center().y),
        vec2(30.0, 30.0),
    );
    let response = ui.interact(heart, Id::unique("bar-heart"), Sense::click());
    widgets::paint_icon_button(
        ui,
        heart,
        &response,
        if liked {
            Icon::HeartFilled
        } else {
            Icon::Heart
        },
        liked.then_some(app.accent),
        true,
    );
    if response
        .on_hover_text(if liked {
            "Remove from Liked Songs"
        } else {
            "Save to Liked Songs"
        })
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
    {
        app.lib.toggle_like(&[track], &app.jobs);
    }
}

fn transport(app: &mut App, ui: &mut Ui, rect: Rect) {
    let has = app.player.now().is_some();
    let cy = rect.top() + 30.0;
    let cx = rect.center().x;

    // Play or pause in the middle, a filled disc.
    let play = Rect::from_center_size(pos2(cx, cy), vec2(36.0, 36.0));
    let response = ui.interact(play, Id::unique("bar-play"), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let fill = if has { theme::TEXT } else { theme::TEXT_FAINT };
    ui.painter()
        .circle_filled(play.center(), 18.0 * (1.0 + 0.05 * hover), fill);
    let playing = app.player.is_playing();
    let icon = if playing { Icon::Pause } else { Icon::Play };
    let inner = Rect::from_center_size(
        play.center() + vec2(if playing { 0.0 } else { 1.0 }, 0.0),
        vec2(16.0, 16.0),
    );
    icons::paint(ui.painter(), inner, icon, theme::BG);
    if app.player.loading && playing {
        spinner(ui, play.center(), 21.5, app.accent);
    }
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        app.player.toggle(&app.config);
    }

    let buttons: [(f32, Icon, &str, bool, Option<Color32>); 4] = [
        (-44.0, Icon::Previous, "Previous", has, None),
        (44.0, Icon::Next, "Next", has, None),
        (
            -88.0,
            Icon::Shuffle,
            "Shuffle",
            true,
            app.player.shuffle.then_some(app.accent),
        ),
        (
            88.0,
            if app.player.repeat == Repeat::One {
                Icon::RepeatOne
            } else {
                Icon::Repeat
            },
            match app.player.repeat {
                Repeat::Off => "Repeat",
                Repeat::All => "Repeat one",
                Repeat::One => "Repeat off",
            },
            true,
            (app.player.repeat != Repeat::Off).then_some(app.accent),
        ),
    ];
    for (dx, icon, tip, enabled, tint) in buttons {
        let r = Rect::from_center_size(pos2(cx + dx, cy), vec2(32.0, 32.0));
        let response = ui.interact(r, Id::unique(("bar", tip)), Sense::click());
        widgets::paint_icon_button(ui, r, &response, icon, tint, enabled);
        if tint.is_some() {
            ui.painter()
                .circle_filled(pos2(r.center().x, r.bottom() - 1.0), 1.6, app.accent);
        }
        if !enabled {
            continue;
        }
        if response.on_hover_text(tip).clicked() {
            match icon {
                Icon::Previous => app.player.previous(),
                Icon::Next => app.player.next(),
                Icon::Shuffle => app.player.set_shuffle(!app.player.shuffle),
                _ => app.player.cycle_repeat(),
            }
        }
    }

    // The progress line with the times either side.
    let width = (rect.width() - 120.0).clamp(160.0, 560.0);
    let line = Rect::from_center_size(pos2(cx, rect.top() + 61.0), vec2(width, 14.0));
    let duration = app.player.duration();
    let position = app.player.position();
    let response = ui.interact(line, Id::unique("bar-progress"), Sense::click_and_drag());
    let hovering = response.hovered() || response.dragged();
    let dragging = response.dragged();
    let hover = ui.ctx().animate_bool(response.id.with("h"), hovering);
    let drag_id = Id::unique("bar-progress-drag");
    let mut shown = if duration > Duration::ZERO {
        position.as_secs_f32() / duration.as_secs_f32()
    } else {
        0.0
    };
    if has && duration > Duration::ZERO {
        if let Some(pointer) = response.interact_pointer_pos() {
            let t = ((pointer.x - line.left()) / line.width()).clamp(0.0, 1.0);
            if response.dragged() {
                ui.data_mut(|d| d.insert_temp(drag_id, t));
                shown = t;
            }
            if response.drag_stopped() || response.clicked() {
                ui.data_mut(|d| d.remove::<f32>(drag_id));
                app.player.seek(duration.mul_f32(t));
                shown = t;
            }
        }
        response.on_hover_cursor(CursorIcon::PointingHand);
    }
    let h = 3.0 + hover * 2.0;
    let track_rect = Rect::from_center_size(line.center(), vec2(line.width(), h));
    ui.painter()
        .rect_filled(track_rect, CornerRadius::same(3), theme::SURFACE_TOP);
    let filled = Rect::from_min_max(
        track_rect.min,
        pos2(
            track_rect.left() + track_rect.width() * shown,
            track_rect.bottom(),
        ),
    );
    let color = theme::mix(theme::TEXT, app.accent, hover);
    ui.painter()
        .rect_filled(filled, CornerRadius::same(3), color);
    if hover > 0.01 && has {
        ui.painter().circle_filled(
            pos2(filled.right(), track_rect.center().y),
            6.0 * hover,
            theme::TEXT,
        );
    }
    let shown_time = if duration > Duration::ZERO {
        duration.mul_f32(shown)
    } else {
        position
    };
    if app.player.is_playing() && !dragging {
        widgets::repaint_progress(
            ui,
            position.as_secs_f64(),
            duration.as_secs_f64(),
            track_rect.width(),
        );
    }
    ui.painter().text(
        pos2(line.left() - 12.0, line.center().y),
        Align2::RIGHT_CENTER,
        widgets::duration(shown_time),
        theme::body(11.0),
        theme::TEXT_FAINT,
    );
    ui.painter().text(
        pos2(line.right() + 12.0, line.center().y),
        Align2::LEFT_CENTER,
        widgets::duration(duration),
        theme::body(11.0),
        theme::TEXT_FAINT,
    );
}

fn spinner(ui: &Ui, centre: egui::Pos2, radius: f32, color: Color32) {
    let t = ui.input(|i| i.time) as f32;
    let start = t * 5.0;
    let points: Vec<egui::Pos2> = (0..=24)
        .map(|i| {
            let a = start + i as f32 / 24.0 * 1.6;
            centre + vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    ui.painter()
        .add(egui::Shape::line(points, Stroke::new(2.0, color)));
    ui.ctx().request_repaint_after(Duration::from_millis(16));
}

fn extras(app: &mut App, ui: &mut Ui, rect: Rect) {
    let cy = rect.center().y;
    let mut x = rect.right() - 20.0;

    // Volume.
    let slider_w = 96.0;
    let slider = Rect::from_min_max(pos2(x - slider_w, cy - 9.0), pos2(x, cy + 9.0));
    let mut volume = app.player.volume as f32;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(slider));
    if widgets::slider(&mut child, &mut volume, slider_w, app.accent).changed() {
        app.player.set_volume(volume as f64);
        app.save_soon();
    }
    if child.rect_contains_pointer(slider) {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            app.player
                .set_volume((app.player.volume + scroll as f64 / 600.0).clamp(0.0, 1.0));
        }
    }
    x = slider.left() - 6.0;
    let icon = if app.player.volume <= 0.001 {
        Icon::Muted
    } else if app.player.volume < 0.5 {
        Icon::VolumeLow
    } else {
        Icon::Volume
    };
    let mute = Rect::from_center_size(pos2(x - 15.0, cy), vec2(30.0, 30.0));
    let response = ui.interact(mute, Id::unique("bar-mute"), Sense::click());
    widgets::paint_icon_button(ui, mute, &response, icon, None, true);
    let restore_id = Id::unique("volume-before-mute");
    if response.on_hover_text("Mute").clicked() {
        if app.player.volume > 0.001 {
            ui.data_mut(|d| d.insert_temp(restore_id, app.player.volume));
            app.player.set_volume(0.0);
        } else {
            let back: f64 = ui.data(|d| d.get_temp(restore_id)).unwrap_or(0.6);
            app.player.set_volume(back);
        }
    }
    x = mute.left() - 4.0;

    // Queue.
    let queue = Rect::from_center_size(pos2(x - 15.0, cy), vec2(30.0, 30.0));
    let on_queue = matches!(app.route, Route::Queue);
    let response = ui.interact(queue, Id::unique("bar-queue"), Sense::click());
    widgets::paint_icon_button(
        ui,
        queue,
        &response,
        Icon::Queue,
        on_queue.then_some(app.accent),
        true,
    );
    if response.on_hover_text("Queue").clicked() {
        if on_queue {
            app.go_back();
        } else {
            app.navigate(Route::Queue);
        }
    }
    x = queue.left() - 4.0;

    // Lyrics.
    let lyrics = Rect::from_center_size(pos2(x - 15.0, cy), vec2(30.0, 30.0));
    let response = ui.interact(lyrics, Id::unique("bar-lyrics"), Sense::click());
    let has = app.player.now().is_some();
    widgets::paint_icon_button(ui, lyrics, &response, Icon::Lyrics, None, has);
    if has && response.on_hover_text("Lyrics  (Ctrl L)").clicked() {
        app.open_lyrics();
    }
    x = lyrics.left() - 10.0;

    // What is streaming.
    let label = quality_label(app);
    if let Some(label) = label {
        let font = theme::semibold(9.5);
        let size = widgets::measure(ui, &label, font.clone());
        let badge = Rect::from_min_max(pos2(x - size.x - 14.0, cy - 9.0), pos2(x, cy + 9.0));
        let lossless = label.contains("LOSSLESS") || label.starts_with("FLAC");
        let color = if lossless {
            app.accent
        } else {
            theme::TEXT_FAINT
        };
        ui.painter().rect_stroke(
            badge,
            CornerRadius::same(4),
            Stroke::new(1.0, color.gamma_multiply(0.7)),
            egui::StrokeKind::Inside,
        );
        ui.painter()
            .text(badge.center(), Align2::CENTER_CENTER, &label, font, color);
        ui.interact(badge, Id::unique("bar-quality"), Sense::hover())
            .on_hover_text(match app.player.kind {
                Some(super::playback::EngineKind::Soloist) => "Streaming through Spotify Soloist",
                _ => "Streaming through Psst's built-in player",
            });
    }
}

fn quality_label(app: &App) -> Option<String> {
    app.player.now()?;
    match app.player.kind? {
        super::playback::EngineKind::Soloist => app.player.soloist.quality.clone(),
        super::playback::EngineKind::Builtin => {
            Some(format!("OGG {}", app.config.quality.builtin_bitrate()))
        }
    }
}
