//! The search field in the title bar, and the recent searches that drop down from it.

use std::time::{Duration, Instant};

use egui::{
    pos2,
    text::{CCursor, CCursorRange},
    vec2, Align2, Area, CornerRadius, CursorIcon, Frame, Id, Key, Modifiers, Order, Rect, Sense, Stroke, StrokeKind, TextEdit, Ui,
};

use super::{library::Load, widgets, App, Route};
use crate::{
    data::SpotifyUrl,
    icons::{self, Icon},
    theme,
};

/// How long typing pauses before it is searched for.
const DELAY: Duration = Duration::from_millis(380);

/// How long a search stays up before it is one to remember and not half a word.
const SETTLED: Duration = Duration::from_millis(2500);

/// How many recent searches drop down, of those that are kept.
const SHOWN: usize = 8;

/// What the field keeps track of besides the words in it.
#[derive(Default)]
pub struct Recent {
    /// The list is down.
    open: bool,
    /// The row the arrow keys are on.
    picked: Option<usize>,
    /// Getting the focus back is no reason to open the list again.
    quiet: bool,
    /// The search that is up, and since when.
    up: Option<(String, Instant)>,
    /// What was last remembered of what is being typed: half a word gives way to the whole.
    half: Option<String>,
}

pub fn field(app: &mut App, ui: &mut Ui, rect: Rect) {
    let id = Id::unique("search-field");
    follow(app, ui);
    let focused = ui.memory(|m| m.has_focus(id));
    let hovered = ui.rect_contains_pointer(rect);
    let fill = if focused {
        theme::SURFACE_HI
    } else if hovered {
        theme::mix(theme::SURFACE, theme::SURFACE_HI, 0.5)
    } else {
        theme::SURFACE
    };
    let edge = if focused { theme::BORDER } else { theme::HAIRLINE };
    ui.painter().rect(rect, CornerRadius::same(18), fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    let icon = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(15.0, 15.0));
    icons::paint(ui.painter(), icon, Icon::Search, theme::TEXT_FAINT);

    // The list takes the arrow keys, and Delete, before the field does.
    let rows = app.config.recent_searches.len().min(SHOWN);
    if app.recent.open && focused && rows > 0 {
        let (down, up) = ui.input_mut(|i| {
            let mut taken = |key| i.consume_key(Modifiers::NONE, key);
            (taken(Key::ArrowDown), taken(Key::ArrowUp))
        });
        if down {
            app.recent.picked = Some(app.recent.picked.map_or(0, |p| (p + 1) % rows));
        }
        if up {
            app.recent.picked = Some(app.recent.picked.map_or(rows - 1, |p| (p + rows - 1) % rows));
        }
        if let Some(k) = app.recent.picked.filter(|_| ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete))) {
            forget(app, k);
        }
    }

    // In a narrow window the field needs its room for the words.
    let keys = app.search_input.is_empty() && !focused && rect.width() > 230.0;
    let end = if keys || !app.search_input.is_empty() { 44.0 } else { 14.0 };
    let inner = Rect::from_min_max(pos2(rect.left() + 36.0, rect.top()), pos2(rect.right() - end, rect.bottom()));
    let before = app.search_input.clone();
    let hint = if rect.width() > 230.0 { "Search songs, artists, albums" } else { "Search" };
    let response = widgets::typed(ui, inner, id, &mut app.search_input, hint, false);
    if app.focus_search {
        app.focus_search = false;
        response.request_focus();
        // What is there is typed over.
        select(ui, id, CCursorRange::select_all_str(&app.search_input));
        app.recent.show();
    }
    if response.gained_focus() && !std::mem::take(&mut app.recent.quiet) || response.clicked() {
        app.recent.show();
    }

    // Shortcut hint, or a clear button.
    let end = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(20.0, 20.0));
    if keys {
        let hint = if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl K" };
        ui.painter()
            .text(pos2(rect.right() - 14.0, rect.center().y), Align2::RIGHT_CENTER, hint, theme::body(10.5), theme::TEXT_FAINT);
    } else if !app.search_input.is_empty() {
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
        ui.data_mut(|d| d.insert_temp(due_id, Instant::now() + DELAY));
        ui.ctx().request_repaint_after(DELAY);
        // The list is for a field nothing has been typed into yet.
        app.recent.open = app.search_input.is_empty();
        app.recent.picked = None;
        if app.search_input.is_empty() {
            app.recent.half = None;
        }
    }
    let entered = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    let mut chosen = None;
    if entered && app.recent.open {
        chosen = app.recent.picked.and_then(|k| app.config.recent_searches.get(k)).cloned();
    }
    if app.recent.open {
        let (pick, over) = list(app, ui, rect, id);
        chosen = chosen.or(pick);
        // Down for as long as the field is typed into, or a row is being clicked.
        let held = ui.input(|i| (i.pointer.any_down() || i.pointer.any_released()) && i.pointer.press_origin().or(i.pointer.interact_pos()).is_some_and(|p| over.contains(p)));
        let escaped = ui.input(|i| i.key_pressed(Key::Escape));
        if escaped || !held && !ui.memory(|m| m.has_focus(id)) {
            app.recent.open = false;
        }
    }
    let due: Option<Instant> = ui.data(|d| d.get_temp(due_id));
    if let Some(query) = chosen {
        ui.data_mut(|d| d.remove::<Instant>(due_id));
        app.recent.open = false;
        app.search_input = query;
        let end = CCursor::new(app.search_input.chars().count());
        select(ui, id, CCursorRange::one(end));
        search(app);
        if entered {
            app.recent.quiet = true;
            response.request_focus();
        }
    } else if entered || due.is_some_and(|at| Instant::now() >= at) {
        ui.data_mut(|d| d.remove::<Instant>(due_id));
        search(app);
        if entered {
            app.recent.open = false;
            app.recent.quiet = true;
            response.request_focus();
        }
    } else if let Some(at) = due {
        ui.ctx().request_repaint_after(at.saturating_duration_since(Instant::now()));
    }
    if focused && ui.input(|i| i.key_pressed(Key::Escape)) {
        ui.memory_mut(|m| m.surrender_focus(id));
    }
}

