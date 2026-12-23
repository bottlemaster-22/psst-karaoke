//! The window's own frame: the title bar with navigation, search and the window buttons, and
//! the edges that resize it.

use std::time::{Duration, Instant};

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, LayerId, Order, PointerButton, Rect,
    Sense, Stroke, StrokeKind, Ui, ViewportCommand,
};

use super::{widgets, App, LibraryTab, Route, SettingsTab};
use crate::{
    data::SpotifyUrl,
    icons::{self, Icon},
    theme,
};

const CONTROL_W: f32 = 46.0;
const SEARCH_DELAY: Duration = Duration::from_millis(380);

/// The title bar, over the page: call it after the page is drawn.
pub fn title_bar(app: &mut App, ui: &mut Ui, show_nav: bool) {
    let screen = ui.ctx().content_rect();
    let rect = Rect::from_min_size(screen.min, vec2(screen.width(), theme::TITLE_BAR));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    bar(app, &mut ui, show_nav);
}

fn bar(app: &mut App, ui: &mut Ui, show_nav: bool) {
    let rect = ui.max_rect();
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));

    // The empty parts of the bar move the window; widgets drawn later sit on top.
    let drag = ui.interact(rect, Id::unique("title-drag"), Sense::click_and_drag());
    if drag.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }

    // Window buttons, right to left.
    let mut right = rect.right();
    let close = Rect::from_min_max(
        pos2(right - CONTROL_W, rect.top()),
        pos2(right, rect.bottom()),
    );
    right -= CONTROL_W;
    let max = Rect::from_min_max(
        pos2(right - CONTROL_W, rect.top()),
        pos2(right, rect.bottom()),
    );
    right -= CONTROL_W;
    let min = Rect::from_min_max(
        pos2(right - CONTROL_W, rect.top()),
        pos2(right, rect.bottom()),
    );
    right -= CONTROL_W;
    if window_button(ui, close, Icon::Close, "close", true) {
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
    let restore_icon = if maximized {
        Icon::Restore
    } else {
        Icon::Maximize
    };
    if window_button(ui, max, restore_icon, "max", false) {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
    if window_button(ui, min, Icon::Minimize, "min", false) {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
    }

    // The mark.
    let left = rect.left() + 18.0;
    let logo = Rect::from_center_size(pos2(left + 11.0, rect.center().y), vec2(22.0, 22.0));
    icons::logo(ui.painter(), logo, app.accent);

    if !show_nav {
        widgets::poster_text(
            ui.painter(),
            pos2(logo.right() + 11.0, rect.center().y),
            egui::Align::Min,
            "PSST",
            21.0,
            theme::TEXT,
        );
        return;
    }

    // Back and forward.
    let mut x = logo.right() + 14.0;
    let size = 30.0;
    for (icon, enabled, tip, back) in [
        (Icon::Back, !app.back.is_empty(), "Back", true),
        (Icon::Forward, !app.forward.is_empty(), "Forward", false),
    ] {
        let r = Rect::from_center_size(pos2(x + size * 0.5, rect.center().y), vec2(size, size));
        let response = ui.interact(r, Id::unique(("nav", tip)), Sense::click());
        widgets::paint_icon_button(ui, r, &response, icon, None, enabled);
        if enabled && response.on_hover_text(tip).clicked() {
            if back {
                app.go_back();
            } else {
                app.go_forward();
            }
        }
        x += size + 2.0;
    }

    // Sections.
    x += 12.0;
    let tabs: [(&str, Route, bool); 3] = [
        ("Home", Route::Home, matches!(app.route, Route::Home)),
        (
            "Library",
            Route::Library(LibraryTab::default()),
            matches!(app.route, Route::Library(_)),
        ),
        ("Liked", Route::Liked, matches!(app.route, Route::Liked)),
    ];
    let mut nav = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_max(
                pos2(x, rect.top()),
                pos2(right, rect.bottom()),
            ))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    nav.spacing_mut().item_spacing.x = 2.0;
    for (label, route, active) in tabs {
        let route = match (&route, &app.route) {
            (Route::Library(_), Route::Library(tab)) => Route::Library(*tab),
            _ => route,
        };
        if widgets::nav_tab(&mut nav, label, active, app.accent).clicked() {
            app.navigate(route);
        }
    }
    let tabs_end = nav.min_rect().right();

    // Settings, just left of the window buttons.
    let gear = Rect::from_center_size(pos2(right - 24.0, rect.center().y), vec2(32.0, 32.0));
    let response = ui.interact(gear, Id::unique("settings-button"), Sense::click());
    let active = matches!(app.route, Route::Settings(_));
    widgets::paint_icon_button(
        ui,
        gear,
        &response,
        Icon::Settings,
        active.then_some(theme::TEXT),
        true,
    );
    if response
        .on_hover_text("Settings")
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
    {
        if active {
            app.go_back();
        } else {
            app.navigate(Route::Settings(SettingsTab::default()));
        }
    }

    // Dark mode, beside it.
    let moon = gear.translate(vec2(-36.0, 0.0));
    let response = ui.interact(moon, Id::unique("dark-button"), Sense::click());
    let dark = app.config.dark;
    widgets::paint_icon_button(
        ui,
        moon,
        &response,
        if dark { Icon::MoonFilled } else { Icon::Moon },
        dark.then_some(theme::TEXT),
        true,
    );
    if response
        .on_hover_text(if dark { "Turn dark mode off" } else { "Dark mode" })
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
    {
        app.set_dark(!dark);
    }

    // Search, centred in the window when there is room.
    let width = 400.0_f32.min((moon.left() - tabs_end - 40.0).max(140.0));
    let centre = rect.center().x.clamp(
        tabs_end + 20.0 + width * 0.5,
        (moon.left() - 16.0 - width * 0.5).max(tabs_end + 20.0 + width * 0.5),
    );
    let search = Rect::from_center_size(pos2(centre, rect.center().y), vec2(width, 36.0));
    search_box(app, ui, search);
}

