//! The player: a dock floating over the foot of the window. Its seek line is the song itself,
//! as loud as it was heard or as busy as it is sung, and pointing at it shows the words there.

use std::{sync::Arc, time::Duration, time::Instant};

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, LayerId, Mesh, Order, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, Ui,
};
use psst_lyrics::CONTOUR;

use super::{widgets, App, Route};
use crate::{
    engine::Repeat,
    icons::{self, Icon},
    theme,
};

/// The bars of the seek line, moving to a new song's shape.
#[derive(Default)]
pub struct Wave {
    song: String,
    from: Vec<f32>,
    to: Arc<Vec<f32>>,
    since: Option<Instant>,
}

impl Wave {
    const SECS: f32 = 0.9;

    /// Takes the shape to show. A new song's grows in from the left; the same song's, filling
    /// in as it is heard, only changes.
    fn set(&mut self, song: &str, shape: &Arc<Vec<f32>>, animate: bool) {
        if Arc::ptr_eq(&self.to, shape) && self.song == song {
            return;
        }
        if self.to.as_ref() != shape.as_ref() {
            let another = self.song != song || self.to.is_empty();
            if another && animate {
                self.from = (0..CONTOUR).map(|i| self.level(i)).collect();
                self.since = Some(Instant::now());
            }
        }
        self.song = song.to_string();
        self.to = shape.clone();
    }

    fn level(&self, i: usize) -> f32 {
        let to = self.to.get(i).copied().unwrap_or(0.0);
        let Some(since) = self.since else { return to };
        let from = self.from.get(i).copied().unwrap_or(0.0);
        let t = since.elapsed().as_secs_f32() / Self::SECS;
        let t = (t * 1.7 - i as f32 / CONTOUR as f32 * 0.7).clamp(0.0, 1.0);
        // A little past its height and back.
        let back = 1.0 + 2.2 * (t - 1.0).powi(3) + 1.2 * (t - 1.0).powi(2);
        (from + (to - from) * back).max(0.0)
    }

    /// The loudest of the steps a bar covers.
    fn bar(&self, i: usize, of: usize) -> f32 {
        let a = i * CONTOUR / of.max(1);
        let b = ((i + 1) * CONTOUR).div_ceil(of.max(1)).clamp(a + 1, CONTOUR.max(a + 1));
        (a..b).map(|k| self.level(k)).fold(0.0, f32::max)
    }

    fn settle(&mut self, ui: &Ui) {
        if let Some(since) = self.since {
            if since.elapsed().as_secs_f32() >= Self::SECS {
                self.since = None;
                self.from.clear();
            }
            ui.ctx().request_repaint();
        }
    }
}

/// The dock, over whatever the page has scrolled under it.
pub fn dock(app: &mut App, ui: &mut Ui) {
    let screen = ui.ctx().content_rect();
    let gap = theme::DOCK_GAP;
    let rect = Rect::from_min_max(
        pos2(screen.left() + gap, screen.bottom() - gap - theme::DOCK),
        pos2(screen.right() - gap, screen.bottom() - gap),
    );
    // Its own layer, so that clicks and the wheel stop here instead of reaching the page.
    egui::Area::new(Id::unique("dock"))
        .order(Order::Middle)
        .fixed_pos(rect.min)
        .default_size(rect.size())
        .constrain(false)
        .movable(false)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            ui.set_min_size(rect.size());
            ui.set_max_size(rect.size());
            contents(app, ui, rect);
        });
}