fn select(ui: &Ui, field: Id, range: CCursorRange) {
    if let Some(mut state) = TextEdit::load_state(ui.ctx(), field) {
        state.cursor.set_char_range(Some(range));
        state.store(ui.ctx(), field);
    }
}

/// Searches for what is in the field.
fn search(app: &mut App) {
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
}

impl Recent {
    fn show(&mut self) {
        self.open = true;
        self.picked = None;
    }
}

/// Remembers the search that is up once it has stayed for a while, or has led somewhere.
fn follow(app: &mut App, ui: &Ui) {
    let up = match &app.route {
        Route::Search(query) => Some(query.trim()),
        _ => None,
    };
    if app.recent.up.as_ref().map(|(query, _)| query.as_str()) != up {
        let up = up.map(|query| (query.to_string(), Instant::now()));
        let before = std::mem::replace(&mut app.recent.up, up);
        if app.recent.up.is_none() {
            // Something it found was opened.
            if let Some((query, _)) = before.filter(|(_, since)| since.elapsed() > DELAY) {
                remember(app, &query);
            }
            app.recent.half = None;
        }
    }
    let Some((query, since)) = &app.recent.up else { return };
    if app.config.recent_searches.first().is_some_and(|newest| newest == query) {
        return;
    }
    let left = SETTLED.saturating_sub(since.elapsed());
    if left.is_zero() {
        let query = query.clone();
        remember(app, &query);
    } else {
        ui.ctx().request_repaint_after(left);
    }
}

/// Puts a search on top of the list, if it found anything.
fn remember(app: &mut App, query: &str) {
    if !matches!(app.lib.searches.get(query), Some(Load::Ready(found)) if !found.is_empty()) {
        return;
    }
    let half = app.recent.half.replace(query.to_string());
    app.config.remember_search(query, half.as_deref());
    app.save_soon();
}

