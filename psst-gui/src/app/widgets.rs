//! The small pieces every page is made of.

use std::time::Duration;

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Rect, Response, Sense,
    Stroke, StrokeKind, TextureHandle, Ui, Vec2,
};

use super::App;
use crate::{
    icons::{self, Icon},
    theme,
};

/// A square icon button with a soft hover.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, tip: &str) -> Response {
    icon_button_tinted(ui, icon, size, tip, None)
}

pub fn icon_button_tinted(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    tip: &str,
    tint: Option<Color32>,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    paint_icon_button(ui, rect, &response, icon, tint, true);
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if tip.is_empty() {
        response
    } else {
        response.on_hover_text(tip)
    }
}

pub fn paint_icon_button(
    ui: &Ui,
    rect: Rect,
    response: &Response,
    icon: Icon,
    tint: Option<Color32>,
    enabled: bool,
) {
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered() && enabled);
    if hover > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same((rect.height() * 0.5).min(8.0) as u8),
            Color32::from_white_alpha((14.0 * hover) as u8),
        );
    }
    let base = tint.unwrap_or(theme::TEXT_DIM);
    let color = if !enabled {
        theme::TEXT_FAINT.gamma_multiply(0.6)
    } else if tint.is_some() {
        base
    } else {
        theme::mix(base, theme::TEXT, hover)
    };
    let inset = rect.height() * 0.2;
    icons::paint(ui.painter(), rect.shrink(inset), icon, color);
}

/// A text tab in the title bar.
pub fn nav_tab(ui: &mut Ui, label: &str, active: bool, accent: Color32) -> Response {
    let font = theme::medium(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme::TEXT);
    let size = vec2(galley.size().x + 20.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let color = if active {
        theme::TEXT
    } else {
        theme::mix(theme::TEXT_DIM, theme::TEXT, hover)
    };
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(15), theme::SURFACE_HI);
    } else if hover > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(15),
            Color32::from_white_alpha((8.0 * hover) as u8),
        );
    }
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
    let _ = accent;
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A rounded button: filled with the accent when `primary`, quiet otherwise.
pub fn button(ui: &mut Ui, label: &str, primary: bool, accent: Color32) -> Response {
    button_with_icon(ui, None, label, primary, accent)
}