pub(super) fn window_button(ui: &mut Ui, rect: Rect, icon: Icon, id: &str, close: bool) -> bool {
    let response = ui.interact(rect, Id::unique(("window", id)), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("h"), response.hovered(), 0.08);
    if hover > 0.0 {
        let fill = if close {
            theme::CLOSE_HOVER.gamma_multiply(hover)
        } else {
            Color32::from_white_alpha((16.0 * hover) as u8)
        };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
    }
    let color = if close && hover > 0.5 {
        Color32::WHITE
    } else {
        theme::mix(theme::TEXT_DIM, theme::TEXT, hover)
    };
    icons::paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(10.0, 10.0)),
        icon,
        color,
    );
    response.clicked()
}

fn search_box(app: &mut App, ui: &mut Ui, rect: Rect) {
    let id = Id::unique("search-field");
    let focused = ui.memory(|m| m.has_focus(id));
    let hovered = ui.rect_contains_pointer(rect);
    let fill = if focused {
        theme::SURFACE_HI
    } else if hovered {
        theme::mix(theme::SURFACE, theme::SURFACE_HI, 0.5)
    } else {
        theme::SURFACE
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(18),
        fill,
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
    let icon = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(15.0, 15.0));
    icons::paint(ui.painter(), icon, Icon::Search, theme::TEXT_FAINT);

    // In a narrow window the field needs its room for the words.
    let keys = app.search_input.is_empty() && !focused && rect.width() > 230.0;
    let end = if keys || !app.search_input.is_empty() { 44.0 } else { 14.0 };
    let inner = Rect::from_min_max(
        pos2(rect.left() + 36.0, rect.top()),
        pos2(rect.right() - end, rect.bottom()),
    );
    let before = app.search_input.clone();
    let hint = if rect.width() > 230.0 { "Search songs, artists, albums" } else { "Search" };
    let response = widgets::typed(ui, inner, id, &mut app.search_input, hint, false);
    if app.focus_search {
        app.focus_search = false;
        response.request_focus();
    }

    // Shortcut hint, or a clear button.
    let end = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(20.0, 20.0));
    if app.search_input.is_empty() {
        if keys {
            ui.painter().text(
                pos2(rect.right() - 14.0, rect.center().y),
                Align2::RIGHT_CENTER,
                if cfg!(target_os = "macos") {
                    "⌘K"
                } else {
                    "Ctrl K"
                },
                theme::body(10.5),
                theme::TEXT_FAINT,
            );
        }
    } else {
        let clear = ui.interact(end, Id::unique("search-clear"), Sense::click());
        widgets::paint_icon_button(ui, end, &clear, Icon::Close, None, true);
        if clear.clicked() {
            app.search_input.clear();
            ui.memory_mut(|m| m.request_focus(id));
        }
    }

    // Search once typing pauses, or right away on Enter.
    let due_id = Id::unique("search-due");
    if app.search_input != before {
        ui.data_mut(|d| d.insert_temp(due_id, Instant::now() + SEARCH_DELAY));
        ui.ctx().request_repaint_after(SEARCH_DELAY);
    }
    let entered = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let due: Option<Instant> = ui.data(|d| d.get_temp(due_id));
    let fire = entered || due.is_some_and(|at| Instant::now() >= at);
    if let Some(at) = due {
        if !fire {
            ui.ctx()
                .request_repaint_after(at.saturating_duration_since(Instant::now()));
        }
    }
    if fire {
        ui.data_mut(|d| d.remove::<Instant>(due_id));
        let query = app.search_input.trim().to_string();
        if let Some(link) = SpotifyUrl::parse(&query) {
            // A pasted link opens what it points at.
            app.search_input.clear();
            app.open_link(link);
        } else if query.is_empty() {
            if matches!(app.route, Route::Search(_)) {
                app.go_back();
            }
        } else if let Route::Search(current) = &mut app.route {
            // Refine in place rather than stacking history for every pause.
            if *current != query {
                *current = query.clone();
                app.lib.search(&query, &app.jobs);
                app.scroll_to_top = true;
            }
        } else {
            app.navigate(Route::Search(query));
        }
        if entered {
            response.request_focus();
        }
    }
    if focused && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.memory_mut(|m| m.surrender_focus(id));
    }
}