fn forget(app: &mut App, k: usize) {
    app.config.recent_searches.remove(k);
    app.recent.picked = None;
    app.save_soon();
}

/// The recent searches, under the field. Returns the one that was clicked, and the room they
/// take.
fn list(app: &mut App, ui: &mut Ui, field: Rect, id: Id) -> (Option<String>, Rect) {
    const ROW: f32 = 36.0;
    const HEAD: f32 = 30.0;
    if app.config.recent_searches.is_empty() {
        return (None, Rect::NOTHING);
    }
    let screen = ui.ctx().content_rect();
    // As wide as the field, or as the words need where the window is narrow.
    let width = field.width().max(300.0).min(screen.width() - 24.0);
    let left = (field.center().x - width * 0.5).clamp(screen.left() + 12.0, screen.right() - 12.0 - width);
    let mut chosen = None;
    let mut gone = None;
    let mut all = false;
    let area = Area::new(Id::unique("recent-searches")).order(Order::Foreground).fixed_pos(pos2(left, field.bottom() + 7.0));
    let shown = area.show(ui.ctx(), |ui| {
        Frame::popup(ui.style()).inner_margin(7.0).show(ui, |ui| {
            ui.set_width(width - 16.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let (head, _) = ui.allocate_exact_size(vec2(width - 16.0, HEAD), Sense::hover());
            ui.painter()
                .text(pos2(head.left() + 11.0, head.center().y - 1.0), Align2::LEFT_CENTER, "Recent searches", theme::semibold(12.0), theme::TEXT_DIM);
            let text = ui.painter().layout_no_wrap("Clear all".into(), theme::medium(12.0), theme::TEXT_FAINT);
            let clear = Rect::from_min_max(pos2(head.right() - text.size().x - 20.0, head.top() + 2.0), pos2(head.right(), head.bottom() - 4.0));
            let response = ui.interact(clear, ui.scope_id().with("clear"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let color = if response.hovered() { theme::TEXT } else { theme::TEXT_FAINT };
            ui.painter().galley_with_override_text_color(clear.center() - text.size() * 0.5, text, color);
            all = response.clicked();

            if ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                app.recent.picked = None;
            }
            for (k, query) in app.config.recent_searches.iter().take(SHOWN).enumerate() {
                let (row, response) = ui.allocate_exact_size(vec2(width - 16.0, ROW), Sense::click());
                let response = response.on_hover_cursor(CursorIcon::PointingHand);
                let cross = Rect::from_center_size(pos2(row.right() - 19.0, row.center().y), vec2(24.0, 24.0));
                let remove = ui.interact(cross, response.id.with("remove"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                let lit = app.recent.picked == Some(k) || app.recent.picked.is_none() && (response.hovered() || remove.hovered());
                if lit {
                    ui.painter().rect_filled(row, CornerRadius::same(6), theme::SURFACE_TOP);
                    widgets::paint_icon_button(ui, cross, &remove, Icon::Close, None, true);
                }
                let icon = Rect::from_center_size(pos2(row.left() + 18.0, row.center().y), vec2(15.0, 15.0));
                icons::paint(ui.painter(), icon, Icon::Clock, theme::TEXT_FAINT);
                let color = if lit { theme::TEXT } else { theme::mix(theme::TEXT_DIM, theme::TEXT, 0.6) };
                widgets::text_clipped(ui, pos2(row.left() + 36.0, row.center().y - 8.5), query, theme::body(13.5), color, row.width() - 36.0 - 40.0);
                if remove.clicked() {
                    gone = Some(k);
                } else if response.clicked() {
                    chosen = Some(query.clone());
                }
            }
        });
    });
    if let Some(k) = gone {
        forget(app, k);
        // Still choosing.
        ui.memory_mut(|m| m.request_focus(id));
    }
    if all {
        app.config.recent_searches.clear();
        app.recent.open = false;
        app.save_soon();
        ui.memory_mut(|m| m.request_focus(id));
        app.recent.quiet = true;
    }
    (chosen, shown.response.rect)
}