pub fn button_with_icon(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    primary: bool,
    accent: Color32,
) -> Response {
    let font = theme::semibold(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme::TEXT);
    let icon_w = if icon.is_some() { 22.0 } else { 0.0 };
    let size = vec2(galley.size().x + 32.0 + icon_w, 34.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let pressed = response.is_pointer_button_down_on();
    let (fill, text) = if primary {
        (
            theme::mix(accent, Color32::WHITE, hover * 0.12),
            theme::on(accent),
        )
    } else {
        (
            theme::mix(theme::SURFACE_HI, theme::SURFACE_TOP, hover),
            theme::TEXT,
        )
    };
    let rect = if pressed { rect.shrink(0.5) } else { rect };
    ui.painter().rect_filled(rect, CornerRadius::same(17), fill);
    let mut x = rect.left() + 16.0;
    if let Some(icon) = icon {
        icons::paint(
            ui.painter(),
            Rect::from_center_size(pos2(x + 8.0, rect.center().y), Vec2::splat(16.0)),
            icon,
            text,
        );
        x += icon_w;
    }
    ui.painter().galley(
        pos2(x, rect.center().y - galley.size().y * 0.5),
        galley,
        text,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// The big round play button on page headers.
pub fn play_button(ui: &mut Ui, size: f32, playing: bool, accent: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let r = size * 0.5 * (1.0 + 0.04 * hover);
    ui.painter().circle_filled(rect.center(), r, accent);
    let icon = if playing { Icon::Pause } else { Icon::Play };
    let inner = Rect::from_center_size(
        rect.center() + vec2(if playing { 0.0 } else { size * 0.03 }, 0.0),
        Vec2::splat(size * 0.46),
    );
    icons::paint(ui.painter(), inner, icon, theme::on(accent));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn paint_cover(app: &mut App, ui: &Ui, rect: Rect, url: Option<&str>, radius: f32) {
    paint_cover_focused(app, ui, rect, url, radius, 0.5);
}

/// Like [`paint_cover`], keeping the part `focus` of the way down in view when the picture is
/// taller than the space: 0.3 keeps faces in a wide crop of a portrait.
pub fn paint_cover_focused(
    app: &mut App,
    ui: &Ui,
    rect: Rect,
    url: Option<&str>,
    radius: f32,
    focus: f32,
) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let px = rect.width().max(rect.height()) * ui.ctx().pixels_per_point();
    let texture = url.and_then(|url| app.images.get(&app.jobs, url, px));
    paint_texture_focused(ui, rect, texture.as_ref(), radius, focus);
}

fn paint_texture_focused(
    ui: &Ui,
    rect: Rect,
    texture: Option<&TextureHandle>,
    radius: f32,
    focus: f32,
) {
    let rounding = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
    match texture {
        Some(texture) => {
            // Crop to fill, like CSS object-fit: cover.
            let [w, h] = texture.resolution();
            let (w, h) = (w as f32, h as f32);
            let target = rect.width() / rect.height();
            let source = w / h;
            let uv = if source > target {
                let cut = (1.0 - target / source) * 0.5;
                Rect::from_min_max(pos2(cut, 0.0), pos2(1.0 - cut, 1.0))
            } else {
                let keep = source / target;
                let top = ((1.0 - keep) * focus.clamp(0.0, 1.0)).max(0.0);
                Rect::from_min_max(pos2(0.0, top), pos2(1.0, top + keep))
            };
            let image = egui::epaint::RectShape::filled(rect, rounding, Color32::WHITE)
                .with_texture(texture.id(), uv);
            ui.painter().add(image);
        }
        None => {
            ui.painter().rect_filled(rect, rounding, theme::SURFACE_HI);
        }
    }
}

/// Text that acts as a link: brightens and underlines on hover.
pub fn link(ui: &mut Ui, text: &str, color: Color32, size: f32) -> Response {
    let font = theme::body(size);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::click());
    let hovered = response.hovered();
    let color = if hovered { theme::TEXT } else { color };
    ui.painter().galley(rect.min, galley, color);
    if hovered {
        ui.painter().line_segment(
            [
                pos2(rect.left(), rect.bottom() - 0.5),
                pos2(rect.right(), rect.bottom() - 0.5),
            ],
            Stroke::new(1.0, color),
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Draws `text` clipped to `width`, ending in an ellipsis. Returns the drawn rect.
pub fn text_clipped(
    ui: &Ui,
    pos: egui::Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let rect = Rect::from_min_size(pos, galley.size());
    ui.painter().galley(pos, galley, color);
    rect
}

pub fn measure(ui: &Ui, text: &str, font: FontId) -> Vec2 {
    ui.fonts_mut(|f| {
        f.layout_no_wrap(text.to_owned(), font, Color32::WHITE)
            .size()
    })
}

/// An on/off switch.
pub fn toggle(ui: &mut Ui, on: &mut bool, accent: Color32) -> Response {
    let size = vec2(36.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool(response.id.with("t"), *on);
    let fill = theme::mix(theme::SURFACE_TOP, accent, t);
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), 7.0, theme::TEXT);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A row of choices, one selected.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str)],
    accent: Color32,
) -> Response {
    let font = theme::medium(12.5);
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, label)| measure(ui, label, font.clone()).x + 24.0)
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 4.0;
    let (rect, mut response) = ui.allocate_exact_size(vec2(total, 30.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(15), theme::SURFACE_HI);
    let mut x = rect.left() + 2.0;
    for ((option, label), w) in options.iter().zip(widths) {
        let r = Rect::from_min_size(pos2(x, rect.top() + 2.0), vec2(w, 26.0));
        let id = response.id.with(label);
        let part = ui.interact(r, id, Sense::click());
        let selected = *value == *option;
        if part.clicked() && !selected {
            *value = *option;
            response.mark_changed();
        }
        if selected {
            ui.painter()
                .rect_filled(r, CornerRadius::same(13), theme::SURFACE_TOP);
        } else if part.hovered() {
            ui.painter()
                .rect_filled(r, CornerRadius::same(13), Color32::from_white_alpha(6));
        }
        let color = if selected {
            theme::TEXT
        } else {
            theme::TEXT_DIM
        };
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            *label,
            font.clone(),
            color,
        );
        if part.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        x += w;
    }
    let _ = accent;
    response
}

