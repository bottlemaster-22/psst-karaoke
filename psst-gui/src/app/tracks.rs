//! The song list every page uses: only the visible rows are drawn, so a 5,000-song playlist
//! costs the same as a ten-song album.

use std::{collections::BTreeSet, sync::Arc};

use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Rect, Sense, Stroke, Ui};

use super::{playback::Origin, widgets, App, Route};
use crate::{
    data::Track,
    icons::{self, Icon},
    theme,
};

/// Which rows of which list are selected: one list at a time, on a page with several.
#[derive(Default)]
pub struct Selection {
    list: u64,
    rows: BTreeSet<usize>,
    anchor: Option<usize>,
    /// The pass being drawn, and the last one its list was in.
    pass: u64,
    seen: u64,
}

impl Selection {
    pub fn clear(&mut self) {
        self.rows.clear();
        self.anchor = None;
    }

    /// `list` is being drawn in `pass`. A selection whose own list has left the page goes too.
    fn draw(&mut self, list: u64, pass: u64) {
        self.pass = pass;
        if self.list == list {
            self.seen = pass;
        } else if self.seen + 1 < pass {
            self.clear();
        }
    }

    fn has(&self, list: u64, row: usize) -> bool {
        self.list == list && self.rows.contains(&row)
    }

    /// Moves to `list`, where nothing is chosen yet, unless it is there already.
    fn enter(&mut self, list: u64) {
        if self.list != list {
            self.clear();
            self.list = list;
            self.seen = self.pass;
        }
    }

    /// Whether a key for a selection means `list`: the one chosen in, or any while none is.
    fn listens(&self, list: u64) -> bool {
        self.list == list || self.rows.is_empty()
    }

    fn all(&mut self, list: u64, n: usize) {
        self.enter(list);
        self.rows = (0..n).collect();
    }

    fn click(&mut self, list: u64, i: usize, mods: egui::Modifiers) {
        self.enter(list);
        if mods.shift {
            let anchor = self.anchor.unwrap_or(i);
            if !mods.command {
                self.rows.clear();
            }
            self.rows.extend(anchor.min(i)..=anchor.max(i));
            return;
        }
        if !mods.command {
            self.rows.clear();
        }
        if !self.rows.remove(&i) {
            self.rows.insert(i);
        }
        self.anchor = Some(i);
    }
}

/// What playing a row does when it does not start its list: on the queue page it moves
/// within what plays.
#[derive(Clone, Copy)]
pub enum Jump {
    /// To the player's own list, whose songs from this one on are shown.
    List(usize),
    /// To one of the songs that were added.
    Added,
    /// To the start of the song that plays.
    Start,
}

#[derive(Clone, Copy)]
pub struct Columns {
    pub album: bool,
    pub cover: bool,
    /// Track numbers from the album rather than positions in the list.
    pub track_numbers: bool,
    pub jump: Option<Jump>,
    /// The line that names the columns. A page with several lists says it once.
    pub head: bool,
    /// How many songs come before the first one here, on a page that counts on.
    pub after: usize,
}

impl Default for Columns {
    fn default() -> Self {
        Self {
            album: true,
            cover: true,
            track_numbers: false,
            jump: None,
            head: true,
            after: 0,
        }
    }
}

/// The line that names the columns.
fn names(ui: &mut Ui, columns: Columns) {
    let size = vec2(ui.available_width(), 32.0);
    let head = ui.allocate_exact_size(size, Sense::hover()).0;
    let layout = Layout::new(head, columns);
    let faint = theme::TEXT_FAINT;
    let font = theme::medium(11.0);
    ui.painter().text(
        pos2(layout.number.center().x, head.center().y),
        Align2::CENTER_CENTER,
        "#",
        font.clone(),
        faint,
    );
    ui.painter().text(
        pos2(layout.title.left(), head.center().y),
        Align2::LEFT_CENTER,
        "TITLE",
        font.clone(),
        faint,
    );
    if let Some(album) = layout.album {
        ui.painter().text(
            pos2(album.left(), head.center().y),
            Align2::LEFT_CENTER,
            "ALBUM",
            font.clone(),
            faint,
        );
    }
    let clock = Rect::from_center_size(
        pos2(layout.time.right() - 21.0, head.center().y),
        vec2(13.0, 13.0),
    );
    icons::paint(ui.painter(), clock, Icon::Clock, faint);
    ui.painter().line_segment(
        [
            pos2(head.left(), head.bottom() - 0.5),
            pos2(head.right(), head.bottom() - 0.5),
        ],
        Stroke::new(1.0, theme::HAIRLINE),
    );
    ui.add_space(6.0);
}

