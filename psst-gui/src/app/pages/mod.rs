//! The pages under the title bar, and the pieces they share: headers, cards, shelves, grids.

mod artist;
mod collection;
mod home;
mod library;
mod queue;
mod search;
mod settings;

use std::sync::Arc;

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Mesh, Rect, Response, Sense, Shape,
    Stroke, Ui, Vec2,
};

pub use settings::{SettingsTab, SettingsUi};

use super::{library::Tracks, playback::Origin, widgets, App, Route};
use crate::{
    data::Track,
    icons::{self, Icon},
    theme,
};

pub fn page(app: &mut App, ui: &mut Ui) {
    let route = app.route.clone();
    if let Route::Settings(tab) = route {
        settings::page(app, ui, tab);
        return;
    }
    let mut area = egui::ScrollArea::vertical()
        .id_salt(route_key(&route))
        .auto_shrink([false, false]);
    if std::mem::take(&mut app.scroll_to_top) {
        area = area.vertical_scroll_offset(0.0);
    }
    area.show(ui, |ui| {
        let pad = theme::PAGE_PAD as i8;
        egui::Frame::NONE
            .inner_margin(egui::Margin {
                left: pad,
                right: pad,
                top: 0,
                bottom: 48,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                match &route {
                    Route::Home => home::page(app, ui),
                    Route::Search(query) => search::page(app, ui, query),
                    Route::Library(tab) => library::page(app, ui, *tab),
                    Route::Liked => collection::liked(app, ui),
                    Route::Playlist(link) => collection::playlist(app, ui, link),
                    Route::Album(link) => collection::album(app, ui, link),
                    Route::Artist(link) => artist::page(app, ui, link),
                    Route::Queue => queue::page(app, ui),
                    Route::Settings(_) => {}
                }
            });
    });
}

fn route_key(route: &Route) -> String {
    match route {
        Route::Home => "home".into(),
        Route::Search(q) => format!("search:{q}"),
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
pub enum Target {
    Route(Route),
    Tracks(Tracks, usize, Origin),
}

#[derive(Clone)]
pub struct Card {
    pub title: String,
    pub subtitle: String,
    pub image: Option<String>,
    pub round: bool,
    pub target: Target,
    /// Something "Play" on the card can start right away.
    pub play: Option<Target>,
}

pub struct CardResponse {
    pub response: Response,
    pub play: bool,
}

/// A tile: artwork, a title and a quiet line under it.
pub fn card(app: &mut App, ui: &mut Ui, card: &Card, width: f32) -> CardResponse {
    let art = width;
    let height = art + 52.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if !ui.is_rect_visible(rect) {
        return CardResponse {
            response,
            play: false,
        };
    }
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let cover = Rect::from_min_size(rect.min, vec2(art, art));
    let radius = if card.round { art * 0.5 } else { 6.0 };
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
    if hover > 0.0 {
        ui.painter().rect_filled(
            cover,
            CornerRadius::same(radius.min(255.0) as u8),
            Color32::from_black_alpha((40.0 * hover) as u8),
        );
    }

    // A play button rises in on hover.
    let mut play = false;
    if card.play.is_some() {
        let size = 42.0;
        let lift = 8.0 * (1.0 - hover);
        let centre = if card.round {
            pos2(
                cover.right() - size * 0.5 - 4.0,
                cover.bottom() - size * 0.5 - 4.0 + lift,
            )
        } else {
            pos2(
                cover.right() - size * 0.5 - 10.0,
                cover.bottom() - size * 0.5 - 10.0 + lift,
            )
        };
        let button = Rect::from_center_size(centre, Vec2::splat(size));
        let hit = ui.interact(button, response.id.with("play"), Sense::click());
        if hover > 0.01 {
            let alpha = hover;
            ui.painter().circle_filled(
                button.center(),
                size * 0.5 * if hit.hovered() { 1.06 } else { 1.0 },
                app.accent.gamma_multiply(alpha),
            );
            icons::paint(
                ui.painter(),
                Rect::from_center_size(button.center() + vec2(1.0, 0.0), Vec2::splat(17.0)),
                Icon::Play,
                theme::on(app.accent).gamma_multiply(alpha),
            );
        }
        if hit.clicked() {
            play = true;
        }
    }

    let text_y = cover.bottom() + 10.0;
    let align_x = if card.round {
        cover.center().x
    } else {
        rect.left()
    };
    let title_font = theme::semibold(13.5);
    let sub_font = theme::body(12.0);
    if card.round {
        let t = clip(ui, &card.title, title_font.clone(), width);
        ui.painter().text(
            pos2(align_x, text_y),
            Align2::CENTER_TOP,
            t,
            title_font,
            theme::TEXT,
        );
        let s = clip(ui, &card.subtitle, sub_font.clone(), width);
        ui.painter().text(
            pos2(align_x, text_y + 20.0),
            Align2::CENTER_TOP,
            s,
            sub_font,
            theme::TEXT_DIM,
        );
    } else {
        widgets::text_clipped(
            ui,
            pos2(align_x, text_y),
            &card.title,
            title_font,
            theme::TEXT,
            width,
        );
        widgets::text_clipped(
            ui,
            pos2(align_x, text_y + 20.0),
            &card.subtitle,
            sub_font,
            theme::TEXT_DIM,
            width,
        );
    }
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    CardResponse { response, play }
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

/// Runs what a card points at.
pub fn open_target(app: &mut App, target: &Target) {
    match target {
        Target::Route(route) => app.navigate(route.clone()),
        Target::Tracks(tracks, i, origin) => {
            app.player
                .play(tracks.as_ref().clone(), *i, origin.clone(), &app.config)
        }
    }
}

/// Starts what a card's play button means: a page's songs, loading them first if needed.
pub fn play_target(app: &mut App, target: &Target) {
    match target {
        Target::Tracks(..) => open_target(app, target),
        Target::Route(route) => collection::play_route(app, route),
    }
}

fn handle_card(app: &mut App, card: &Card, out: CardResponse) {
    if out.play {
        if let Some(target) = &card.play {
            play_target(app, target);
        }
    } else if out.response.clicked() {
        open_target(app, &card.target);
    }
}

/// Cards in rows filling the width. Returns where each card went.
pub fn grid(app: &mut App, ui: &mut Ui, cards: &[Card], min_width: f32) -> Vec<Rect> {
    let gap = 22.0;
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
    let gap = 20.0;
    let width = ui.available_width();
    let columns = ((width + gap) / (156.0 + gap)).floor().clamp(1.0, 10.0);
    let card_w = ((width - gap * (columns - 1.0)) / columns).min(230.0);
    let pitch = card_w + gap;
    let id = Id::unique(("shelf", key));
    let seen_id = id.with("seen");
    // Where the row was last frame: (offset, furthest offset).
    let (offset, furthest): (f32, f32) = ui.data(|d| d.get_temp(seen_id)).unwrap_or((0.0, 0.0));
    let overflows = cards.len() as f32 > columns;
    let mut target = None;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(theme::display(21.0))
                .color(theme::TEXT),
        );
        if !overflows {
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let page = columns * pitch;
            if pager_button(ui, Icon::ChevronRight, offset < furthest - 1.0) {
                target = Some(snap(offset + page, pitch).min(furthest));
            }
            if pager_button(ui, Icon::Back, offset > 1.0) {
                target = Some(snap(offset - page, pitch).max(0.0));
            }
        });
    });
    ui.add_space(12.0);
    let out = egui::ScrollArea::horizontal()
        .id_salt(id)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            if let Some(target) = target {
                ui.scroll_with_delta(vec2(offset - target, 0.0));
            }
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
    ui.add_space(26.0);
}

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
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(28.0), sense);
    widgets::paint_icon_button(ui, rect, &response, icon, None, enabled);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand).clicked()
    } else {
        false
    }
}

