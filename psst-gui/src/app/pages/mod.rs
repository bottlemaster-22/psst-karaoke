//! The pages under the title bar, and the pieces they share: headers, cards, shelves, grids.

mod artist;
mod barred;
mod collection;
mod home;
mod library;
mod queue;
mod search;
mod settings;

use std::{sync::Arc, time::Instant};

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Mesh, Pos2, Rect, Response, Sense,
    Shape, Stroke, Ui, Vec2,
};

pub use home::HomeState;
pub use settings::{SettingsTab, SettingsUi};

use super::{library::Tracks, playback::Origin, widgets, App, Route};
use crate::{
    data::Track,
    icons::{self, Icon},
    theme,
};

/// Room under the title bar before a page starts.
const TOP: f32 = theme::TITLE_BAR + 18.0;
/// Room after a page's end, so its last row clears the player.
const BOTTOM: f32 = theme::DOCK + theme::DOCK_GAP * 2.0 + 44.0;
/// Seconds a page takes to come in.
const ENTER: f32 = 0.24;

/// Where a page is: when it opened, how far it is scrolled, and what sticks to the top once
/// its header has gone.
#[derive(Default)]
pub struct PageState {
    key: String,
    /// When it opened, unless it did so without moving.
    opened: Option<Instant>,
    /// Points scrolled, as drawn last.
    pub offset: f32,
    sticky: Option<Sticky>,
}

struct Sticky {
    title: String,
    /// The foot of the header's buttons in the window.
    foot: f32,
    origin: Origin,
    tracks: Option<Tracks>,
}

impl PageState {
    /// Notes which page is on screen.
    fn turn_to(&mut self, key: String, animate: bool) {
        if self.key != key {
            self.key = key;
            self.opened = animate.then(Instant::now);
        }
    }

    /// Seconds since the page opened; long ago when it is not to move.
    pub fn age(&self) -> f32 {
        self.opened
            .map_or(f32::INFINITY, |at| at.elapsed().as_secs_f32())
    }

    /// The name that stays at the top once the header has scrolled away.
    fn name(&mut self, title: &str) {
        self.sticky = Some(Sticky {
            title: title.to_string(),
            foot: f32::INFINITY,
            origin: Origin::None,
            tracks: None,
        });
    }

    /// How far the page has come in, 0..1.
    fn entered(&self) -> f32 {
        1.0 - (1.0 - (self.age() / ENTER).min(1.0)).powi(3)
    }
}

/// The page, over the whole window: it scrolls under the title bar and the player.
pub fn page(app: &mut App, ui: &mut Ui) {
    let route = app.route.clone();
    let screen = ui.max_rect();
    app.page
        .turn_to(route_key(&route), app.config.animations);
    let entered = app.page.entered();
    if entered < 1.0 {
        ui.ctx().request_repaint();
    }
    app.page.sticky = None;
    let mut area = egui::ScrollArea::vertical()
        .id_salt(route_key(&route))
        .auto_shrink([false, false])
        .scroll_bar_rect(Rect::from_min_max(
            pos2(screen.left(), screen.top() + theme::TITLE_BAR + 8.0),
            pos2(
                screen.right() - 3.0,
                screen.bottom() - theme::DOCK - theme::DOCK_GAP * 2.0 - 8.0,
            ),
        ));
    if std::mem::take(&mut app.scroll_to_top) {
        area = area.vertical_scroll_offset(0.0);
    }
    let out = area.show(ui, |ui| {
        if entered < 1.0 {
            ui.multiply_opacity(entered);
        }
        let pad = theme::PAGE_PAD as i8;
        egui::Frame::NONE
            .inner_margin(egui::Margin {
                left: pad,
                right: pad,
                top: 0,
                bottom: BOTTOM as i8,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(((1.0 - entered) * 18.0).round());
                match &route {
                    Route::Home => home::page(app, ui),
                    Route::Search(query) => search::page(app, ui, query),
                    Route::Library(tab) => library::page(app, ui, *tab),
                    Route::Liked => collection::liked(app, ui),
                    Route::Playlist(link) => collection::playlist(app, ui, link),
                    Route::Album(link) => collection::album(app, ui, link),
                    Route::Artist(link) => artist::page(app, ui, link),
                    Route::Queue => queue::page(app, ui),
                    Route::Settings(tab) => settings::page(app, ui, *tab),
                }
            });
    });
    app.page.offset = out.state.clamped_offset().y;
    curtain(app, ui, screen);
}