/// A thin horizontal slider. Returns the response; `value` is 0..1.
pub fn slider(ui: &mut Ui, value: &mut f32, width: f32, accent: Color32) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click_and_drag());
    let hover = ui.ctx().animate_bool(
        response.id.with("h"),
        response.hovered() || response.dragged(),
    );
    if let Some(pos) = response.interact_pointer_pos() {
        if response.dragged() || response.clicked() {
            let t = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            if (t - *value).abs() > f32::EPSILON {
                *value = t;
                response.mark_changed();
            }
        }
    }
    let h = 3.0 + hover;
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), h));
    ui.painter()
        .rect_filled(track, CornerRadius::same(2), theme::SURFACE_TOP);
    let filled = Rect::from_min_max(
        track.min,
        pos2(track.left() + track.width() * *value, track.bottom()),
    );
    let fill = theme::mix(theme::TEXT_DIM, accent, hover);
    ui.painter()
        .rect_filled(filled, CornerRadius::same(2), fill);
    if hover > 0.0 {
        ui.painter().circle_filled(
            pos2(filled.right(), track.center().y),
            5.5 * hover,
            theme::TEXT,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A field with a hint and an optional "secret" mode.
pub fn field(ui: &mut Ui, text: &mut String, hint: &str, width: f32, secret: bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    let id = ui.next_auto_id();
    let focused = ui.memory(|m| m.has_focus(id));
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        theme::SURFACE,
        Stroke::new(
            1.0,
            if focused {
                theme::BORDER
            } else {
                theme::HAIRLINE
            },
        ),
        StrokeKind::Inside,
    );
    let inner = rect.shrink2(vec2(12.0, 8.0));
    let edit = egui::TextEdit::singleline(text)
        .id(id)
        .hint_text(egui::RichText::new(hint).color(theme::TEXT_FAINT))
        .frame(egui::Frame::NONE)
        .font(theme::body(13.5))
        .text_color(theme::TEXT)
        .password(secret)
        .desired_width(inner.width());
    ui.put(inner, edit)
}

/// A text field with a small button inside its right end, such as Paste, for people who
/// type on an on-screen keyboard or can't reach a shortcut. Returns the field's response
/// and whether the button was clicked.
pub fn field_with_action(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    width: f32,
    secret: bool,
    action: &str,
    accent: Color32,
) -> (Response, bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    let id = ui.next_auto_id();
    let focused = ui.memory(|m| m.has_focus(id));
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        theme::SURFACE,
        Stroke::new(
            1.0,
            if focused {
                theme::BORDER
            } else {
                theme::HAIRLINE
            },
        ),
        StrokeKind::Inside,
    );
    let galley = ui
        .painter()
        .layout_no_wrap(action.to_owned(), theme::semibold(12.0), accent);
    let size = vec2(galley.size().x + 22.0, rect.height() - 10.0);
    let button = Rect::from_min_size(pos2(rect.right() - 5.0 - size.x, rect.top() + 5.0), size);
    let response = ui
        .interact(button, id.with("action"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let pressed = response.is_pointer_button_down_on();
    let shape = if pressed { button.shrink(0.5) } else { button };
    ui.painter().rect_filled(
        shape,
        CornerRadius::same(6),
        theme::mix(theme::SURFACE_HI, theme::SURFACE_TOP, hover),
    );
    let label = pos2(
        button.center().x - galley.size().x * 0.5,
        button.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(label, galley, accent);
    let inner = Rect::from_min_max(
        rect.min + vec2(12.0, 8.0),
        pos2(button.left() - 8.0, rect.bottom() - 8.0),
    );
    let edit = egui::TextEdit::singleline(text)
        .id(id)
        .hint_text(egui::RichText::new(hint).color(theme::TEXT_FAINT))
        .frame(egui::Frame::NONE)
        .font(theme::body(13.5))
        .text_color(theme::TEXT)
        .password(secret)
        .desired_width(inner.width());
    (ui.put(inner, edit), response.clicked())
}

/// The text on the system clipboard, trimmed, or why there is none.
pub fn clipboard_text() -> Result<String, String> {
    let text = arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.get_text())
        .map_err(|err| match err {
            arboard::Error::ContentNotAvailable => "The clipboard has no text in it".to_string(),
            other => format!("Couldn't read the clipboard: {other}"),
        })?;
    let text = text.trim().trim_matches('"').trim().to_string();
    if text.is_empty() {
        return Err("The clipboard has no text in it".to_string());
    }
    Ok(text)
}

/// How far a progress line `width` points wide is filled at `fraction`, in whole pixels. The
/// fill moves only when it moves a pixel, so a frame drawn in between, as a pointer move
/// asks for, paints the same and costs nothing.
pub fn progress_fill(ui: &Ui, width: f32, fraction: f32) -> f32 {
    let ppp = ui.ctx().pixels_per_point();
    (width * ppp * fraction.clamp(0.0, 1.0)).floor() / ppp
}

/// The clock of an animation that moves `fps` times a second, held still between its steps
/// so that a frame drawn in between paints the same. Asks for the next step.
pub fn ticking(ui: &Ui, fps: f64) -> f32 {
    let now = ui.input(|i| i.time);
    let step = 1.0 / fps;
    let n = (now / step).floor();
    ui.ctx().request_repaint_after(Duration::from_secs_f64(
        ((n + 1.0) * step - now).max(0.0) + 0.001,
    ));
    (n * step) as f32
}

/// Asks for the next frame when a progress line `width` points wide, or the clocks beside it,
/// will visibly change: not sooner. `position` and `duration` are in seconds.
pub fn repaint_progress(ui: &Ui, position: f64, duration: f64, width: f32) {
    if duration <= 0.0 {
        return;
    }
    // The elapsed clock turns over at whole seconds, the remaining one at its own.
    let mut next = 1.0 - position.fract();
    let remaining = (duration - position).max(0.0).fract();
    if remaining > 0.0 {
        next = next.min(remaining);
    }
    let pixels = (width * ui.ctx().pixels_per_point()) as f64;
    if pixels >= 1.0 {
        let per_pixel = duration / pixels;
        let into = position / per_pixel;
        next = next.min((into.floor() + 1.0 - into) * per_pixel);
    }
    ui.ctx()
        .request_repaint_after(Duration::from_secs_f64(next.max(0.004) + 0.002));
}

/// The frame-cost readout from Settings → Performance, in the top right corner.
pub fn frame_cost(app: &App, ui: &Ui) {
    let (Some(report), true) = (&app.perf, app.config.show_frame_cost) else {
        return;
    };
    let gpu = match (report.gpu_ms, report.gpu_busy_ms) {
        (Some(ms), Some(busy)) => format!("GPU {ms:.3} ms a frame · busy {:.2}%", busy / 10.0),
        (None, Some(_)) => "GPU idle".to_string(),
        _ => "GPU timing not supported here".to_string(),
    };
    let cpu = match report.process_cpu {
        Some(share) => format!(
            "CPU {:.2} ms a frame · Psst uses {share:.2}% of the processor",
            report.cpu_ms
        ),
        None => format!("CPU {:.2} ms a frame", report.cpu_ms),
    };
    let names = ["input", "resize", "timer", "app", "lyrics"];
    let why: Vec<String> = names
        .iter()
        .zip(report.wakes)
        .filter(|(_, n)| *n > 0)
        .map(|(name, n)| format!("{name} {n}"))
        .collect();
    let lines = [
        format!(
            "{} frames a second · {} interface · {} lyrics",
            report.frames, report.interface, report.lyrics
        ),
        gpu,
        cpu,
        if why.is_empty() {
            "Nothing to draw".to_string()
        } else {
            format!("Woken by {}", why.join(", "))
        },
    ];
    let painter = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("frame-cost"),
    ));
    let galleys: Vec<_> = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let color = if i == 0 { theme::TEXT } else { theme::TEXT_DIM };
            painter.layout_no_wrap(line.clone(), theme::body(11.5), color)
        })
        .collect();
    let width = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max) + 24.0;
    let height = galleys.iter().map(|g| g.size().y + 3.0).sum::<f32>() + 18.0;
    let screen = ui.ctx().content_rect();
    let rect = Rect::from_min_size(
        egui::pos2(
            screen.right() - width - 14.0,
            screen.top() + theme::TITLE_BAR + 10.0,
        ),
        vec2(width, height),
    );
    painter.rect_filled(
        rect,
        CornerRadius::same(10),
        theme::SURFACE_TOP.gamma_multiply(0.96),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, theme::BORDER),
        StrokeKind::Inside,
    );
    let mut y = rect.top() + 9.0;
    for galley in galleys {
        let h = galley.size().y;
        painter.galley(egui::pos2(rect.left() + 12.0, y), galley, theme::TEXT);
        y += h + 3.0;
    }
}

