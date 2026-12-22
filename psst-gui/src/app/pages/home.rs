//! Home: what plays, standing up front with what comes next behind it, then pinned things, the
//! songs on repeat, and what Spotify suggests.

use std::{sync::Arc, time::Instant};

use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui,
};
use psst_lyrics::Focus;

use super::{shelf, Card, TOP};
use crate::{
    app::{
        deck::{self, Pose},
        library::{Load, Tracks, SHELVES},
        playback::Origin,
        room, tracks, widgets, App, LibraryTab, Route,
    },
    data::{config::PinKind, AlbumLink, ArtistLink, MixedView, PlaylistLink, Track},
    icons::{self, Icon},
    theme,
};

/// What moves on Home by itself: the sleeves stepping up when a song ends, and the line that
/// is sung giving way to the next.
#[derive(Default)]
pub struct HomeState {
    front: Option<Arc<Track>>,
    /// The sleeve that stood in front before, on its way out.
    left: Option<Arc<Track>>,
    stepped: Option<Instant>,
    line: Option<usize>,
    turned: Option<Instant>,
}

pub fn page(app: &mut App, ui: &mut Ui) {
    match app.barred {
        Some(barred) => super::barred::notice(app, ui, barred),
        None => stage(app, ui),
    }
    quick_grid(app, ui);
    ui.add_space(38.0);

    // With nothing playing the greeting says so, and the notice says more.
    let said = app.barred.is_some() || app.player.now().is_none();
    if let Some(why) = app.lib.trouble().filter(|_| !said) {
        if widgets::failed(ui, why) {
            app.lib.load_all(&app.jobs);
        }
        return;
    }
    if let Some(top) = app.lib.top_tracks.ready().filter(|t| t.len() > 1).cloned() {
        chart(app, ui, &top);
        ui.add_space(34.0);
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
    match local_hour() {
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

// The stage.

/// What a click on a sleeve does.
#[derive(Clone, Copy)]
enum Go {
    Lyrics,
    /// To this place in the player's list.
    Jump(usize),
    /// To one of the songs added.
    Added(usize),
    /// Starts the songs you play most from here.
    Top(usize),
}

/// The most sleeves standing behind the front one.
const BEHIND: usize = 5;

/// The song that plays, as large as it goes, beside its sleeve and the ones that come next.
fn stage(app: &mut App, ui: &mut Ui) {
    let screen = ui.ctx().content_rect();
    let width = ui.available_width();
    let height = ((screen.height() - theme::DOCK) * 0.56).clamp(316.0, 520.0);
    ui.add_space(TOP);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.add_space(30.0);

    let now = app.player.now_track();
    let sleeves = sleeves(app, now.as_ref());
    let size = (height * 0.72).min(width * 0.27).clamp(190.0, 360.0);
    let deck_w = if sleeves.len() > 1 { size * 1.92 } else { size * 1.1 };
    let words = if sleeves.is_empty() {
        rect
    } else {
        Rect::from_min_max(rect.min, pos2(rect.right() - deck_w - 36.0, rect.bottom()))
    };
    // The pointer over a visible part of the page only.
    if !ui.is_rect_visible(rect) {
        app.home.step(&sleeves, false);
        return;
    }
    app.home.step(&sleeves, app.config.animations);
    let eye = pos2(words.right() + 36.0 + size * 0.5, rect.center().y - 8.0);
    stand(app, ui, eye, size, &sleeves);
    match now {
        Some(track) => now_playing(app, ui, words, &track),
        None => welcome(app, ui, words),
    }
}

/// The sleeves on the stage, front first.
fn sleeves(app: &App, now: Option<&Arc<Track>>) -> Vec<(Arc<Track>, Go)> {
    let mut out = Vec::new();
    let Some(now) = now else {
        if let Some(top) = app.lib.top_tracks.ready() {
            out.extend(
                top.iter()
                    .take(BEHIND + 1)
                    .enumerate()
                    .map(|(i, t)| (t.clone(), Go::Top(i))),
            );
        }
        return out;
    };
    out.push((now.clone(), Go::Lyrics));
    let added = app.player.added.iter().enumerate();
    out.extend(added.map(|(i, t)| (t.clone(), Go::Added(i))));
    let next = app.player.index + 1;
    let queue = app.player.queue.iter().enumerate().skip(next);
    out.extend(queue.take(BEHIND).map(|(i, t)| (t.clone(), Go::Jump(i))));
    out.truncate(BEHIND + 1);
    out
}

impl HomeState {
    /// Seconds the sleeves take to step up.
    const STEP: f32 = 0.6;

    /// Notes which sleeve stands in front, and sets them moving when it is another one.
    fn step(&mut self, sleeves: &[(Arc<Track>, Go)], animate: bool) {
        let front = sleeves.first().map(|(track, _)| track.clone());
        if self.front.as_ref().map(|t| t.id) == front.as_ref().map(|t| t.id) {
            return;
        }
        self.left = self.front.take();
        self.front = front;
        self.stepped = (animate && self.left.is_some()).then(Instant::now);
    }

    /// How far the sleeves still have to come, 1..0.
    fn behind(&mut self) -> f32 {
        let Some(since) = self.stepped else { return 0.0 };
        let t = since.elapsed().as_secs_f32() / Self::STEP;
        if t >= 1.0 {
            self.stepped = None;
            self.left = None;
            return 0.0;
        }
        (1.0 - t).powi(4)
    }
}

/// Where the sleeve `d` places from the front stands. Between places while they step up, and
/// before the front one on its way out.
fn place(d: f32, size: f32, fan: f32) -> Pose {
    if d < 0.0 {
        // Off to the left and turning away.
        return Pose {
            x: d * size * 0.9,
            y: 0.0,
            z: -d * 30.0,
            turn: 0.3 + d * 1.1,
            size,
        };
    }
    Pose {
        x: size * 0.4 * d * fan,
        y: 0.0,
        z: size * 0.46 * d,
        turn: 0.3 + 0.24 * d.min(1.0),
        size,
    }
}

/// The sleeves in perspective. Pointed at, one turns to face you and comes forward; clicked,
/// its song plays.
fn stand(
    app: &mut App,
    ui: &mut Ui,
    eye: Pos2,
    size: f32,
    sleeves: &[(Arc<Track>, Go)],
) {
    let behind = app.home.behind();
    // They fan out as the page opens.
    let opened = (app.page.age() / 0.8).min(1.0);
    let fan = 0.35 + 0.65 * (1.0 - (1.0 - opened).powi(4));
    if behind > 0.0 || opened < 1.0 {
        ui.ctx().request_repaint();
    }

    let mut chosen = None;
    let mut pointed = None;
    let mut stood: Vec<(Pose, Arc<Track>, f32, f32)> = Vec::new();
    for (i, (track, go)) in sleeves.iter().enumerate().rev() {
        let d = i as f32 + behind;
        let mut pose = place(d, size, fan);
        let id = Id::unique(("sleeve", i));
        let response = ui
            .interact(pose.bounds(eye), id, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let hover = ui
            .ctx()
            .animate_bool_with_time(id.with("h"), response.hovered(), 0.2);
        let lift = hover * hover * (3.0 - 2.0 * hover);
        pose.turn *= 1.0 - 0.75 * lift;
        pose.z -= size * 0.16 * lift;
        pose.y -= size * if i == 0 { 0.012 } else { 0.05 } * lift;
        if response.hovered() {
            pointed = Some(i);
        }
        if response.clicked() {
            chosen = Some(*go);
        }
        stood.push((pose, track.clone(), d, lift));
    }
    if let Some(left) = app.home.left.clone().filter(|_| behind > 0.0) {
        stood.push((place(behind - 1.0, size, fan), left, behind - 1.0, 0.0));
    }

    if let Some((pose, ..)) = stood.iter().rev().find(|s| s.2 >= 0.0) {
        // The front sleeve's colour on the wall behind it.
        let glow = pose.bounds(eye).shrink(size * 0.06);
        ui.painter()
            .add(widgets::halo(glow, 20.0, 120, 26, app.accent.gamma_multiply(0.42)));
    }
    let px = size * 1.05;
    for (pose, track, d, lift) in &stood {
        let there = (1.0 + d.min(0.0)).clamp(0.0, 1.0) * (BEHIND as f32 + 1.0 - d).clamp(0.0, 1.0);
        let url = track.album.as_ref().and_then(|a| a.image(300.0, 300.0));
        let url = url.map(|i| i.url.to_string());
        let ppp = ui.ctx().pixels_per_point();
        let texture = url.and_then(|url| app.images.get(&app.jobs, &url, px * ppp));
        let light = (1.0 - 0.125 * d.max(0.0) + 0.3 * lift).clamp(0.0, 1.0);
        let tone = Color32::from_gray((255.0 * light) as u8);
        let painter = ui.painter();
        let shadow = Color32::from_black_alpha((120.0 * there) as u8);
        painter.add(deck::shade(eye, pose, size * 0.13, vec2(size * 0.03, size * 0.05), shadow));
        let tint = match &texture {
            Some(_) => tone,
            None => theme::mix(app.look.deep, app.look.panel, light),
        };
        painter.add(deck::sleeve(
            eye,
            pose,
            texture.as_ref(),
            size * 0.035,
            tint.gamma_multiply(there),
        ));
    }

    // What the sleeves behind are.
    if sleeves.len() > 1 && behind == 0.0 {
        let i = pointed.unwrap_or(1).max(1);
        let (track, go) = &sleeves[i];
        let over = match go {
            Go::Top(_) => "On repeat",
            _ if app.player.shuffle => "In the mix",
            _ if i == 1 => "Up next",
            _ => "Coming up",
        };
        let last = place(1.0, size, fan).bounds(eye);
        let left = place(0.0, size, fan).bounds(eye).right() + 14.0;
        let top = last.bottom() + 20.0;
        let room = ui.ctx().content_rect().right() - theme::PAGE_PAD - left;
        widgets::eyebrow(ui, pos2(left, top), over, theme::TEXT_FAINT);
        widgets::text_clipped(
            ui,
            pos2(left, top + 17.0),
            &format!("{}  ·  {}", track.name, track.artist_names()),
            theme::medium(13.0),
            theme::TEXT_DIM,
            room,
        );
    }

    match chosen {
        Some(Go::Lyrics) => app.open_lyrics(),
        Some(Go::Jump(i)) => app.player.jump_to(i, &app.config),
        Some(Go::Added(i)) => app.player.jump_to_added(i, &app.config),
        Some(Go::Top(i)) => {
            if let Some(top) = app.lib.top_tracks.ready().cloned() {
                app.player
                    .play(top.as_ref().clone(), i, Origin::None, &app.config);
            }
        }
        None => {}
    }
}

/// The song's name as large as it goes, its artists, and the line being sung.
fn now_playing(app: &mut App, ui: &mut Ui, rect: Rect, track: &Arc<Track>) {
    let sung = app.lyrics.song().is_some();
    let width = rect.width();
    // Everything but the name, from top to bottom.
    let (over, artists, lyric, buttons) = (30.0, 40.0, if sung { 84.0 } else { 6.0 }, 44.0);
    let room = rect.height() - over - artists - lyric - buttons;
    let name = widgets::Poster::fit(ui, &track.name, vec2(width, room), 3, 40.0..=172.0);
    let total = over + name.height + artists + lyric + buttons;
    let mut y = (rect.center().y - total * 0.5).max(rect.top()).round();
    let left = rect.left();

    let label = if app.player.is_playing() {
        "Now playing"
    } else {
        "Paused"
    };
    widgets::eyebrow(ui, pos2(left, y), label, app.accent);
    y += over;
    name.paint(ui.painter(), pos2(left, y), theme::TEXT);
    let hit = Rect::from_min_size(pos2(left, y), vec2(name.width, name.height));
    let title = ui
        .interact(hit, Id::unique("stage-title"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if title.clicked() {
        if let Some(album) = track.album.clone() {
            app.navigate(Route::Album(album));
            return;
        }
    }
    y += name.height + 18.0;

    let mut x = left;
    let mut open = None;
    for (i, artist) in track.artists.iter().enumerate() {
        if x > left + width - 40.0 {
            break;
        }
        let last = i + 1 == track.artists.len();
        let text = if last { artist.name.to_string() } else { format!("{},", artist.name) };
        let at = pos2(x, y);
        let font = theme::semibold(17.0);
        let r = widgets::text_clipped(ui, at, &text, font, theme::TEXT, left + width - x);
        let response = ui
            .interact(r, Id::unique(("stage-artist", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.hovered() {
            ui.painter()
                .hline(r.x_range(), r.bottom(), Stroke::new(1.0, theme::TEXT));
        }
        if response.clicked() {
            open = Some(artist.clone());
        }
        x = r.right() + 6.0;
    }
    if let Some(artist) = open {
        app.navigate(Route::Artist(artist));
        return;
    }
    y += artists - 18.0 + 6.0;

    if sung {
        sung_line(app, ui, Rect::from_min_size(pos2(left, y), vec2(width, lyric - 18.0)));
    }
    y += lyric;

    let row = Rect::from_min_size(pos2(left, y), vec2(width, buttons));
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row)
            .layout(egui::Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().item_spacing.x = 10.0;
    if widgets::button_with_icon(&mut row, Some(Icon::Lyrics), "Open lyrics", true, app.accent)
        .clicked()
    {
        app.open_lyrics();
    }
    if widgets::button_with_icon(&mut row, Some(Icon::Radio), "Song radio", false, app.accent)
        .on_hover_text("Songs like this one")
        .clicked()
    {
        app.start_radio(track.clone());
    }
}

/// The line being sung, its words lighting up as they are. Drawn again only when a word or
/// the line changes.
fn sung_line(app: &mut App, ui: &mut Ui, rect: Rect) {
    let Some(song) = app.lyrics.song().cloned() else {
        return;
    };
    let t = app.lyrics.song_time(app.player.position());
    // Between lines, the next one waits unlit.
    let line = match song.focus_at(t) {
        Focus::Line(i) => i,
        _ => match song.lines.iter().position(|l| l.start > t) {
            Some(i) => i,
            None => return,
        },
    };
    if app.home.line != Some(line) {
        let turned = app.home.line.is_some() && app.config.animations;
        app.home.line = Some(line);
        app.home.turned = turned.then(Instant::now);
    }
    let mut shown = 1.0;
    if let Some(since) = app.home.turned {
        let k = (since.elapsed().as_secs_f32() / 0.28).min(1.0);
        shown = 1.0 - (1.0 - k).powi(3);
        if k >= 1.0 {
            app.home.turned = None;
        }
        ui.ctx().request_repaint();
    }

    let line = &song.lines[line];
    let mut job = egui::text::LayoutJob {
        wrap: egui::text::TextWrapping {
            max_width: rect.width().min(620.0),
            max_rows: 2,
            ..Default::default()
        },
        ..Default::default()
    };
    let font = theme::semibold(21.0);
    let mut next = f64::INFINITY;
    let mut done = 0;
    for word in &line.words {
        let range = word.range.clone();
        if range.start < done || range.end > line.text.len() {
            continue;
        }
        let lit = word.start <= t;
        if !lit {
            next = next.min(word.start - t);
        }
        let color = if lit { theme::TEXT } else { theme::TEXT_FAINT };
        let mut format = egui::TextFormat::simple(font.clone(), color);
        format.line_height = Some(29.0);
        job.append(&line.text[done..range.end], 0.0, format);
        done = range.end;
    }
    if done < line.text.len() {
        let lit = line.start <= t;
        let color = if lit { theme::TEXT } else { theme::TEXT_FAINT };
        let mut format = egui::TextFormat::simple(font, color);
        format.line_height = Some(29.0);
        job.append(&line.text[done..], 0.0, format);
        if !lit {
            next = next.min(line.start - t);
        }
    }
    next = next.min(if line.end > t { line.end - t } else { 0.2 });
    if app.player.is_playing() && next.is_finite() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(next.max(0.02) + 0.004));
    }
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let at = rect.min + vec2(0.0, ((1.0 - shown) * 14.0).round());
    let painter = ui.painter();
    let mut text = egui::epaint::TextShape::new(at, galley, theme::TEXT);
    text.opacity_factor = shown;
    painter.add(text);
}

/// Nothing has played yet: a greeting, and somewhere to start.
fn welcome(app: &mut App, ui: &mut Ui, rect: Rect) {
    let name = app
        .lib
        .profile
        .ready()
        .map(|p| p.display_name.to_string())
        .filter(|name| !name.is_empty());
    let hello = match &name {
        Some(name) => format!("{}, {name}", greeting()),
        None => greeting().to_string(),
    };
    let liked = app.lib.liked.ready().map_or(0, |l| l.len());
    let (gap, line, buttons) = (22.0, 48.0, 44.0);
    let room = rect.height() - gap - line - buttons;
    let hello = widgets::Poster::fit(ui, &hello, vec2(rect.width(), room), 3, 44.0..=168.0);
    let total = hello.height + gap + line + buttons;
    let mut y = (rect.center().y - total * 0.5).max(rect.top()).round();
    hello.paint(ui.painter(), pos2(rect.left(), y), theme::TEXT);
    y += hello.height + gap;
    let trouble = app.lib.trouble().map(str::to_string);
    let text = match (&trouble, liked) {
        (Some(why), _) => why.clone(),
        (None, 0) => "Search for a song, or pick something below.".to_string(),
        (None, n) => format!("{} liked songs, ready when you are.", widgets::count(n as i64)),
    };
    widgets::text_clipped(
        ui,
        pos2(rect.left(), y),
        &text,
        theme::body(16.0),
        theme::TEXT_DIM,
        rect.width(),
    );
    y += line;
    let row = Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), buttons));
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row)
            .layout(egui::Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().item_spacing.x = 10.0;
    let mut button = |icon, label, first| {
        widgets::button_with_icon(&mut row, Some(icon), label, first, app.accent).clicked()
    };
    let again = trouble.is_some() && button(Icon::Refresh, "Try again", true);
    let play = liked > 0 && button(Icon::Play, "Play liked songs", true);
    let search = button(Icon::Search, "Search", trouble.is_none() && liked == 0);
    if again {
        app.lib.load_all(&app.jobs);
    }
    if play {
        super::play_liked(app);
    }
    if search {
        app.focus_search = true;
    }
}

// The songs on repeat.

/// The songs you play most as a chart: the first one large, the rest in numbered rows.
fn chart(app: &mut App, ui: &mut Ui, top: &Tracks) {
    super::section(ui, "On repeat");
    const ROW: f32 = 64.0;
    const GAP: f32 = 6.0;
    let width = ui.available_width();
    let columns = if width > 1040.0 { 2 } else { 1 };
    let rows = 4usize;
    let height = rows as f32 * ROW + (rows as f32 - 1.0) * GAP;
    let first_w = (width * if columns == 2 { 0.34 } else { 0.42 }).clamp(280.0, 460.0);
    let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    first(app, ui, Rect::from_min_size(area.min, vec2(first_w, height)), top);

    let gap = 28.0;
    let left = area.left() + first_w + gap;
    let col_w = (area.right() - left - gap * (columns as f32 - 1.0)) / columns as f32;
    for (i, track) in top.iter().enumerate().skip(1).take(rows * columns) {
        let (col, row) = ((i - 1) / rows, (i - 1) % rows);
        let rect = Rect::from_min_size(
            pos2(
                left + col as f32 * (col_w + gap),
                area.top() + row as f32 * (ROW + GAP),
            ),
            vec2(col_w, ROW),
        );
        let response = ui
            .interact(rect, Id::unique(("chart", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let hover = ui
            .ctx()
            .animate_bool(response.id.with("h"), response.hovered());
        let current = app.player.is_current(&track.id);
        if hover > 0.0 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(12),
                theme::fade(theme::SURFACE_HI, hover),
            );
        }
        let number = pos2(rect.left() + 34.0, rect.center().y);
        if hover > 0.5 {
            let icon = if current && app.player.is_playing() { Icon::Pause } else { Icon::Play };
            let rect = Rect::from_center_size(number, vec2(20.0, 20.0));
            icons::paint(ui.painter(), rect, icon, theme::TEXT);
        } else {
            let color = if current { app.accent } else { theme::TEXT_DIM };
            let text = (i + 1).to_string();
            widgets::poster_text(ui.painter(), number, Align::Center, &text, 46.0, color);
        }
        let cover = Rect::from_center_size(
            pos2(rect.left() + 68.0 + 24.0, rect.center().y),
            vec2(48.0, 48.0),
        );
        widgets::paint_cover(app, ui, cover, cover_of(track).as_deref(), 7.0);
        let x = cover.right() + 14.0;
        let room = rect.right() - x - 12.0;
        let title = if current { app.accent } else { theme::TEXT };
        let y = rect.center().y;
        widgets::text_clipped(ui, pos2(x, y - 19.0), &track.name, theme::semibold(14.0), title, room);
        widgets::text_clipped(
            ui,
            pos2(x, y + 2.0),
            &track.artist_names(),
            theme::body(12.5),
            theme::TEXT_DIM,
            room,
        );
        press(app, &response, top, i);
    }
}

/// Number one, on a panel in its own colours.
fn first(app: &mut App, ui: &mut Ui, rect: Rect, top: &Tracks) {
    let track = &top[0];
    let response = ui
        .interact(rect, Id::unique("chart-first"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let url = cover_of(track);
    let look = url
        .as_deref()
        .and_then(|url| app.images.impression(url))
        .map_or(app.look, |i| i.look);
    let light = 0.03 * hover;
    ui.painter().add(super::blend_rounded(
        rect,
        16.0,
        room::shade(look.accent, 0.5 + light, 0.85),
        room::shade(look.second, 0.27 + light, 0.7),
    ));
    let clipped = ui.painter().with_clip_rect(rect);
    widgets::poster_text(
        &clipped,
        pos2(rect.right() - 22.0, rect.top() + 104.0),
        Align::Max,
        "1",
        270.0,
        Color32::from_white_alpha(58),
    );
    let side = (rect.height() * 0.52).round();
    let cover = Rect::from_min_size(rect.min + vec2(20.0, 20.0), vec2(side, side));
    ui.painter()
        .add(widgets::halo(cover, 10.0, 26, 8, Color32::from_black_alpha(110)));
    widgets::paint_cover(app, ui, cover, url.as_deref(), 10.0);

    let room = rect.width() - 40.0;
    let foot = rect.bottom() - 20.0;
    widgets::text_clipped(
        ui,
        pos2(rect.left() + 20.0, foot - 17.0),
        &track.artist_names(),
        theme::medium(13.5),
        theme::fade(theme::TEXT, 0.8),
        room - 60.0,
    );
    let space = vec2(room, foot - 28.0 - cover.bottom() - 16.0);
    let name = widgets::Poster::fit(ui, &track.name, space, 1, 28.0..=64.0);
    name.paint(
        ui.painter(),
        pos2(rect.left() + 20.0, foot - 28.0 - name.height),
        theme::TEXT,
    );
    if hover > 0.0 {
        let playing = app.player.is_current(&track.id) && app.player.is_playing();
        let centre = pos2(rect.right() - 44.0, rect.bottom() - 44.0 + 8.0 * (1.0 - hover));
        widgets::play_disc(ui, centre, 48.0, playing, theme::TEXT, hover);
    }
    press(app, &response, top, 0);
}

fn press(app: &mut App, response: &egui::Response, top: &Tracks, i: usize) {
    if response.clicked() {
        if app.player.is_current(&top[i].id) {
            app.player.toggle(&app.config);
        } else {
            app.player
                .play(top.as_ref().clone(), i, Origin::None, &app.config);
        }
    }
    response.context_menu(|ui| {
        tracks::context_menu(app, ui, top, i, &Origin::None, None);
    });
}

fn cover_of(track: &Track) -> Option<String> {
    let album = track.album.as_ref()?;
    Some(album.image(300.0, 300.0)?.url.to_string())
}

// What Spotify suggests.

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
            route,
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
            route,
        });
    }
    for artist in view.artists.iter() {
        let route = Route::Artist(artist.link());
        cards.push(Card {
            title: artist.name.to_string(),
            subtitle: "Artist".into(),
            image: artist.image(300.0, 300.0).map(|i| i.url.to_string()),
            round: true,
            route,
        });
    }
    cards
}

// Pinned things.

struct Tile {
    name: String,
    image: Option<String>,
    route: Route,
    liked: bool,
    round: bool,
}

/// Liked Songs and the pins, each tile in the colour of its own cover.
fn quick_grid(app: &mut App, ui: &mut Ui) {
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
    let columns = if width > 1080.0 {
        4
    } else if width > 760.0 {
        3
    } else {
        2
    };
    let tile_w = (width - gap * (columns as f32 - 1.0)) / columns as f32;
    let tile_h = 72.0;
    let hint = app.config.pinned.len() < 3;
    let count = tiles.len() + usize::from(hint);
    let rows = count.div_ceil(columns);
    let (area, _) = ui.allocate_exact_size(
        vec2(width, rows as f32 * tile_h + (rows as f32 - 1.0) * gap),
        Sense::hover(),
    );
    let at = |i: usize| {
        let (row, col) = (i / columns, i % columns);
        Rect::from_min_size(
            pos2(
                area.left() + col as f32 * (tile_w + gap),
                area.top() + row as f32 * (tile_h + gap),
            ),
            vec2(tile_w, tile_h),
        )
    };
    let mut unpin = None;
    for (i, shown) in tiles.iter().enumerate() {
        let response = tile(app, ui, at(i), i, shown);
        let Some(response) = response else { return };
        if !shown.liked {
            response.context_menu(|ui| {
                ui.set_width(200.0);
                if tracks::menu_item(ui, Icon::Pin, "Unpin from Home") {
                    unpin = Some(i - 1);
                    ui.close();
                }
            });
        }
    }
    if hint {
        let rect = at(tiles.len());
        let response = ui
            .interact(rect, Id::unique("quick-hint"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let color = if response.hovered() {
            theme::TEXT
        } else {
            theme::TEXT_DIM
        };
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(12),
            Stroke::new(1.0, theme::BORDER),
            StrokeKind::Inside,
        );
        icons::paint(
            ui.painter(),
            Rect::from_center_size(pos2(rect.left() + 34.0, rect.center().y), vec2(18.0, 18.0)),
            Icon::Pin,
            color,
        );
        ui.painter().text(
            pos2(rect.left() + 62.0, rect.center().y),
            Align2::LEFT_CENTER,
            "Pin something from your Library",
            theme::medium(13.0),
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

/// One tile. Nothing when it was opened, and the page is about to change.
fn tile(app: &mut App, ui: &mut Ui, rect: Rect, i: usize, tile: &Tile) -> Option<egui::Response> {
    let response = ui
        .interact(rect, Id::unique(("quick", i)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if !ui.is_rect_visible(rect) {
        return Some(response);
    }
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let look = if tile.liked {
        Some(app.look)
    } else {
        let image = tile.image.as_deref();
        image.and_then(|url| app.images.impression(url)).map(|i| i.look)
    };
    let (a, b) = match look {
        Some(look) => (
            room::shade(look.accent, 0.46 + 0.05 * hover, 0.8),
            room::shade(look.accent, 0.31 + 0.05 * hover, 0.62),
        ),
        None => (theme::SURFACE_TOP, theme::SURFACE_HI),
    };
    ui.painter().add(super::blend_rounded(rect, 12.0, a, b));
    let art = Rect::from_min_size(rect.min, vec2(rect.height(), rect.height())).shrink(8.0);
    if tile.liked {
        super::liked_tile(ui, art, app.look.accent, app.look.second);
    } else {
        let radius = if tile.round { art.height() * 0.5 } else { 7.0 };
        ui.painter()
            .add(widgets::halo(art, radius, 14, 3, Color32::from_black_alpha(80)));
        widgets::paint_cover(app, ui, art, tile.image.as_deref(), radius);
    }
    let left = art.right() + 16.0;
    let space = vec2(rect.right() - left - 16.0 - 46.0 * hover, rect.height() - 26.0);
    let name = widgets::Poster::fit(ui, &tile.name, space, 2, 22.0..=26.0);
    name.paint(
        ui.painter(),
        pos2(left, (rect.center().y - name.height * 0.5).round()),
        theme::TEXT,
    );
    // Play on hover.
    let centre = pos2(rect.right() - 34.0, rect.center().y);
    let button = Rect::from_center_size(centre, vec2(42.0, 42.0));
    let hit = ui.interact(button, response.id.with("play"), Sense::click());
    if hover > 0.01 {
        let size = 42.0 * if hit.hovered() { 1.08 } else { 1.0 };
        widgets::play_disc(ui, centre, size, false, theme::TEXT, hover);
    }
    if hit.clicked() {
        super::collection::play_route(app, &tile.route);
    } else if response.clicked() {
        app.navigate(tile.route.clone());
        return None;
    }
    Some(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleeves_recede_and_leave_to_the_left() {
        let eye = pos2(500.0, 300.0);
        let mut last = place(0.0, 300.0, 1.0).bounds(eye);
        for d in 1..=BEHIND {
            let next = place(d as f32, 300.0, 1.0).bounds(eye);
            assert!(next.height() < last.height(), "each one is smaller");
            assert!(next.right() > last.right() + 14.0, "and shows past the one before");
            last = next;
        }
        assert!(last.right() - (eye.x - 150.0) < 300.0 * 1.95, "the row fits its room");
        assert!(place(-1.0, 300.0, 1.0).bounds(eye).center().x < eye.x - 200.0);
    }
}