/// What scrolls away dissolves into the room at the top and under the player. Once a header
/// has gone its name stays, with its play button.
fn curtain(app: &mut App, ui: &mut Ui, screen: Rect) {
    let bar = screen.top() + theme::TITLE_BAR;
    let sticky = app.page.sticky.take();
    let gone = sticky.as_ref().is_some_and(|s| s.foot < bar + 4.0);
    let row = ui
        .ctx()
        .animate_bool_with_time(Id::unique("sticky"), gone, 0.16);
    let strength = (app.page.offset / 40.0).clamp(0.0, 1.0);
    if strength > 0.0 {
        let solid = bar - 8.0 + 58.0 * row;
        let painter = ui.painter();
        app.room.veil(
            painter,
            Rect::from_min_max(screen.min, pos2(screen.right(), solid)),
            [strength, strength],
        );
        app.room.veil(
            painter,
            Rect::from_min_max(pos2(screen.left(), solid), pos2(screen.right(), solid + 30.0)),
            [strength, 0.0],
        );
    }
    let foot = screen.bottom() - theme::DOCK * 0.6 - theme::DOCK_GAP;
    let top = screen.bottom() - theme::DOCK - theme::DOCK_GAP * 2.0 - 34.0;
    app.room.veil(
        ui.painter(),
        Rect::from_min_max(pos2(screen.left(), top), pos2(screen.right(), foot)),
        [0.0, 1.0],
    );
    app.room.veil(
        ui.painter(),
        Rect::from_min_max(pos2(screen.left(), foot), screen.max),
        [1.0, 1.0],
    );

    let Some(sticky) = sticky.filter(|_| row > 0.01) else {
        return;
    };
    let y = bar + 22.0 - 10.0 * (1.0 - row);
    let mut left = screen.left() + theme::PAGE_PAD;
    let playing = here(app, &sticky.origin) && app.player.is_playing();
    let centre = pos2(left + 21.0, y);
    let button = Rect::from_center_size(centre, vec2(42.0, 42.0));
    let response = ui
        .interact(button, Id::unique("sticky-play"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    widgets::play_disc(ui, centre, 42.0 + 3.0 * hover, playing, app.accent, row);
    if response.clicked() {
        play_or_pause(app, sticky.tracks.as_ref(), &sticky.origin);
    }
    left = button.right() + 16.0;
    let name = widgets::Poster::line(ui, &sticky.title, 34.0, screen.right() - left - 60.0);
    name.paint(
        ui.painter(),
        pos2(left, y - name.height * 0.5),
        theme::TEXT.gamma_multiply(row),
    );
}

/// Whose light a page stands in.
pub enum Light {
    /// It has no picture: what plays lights it.
    Playing,
    /// It has one, not known yet.
    Waiting,
    Own(String),
}

pub fn light(app: &App) -> Light {
    let url = |i: Option<&crate::data::Image>| i.map(|i| i.url.to_string());
    let (own, waiting) = match &app.route {
        Route::Playlist(link) => {
            let page = app.lib.playlist_pages.get(&link.id);
            let info = page.and_then(|p| p.info.ready());
            let listed = app.lib.find_playlist(&link.id);
            (
                url(info.and_then(|p| p.image(320.0, 320.0)))
                    .or_else(|| url(listed.as_ref()?.image(320.0, 320.0))),
                page.is_none_or(|p| p.info.is_loading()),
            )
        }
        Route::Album(link) => {
            let page = app.lib.album_pages.get(&link.id);
            (
                url(page.and_then(|a| a.ready()?.image(320.0, 320.0)))
                    .or_else(|| url(link.image(320.0, 320.0))),
                page.is_none_or(|p| p.is_loading()),
            )
        }
        Route::Artist(link) => {
            let page = app.lib.artist_pages.get(&link.id);
            (
                page.and_then(artist::picture),
                page.is_none_or(|p| p.overview.is_loading() || p.artist.is_loading()),
            )
        }
        _ => (None, false),
    };
    match own {
        Some(url) => Light::Own(url),
        None if waiting => Light::Waiting,
        None => Light::Playing,
    }
}

fn route_key(route: &Route) -> String {
    match route {
        Route::Home => "home".into(),
        // One key for every search, so that a page refined while typing does not come in anew.
        Route::Search(_) => "search".into(),
        Route::Library(tab) => format!("library:{tab:?}"),
        Route::Liked => "liked".into(),
        Route::Playlist(l) => format!("playlist:{}", l.id),
        Route::Album(l) => format!("album:{}", l.id),
        Route::Artist(l) => format!("artist:{}", l.id),
        Route::Queue => "queue".into(),
        Route::Settings(_) => "settings".into(),
    }
}

// Cards.

#[derive(Clone)]
pub struct Card {
    pub title: String,
    pub subtitle: String,
    pub image: Option<String>,
    pub round: bool,
    /// The page it opens, and whose songs its play button starts.
    pub route: Route,
}

pub struct CardResponse {
    pub response: Response,
    pub play: bool,
}

/// A tile: artwork, a title and a quiet line under it. Pointed at, it lifts and glows in its
/// own colour.
pub fn card(app: &mut App, ui: &mut Ui, card: &Card, width: f32) -> CardResponse {
    let art = width;
    let height = art + 56.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if !ui.is_rect_visible(rect.expand(24.0)) {
        return CardResponse {
            response,
            play: false,
        };
    }
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let cover = Rect::from_min_size(rect.min - vec2(0.0, 5.0 * hover), vec2(art, art));
    let radius = if card.round { art * 0.5 } else { 10.0 };
    if hover > 0.0 {
        let tint = card
            .image
            .as_deref()
            .and_then(|url| app.images.tint(url))
            .unwrap_or(app.accent);
        ui.painter().add(widgets::halo(
            cover.shrink(2.0),
            radius,
            44,
            12,
            tint.gamma_multiply(0.5 * hover),
        ));
    }
    widgets::paint_cover(app, ui, cover, card.image.as_deref(), radius);
    if card.image.is_none() {
        let icon = if card.round { Icon::User } else { Icon::Disc };
        icons::paint(
            ui.painter(),
            Rect::from_center_size(cover.center(), Vec2::splat(art * 0.28)),
            icon,
            theme::TEXT_FAINT,
        );
    }

    // A play button rises in on hover.
    let size = 48.0;
    let inset = if card.round { 4.0 } else { 10.0 };
    let centre = pos2(
        cover.right() - size * 0.5 - inset,
        cover.bottom() - size * 0.5 - inset + 10.0 * (1.0 - hover),
    );
    let button = Rect::from_center_size(centre, Vec2::splat(size));
    let hit = ui.interact(button, response.id.with("play"), Sense::click());
    if hover > 0.01 {
        let grown = size * if hit.hovered() { 1.08 } else { 1.0 };
        let disc = Rect::from_center_size(centre, Vec2::splat(grown));
        ui.painter().add(widgets::halo(
            disc,
            grown * 0.5,
            16,
            4,
            Color32::from_black_alpha((120.0 * hover) as u8),
        ));
        widgets::play_disc(ui, centre, grown, false, app.accent, hover);
    }

    let text_y = rect.top() + art + 12.0;
    let title_font = theme::semibold(14.0);
    let sub_font = theme::body(12.5);
    if card.round {
        let middle = cover.center().x;
        for (text, font, color, dy) in [
            (&card.title, title_font, theme::TEXT, 0.0),
            (&card.subtitle, sub_font, theme::TEXT_DIM, 21.0),
        ] {
            let text = clip(ui, text, font.clone(), width);
            ui.painter()
                .text(pos2(middle, text_y + dy), Align2::CENTER_TOP, text, font, color);
        }
    } else {
        let at = pos2(rect.left(), text_y);
        widgets::text_clipped(ui, at, &card.title, title_font, theme::TEXT, width);
        widgets::text_clipped(
            ui,
            at + vec2(0.0, 21.0),
            &card.subtitle,
            sub_font,
            theme::TEXT_DIM,
            width,
        );
    }
    CardResponse {
        response: response.on_hover_cursor(CursorIcon::PointingHand),
        play: hit.clicked(),
    }
}

fn clip(ui: &Ui, text: &str, font: egui::FontId, width: f32) -> String {
    if widgets::measure(ui, text, font.clone()).x <= width {
        return text.to_string();
    }
    let mut out: String = text.to_string();
    while !out.is_empty() && widgets::measure(ui, &format!("{out}…"), font.clone()).x > width {
        out.pop();
    }
    format!("{}…", out.trim_end())
}

fn handle_card(app: &mut App, card: &Card, out: CardResponse) {
    if out.play {
        collection::play_route(app, &card.route);
    } else if out.response.clicked() {
        app.navigate(card.route.clone());
    }
}

/// Cards in rows filling the width. Returns where each card went.
pub fn grid(app: &mut App, ui: &mut Ui, cards: &[Card], min_width: f32) -> Vec<Rect> {
    let gap = 24.0;
    let width = ui.available_width();
    let columns = ((width + gap) / (min_width + gap)).floor().max(1.0) as usize;
    let card_w = (width - gap * (columns as f32 - 1.0)) / columns as f32;
    let mut rects = Vec::with_capacity(cards.len());
    for row in cards.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for card in row {
                let out = self::card(app, ui, card, card_w);
                rects.push(out.response.rect);
                card_menu(app, &out.response, card);
                handle_card(app, card, out);
            }
        });
        ui.add_space(18.0);
    }
    rects
}