fn card_menu(app: &mut App, response: &Response, card: &Card) {
    let Target::Route(route) = &card.target else {
        return;
    };
    let route = route.clone();
    response.context_menu(|ui| {
        ui.set_min_width(200.0);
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

/// The top of a playlist, album or Liked Songs: artwork, the name large, and a quiet line of
/// facts. The artwork's color washes the top of the page.
pub fn header(app: &mut App, ui: &mut Ui, header: Header) {
    let wash = ui.painter().add(Shape::Noop);
    let top = ui.cursor().top();
    ui.add_space(32.0);
    let art = if ui.available_width() > 760.0 {
        216.0
    } else {
        168.0
    };
    let tint = header
        .image
        .as_deref()
        .and_then(|url| app.images.tint(url))
        .unwrap_or(if header.liked {
            app.accent
        } else {
            theme::SURFACE_TOP
        });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 28.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(art), Sense::hover());
        if header.liked {
            liked_tile(ui, rect, app.accent);
        } else {
            let radius = if header.round { art * 0.5 } else { 8.0 };
            widgets::paint_cover(app, ui, rect, header.image.as_deref(), radius);
        }
        ui.vertical(|ui| {
            ui.set_min_height(art);
            ui.add_space((art - 150.0).max(0.0) * 0.6);
            ui.label(
                egui::RichText::new(header.kind)
                    .font(theme::semibold(11.0))
                    .color(theme::TEXT_DIM)
                    .extra_letter_spacing(1.2),
            );
            ui.add_space(4.0);
            let available = ui.available_width();
            let size = title_size(ui, header.title, available);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(header.title)
                        .font(theme::display(size))
                        .color(theme::TEXT),
                )
                .wrap(),
            );
            if let Some(description) = header.description.filter(|d| !d.trim().is_empty()) {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(description)
                            .font(theme::body(13.0))
                            .color(theme::TEXT_DIM),
                    )
                    .truncate(),
                );
            }
            ui.add_space(8.0);
            meta_line(app, ui, header.meta);
        });
    });
    // The wash, now that the header's height is known.
    let full = ui.max_rect();
    let pad = theme::PAGE_PAD;
    let rect = Rect::from_min_max(
        pos2(full.left() - pad, top),
        pos2(full.right() + pad, ui.cursor().top() + 120.0),
    );
    ui.painter().set(
        wash,
        gradient(rect, tint.gamma_multiply(0.28), Color32::TRANSPARENT),
    );
    ui.add_space(24.0);
}