/// Resizing from the window's edges, since the system frame is gone.
pub fn window_edges(app: &mut App, ui: &mut Ui) {
    let _ = app;
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    let fullscreen = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
    if maximized || fullscreen {
        return;
    }
    let screen = ui.ctx().content_rect();
    let t = 5.0;
    let c = 12.0;
    use egui::viewport::ResizeDirection as D;
    let edges = [
        (
            Rect::from_min_max(
                pos2(screen.left() + c, screen.top()),
                pos2(screen.right() - c, screen.top() + t),
            ),
            D::North,
            CursorIcon::ResizeVertical,
        ),
        (
            Rect::from_min_max(
                pos2(screen.left() + c, screen.bottom() - t),
                pos2(screen.right() - c, screen.bottom()),
            ),
            D::South,
            CursorIcon::ResizeVertical,
        ),
        (
            Rect::from_min_max(
                pos2(screen.left(), screen.top() + c),
                pos2(screen.left() + t, screen.bottom() - c),
            ),
            D::West,
            CursorIcon::ResizeHorizontal,
        ),
        (
            Rect::from_min_max(
                pos2(screen.right() - t, screen.top() + c),
                pos2(screen.right(), screen.bottom() - c),
            ),
            D::East,
            CursorIcon::ResizeHorizontal,
        ),
        (
            Rect::from_min_size(screen.left_top(), vec2(c, c)),
            D::NorthWest,
            CursorIcon::ResizeNwSe,
        ),
        (
            Rect::from_min_size(pos2(screen.right() - c, screen.top()), vec2(c, c)),
            D::NorthEast,
            CursorIcon::ResizeNeSw,
        ),
        (
            Rect::from_min_size(pos2(screen.left(), screen.bottom() - c), vec2(c, c)),
            D::SouthWest,
            CursorIcon::ResizeNeSw,
        ),
        (
            Rect::from_min_size(pos2(screen.right() - c, screen.bottom() - c), vec2(c, c)),
            D::SouthEast,
            CursorIcon::ResizeNwSe,
        ),
    ];
    let layer = LayerId::new(Order::Foreground, Id::unique("window-edges"));
    let edge_ui = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(screen));
    for (i, (rect, direction, cursor)) in edges.into_iter().enumerate() {
        let response = edge_ui.interact(rect, Id::unique(("edge", i)), Sense::drag());
        if response.hovered() || response.dragged() {
            edge_ui.ctx().set_cursor_icon(cursor);
        }
        if response.drag_started_by(PointerButton::Primary) {
            edge_ui
                .ctx()
                .send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
    // A hairline so the window reads as one piece on any background.
    ui.ctx()
        .layer_painter(LayerId::new(Order::Foreground, Id::unique("window-border")))
        .rect_stroke(
            screen,
            CornerRadius::ZERO,
            Stroke::new(1.0, Color32::from_white_alpha(14)),
            StrokeKind::Inside,
        );
}