/// A titled row of cards that pages sideways. Cards are sized so a whole
/// number of them fill the row, and paging moves by whole pages, so no card
/// is ever cut off at the right edge.
pub fn shelf(app: &mut App, ui: &mut Ui, key: &str, title: &str, cards: &[Card]) {
    if cards.is_empty() {
        return;
    }
    let gap = 22.0;
    let width = ui.available_width();
    let columns = ((width + gap) / (178.0 + gap)).floor().clamp(1.0, 10.0);
    let card_w = ((width - gap * (columns - 1.0)) / columns).min(250.0);
    let pitch = card_w + gap;
    let id = Id::unique(("shelf", key));
    let seen_id = id.with("seen");
    // Where the row was last frame: (offset, furthest offset).
    let (offset, furthest): (f32, f32) = ui.data(|d| d.get_temp(seen_id)).unwrap_or((0.0, 0.0));
    let overflows = cards.len() as f32 > columns;
    let mut target = None;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let room = ui.available_width() - 90.0;
        widgets::Poster::line(ui, title, SECTION, room).show(ui, theme::TEXT);
        if !overflows {
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let page = columns * pitch;
            if pager_button(ui, Icon::ChevronRight, offset < furthest - 1.0) {
                target = Some(snap(offset + page, pitch).min(furthest));
            }
            if pager_button(ui, Icon::Back, offset > 1.0) {
                target = Some(snap(offset - page, pitch).max(0.0));
            }
        });
    });
    // Inside the row's own clip there has to be room for a card to lift and glow.
    ui.add_space(4.0);
    let out = egui::ScrollArea::horizontal()
        .id_salt(id)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            if let Some(target) = target {
                ui.scroll_with_delta(vec2(offset - target, 0.0));
            }
            let clip = ui.clip_rect();
            ui.set_clip_rect(clip.expand2(vec2(theme::PAGE_PAD * 0.8, 0.0)));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for card in cards {
                    let out = self::card(app, ui, card, card_w);
                    card_menu(app, &out.response, card);
                    handle_card(app, card, out);
                }
            });
        });
    let seen = (
        out.state.clamped_offset().x,
        (out.content_size.x - out.inner_rect.width()).max(0.0),
    );
    if seen != (offset, furthest) {
        ui.data_mut(|d| d.insert_temp(seen_id, seen));
        // The arrows were drawn from last frame's numbers.
        ui.ctx().request_repaint();
    }
    ui.add_space(30.0);
}