/// Draws `tracks` from the current cursor down, inside a scroll area.
pub fn table(
    app: &mut App,
    ui: &mut Ui,
    tracks: &Arc<Vec<Arc<Track>>>,
    origin: &Origin,
    columns: Columns,
) {
    let list_key = Arc::as_ptr(tracks) as u64;
    app.select.draw(list_key, ui.ctx().cumulative_pass_nr());
    let columns = Columns {
        cover: columns.cover && app.config.show_track_covers,
        ..columns
    };
    let row_h = if app.config.compact_rows { 42.0 } else { 62.0 };
    let width = ui.available_width();
    // Inside a scroll area the clip rect is the part on screen.
    let visible = ui.clip_rect();

    if columns.head {
        names(ui, columns);
    }

    // Room for every row; only the visible ones are drawn.
    let n = tracks.len();
    let body = ui
        .allocate_exact_size(vec2(width, row_h * n as f32), Sense::hover())
        .0;
    let first = (((visible.top() - body.top()) / row_h).floor().max(0.0)) as usize;
    let last = ((((visible.bottom() - body.top()) / row_h).ceil()).max(0.0) as usize).min(n);

    let mut play_at = None;
    for i in first..last {
        let track = &tracks[i];
        let rect = Rect::from_min_size(
            pos2(body.left(), body.top() + i as f32 * row_h),
            vec2(width, row_h),
        );
        let response = ui.interact(rect, Id::unique(("row", list_key, i)), Sense::click());
        let selected = app.select.has(list_key, i);
        let current = app.player.is_current(&track.id);
        let hovered = response.hovered() || response.context_menu_opened();
        let unavailable = track.is_unavailable() || track.is_local;

        // The song that plays stands on a band of its colour; glass over it when chosen.
        let band = CornerRadius::same(10);
        let painter = ui.painter();
        if current {
            painter.rect_filled(rect, band, app.accent.gamma_multiply(0.17));
        }
        if selected {
            painter.rect_filled(rect, band, theme::SURFACE_HI);
        } else if hovered {
            painter.rect_filled(rect, band, Color32::from_white_alpha(11));
        }

        // Number, or a play button on hover, or bars for the current song.
        let row = Layout::new(rect, columns);
        let number_rect = Rect::from_center_size(row.number.center(), vec2(26.0, 26.0));
        if hovered && !unavailable {
            let icon = if current && app.player.is_playing() {
                Icon::Pause
            } else {
                Icon::Play
            };
            icons::paint(ui.painter(), number_rect.shrink(6.0), icon, theme::TEXT);
        } else if current {
            bars(
                ui,
                number_rect.center(),
                app.accent,
                app.player.is_playing(),
            );
        } else {
            let number = if columns.track_numbers {
                track.track_number
            } else {
                columns.after + i + 1
            };
            widgets::poster_text(
                ui.painter(),
                number_rect.center(),
                egui::Align::Center,
                &number.to_string(),
                if row_h > 50.0 { 23.0 } else { 19.0 },
                theme::TEXT_DIM,
            );
        }
        let number_hit = ui.interact(
            number_rect,
            Id::unique(("num", list_key, i)),
            Sense::click(),
        );

        // Cover, title and artists.
        let mut text_left = row.title.left();
        if columns.cover {
            let size = row_h - if row_h > 50.0 { 16.0 } else { 12.0 };
            let cover = Rect::from_min_size(
                pos2(row.title.left(), rect.center().y - size * 0.5),
                vec2(size, size),
            );
            let url = track
                .album
                .as_ref()
                .and_then(|a| a.image(64.0, 64.0))
                .map(|i| i.url.to_string());
            widgets::paint_cover(app, ui, cover, url.as_deref(), if size > 40.0 { 7.0 } else { 4.0 });
            text_left = cover.right() + 14.0;
        }
        let text_w = (row.title.right() - text_left - 8.0).max(20.0);
        let title_color = if unavailable {
            theme::TEXT_FAINT
        } else if current {
            app.accent
        } else {
            theme::TEXT
        };
        let compact = app.config.compact_rows;
        let title_y = if compact {
            rect.center().y - 8.0
        } else {
            rect.center().y - 19.0
        };
        let mut title_x = text_left;
        if track.explicit {
            let e = Rect::from_min_size(pos2(text_left, title_y + 2.0), vec2(14.0, 14.0));
            ui.painter()
                .rect_filled(e, CornerRadius::same(3), theme::SURFACE_TOP);
            ui.painter().text(
                e.center(),
                Align2::CENTER_CENTER,
                "E",
                theme::semibold(9.0),
                theme::TEXT_DIM,
            );
            title_x += 19.0;
        }
        widgets::text_clipped(
            ui,
            pos2(title_x, title_y),
            &track.name,
            theme::semibold(14.0),
            title_color,
            text_w - (title_x - text_left),
        );
        if !compact {
            let mut x = text_left;
            let y = rect.center().y + 3.0;
            if app.dynamic.has(&track.id) {
                let mark = Rect::from_min_size(pos2(x, y + 1.0), vec2(12.0, 12.0));
                icons::paint(ui.painter(), mark, Icon::Sparkle, app.accent);
                x += 17.0;
            }
            let artists = track.artist_names();
            let r = widgets::text_clipped(
                ui,
                pos2(x, y),
                &artists,
                theme::body(12.5),
                theme::TEXT_DIM,
                text_left + text_w - x,
            );
            // The first artist is a link.
            if track.artists.len() == 1 || hovered {
                let hit = ui.interact(r, Id::unique(("artist", list_key, i)), Sense::click());
                if hit.hovered() {
                    ui.painter().line_segment(
                        [pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())],
                        Stroke::new(1.0, theme::TEXT_DIM),
                    );
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if hit.clicked() {
                    if let Some(artist) = track.artists.front().cloned() {
                        app.navigate(Route::Artist(artist));
                        return;
                    }
                }
            }
        }

        // Album.
        if let (Some(album_rect), Some(album)) = (row.album, track.album.as_ref()) {
            let r = widgets::text_clipped(
                ui,
                pos2(album_rect.left(), rect.center().y - 8.0),
                &album.name,
                theme::body(12.5),
                theme::TEXT_DIM,
                album_rect.width() - 12.0,
            );
            let hit = ui.interact(r, Id::unique(("album", list_key, i)), Sense::click());
            if hit.hovered() {
                ui.painter().line_segment(
                    [pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())],
                    Stroke::new(1.0, theme::TEXT_DIM),
                );
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if hit.clicked() {
                app.navigate(Route::Album(album.clone()));
                return;
            }
        }

        // Like and duration.
        let liked = app.lib.is_liked(&track.id);
        let heart = Rect::from_center_size(
            pos2(row.time.left() + 14.0, rect.center().y),
            vec2(30.0, 30.0),
        );
        if liked || hovered {
            let hit = ui.interact(heart, Id::unique(("heart", list_key, i)), Sense::click());
            widgets::paint_heart(ui, heart, &hit, liked, app.accent);
            if hit.clicked() {
                app.lib.toggle_like(std::slice::from_ref(track), &app.jobs);
            }
        }
        ui.painter().text(
            pos2(row.time.right() - 14.0, rect.center().y),
            Align2::RIGHT_CENTER,
            widgets::duration(track.duration),
            theme::body(12.5),
            theme::TEXT_DIM,
        );

        // Selection and playing.
        if number_hit.clicked() && !unavailable {
            if current {
                app.player.toggle(&app.config);
            } else {
                play_at = Some(i);
            }
        } else if response.double_clicked() && !unavailable {
            play_at = Some(i);
        } else if response.clicked() {
            let mods = ui.input(|input| input.modifiers);
            app.select.click(list_key, i, mods);
        }
        if response.secondary_clicked() && !app.select.has(list_key, i) {
            app.select.click(list_key, i, egui::Modifiers::NONE);
        }
        response.context_menu(|ui| {
            context_menu(app, ui, tracks, i, origin, columns.jump);
        });
    }

    // Keyboard: Ctrl+A selects all, Enter plays the selection's first row.
    if !ui.ctx().egui_wants_keyboard_input() {
        let (all, enter, esc) = ui.input(|i| {
            (
                i.modifiers.command && i.key_pressed(egui::Key::A),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if all && app.select.listens(list_key) {
            app.select.all(list_key, n);
        }
        if enter && app.select.list == list_key {
            if let Some(&i) = app.select.rows.iter().next() {
                play_at = Some(i);
            }
        }
        if esc && !app.menu {
            app.select.clear();
        }
    }

    if let Some(i) = play_at {
        play_row(app, tracks, i, origin, columns.jump);
    }
}

fn play_row(
    app: &mut App,
    tracks: &Arc<Vec<Arc<Track>>>,
    i: usize,
    origin: &Origin,
    jump: Option<Jump>,
) {
    match jump {
        Some(Jump::List(from)) => app.player.jump_to(from + i, &app.config),
        Some(Jump::Added) => app.player.jump_to_added(i, &app.config),
        Some(Jump::Start) => app.player.start_over(&app.config),
        None => app
            .player
            .play(tracks.as_ref().clone(), i, origin.clone(), &app.config),
    }
}

/// What a right click offers, for the selection when the row is part of it.
pub fn context_menu(
    app: &mut App,
    ui: &mut Ui,
    tracks: &Arc<Vec<Arc<Track>>>,
    i: usize,
    origin: &Origin,
    jump: Option<Jump>,
) {
    let selected = app.select.has(Arc::as_ptr(tracks) as u64, i);
    let chosen: Vec<Arc<Track>> = if selected && app.select.rows.len() > 1 {
        app.select
            .rows
            .iter()
            .filter_map(|&r| tracks.get(r).cloned())
            .collect()
    } else {
        vec![tracks[i].clone()]
    };
    let many = chosen.len() > 1;
    ui.set_width(MENU);

    if menu_item(ui, Icon::Play, if many { "Play selected" } else { "Play" }) {
        if many {
            app.player
                .play(chosen.clone(), 0, Origin::None, &app.config);
        } else {
            play_row(app, tracks, i, origin, jump);
        }
        ui.close();
    }
    song_items(app, ui, &chosen, origin);
}

/// What a right click offers on a song that stands by itself, as the one that plays does.
pub fn song_menu(app: &mut App, ui: &mut Ui, track: &Arc<Track>) {
    ui.set_width(MENU);
    song_items(app, ui, std::slice::from_ref(track), &Origin::None);
}

/// All that can be done with songs but play them.
fn song_items(app: &mut App, ui: &mut Ui, chosen: &[Arc<Track>], origin: &Origin) {
    let Some(track) = chosen.first() else {
        return;
    };
    let many = chosen.len() > 1;
    if menu_item(ui, Icon::Queue, "Add to queue") {
        let count = chosen.len();
        app.player.add_to_queue(chosen.to_vec());
        app.toast(if count == 1 {
            "Added to queue".to_string()
        } else {
            format!("Added {count} songs to queue")
        });
        ui.close();
    }
    add_to_playlist(app, ui, chosen);
    if let Origin::Playlist(link) = origin {
        let editable = app
            .lib
            .find_playlist(&link.id)
            .is_some_and(|p| app.lib.can_edit(&p));
        if editable && menu_item(ui, Icon::Trash, "Remove from this playlist") {
            app.lib.remove_from_playlist(link, chosen, &app.jobs);
            ui.close();
        }
    }
    if !many && menu_item(ui, Icon::Radio, "Start song radio") {
        app.start_radio(track.clone());
        ui.close();
    }
    ui.separator();
    let unprocessed: Vec<Arc<Track>> = chosen
        .iter()
        .filter(|t| !app.dynamic.has(&t.id))
        .cloned()
        .collect();
    let label = if unprocessed.is_empty() {
        if many {
            "Reprocess for Dynamic Lyrics".to_string()
        } else {
            "Reprocess Dynamic Lyrics".to_string()
        }
    } else if unprocessed.len() == 1 {
        "Process for Dynamic Lyrics".to_string()
    } else {
        format!("Process {} songs for Dynamic Lyrics", unprocessed.len())
    };
    if menu_item(ui, Icon::Sparkle, &label) {
        let list = if unprocessed.is_empty() {
            chosen.to_vec()
        } else {
            unprocessed
        };
        let count = list.len();
        app.dynamic.enqueue_forced(list, &app.jobs, &app.config);
        app.toast(if count == 1 {
            "Processing for Dynamic Lyrics".to_string()
        } else {
            format!("Processing {count} songs for Dynamic Lyrics")
        });
        ui.close();
    }
    if chosen.iter().any(|t| app.dynamic.has(&t.id))
        && menu_item(ui, Icon::Trash, "Remove Dynamic Lyrics")
    {
        for t in chosen {
            app.dynamic.remove(&t.id, &app.jobs);
            app.lyrics.film_removed(&t.id.0.to_base62());
        }
        ui.close();
    }
    ui.separator();
    let all_liked = chosen.iter().all(|t| app.lib.is_liked(&t.id));
    let like_label = if all_liked {
        "Remove from Liked Songs"
    } else {
        "Save to Liked Songs"
    };
    if menu_item(
        ui,
        if all_liked {
            Icon::HeartFilled
        } else {
            Icon::Heart
        },
        like_label,
    ) {
        app.lib.toggle_like(chosen, &app.jobs);
        ui.close();
    }
    if !many {
        if let Some(album) = track.album.clone() {
            if menu_item(ui, Icon::Disc, "Go to album") {
                app.navigate(Route::Album(album));
                ui.close();
            }
        }
        for artist in track.artists.iter().take(3) {
            if menu_item(ui, Icon::User, &format!("Go to {}", artist.name)) {
                app.navigate(Route::Artist(artist.clone()));
                ui.close();
            }
        }
        ui.separator();
        if menu_item(ui, Icon::Link, "Copy song link") {
            ui.ctx().copy_text(track.url());
            app.toast("Link copied");
            ui.close();
        }
    }
}

/// How wide menus are: enough for the longest thing they offer.
pub const MENU: f32 = 268.0;

pub fn menu_item(ui: &mut Ui, icon: Icon, label: &str) -> bool {
    menu_row(ui, Some(icon), label, false)
        .0
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}

/// One row of a menu: an icon, a label, and an arrow when it opens a submenu. Also returns
/// the slot of its highlight, so a submenu row can stay lit while its submenu is open.
fn menu_row(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    submenu: bool,
) -> (egui::Response, egui::layers::ShapeIdx) {
    let width = ui.available_width().max(200.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let highlight = ui.painter().add(egui::Shape::Noop);
    if response.hovered() {
        light(ui, highlight, rect);
    }
    let text_x = match icon {
        Some(icon) => {
            let icon_rect =
                Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(15.0, 15.0));
            icons::paint(ui.painter(), icon_rect, icon, theme::TEXT_DIM);
            rect.left() + 36.0
        }
        None => rect.left() + 12.0,
    };
    let room = rect.right() - text_x - if submenu { 30.0 } else { 10.0 };
    widgets::text_clipped(
        ui,
        pos2(text_x, rect.center().y - 8.0),
        label,
        theme::body(13.0),
        theme::TEXT,
        room,
    );
    if submenu {
        let arrow =
            Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(12.0, 12.0));
        icons::paint(ui.painter(), arrow, Icon::ChevronRight, theme::TEXT_FAINT);
    }
    (response, highlight)
}

fn light(ui: &Ui, slot: egui::layers::ShapeIdx, rect: Rect) {
    ui.painter().set(
        slot,
        egui::epaint::RectShape::filled(rect, CornerRadius::same(5), theme::SURFACE_TOP),
    );
}

/// "Add to playlist", opening a list of the playlists you can change.
fn add_to_playlist(app: &mut App, ui: &mut Ui, chosen: &[Arc<Track>]) {
    let (row, highlight) = menu_row(ui, Some(Icon::Plus), "Add to playlist", true);
    let open = egui::containers::menu::SubMenu::new().show(ui, &row, |ui| {
        ui.set_width(MENU);
        let playlists = app.lib.editable_playlists();
        if playlists.is_empty() {
            let text = if app.lib.playlists.is_loading() {
                "Loading your playlists"
            } else {
                "You have no playlists to add to"
            };
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(text)
                    .font(theme::body(12.5))
                    .color(theme::TEXT_DIM),
            );
            ui.add_space(6.0);
            return;
        }
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for playlist in &playlists {
                    if menu_row(ui, None, &playlist.name, false)
                        .0
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        app.lib.add_to_playlist(&playlist.link(), chosen, &app.jobs);
                        ui.close();
                    }
                }
            });
    });
    if open.is_some() {
        light(ui, highlight, row.rect);
    }
}