/// Short notes over the bottom of the window. They slide in, stay while the
/// pointer is on them, fade out at the end of their time, and go on a click.
pub fn toasts(app: &mut App, ui: &mut Ui) {
    if app.toasts.is_empty() {
        return;
    }
    let now = std::time::Instant::now();
    let fade = super::TOAST_FADE.as_secs_f32();
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let mut bottom = screen.bottom() - 18.0;
    if app.signed_in && app.lyrics.view.is_none() {
        bottom -= theme::PLAYER_BAR;
    }
    let mut animating = false;
    let mut closed = None;
    let mut held = Vec::new();
    for (i, toast) in app.toasts.iter().enumerate().rev() {
        let age = now.saturating_duration_since(toast.born).as_secs_f32();
        let left = toast.until.saturating_duration_since(now).as_secs_f32();
        let shown = (age / 0.2).min(left / fade).clamp(0.0, 1.0);
        animating |= shown < 1.0;
        let ease = 1.0 - (1.0 - shown).powi(3);
        let max = (screen.width() - 160.0).clamp(200.0, 520.0);
        let galley = ui
            .painter()
            .layout(toast.text.clone(), theme::medium(13.0), theme::TEXT, max);
        let mark = 18.0;
        let size = vec2(
            galley.size().x + mark + 12.0 + 32.0,
            galley.size().y.max(mark) + 22.0,
        );
        let top = bottom - size.y + (1.0 - ease) * 12.0;
        let at = pos2((screen.center().x - size.x * 0.5).round(), top.round());
        let response = egui::Area::new(Id::unique(("toast", &toast.text)))
            .order(egui::Order::Tooltip)
            .fixed_pos(at)
            .show(&ctx, |ui| {
                ui.multiply_opacity(ease);
                let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                let painter = ui.painter();
                painter.add(
                    egui::epaint::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: Color32::from_black_alpha(110),
                    }
                    .as_shape(rect, CornerRadius::same(12)),
                );
                let (fill, edge, tint) = if toast.error {
                    (
                        Color32::from_rgb(0x34, 0x15, 0x17),
                        theme::DANGER.gamma_multiply(0.55),
                        theme::DANGER,
                    )
                } else {
                    (theme::SURFACE_TOP, theme::BORDER, app.accent)
                };
                painter.rect(
                    rect,
                    CornerRadius::same(12),
                    fill,
                    Stroke::new(1.0, edge),
                    StrokeKind::Inside,
                );
                let mark_rect = Rect::from_center_size(
                    pos2(rect.left() + 16.0 + mark * 0.5, rect.center().y),
                    Vec2::splat(mark),
                );
                painter.circle_filled(mark_rect.center(), mark * 0.5, tint.gamma_multiply(0.22));
                if toast.error {
                    painter.text(
                        mark_rect.center(),
                        Align2::CENTER_CENTER,
                        "!",
                        theme::semibold(12.5),
                        tint,
                    );
                } else {
                    icons::paint(painter, mark_rect.shrink(4.0), Icon::Check, tint);
                }
                let text_at = pos2(
                    mark_rect.right() + 12.0,
                    rect.center().y - galley.size().y * 0.5,
                );
                painter.galley(text_at, galley, theme::TEXT);
                response
            })
            .inner;
        if response.clicked() {
            closed = Some(i);
        } else if response.hovered() && !toast.closing {
            held.push(i);
        }
        bottom = top - 8.0;
    }
    for i in held {
        let toast = &mut app.toasts[i];
        toast.until = toast
            .until
            .max(now + super::TOAST_FADE + std::time::Duration::from_millis(1200));
    }
    if let Some(i) = closed {
        // Let it fade from where it is rather than vanish.
        let toast = &mut app.toasts[i];
        toast.closing = true;
        toast.until = toast.until.min(now + super::TOAST_FADE);
    }
    if animating || closed.is_some() {
        ctx.request_repaint();
    }
}