/// The size of the titles over sections.
pub const SECTION: f32 = 34.0;

/// The nearest card edge to an offset.
fn snap(offset: f32, pitch: f32) -> f32 {
    ((offset / pitch).round() * pitch).max(0.0)
}

fn pager_button(ui: &mut Ui, icon: Icon, enabled: bool) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(34.0), sense);
    ui.painter()
        .circle_filled(rect.center(), 17.0, theme::SURFACE);
    widgets::paint_icon_button(ui, rect, &response, icon, None, enabled);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand).clicked()
    } else {
        false
    }
}

fn card_menu(app: &mut App, response: &Response, card: &Card) {
    let route = card.route.clone();
    response.context_menu(|ui| {
        ui.set_width(super::tracks::MENU);
        if super::tracks::menu_item(ui, Icon::Play, "Play") {
            collection::play_route(app, &route);
            ui.close();
        }
        if let Some(pin) = collection::pin_for(&route, card) {
            let pinned = app.config.pinned.iter().any(|p| p.id == pin.id);
            if super::tracks::menu_item(
                ui,
                Icon::Pin,
                if pinned {
                    "Unpin from Home"
                } else {
                    "Pin to Home"
                },
            ) {
                collection::toggle_pin(app, pin);
                ui.close();
            }
        }
        if matches!(route, Route::Playlist(_) | Route::Album(_))
            && super::tracks::menu_item(ui, Icon::Sparkle, "Process for Dynamic Lyrics")
        {
            collection::process_route(app, &route);
            ui.close();
        }
    });
}