/// Three little bars for the song that is playing.
fn bars(ui: &Ui, centre: egui::Pos2, color: Color32, moving: bool) {
    // Slow enough to cost nothing, smooth enough to read as motion.
    let t = if moving {
        widgets::ticking(ui, 15.0)
    } else {
        0.0
    };
    for k in 0..3 {
        let phase = if moving {
            ((t * (5.0 + k as f32 * 1.3)) + k as f32 * 1.7).sin() * 0.5 + 0.5
        } else {
            0.35
        };
        let h = 4.0 + 8.0 * phase;
        let x = centre.x + (k as f32 - 1.0) * 4.5;
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(x - 1.5, centre.y + 6.0 - h),
                pos2(x + 1.5, centre.y + 6.0),
            ),
            CornerRadius::same(1),
            color,
        );
    }
}

/// Where each column of a row sits.
struct Layout {
    number: Rect,
    title: Rect,
    album: Option<Rect>,
    time: Rect,
}

impl Layout {
    fn new(rect: Rect, columns: Columns) -> Self {
        let number = Rect::from_min_max(rect.min, pos2(rect.left() + 54.0, rect.bottom()));
        let time = Rect::from_min_max(pos2(rect.right() - 104.0, rect.top()), rect.max);
        let middle = Rect::from_min_max(
            pos2(number.right(), rect.top()),
            pos2(time.left(), rect.bottom()),
        );
        let show_album = columns.album && middle.width() > 520.0;
        if show_album {
            let split = middle.left() + middle.width() * 0.58;
            Self {
                number,
                title: Rect::from_min_max(middle.min, pos2(split, middle.bottom())),
                album: Some(Rect::from_min_max(
                    pos2(split + 12.0, middle.top()),
                    middle.max,
                )),
                time,
            }
        } else {
            Self {
                number,
                title: middle,
                album: None,
                time,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    /// One pass over a page that shows `lists`.
    fn pass(selection: &mut Selection, nr: u64, lists: &[u64]) {
        for &list in lists {
            selection.draw(list, nr);
        }
    }

    #[test]
    fn a_selection_stays_beside_another_list() {
        let mut selection = Selection::default();
        pass(&mut selection, 10, &[1, 2]);
        selection.click(1, 3, Modifiers::NONE);
        selection.draw(2, 10);
        pass(&mut selection, 11, &[1, 2]);
        pass(&mut selection, 12, &[1, 2]);
        assert!(selection.has(1, 3) && !selection.has(2, 3));
        selection.click(1, 5, Modifiers::SHIFT);
        assert!(selection.has(1, 4) && selection.listens(1) && !selection.listens(2));
        // Over to the other list, which comes first to the eye now.
        selection.click(2, 0, Modifiers::COMMAND);
        pass(&mut selection, 13, &[1, 2]);
        assert!(selection.has(2, 0) && !selection.has(1, 4));
        selection.click(2, 0, Modifiers::COMMAND);
        assert!(!selection.has(2, 0));
    }

    #[test]
    fn a_selection_goes_with_its_list() {
        let mut selection = Selection::default();
        pass(&mut selection, 1, &[1]);
        selection.click(1, 0, Modifiers::NONE);
        pass(&mut selection, 2, &[2]);
        pass(&mut selection, 3, &[2]);
        assert!(selection.rows.is_empty());
        // All of the first list there is, when none is chosen in.
        for list in [2, 3] {
            if selection.listens(list) {
                selection.all(list, 4);
            }
        }
        assert!(selection.has(2, 3) && !selection.has(3, 3));
    }
}