fn title_size(ui: &Ui, title: &str, width: f32) -> f32 {
    for size in [52.0, 44.0, 36.0, 30.0] {
        if widgets::measure(ui, title, theme::display(size)).x <= width {
            return size;
        }
    }
    28.0
}

fn meta_line(app: &mut App, ui: &mut Ui, meta: Vec<Meta>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (i, part) in meta.into_iter().enumerate() {
            if i > 0 {
                ui.label(
                    egui::RichText::new("  ·  ")
                        .font(theme::body(13.0))
                        .color(theme::TEXT_FAINT),
                );
            }
            match part {
                Meta::Text(text) => {
                    ui.label(
                        egui::RichText::new(text)
                            .font(theme::body(13.0))
                            .color(theme::TEXT_DIM),
                    );
                }
                Meta::Link(text, route) => {
                    if widgets::link(ui, &text, theme::TEXT, 13.0).clicked() {
                        app.navigate(route);
                    }
                }
            }
        }
    });
}

pub fn liked_tile(ui: &Ui, rect: Rect, accent: Color32) {
    let radius = (rect.width() * 0.04).clamp(4.0, 8.0) as u8;
    ui.painter().add(gradient_rounded(
        rect,
        theme::mix(accent, Color32::WHITE, 0.12),
        theme::mix(accent, Color32::BLACK, 0.35),
        radius,
    ));
    icons::paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.36)),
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

/// A diagonal fade clipped to a rounded rect, made of thin strips.
fn gradient_rounded(rect: Rect, a: Color32, b: Color32, radius: u8) -> Shape {
    // Rounded corners from a plain rect underneath and the gradient inset by the radius at
    // the corners would need a custom mesh; a rect with the average color under a slightly
    // inset gradient reads the same at these sizes.
    let r = radius as f32;
    let mut shapes = vec![Shape::rect_filled(
        rect,
        CornerRadius::same(radius),
        theme::mix(a, b, 0.5),
    )];
    let inner = rect.shrink2(vec2(0.0, r));
    let mut mesh = Mesh::default();
    mesh.colored_vertex(inner.left_top(), a);
    mesh.colored_vertex(inner.right_top(), theme::mix(a, b, 0.5));
    mesh.colored_vertex(inner.left_bottom(), theme::mix(a, b, 0.5));
    mesh.colored_vertex(inner.right_bottom(), b);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    shapes.push(Shape::mesh(mesh));
    shapes.push(Shape::rect_filled(
        Rect::from_min_max(
            rect.left_top() + vec2(r, 0.0),
            pos2(rect.right() - r, rect.top() + r),
        ),
        CornerRadius::ZERO,
        theme::mix(a, b, 0.25),
    ));
    shapes.push(Shape::rect_filled(
        Rect::from_min_max(
            pos2(rect.left() + r, rect.bottom() - r),
            rect.right_bottom() - vec2(r, 0.0),
        ),
        CornerRadius::ZERO,
        theme::mix(a, b, 0.75),
    ));
    Shape::Vec(shapes)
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
        let playing_here =
            app.player.is_playing() && app.player.origin == *origin && *origin != Origin::None;
        if widgets::play_button(ui, 52.0, playing_here, app.accent)
            .on_hover_text(if playing_here { "Pause" } else { "Play" })
            .clicked()
        {
            let resumable =
                app.player.origin == *origin && app.player.now().is_some() && *origin != Origin::None;
            if playing_here {
                app.player.pause();
            } else if resumable {
                app.player.resume(&app.config);
            } else if let Some(tracks) = tracks.filter(|t| !t.is_empty()) {
                app.player
                    .play(tracks.as_ref().clone(), 0, origin.clone(), &app.config);
            } else if origin.context().is_some() {
                // No songs to hand, as with the DJ, or not loaded yet: Spotify runs it.
                app.player.play_context(origin.clone());
            }
        }
        if let Some(tracks) = tracks {
            if widgets::icon_button(ui, Icon::Shuffle, 36.0, "Shuffle play").clicked()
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
    ui.add_space(18.0);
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
            pos2(r.left() + 16.0, r.bottom() - 4.0),
            pos2(r.right() - 16.0, r.bottom() - 2.0),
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

/// A small header for sections inside a page.
pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(10.0);
    ui.label(
        egui::RichText::new(title)
            .font(theme::display(21.0))
            .color(theme::TEXT),
    );
    ui.add_space(12.0);
}

pub fn hairline(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0, theme::HAIRLINE),
    );
}