// Headers.

pub struct Header<'a> {
    pub kind: &'a str,
    pub title: &'a str,
    pub description: Option<&'a str>,
    pub meta: Vec<Meta>,
    pub image: Option<String>,
    pub round: bool,
    /// Draw the Liked Songs tile instead of artwork.
    pub liked: bool,
}

pub enum Meta {
    Text(String),
    Link(String, Route),
}

/// The top of a playlist, album or Liked Songs: the artwork glowing into the room, the name
/// as large as it goes, and a quiet line of facts.
pub fn header(app: &mut App, ui: &mut Ui, header: Header) {
    ui.add_space(TOP + 14.0);
    let width = ui.available_width();
    let art = (width * 0.22).clamp(196.0, 276.0);
    let gap = 36.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, art), Sense::hover());
    let cover = Rect::from_min_size(rect.min, Vec2::splat(art));
    let radius = if header.round { art * 0.5 } else { 14.0 };
    let painter = ui.painter();
    painter.add(widgets::halo(cover, radius, 90, 22, app.accent.gamma_multiply(0.34)));
    painter.add(widgets::halo(cover, radius, 34, 14, Color32::from_black_alpha(130)));
    if header.liked {
        liked_tile(ui, cover, app.look.accent, app.look.second);
    } else {
        widgets::paint_cover(app, ui, cover, header.image.as_deref(), radius);
    }

    // Upward from the artwork's foot: the facts, the description, the name.
    let left = cover.right() + gap;
    let room = rect.right() - left;
    let mut foot = rect.bottom() - 2.0;
    let line = Rect::from_min_max(pos2(left, foot - 20.0), pos2(rect.right(), foot));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(line)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    meta_line(app, &mut child, header.meta);
    foot = line.top() - 10.0;
    if let Some(description) = header.description.filter(|d| !d.trim().is_empty()) {
        let at = pos2(left, foot - 18.0);
        widgets::text_clipped(
            ui,
            at,
            description,
            theme::body(14.0),
            theme::TEXT_DIM,
            room.min(760.0),
        );
        foot = at.y - 10.0;
    }
    let kind_h = 26.0;
    let space = vec2(room, foot - rect.top() - kind_h - 8.0);
    let name = widgets::Poster::fit(ui, header.title, space, 2, 34.0..=148.0);
    let top = foot - 6.0 - name.height;
    name.paint(ui.painter(), pos2(left, top), theme::TEXT);
    widgets::eyebrow(ui, pos2(left, top - 24.0), header.kind, theme::TEXT_DIM);
    app.page.name(header.title);
    ui.add_space(26.0);
}