fn contents(app: &mut App, ui: &mut Ui, rect: Rect) {
    let radius = CornerRadius::same(18);
    let painter = ui.painter();
    painter.add(widgets::halo(rect, 18.0, 34, 10, Color32::from_black_alpha(120)));
    painter.rect(
        rect,
        radius,
        app.look.panel,
        Stroke::new(1.0, theme::SURFACE_HI),
        StrokeKind::Inside,
    );

    let Some(track) = app.player.now_track() else {
        idle(app, ui, rect);
        return;
    };

    // The cover, the height of the dock.
    let inset = 12.0;
    let side = rect.height() - inset * 2.0;
    let cover = Rect::from_min_size(rect.min + vec2(inset, inset), vec2(side, side));
    let url = track
        .album
        .as_ref()
        .and_then(|a| a.image(128.0, 128.0))
        .map(|i| i.url.to_string());
    let response = ui
        .interact(cover, Id::unique("bar-cover"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Lyrics");
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    widgets::paint_cover(app, ui, cover, url.as_deref(), 10.0);
    if hover > 0.0 {
        ui.painter().rect_filled(
            cover,
            CornerRadius::same(10),
            Color32::from_black_alpha((130.0 * hover) as u8),
        );
        icons::paint(
            ui.painter(),
            Rect::from_center_size(cover.center(), vec2(28.0, 28.0)),
            Icon::Lyrics,
            theme::TEXT.gamma_multiply(hover),
        );
    }
    if response.clicked() {
        app.open_lyrics();
    }

    let left = cover.right() + 16.0;
    let right = rect.right() - 18.0;
    seek_line(
        app,
        ui,
        Rect::from_min_max(pos2(left, rect.top() + 11.0), pos2(right, rect.top() + 41.0)),
        theme::mix(theme::SURFACE_TOP, theme::BORDER, 0.5),
    );

    let row = Rect::from_min_max(pos2(left, rect.top() + 46.0), pos2(right, rect.bottom() - 10.0));
    let centre = pos2(rect.center().x, row.center().y);
    extras(app, ui, row, centre.x + 124.0);
    transport(app, ui, centre);
    song(
        app,
        ui,
        Rect::from_min_max(row.min, pos2(centre.x - 124.0, row.bottom())),
        &track,
    );
}

/// Nothing playing: the mark, and where to start.
fn idle(app: &mut App, ui: &mut Ui, rect: Rect) {
    let mark = Rect::from_center_size(pos2(rect.left() + 44.0, rect.center().y), vec2(28.0, 28.0));
    icons::logo(ui.painter(), mark, theme::TEXT_FAINT);
    let quiet = app.lib.liked.ready().is_none_or(|l| l.is_empty());
    ui.painter().text(
        pos2(mark.right() + 18.0, rect.center().y),
        Align2::LEFT_CENTER,
        if quiet {
            "Nothing playing"
        } else {
            "Nothing playing. Start with your liked songs?"
        },
        theme::medium(14.0),
        theme::TEXT_DIM,
    );
    if quiet {
        return;
    }
    let centre = pos2(rect.right() - 54.0, rect.center().y);
    let button = Rect::from_center_size(centre, vec2(48.0, 48.0));
    let response = ui
        .interact(button, Id::unique("bar-start"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    widgets::play_disc(ui, centre, 48.0 + 3.0 * hover, false, app.accent, 1.0);
    if response.clicked() {
        super::pages::play_liked(app);
    }
}

/// The song's name, its artists, and the heart.
fn song(app: &mut App, ui: &mut Ui, rect: Rect, track: &Arc<crate::data::Track>) {
    let heart_w = 36.0;
    let width = (rect.width() - heart_w - 8.0).max(40.0);
    let title_rect = widgets::text_clipped(
        ui,
        pos2(rect.left(), rect.center().y - 20.0),
        &track.name,
        theme::semibold(14.5),
        theme::TEXT,
        width,
    );
    let title = ui
        .interact(title_rect, Id::unique("bar-title"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if title.hovered() {
        underline(ui, title_rect, theme::TEXT_DIM);
    }
    if title.clicked() {
        if let Some(album) = track.album.clone() {
            app.navigate(Route::Album(album));
        }
    }

    // Each artist is its own link.
    let mut x = rect.left();
    let y = rect.center().y + 2.0;
    let end = rect.left() + width;
    let count = track.artists.len();
    let mut open = None;
    for (i, artist) in track.artists.iter().enumerate() {
        if x >= end - 10.0 {
            break;
        }
        let name = if i + 1 < count {
            format!("{},", artist.name)
        } else {
            artist.name.to_string()
        };
        let font = theme::body(12.5);
        let r = widgets::text_clipped(ui, pos2(x, y), &name, font.clone(), theme::TEXT_DIM, end - x);
        let response = ui
            .interact(r, Id::unique(("bar-artist", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.hovered() {
            underline(ui, r, theme::TEXT_DIM);
        }
        if response.clicked() {
            open = Some(artist.clone());
        }
        x = r.right() + 4.0;
    }
    if let Some(artist) = open {
        app.navigate(Route::Artist(artist));
    }

    let liked = app.lib.is_liked(&track.id);
    let texts = title_rect.right().max(x - 4.0);
    let heart = Rect::from_center_size(
        pos2(texts.min(end) + 12.0 + heart_w * 0.5, rect.center().y),
        vec2(32.0, 32.0),
    );
    let response = ui.interact(heart, Id::unique("bar-heart"), Sense::click());
    widgets::paint_heart(ui, heart, &response, liked, app.accent);
    if response
        .on_hover_text(if liked {
            "Remove from Liked Songs"
        } else {
            "Save to Liked Songs"
        })
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
    {
        app.lib.toggle_like(std::slice::from_ref(track), &app.jobs);
    }
}

fn underline(ui: &Ui, rect: Rect, color: Color32) {
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, color),
    );
}

fn transport(app: &mut App, ui: &mut Ui, centre: Pos2) {
    let size = 44.0;
    let play = Rect::from_center_size(centre, vec2(size, size));
    let response = ui.interact(play, Id::unique("bar-play"), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let playing = app.player.is_playing();
    let pressed = response.is_pointer_button_down_on();
    let shown = size * (1.0 + 0.06 * hover) * if pressed { 0.93 } else { 1.0 };
    if hover > 0.0 {
        let disc = Rect::from_center_size(centre, vec2(shown, shown));
        ui.painter().add(widgets::halo(
            disc,
            shown * 0.5,
            20,
            0,
            theme::TEXT.gamma_multiply(0.25 * hover),
        ));
    }
    widgets::play_disc(ui, centre, shown, playing, theme::TEXT, 1.0);
    if app.player.loading && playing {
        spinner(ui, centre, size * 0.5 + 3.5, app.accent);
    }
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        app.player.toggle(&app.config);
    }

    let buttons: [(f32, Icon, &str, Option<Color32>); 4] = [
        (-48.0, Icon::Previous, "Previous", None),
        (48.0, Icon::Next, "Next", None),
        (
            -92.0,
            Icon::Shuffle,
            "Shuffle",
            app.player.shuffle.then_some(app.accent),
        ),
        (
            92.0,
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
            (app.player.repeat != Repeat::Off).then_some(app.accent),
        ),
    ];
    for (dx, icon, tip, tint) in buttons {
        let r = Rect::from_center_size(centre + vec2(dx, 0.0), vec2(36.0, 36.0));
        let response = ui.interact(r, Id::unique(("bar", tip)), Sense::click());
        widgets::paint_icon_button(ui, r, &response, icon, tint, true);
        if tint.is_some() {
            ui.painter()
                .circle_filled(pos2(r.center().x, r.bottom() - 1.0), 1.8, app.accent);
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
}

/// The song from end to end, the played part in its colour and the rest in `quiet`, with the
/// times either side. Gives the place in the song when the listener went there.
pub fn seek_line(app: &mut App, ui: &mut Ui, rect: Rect, quiet: Color32) -> Option<Duration> {
    let duration = app.player.duration();
    let position = app.player.position();
    let secs = duration.as_secs_f32();
    let times = 44.0;
    let line = rect.shrink2(vec2(times, 0.0));
    let response = ui.interact(line, Id::unique("bar-progress"), Sense::click_and_drag());
    let drag_id = Id::unique("bar-progress-drag");
    let fraction_at = |x: f32| ((x - line.left()) / line.width()).clamp(0.0, 1.0);
    let mut shown = if secs > 0.0 { position.as_secs_f32() / secs } else { 0.0 };
    let mut pointed = None;
    let mut sought = None;
    if secs > 0.0 {
        if let Some(pointer) = response.interact_pointer_pos() {
            let t = fraction_at(pointer.x);
            if response.dragged() {
                ui.data_mut(|d| d.insert_temp(drag_id, t));
                shown = t;
                pointed = Some(t);
            }
            if response.drag_stopped() || response.clicked() {
                ui.data_mut(|d| d.remove::<f32>(drag_id));
                sought = Some(duration.mul_f32(t));
                shown = t;
            }
        }
        if response.hovered() && !response.dragged() {
            pointed = ui.input(|i| i.pointer.hover_pos()).map(|p| fraction_at(p.x));
        }
    }
    let dragging = response.dragged();
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), pointed.is_some());
    response.on_hover_cursor(CursorIcon::PointingHand);

    let song = app.player.now().map(|t| t.id.0.to_base62()).unwrap_or_default();
    app.wave
        .set(&song, app.lyrics.contour(), app.config.animations);
    app.wave.settle(ui);
    let bars = app.wave.since.is_some() || !app.lyrics.contour().is_empty();

    if bars {
        // Bars three pixels wide or so, on whole pixels, two apart.
        let ppp = ui.ctx().pixels_per_point();
        let pitch = (5.0 * ppp).round() / ppp;
        let thick = (pitch * 0.6 * ppp).round().max(1.0) / ppp;
        let n = ((line.width() + pitch - thick) / pitch).floor().max(1.0) as usize;
        let played = shown * n as f32;
        let mut mesh = Mesh::default();
        for i in 0..n {
            let x = line.left() + i as f32 * pitch;
            let level = app.wave.bar(i, n);
            let h = (3.0 + (line.height() - 3.0) * level.min(1.05)).max(3.0);
            let h = (h * ppp * 0.5).round() / ppp * 2.0;
            let color = if (i as f32) < played.floor() {
                app.accent
            } else if i as f32 == played.floor() {
                theme::TEXT
            } else if pointed.is_some_and(|p| (i as f32) < p * n as f32) {
                theme::mix(quiet, theme::TEXT_DIM, 0.55 * hover)
            } else {
                quiet
            };
            mesh.add_colored_rect(
                Rect::from_min_max(
                    pos2(x, line.center().y - h * 0.5),
                    pos2(x + thick, line.center().y + h * 0.5),
                ),
                color,
            );
        }
        ui.painter().add(Shape::mesh(mesh));
        if app.player.is_playing() && !dragging {
            // The next bar, or the clocks beside it.
            let step = secs as f64 / n as f64;
            repaint_steps(ui, position.as_secs_f64(), step, duration.as_secs_f64());
        }
    } else {
        let h = 4.0 + hover * 2.0;
        let track = Rect::from_center_size(line.center(), vec2(line.width(), h));
        ui.painter().rect_filled(track, CornerRadius::same(3), quiet);
        let filled = Rect::from_min_max(
            track.min,
            pos2(
                track.left() + widgets::progress_fill(ui, track.width(), shown),
                track.bottom(),
            ),
        );
        ui.painter()
            .rect_filled(filled, CornerRadius::same(3), app.accent);
        ui.painter()
            .circle_filled(pos2(filled.right(), track.center().y), 5.0 + 2.0 * hover, theme::TEXT);
        if app.player.is_playing() && !dragging {
            widgets::repaint_progress(
                ui,
                position.as_secs_f64(),
                duration.as_secs_f64(),
                track.width(),
            );
        }
    }

    let shown_time = if secs > 0.0 { duration.mul_f32(shown) } else { position };
    let font = theme::medium(11.5);
    ui.painter().text(
        pos2(rect.left(), line.center().y),
        Align2::LEFT_CENTER,
        widgets::duration(shown_time),
        font.clone(),
        theme::TEXT_DIM,
    );
    ui.painter().text(
        pos2(rect.right(), line.center().y),
        Align2::RIGHT_CENTER,
        widgets::duration(duration),
        font,
        theme::TEXT_FAINT,
    );

    if let Some(at) = pointed {
        peek(app, ui, pos2(line.left() + line.width() * at, rect.top()), duration.mul_f32(at));
    }
    if let Some(at) = sought {
        app.player.seek(at);
    }
    sought
}

/// Asks for the next frame when a line of `step`-second bars, or the clocks, will change.
fn repaint_steps(ui: &Ui, position: f64, step: f64, duration: f64) {
    if step <= 0.0 {
        return;
    }
    let mut next = 1.0 - position.fract();
    next = next.min(((position / step).floor() + 1.0) * step - position);
    if duration > position {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(next.max(0.004) + 0.002));
    }
}

/// What is sung where the pointer is on the seek line, in a bubble above it.
fn peek(app: &App, ui: &Ui, tip: Pos2, at: Duration) {
    let words = app.lyrics.song().and_then(|song| {
        let t = app.lyrics.song_time(at);
        match song.focus_at(t) {
            psst_lyrics::Focus::Line(i) => Some(song.lines[i].text.clone()),
            _ => None,
        }
    });
    let painter = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::unique("peek")));
    let time = painter.layout_no_wrap(
        widgets::duration(at),
        theme::semibold(12.5),
        theme::TEXT,
    );
    let words = words.map(|words| {
        let mut job = egui::text::LayoutJob::simple_singleline(
            words,
            theme::body(13.0),
            theme::TEXT_DIM,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(380.0);
        painter.layout_job(job)
    });
    let text_w = words.as_ref().map_or(0.0, |w| w.size().x + 12.0);
    let size = vec2(time.size().x + text_w + 28.0, 34.0);
    let screen = ui.ctx().content_rect();
    let x = (tip.x - size.x * 0.5).clamp(screen.left() + 12.0, (screen.right() - 12.0 - size.x).max(12.0));
    let rect = Rect::from_min_size(pos2(x, tip.y - 24.0 - size.y), size);
    painter.add(widgets::halo(rect, 10.0, 18, 4, Color32::from_black_alpha(110)));
    painter.rect(
        rect,
        CornerRadius::same(10),
        widgets::lift(app.look.panel, 0.05),
        Stroke::new(1.0, theme::BORDER),
        StrokeKind::Inside,
    );
    let mid = rect.center().y;
    let time_w = time.size().x;
    painter.galley(pos2(rect.left() + 14.0, mid - time.size().y * 0.5), time, theme::TEXT);
    if let Some(words) = words {
        painter.galley(
            pos2(rect.left() + 26.0 + time_w, mid - words.size().y * 0.5),
            words,
            theme::TEXT_DIM,
        );
    }
}

fn spinner(ui: &Ui, centre: Pos2, radius: f32, color: Color32) {
    let t = widgets::ticking(ui, 30.0);
    let start = t * 5.0;
    let points: Vec<Pos2> = (0..=24)
        .map(|i| {
            let a = start + i as f32 / 24.0 * 1.6;
            centre + vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    ui.painter()
        .add(Shape::line(points, Stroke::new(2.5, color)));
}

/// Lyrics, queue, volume and what is streaming, from the right, not past `limit`.
fn extras(app: &mut App, ui: &mut Ui, rect: Rect, limit: f32) {
    let cy = rect.center().y;
    let mut x = rect.right();

    // Volume.
    let slider_w = if rect.right() - limit > 330.0 { 96.0 } else { 68.0 };
    let slider = Rect::from_min_max(pos2(x - slider_w, cy - 9.0), pos2(x, cy + 9.0));
    let mut volume = app.player.volume as f32;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(slider));
    if widgets::slider(&mut child, &mut volume, slider_w, app.accent).changed() {
        app.player.set_volume(volume as f64);
        app.save_soon();
    }
    let around = slider.expand2(vec2(40.0, 12.0));
    if child.rect_contains_pointer(around) {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            app.player
                .set_volume((app.player.volume + scroll as f64 / 600.0).clamp(0.0, 1.0));
            app.save_soon();
        }
    }
    x = slider.left() - 4.0;
    let icon = if app.player.volume <= 0.001 {
        Icon::Muted
    } else if app.player.volume < 0.5 {
        Icon::VolumeLow
    } else {
        Icon::Volume
    };
    let mute = Rect::from_center_size(pos2(x - 17.0, cy), vec2(34.0, 34.0));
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
    x = mute.left() - 2.0;

    // Queue.
    let queue = Rect::from_center_size(pos2(x - 17.0, cy), vec2(34.0, 34.0));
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
    x = queue.left() - 8.0;

    // Lyrics: what this player is for, so it says so.
    let label = "Lyrics";
    let font = theme::semibold(13.0);
    let text_w = widgets::measure(ui, label, font.clone()).x;
    let pill_w = if x - (text_w + 50.0) > limit { text_w + 50.0 } else { 40.0 };
    let pill = Rect::from_min_max(pos2(x - pill_w, cy - 18.0), pos2(x, cy + 18.0));
    let response = ui.interact(pill, Id::unique("bar-lyrics"), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    if hover > 0.0 {
        let glow = app.accent.gamma_multiply(0.45 * hover);
        ui.painter().add(widgets::halo(pill, 18.0, 20, 2, glow));
    }
    ui.painter().rect_filled(
        pill,
        CornerRadius::same(18),
        theme::mix(app.accent, Color32::WHITE, 0.12 * hover),
    );
    let ink = theme::on(app.accent);
    icons::paint(
        ui.painter(),
        Rect::from_center_size(pos2(pill.left() + 20.0, cy), vec2(18.0, 18.0)),
        Icon::Lyrics,
        ink,
    );
    if pill_w > 41.0 {
        ui.painter()
            .text(pos2(pill.left() + 35.0, cy), Align2::LEFT_CENTER, label, font, ink);
    }
    if response
        .on_hover_text("Lyrics  (Ctrl L)")
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
    {
        app.open_lyrics();
    }
    x = pill.left() - 12.0;

    // What is streaming, when there is room to say.
    if let Some(label) = quality_label(app) {
        let font = theme::semibold(9.5);
        let size = widgets::measure(ui, &label, font.clone());
        let badge = Rect::from_min_max(pos2(x - size.x - 14.0, cy - 9.0), pos2(x, cy + 9.0));
        if badge.left() > limit {
            let lossless = label.contains("LOSSLESS") || label.starts_with("FLAC");
            let color = if lossless {
                app.accent
            } else {
                theme::TEXT_FAINT
            };
            ui.painter().rect_stroke(
                badge,
                CornerRadius::same(5),
                Stroke::new(1.0, color.gamma_multiply(0.7)),
                StrokeKind::Inside,
            );
            ui.painter()
                .text(badge.center(), Align2::CENTER_CENTER, &label, font, color);
            ui.interact(badge, Id::unique("bar-quality"), Sense::hover())
                .on_hover_text(match app.player.kind {
                    Some(super::playback::EngineKind::Soloist) => {
                        "Streaming through Spotify Soloist"
                    }
                    _ => "Streaming through Psst's built-in player",
                });
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_cover_the_whole_shape() {
        let mut wave = Wave::default();
        let mut shape = vec![0.2; CONTOUR];
        shape[CONTOUR - 1] = 0.9;
        wave.set("a", &Arc::new(shape), false);
        for n in [1, 40, 200, CONTOUR, 700] {
            assert_eq!(wave.bar(0, n), if n == 1 { 0.9 } else { 0.2 });
            assert_eq!(wave.bar(n - 1, n), 0.9, "{n} bars");
        }
    }

    #[test]
    fn only_another_song_moves_the_bars() {
        let mut wave = Wave::default();
        wave.set("a", &Arc::new(vec![0.2; CONTOUR]), true);
        assert!(wave.since.is_some(), "the first shape grows in");
        wave.since = None;
        wave.set("a", &Arc::new(vec![0.3; CONTOUR]), true);
        assert!(wave.since.is_none(), "hearing more of a song only fills it in");
        wave.set("b", &Arc::new(vec![0.5; CONTOUR]), true);
        assert!(wave.since.is_some());
    }
}