pub fn duration(d: Duration) -> String {
    let secs = d.as_secs();
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

pub fn long_duration(d: Duration) -> String {
    let mins = d.as_secs() / 60;
    if mins >= 60 {
        format!("{} hr {} min", mins / 60, mins % 60)
    } else {
        format!("{mins} min")
    }
}

/// A folder as a person reads it: the home folder shortened to ~ outside Windows.
pub fn short_path(path: &std::path::Path) -> String {
    if !cfg!(windows) {
        if let Some(home) = directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf()) {
            if let Ok(rest) = path.strip_prefix(&home) {
                return format!("~/{}", rest.display());
            }
        }
    }
    path.display().to_string()
}

/// How long ago `then` was, the way a person would say it.
pub fn ago(then: std::time::SystemTime) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(then)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let plural = |n: u64, unit: &str| {
        if n == 1 {
            format!("1 {unit} ago")
        } else {
            format!("{n} {unit}s ago")
        }
    };
    match secs {
        0..=59 => "just now".to_string(),
        60..=3599 => plural(secs / 60, "minute"),
        3600..=86_399 => plural(secs / 3600, "hour"),
        86_400..=2_591_999 => plural(secs / 86_400, "day"),
        2_592_000..=31_535_999 => plural(secs / 2_592_000, "month"),
        _ => plural(secs / 31_536_000, "year"),
    }
}

pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{n} B")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn count(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// A loading indicator: three dots breathing.
pub fn loading(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::hover());
    let t = ticking(ui, 30.0);
    for i in 0..3 {
        let phase = (t * 3.0 - i as f32 * 0.6).sin() * 0.5 + 0.5;
        ui.painter().circle_filled(
            rect.center() + vec2((i as f32 - 1.0) * 14.0, 0.0),
            3.0,
            theme::TEXT_FAINT.gamma_multiply(0.4 + 0.6 * phase),
        );
    }
}

pub fn failed(ui: &mut Ui, message: &str) -> bool {
    let mut retry = false;
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new("Couldn't load this")
                .font(theme::semibold(15.0))
                .color(theme::TEXT),
        );
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(message)
                .font(theme::body(12.5))
                .color(theme::TEXT_DIM),
        );
        ui.add_space(12.0);
        retry = button(ui, "Try again", false, theme::EMBER).clicked();
    });
    retry
}

pub fn empty(ui: &mut Ui, title: &str, detail: &str) {
    ui.add_space(48.0);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(theme::semibold(15.0))
                .color(theme::TEXT),
        );
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(detail)
                .font(theme::body(12.5))
                .color(theme::TEXT_DIM),
        );
    });
}