fn meta_line(app: &mut App, ui: &mut Ui, meta: Vec<Meta>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (i, part) in meta.into_iter().enumerate() {
            if i > 0 {
                ui.label(
                    egui::RichText::new("  ·  ")
                        .font(theme::body(13.5))
                        .color(theme::TEXT_FAINT),
                );
            }
            match part {
                Meta::Text(text) => {
                    ui.label(
                        egui::RichText::new(text)
                            .font(theme::body(13.5))
                            .color(theme::TEXT_DIM),
                    );
                }
                Meta::Link(text, route) => {
                    if widgets::link(ui, &text, theme::TEXT, 13.5).clicked() {
                        app.navigate(route);
                    }
                }
            }
        }
    });
}

/// The Liked Songs artwork: a heart on the room's two colours.
pub fn liked_tile(ui: &Ui, rect: Rect, accent: Color32, second: Color32) {
    let radius = (rect.width() * 0.05).clamp(6.0, 14.0);
    ui.painter().add(blend_rounded(
        rect,
        radius,
        widgets::lift(accent, 0.02),
        widgets::lift(second, -0.14),
    ));
    icons::paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.4)),
        Icon::HeartFilled,
        theme::on(accent),
    );
}

/// A vertical fade from `top` to `bottom`.
pub fn gradient(rect: Rect, top: Color32, bottom: Color32) -> Shape {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    Shape::mesh(mesh)
}

/// A rounded rect fading across from `a` at the top left to `b` at the bottom right.
pub fn blend_rounded(rect: Rect, radius: f32, a: Color32, b: Color32) -> Shape {
    let radius = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let mut mesh = Mesh::default();
    let color = |p: Pos2| {
        let t = ((p.x - rect.left()) / rect.width() + (p.y - rect.top()) / rect.height()) * 0.5;
        theme::mix(a, b, t)
    };
    mesh.colored_vertex(rect.center(), color(rect.center()));
    let corners = [
        (rect.right_bottom() - vec2(radius, radius), 0.0f32),
        (rect.left_bottom() + vec2(radius, -radius), 0.25),
        (rect.left_top() + vec2(radius, radius), 0.5),
        (rect.right_top() + vec2(-radius, radius), 0.75),
    ];
    // Two rings: the shape, and half a pixel out where it has faded, for a smooth edge.
    const ARC: usize = 7;
    for (centre, turn) in corners {
        for i in 0..=ARC {
            let angle = (turn + 0.25 * i as f32 / ARC as f32) * std::f32::consts::TAU;
            let out = vec2(angle.cos(), angle.sin());
            let p = centre + out * (radius - 0.4);
            mesh.colored_vertex(p, color(p));
            mesh.colored_vertex(centre + out * (radius + 0.5), Color32::TRANSPARENT);
        }
    }
    let n = (corners.len() * (ARC + 1)) as u32;
    for i in 0..n {
        let j = (i + 1) % n;
        let (p, q) = (1 + i * 2, 1 + j * 2);
        mesh.add_triangle(0, p, q);
        mesh.add_triangle(p, p + 1, q + 1);
        mesh.add_triangle(p, q + 1, q);
    }
    Shape::mesh(mesh)
}

/// Whether what plays came from `origin`.
fn here(app: &App, origin: &Origin) -> bool {
    app.player.origin == *origin && *origin != Origin::None && app.player.now().is_some()
}

/// Starts a page's songs, or pauses and resumes them when they are what plays.
fn play_or_pause(app: &mut App, tracks: Option<&Tracks>, origin: &Origin) {
    if here(app, origin) {
        if app.player.is_playing() {
            app.player.pause();
        } else {
            app.player.resume(&app.config);
        }
    } else if let Some(tracks) = tracks.filter(|t| !t.is_empty()) {
        app.player
            .play(tracks.as_ref().clone(), 0, origin.clone(), &app.config);
    } else if origin.context().is_some() {
        // No songs to hand, as with the DJ, or not loaded yet: Spotify runs it.
        app.player.play_context(origin.clone());
    }
}

/// Plays Liked Songs from the start.
pub fn play_liked(app: &mut App) {
    collection::play_route(app, &Route::Liked);
}

/// The row under a header: play, shuffle, and whatever else the page offers.
pub fn actions(
    app: &mut App,
    ui: &mut Ui,
    tracks: Option<&Tracks>,
    origin: &Origin,
    extra: impl FnOnce(&mut App, &mut Ui),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let playing = here(app, origin) && app.player.is_playing();
        let button = widgets::play_button(ui, 60.0, playing, app.accent)
            .on_hover_text(if playing { "Pause" } else { "Play" });
        if button.clicked() {
            play_or_pause(app, tracks, origin);
        }
        if let Some(sticky) = &mut app.page.sticky {
            sticky.foot = button.rect.bottom();
            sticky.origin = origin.clone();
            sticky.tracks = tracks.cloned();
        }
        if let Some(tracks) = tracks {
            if widgets::icon_button(ui, Icon::Shuffle, 40.0, "Shuffle play").clicked()
                && !tracks.is_empty()
            {
                app.player.set_shuffle(true);
                let start = fastrand_index(tracks.len());
                app.player
                    .play(tracks.as_ref().clone(), start, origin.clone(), &app.config);
            }
            dynamic_button(app, ui, tracks);
        }
        extra(app, ui);
    });
    ui.add_space(22.0);
}

/// Processing a whole list for Dynamic Lyrics, with how far along it is.
fn dynamic_button(app: &mut App, ui: &mut Ui, tracks: &Tracks) {
    let total = tracks.iter().filter(|t| !t.is_local).count();
    if total == 0 {
        return;
    }
    let done = tracks.iter().filter(|t| app.dynamic.has(&t.id)).count();
    let queued = tracks
        .iter()
        .filter(|t| app.dynamic.is_queued(&t.id))
        .count();
    let label = if queued > 0 {
        format!("Processing · {done} of {total}")
    } else if done == total {
        "Dynamic Lyrics ready".to_string()
    } else if done == 0 {
        "Process for Dynamic Lyrics".to_string()
    } else {
        format!("Process remaining {}", total - done)
    };
    let response = widgets::button_with_icon(ui, Some(Icon::Sparkle), &label, false, app.accent);
    if queued > 0 {
        // A thin line showing the share processed.
        let r = response.rect;
        let line = Rect::from_min_max(
            pos2(r.left() + 18.0, r.bottom() - 5.0),
            pos2(r.right() - 18.0, r.bottom() - 3.0),
        );
        ui.painter()
            .rect_filled(line, CornerRadius::same(1), theme::SURFACE_TOP);
        let filled = Rect::from_min_max(
            line.min,
            pos2(
                line.left() + line.width() * done as f32 / total as f32,
                line.bottom(),
            ),
        );
        ui.painter()
            .rect_filled(filled, CornerRadius::same(1), app.accent);
    }
    let tip = if done == total {
        "Every song here has Dynamic Lyrics. Right-click songs to redo them."
    } else {
        "Builds Dynamic Lyrics for the songs here, in the background"
    };
    if response.on_hover_text(tip).clicked() && done < total && queued == 0 {
        let list: Vec<Arc<Track>> = tracks
            .iter()
            .filter(|t| !t.is_local && !app.dynamic.has(&t.id))
            .cloned()
            .collect();
        let count = list.len();
        app.dynamic.enqueue(list, &app.jobs, &app.config);
        app.toast(format!("Processing {count} songs for Dynamic Lyrics"));
    }
}

fn fastrand_index(n: usize) -> usize {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as usize)
        .unwrap_or(0);
    nanos % n.max(1)
}

/// The name of a page that has no artwork, as large as it goes.
pub fn page_title(ui: &mut Ui, title: &str) {
    ui.add_space(TOP + 10.0);
    let room = vec2(ui.available_width(), 84.0);
    widgets::Poster::fit(ui, title, room, 1, 40.0..=108.0).show(ui, theme::TEXT);
    ui.add_space(26.0);
}

/// A title over a section inside a page.
pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(12.0);
    let room = ui.available_width();
    widgets::Poster::line(ui, title, SECTION, room).show(ui, theme::TEXT);
    ui.add_space(16.0);
}

pub fn hairline(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0, theme::HAIRLINE),
    );
}
