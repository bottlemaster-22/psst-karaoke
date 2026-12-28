//! Settings: a list of sections on the left, plain rows of label and control on the right.

use std::{path::PathBuf, sync::Arc, time::SystemTime};

use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Rect, Sense, Stroke, Ui};

use super::TOP;
use crate::{
    app::{jobs::Jobs, playback::EngineKind, widgets, App, Route},
    data::{
        config::{
            dir_size, Accent, Engine, FpsCap, GpuPower, Intensity, LyricsMode, LyricsSize,
            Unfocused,
        },
        AudioQuality, Config, TrackId,
    },
    dynamic::{Dynamic, Entry},
    engine::soloist::{self, Note},
    icons::{self, Icon},
    theme,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum SettingsTab {
    #[default]
    Playback,
    Lyrics,
    Dynamic,
    Appearance,
    Performance,
    Storage,
    Account,
    LastFm,
    Advanced,
    Shortcuts,
    About,
}

const TABS: [(SettingsTab, &str, Icon); 11] = [
    (SettingsTab::Playback, "Playback", Icon::Play),
    (SettingsTab::Lyrics, "Lyrics", Icon::Lyrics),
    (SettingsTab::Dynamic, "Dynamic Lyrics", Icon::Sparkle),
    (SettingsTab::Appearance, "Appearance", Icon::Disc),
    (SettingsTab::Performance, "Performance", Icon::Wave),
    (SettingsTab::Storage, "Storage", Icon::Folder),
    (SettingsTab::Account, "Account", Icon::User),
    (SettingsTab::LastFm, "Last.fm", Icon::Heart),
    (SettingsTab::Advanced, "Advanced", Icon::Settings),
    (SettingsTab::Shortcuts, "Shortcuts", Icon::Queue),
    (SettingsTab::About, "About", Icon::Check),
];

#[derive(Clone, Default)]
pub struct Storage {
    pub dynamic_total: u64,
    pub entries: Vec<Entry>,
    pub audio_cache: u64,
    pub metadata_cache: u64,
    pub soloist_cache: u64,
    pub measured_at: Option<SystemTime>,
}

#[derive(Default)]
pub struct SettingsUi {
    filled: bool,
    soloist_key: String,
    soloist_path: String,
    client_id: String,
    proxy: String,
    dynamic_dir: String,
    lastfm_key: String,
    lastfm_secret: String,
    pub lastfm_status: Option<String>,
    pub download: Option<Result<u8, String>>,
    pub storage: Option<Arc<Storage>>,
    pub measuring: bool,
    measure_again: bool,
    /// Caches being emptied, off the interface thread.
    clearing: bool,
    storage_filter: String,
    storage_sort: StorageSort,
    /// Where Soloist was found, and when that was looked up, so the disk is not asked
    /// on every frame.
    soloist_found: Option<(std::time::Instant, Option<std::path::PathBuf>)>,
    /// The Open dialog for soloist.exe is up.
    browsing: bool,
}

/// The order of the per-song list in Settings → Storage.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum StorageSort {
    #[default]
    Largest,
    Newest,
    Name,
}

impl SettingsUi {
    fn fill(&mut self, config: &Config) {
        if self.filled {
            return;
        }
        self.filled = true;
        self.soloist_key = config.soloist_key.clone().unwrap_or_default();
        self.soloist_path = config.soloist_path.clone().unwrap_or_default();
        self.client_id = config.webapi_client_id.clone().unwrap_or_default();
        self.proxy = config.proxy.clone().unwrap_or_default();
        self.dynamic_dir = config.dynamic_lyrics_dir().display().to_string();
        self.lastfm_key = config.lastfm_api_key.clone().unwrap_or_default();
        self.lastfm_secret = config.lastfm_api_secret.clone().unwrap_or_default();
    }

    /// Measures what Psst keeps on disk, off the interface thread, and not behind Dynamic
    /// Lyrics processing.
    pub fn measure(&mut self, jobs: &Jobs, dynamic: &Dynamic) {
        if self.measuring {
            self.measure_again = true;
            return;
        }
        self.measuring = true;
        let entries = dynamic.entries();
        let dir = dynamic.dir().to_path_buf();
        let cache = Config::cache_dir();
        let soloist_cache = soloist::home().join("cache");
        jobs.spawn_thread("measure-disk", move || {
            let mut entries = entries;
            for entry in &mut entries {
                entry.size = dir_size(&dir.join(entry.id.0.to_base62()));
            }
            entries.sort_by_key(|e| std::cmp::Reverse(e.size));
            // The songs' folders, the index, and the artists' pictures they share.
            let dynamic_total = entries.iter().map(|e| e.size).sum::<u64>()
                + dir_size(&dir.join("index.json"))
                + dir_size(&dir.join("artists"));
            let (audio_cache, metadata_cache) = match &cache {
                Some(base) => {
                    let audio = ["audio", "key", "track", "episode"]
                        .iter()
                        .map(|d| dir_size(&base.join(d)))
                        .sum::<u64>();
                    let all = dir_size(base);
                    (audio, all.saturating_sub(audio))
                }
                None => (0, 0),
            };
            let storage = Storage {
                dynamic_total,
                entries,
                audio_cache,
                metadata_cache,
                soloist_cache: dir_size(&soloist_cache),
                measured_at: Some(SystemTime::now()),
            };
            Box::new(move |app: &mut App| {
                app.settings.storage = Some(Arc::new(storage));
                app.settings.measuring = false;
                if std::mem::take(&mut app.settings.measure_again) {
                    app.settings.measure(&app.jobs, &app.dynamic);
                }
            })
        });
    }
}

impl SettingsUi {
    /// Files were deleted: measure again if Storage has been shown.
    pub fn disk_changed(&mut self, jobs: &Jobs, dynamic: &Dynamic) {
        if self.storage.is_some() {
            self.measure(jobs, dynamic);
        }
    }

    /// Takes deleted films off the list at once, before the disk is measured again.
    fn forget_films(&mut self, which: Option<&TrackId>) {
        if let Some(storage) = &mut self.storage {
            let storage = Arc::make_mut(storage);
            let before: u64 = storage.entries.iter().map(|e| e.size).sum();
            storage
                .entries
                .retain(|e| which.is_some_and(|id| e.id != *id));
            let after: u64 = storage.entries.iter().map(|e| e.size).sum();
            storage.dynamic_total = storage.dynamic_total.saturating_sub(before - after);
        }
    }
}

pub fn page(app: &mut App, ui: &mut Ui, tab: SettingsTab) {
    app.settings.fill(&app.config);
    let screen = ui.ctx().content_rect();
    let width = ui.available_width();
    let nav_w = (width * 0.2).clamp(180.0, 250.0);
    // The list of sections keeps its place while the settings beside it scroll.
    let top = screen.top() + TOP + 10.0;
    let nav = Rect::from_min_max(
        pos2(ui.cursor().left(), top),
        pos2(
            ui.cursor().left() + nav_w,
            screen.bottom() - theme::DOCK - theme::DOCK_GAP * 2.0 - 8.0,
        ),
    );
    sections(app, ui, nav, tab);

    ui.horizontal_top(|ui| {
        ui.add_space(nav_w + 56.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width().min(820.0));
            ui.add_space(TOP + 10.0);
            let before = app.config.fingerprint();
            match tab {
                SettingsTab::Playback => playback(app, ui),
                SettingsTab::Lyrics => lyrics(app, ui),
                SettingsTab::Dynamic => dynamic(app, ui),
                SettingsTab::Appearance => appearance(app, ui),
                SettingsTab::Performance => performance(app, ui),
                SettingsTab::Storage => storage(app, ui),
                SettingsTab::Account => account(app, ui),
                SettingsTab::LastFm => lastfm(app, ui),
                SettingsTab::Advanced => advanced(app, ui),
                SettingsTab::Shortcuts => shortcuts(ui),
                SettingsTab::About => about(app, ui),
            }
            if before != app.config.fingerprint() {
                app.save_soon();
            }
        });
    });
}

/// The list of sections down the left.
fn sections(app: &mut App, ui: &mut Ui, rect: Rect, tab: SettingsTab) {
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    ui.spacing_mut().item_spacing.y = 0.0;
    widgets::Poster::line(&ui, "Settings", 52.0, rect.width()).show(&mut ui, theme::TEXT);
    ui.add_space(22.0);
    let row = ((rect.height() - 58.0) / TABS.len() as f32).clamp(26.0, 40.0);
    for (t, label, icon) in TABS {
        let (r, response) = ui.allocate_exact_size(vec2(rect.width(), row), Sense::click());
        let active = t == tab;
        let hover = ui
            .ctx()
            .animate_bool(response.id.with("h"), response.hovered());
        let on = ui.ctx().animate_bool(response.id.with("on"), active);
        let glass = theme::SURFACE.gamma_multiply(hover);
        let r = r.shrink2(vec2(0.0, 1.0)).translate(vec2(-12.0, 0.0));
        ui.painter().rect_filled(
            r,
            CornerRadius::same(10),
            theme::mix(glass, theme::SURFACE_TOP, on),
        );
        let color = theme::mix(theme::TEXT_DIM, theme::TEXT, hover.max(on));
        icons::paint(
            ui.painter(),
            Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), vec2(16.0, 16.0)),
            icon,
            theme::mix(color, app.accent, on),
        );
        ui.painter().text(
            pos2(r.left() + 40.0, r.center().y),
            Align2::LEFT_CENTER,
            label,
            theme::medium(14.0),
            color,
        );
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !active {
            app.route = Route::Settings(t);
            app.scroll_to_top = true;
            if t == SettingsTab::Storage {
                app.settings.measure(&app.jobs, &app.dynamic);
            }
        }
    }
}

// Building blocks.

fn title(ui: &mut Ui, text: &str, detail: &str) {
    let room = ui.available_width();
    widgets::Poster::line(ui, text, 52.0, room).show(ui, theme::TEXT);
    if !detail.is_empty() {
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new(detail)
                .font(theme::body(14.0))
                .color(theme::TEXT_DIM),
        );
    }
    ui.add_space(20.0);
}

fn group(ui: &mut Ui, text: &str) {
    ui.add_space(30.0);
    let room = ui.available_width();
    widgets::Poster::line(ui, text, 27.0, room).show(ui, theme::TEXT);
    ui.add_space(6.0);
}

/// A label with a line of explanation on the left, its control on the right.
fn row(ui: &mut Ui, label: &str, detail: &str, control: impl FnOnce(&mut Ui)) {
    row_inner(ui, label, detail, None, control);
}

/// A row whose explanation ends in a link, such as where to get what the field wants. True
/// when the link was clicked.
fn row_with_link(
    ui: &mut Ui,
    label: &str,
    detail: &str,
    link: &str,
    accent: Color32,
    control: impl FnOnce(&mut Ui),
) -> bool {
    row_inner(ui, label, detail, Some((link, accent)), control)
}

fn row_inner(
    ui: &mut Ui,
    label: &str,
    detail: &str,
    link: Option<(&str, Color32)>,
    control: impl FnOnce(&mut Ui),
) -> bool {
    const GAP: f32 = 16.0;
    let width = ui.available_width();
    let mut clicked = false;
    ui.add_space(12.0);
    // How wide the control is, once it has run into the text: in a narrow window the text then
    // leaves it that much room.
    let id = ui.scope_id().with(("control", label));
    let wide = ui.data(|d| d.get_temp::<f32>(id));
    ui.horizontal(|ui| {
        ui.set_width(width);
        let text_w = (width * 0.55).min(width - 280.0).max(220.0);
        let text_w = wide.map_or(text_w, |w| text_w.min(width - w - GAP).max(120.0));
        let text = ui.vertical(|ui| {
            ui.set_width(text_w);
            ui.label(
                egui::RichText::new(label)
                    .font(theme::medium(14.0))
                    .color(theme::TEXT),
            );
            if !detail.is_empty() {
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(detail)
                            .font(theme::body(12.5))
                            .color(theme::TEXT_DIM),
                    )
                    .wrap(),
                );
            }
            if let Some((link, accent)) = link {
                ui.add_space(4.0);
                clicked = widgets::link(ui, link, accent, 12.0).clicked();
            }
        });
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let control = ui.with_layout(layout, control).response.rect;
        if text.response.rect.left() + text_w + GAP > control.left() + 0.5
            && wide.is_none_or(|w| (w - control.width()).abs() > 0.5)
        {
            ui.data_mut(|d| d.insert_temp(id, control.width()));
            ui.ctx().request_discard("a control ran into its text");
        }
    });
    ui.add_space(12.0);
    super::hairline(ui);
    clicked
}

fn status_line(ui: &mut Ui, color: Color32, text: &str) {
    ui.horizontal_top(|ui| {
        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 16.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 3.5, color);
        // Long news, such as why Spotify refused Soloist, wraps rather than runs off.
        ui.add(
            egui::Label::new(
                egui::RichText::new(text)
                    .font(theme::body(12.5))
                    .color(theme::TEXT_DIM),
            )
            .wrap(),
        );
    });
}

// Sections.

fn playback(app: &mut App, ui: &mut Ui) {
    title(ui, "Playback", "How songs reach your speakers.");

    // What is playing through right now.
    let (color, text) = engine_status(app);
    status_line(ui, color, &text);
    ui.add_space(6.0);

    group(ui, "Player");
    let mut engine = app.config.engine;
    row(
        ui,
        "Player",
        "Soloist is Spotify's own player and streams up to lossless. The built-in player tops out at 320 kbps, and Spotify blocks it for many accounts.",
        |ui| {
            widgets::segmented(
                ui,
                &mut engine,
                &[(Engine::Builtin, "Built-in"), (Engine::Soloist, "Soloist"), (Engine::Auto, "Auto")],
                app.accent,
            );
        },
    );
    if engine != app.config.engine {
        app.config.engine = engine;
        reattach(app);
    }

    let mut save_key = false;
    let mut paste_key = false;
    let get_key = row_with_link(
        ui,
        "Soloist API key",
        "Make it on Spotify's Soloist API key page while signed in as the Premium account you \
         play with. It isn't the Client ID or Secret you signed in with. It stays on this computer.",
        "Open the Soloist API key page",
        app.accent,
        |ui| {
            if widgets::button(ui, "Save", false, app.accent).clicked() {
                save_key = true;
            }
            let (field, paste) = widgets::field_with_action(
                ui,
                &mut app.settings.soloist_key,
                "Soloist API key",
                250.0,
                true,
                "Paste",
                app.accent,
            );
            paste_key = paste;
            if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                save_key = true;
            }
        },
    );
    if get_key {
        let _ = open::that_in_background(soloist::KEY_PAGE);
    }
    if paste_key {
        match widgets::clipboard_text() {
            Ok(text) if text.chars().any(char::is_whitespace) || text.contains("://") => {
                app.toast_error("That isn't a key: copy just the key from the Soloist API key page");
            }
            Ok(text) => {
                app.settings.soloist_key = text;
                save_key = true;
            }
            Err(err) => app.toast_error(err),
        }
    }
    let key = app.settings.soloist_key.trim().to_string();
    // The likeliest mix-up: the Client ID from signing in, which Spotify refuses to Soloist.
    let is_client_id = !key.is_empty() && app.config.webapi_client_id_value() == Some(key.as_str());
    if save_key && is_client_id {
        app.toast_error(
            "That's the Client ID Psst signs in with, not a Soloist key. Make one on the \
             Soloist API key page.",
        );
    } else if save_key {
        app.config.soloist_key = (!key.is_empty()).then_some(key);
        app.save_now();
        reattach(app);
        app.toast(if paste_key {
            "Key pasted and saved. Soloist restarts with it"
        } else {
            "Soloist key saved"
        });
    }
    if is_client_id {
        ui.add_space(6.0);
        status_line(
            ui,
            theme::DANGER,
            "This is the Client ID Psst signs in with. Soloist needs its own key from the \
             Soloist API key page.",
        );
        ui.add_space(6.0);
    }

    let fresh = app
        .settings
        .soloist_found
        .as_ref()
        .is_some_and(|(at, _)| at.elapsed() < std::time::Duration::from_secs(2));
    if !fresh || save_key {
        let found = soloist::wanted(&app.config)
            .map(|(exe, _)| exe)
            .or_else(soloist::default_binary)
            .filter(|p| p.is_file());
        app.settings.soloist_found = Some((std::time::Instant::now(), found));
    }
    let found = app
        .settings
        .soloist_found
        .as_ref()
        .and_then(|(_, f)| f.clone());
    let detail = match &found {
        Some(path) => format!("Using {}", path.display()),
        None => "Not installed yet. Psst can download it straight from Spotify.".to_string(),
    };
    let mut download = false;
    row(ui, "Soloist program", &detail, |ui| {
        match &app.settings.download {
            Some(Ok(p)) if *p < 100 => {
                ui.label(
                    egui::RichText::new(format!("Downloading… {p}%"))
                        .font(theme::body(12.5))
                        .color(theme::TEXT_DIM),
                );
            }
            _ => {
                let label = if found.is_some() {
                    "Update"
                } else {
                    "Download"
                };
                if widgets::button_with_icon(
                    ui,
                    Some(Icon::Folder),
                    label,
                    found.is_none(),
                    app.accent,
                )
                .on_hover_text("Downloads Soloist from Spotify's servers")
                .clicked()
                {
                    download = true;
                }
            }
        }
    });
    if let Some(Err(err)) = &app.settings.download {
        ui.label(
            egui::RichText::new(format!("Download failed: {err}"))
                .font(theme::body(12.0))
                .color(theme::DANGER),
        );
    }
    if download {
        start_download(app);
    }

    let mut save_path = false;
    let mut browse = false;
    row(
        ui,
        "Soloist location",
        "Point Psst at soloist.exe if it lives somewhere else. Leave empty to use the \
         downloaded copy or one next to Psst.",
        |ui| {
            if widgets::button(ui, "Save", false, app.accent).clicked() {
                save_path = true;
            }
            let (field, clicked) = widgets::field_with_action(
                ui,
                &mut app.settings.soloist_path,
                "Automatic",
                250.0,
                false,
                if cfg!(windows) { "Browse…" } else { "Paste" },
                app.accent,
            );
            browse = clicked;
            if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                save_path = true;
            }
        },
    );
    if browse {
        if cfg!(windows) {
            browse_for_soloist(app);
        } else {
            match widgets::clipboard_text() {
                Ok(text) => {
                    app.settings.soloist_path = text;
                    save_path = true;
                }
                Err(err) => app.toast_error(err),
            }
        }
    }
    if save_path {
        let path = app
            .settings
            .soloist_path
            .trim()
            .trim_matches('"')
            .trim()
            .to_string();
        app.settings.soloist_path = path.clone();
        app.config.soloist_path = (!path.is_empty()).then_some(path);
        app.settings.soloist_found = None;
        app.save_now();
        reattach(app);
        app.toast("Soloist location saved");
    }

    if app.player.kind == Some(EngineKind::Soloist) {
        row(
            ui,
            "Restart Soloist",
            "If playback gets stuck, this usually frees it.",
            |ui| {
                if widgets::button_with_icon(ui, Some(Icon::Refresh), "Restart", false, app.accent)
                    .clicked()
                {
                    app.player.restart_soloist();
                    app.toast("Restarting Soloist");
                }
            },
        );
    }

    group(ui, "Sound");
    let mut quality = app.config.quality;
    let options: Vec<(AudioQuality, &str)> =
        AudioQuality::ALL.iter().map(|q| (*q, q.label())).collect();
    row(
        ui,
        "Quality",
        "Lossless is CD quality FLAC through Soloist with Premium. The built-in player uses 320 kbps for anything above High.",
        |ui| {
            widgets::segmented(ui, &mut quality, &options, app.accent);
        },
    );
    if quality != app.config.quality {
        app.config.quality = quality;
        app.player.configure(&app.config);
        if app.player.kind == Some(EngineKind::Soloist) {
            app.toast("Soloist restarts to switch quality");
        }
    }
    let mut normalize = app.config.normalize;
    row(
        ui,
        "Even out loudness",
        "Plays every song at a similar volume.",
        |ui| {
            widgets::toggle(ui, &mut normalize, app.accent);
        },
    );
    if normalize != app.config.normalize {
        app.config.normalize = normalize;
        app.player.configure(&app.config);
    }

    group(ui, "Behaviour");
    row(ui, "Seek step", "How far the arrow keys jump.", |ui| {
        widgets::segmented(
            ui,
            &mut app.config.seek_step_secs,
            &[(5, "5 s"), (10, "10 s"), (15, "15 s"), (30, "30 s")],
            app.accent,
        );
    });
    row(
        ui,
        "Pick up where you left off",
        "Shows last session's song, paused at the same spot.",
        |ui| {
            widgets::toggle(ui, &mut app.config.resume_on_start, app.accent);
        },
    );
    let mut keys = app.config.media_keys;
    row(
        ui,
        "Media keys",
        "Play, pause and skip from your keyboard and the system's media panel.",
        |ui| {
            widgets::toggle(ui, &mut keys, app.accent);
        },
    );
    if keys != app.config.media_keys {
        app.config.media_keys = keys;
        app.toast("Takes effect after a restart");
    }
    let mut cache = app.config.soloist_cache_mb;
    row(
        ui,
        "Soloist cache",
        "Songs Soloist keeps on disk to start faster.",
        |ui| {
            widgets::segmented(
                ui,
                &mut cache,
                &[
                    (1024, "1 GB"),
                    (2048, "2 GB"),
                    (4096, "4 GB"),
                    (8192, "8 GB"),
                ],
                app.accent,
            );
        },
    );
    if cache != app.config.soloist_cache_mb {
        app.config.soloist_cache_mb = cache;
        if app.player.kind == Some(EngineKind::Soloist) {
            reattach(app);
        }
    }
}

fn engine_status(app: &App) -> (Color32, String) {
    if app.player.is_starting() {
        return (theme::BONE, "Starting the player…".into());
    }
    if let Some(err) = &app.player.engine_error {
        if !app.player.has_engine() {
            return (theme::DANGER, err.clone());
        }
    }
    match app.player.kind {
        Some(EngineKind::Soloist) => {
            let mut text = match &app.player.soloist.note {
                Some(Note::Ready) | None => "Playing through Soloist".to_string(),
                Some(Note::Starting) => "Soloist is starting…".to_string(),
                Some(Note::NeedsPairing) => {
                    "Soloist is waiting: pick “Psst” once in another Spotify app's device list"
                        .to_string()
                }
                Some(Note::Restarting(why)) => format!("Soloist is restarting ({why})"),
                Some(Note::LoginFailed) => "Spotify won't sign Soloist in with this key. It must \
                                            come from the Soloist API key page, made by the \
                                            Premium account you play with."
                    .to_string(),
                Some(Note::Expired) => "This Soloist build expired. Update it below.".to_string(),
                Some(Note::AnotherSession) => "Another Soloist is using this key.".to_string(),
                Some(Note::Exited(why)) => format!("Soloist stopped: {why}"),
                Some(other) => format!("{other:?}"),
            };
            if let Some(quality) = &app.player.soloist.quality {
                text.push_str(&format!(" · {quality}"));
            }
            if let Some(expires) = &app.player.soloist.expires {
                text.push_str(&format!(" · build expires in {expires}"));
            }
            let color = match app.player.soloist.note {
                Some(Note::Ready) | None => theme::OK,
                Some(Note::Starting) | Some(Note::NeedsPairing) | Some(Note::Restarting(_)) => {
                    theme::BONE
                }
                _ => theme::DANGER,
            };
            (color, text)
        }
        Some(EngineKind::Builtin) => (
            theme::OK,
            format!(
                "Playing through the built-in player · {} kbps",
                app.config.quality.builtin_bitrate()
            ),
        ),
        None => (theme::TEXT_FAINT, "No player running".into()),
    }
}

/// Opens the system's Open dialog for soloist.exe, on its own thread so the window keeps
/// drawing, and saves what was picked.
fn browse_for_soloist(app: &mut App) {
    if std::mem::replace(&mut app.settings.browsing, true) {
        return;
    }
    let current = std::path::PathBuf::from(app.settings.soloist_path.trim().trim_matches('"'));
    let start = current
        .parent()
        .filter(|dir| dir.is_dir())
        .map(std::path::Path::to_path_buf)
        .or_else(|| {
            let downloads = std::env::var_os("USERPROFILE")?;
            let downloads = std::path::Path::new(&downloads).join("Downloads");
            downloads.is_dir().then_some(downloads)
        });
    let window = app.window.clone();
    app.jobs.spawn_thread("soloist-browse", move || {
        let picked = pick_soloist(&window, start);
        Box::new(move |app: &mut App| {
            app.settings.browsing = false;
            let Some(path) = picked else {
                return;
            };
            let named = path.file_stem().is_some_and(|stem| {
                stem.to_string_lossy()
                    .to_ascii_lowercase()
                    .contains("soloist")
            });
            if !named {
                app.toast_error(format!(
                    "{} isn't soloist.exe. Pick the soloist.exe from Spotify's download.",
                    path.display()
                ));
                return;
            }
            let path = path.display().to_string();
            app.settings.soloist_path = path.clone();
            app.config.soloist_path = Some(path);
            app.settings.soloist_found = None;
            app.save_now();
            reattach(app);
            app.toast("Soloist location saved");
        })
    });
}

#[cfg(windows)]
fn pick_soloist(
    window: &winit::window::Window,
    start: Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title("Find soloist.exe")
        .add_filter("Soloist", &["exe"])
        .set_parent(window);
    if let Some(dir) = start {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_file()
}

#[cfg(not(windows))]
fn pick_soloist(
    _window: &winit::window::Window,
    _start: Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    None
}

fn reattach(app: &mut App) {
    if !app.signed_in {
        return;
    }
    let session = app.session.clone();
    let window = app.window.clone();
    app.player
        .reattach(&session, &app.config, &app.jobs, &window);
}

fn start_download(app: &mut App) {
    app.settings.download = Some(Ok(0));
    let jobs = app.jobs.clone();
    std::thread::Builder::new()
        .name("soloist-download".into())
        .spawn(move || {
            let progress_jobs = jobs.clone();
            let last = std::sync::atomic::AtomicU8::new(0);
            let result = soloist::download(|p| {
                if last.swap(p, std::sync::atomic::Ordering::Relaxed) != p {
                    progress_jobs.send(Box::new(move |app: &mut App| {
                        app.settings.download = Some(Ok(p.min(99)));
                    }));
                }
            });
            jobs.send(Box::new(move |app: &mut App| match result {
                Ok(path) => {
                    app.settings.download = Some(Ok(100));
                    app.settings.soloist_found = None;
                    app.toast(format!("Soloist installed at {}", path.display()));
                    if app.config.soloist_path.is_none() || app.config.uses_soloist() {
                        reattach(app);
                    }
                }
                Err(err) => app.settings.download = Some(Err(err)),
            }));
        })
        .ok();
}

fn lyrics(app: &mut App, ui: &mut Ui) {
    title(ui, "Lyrics", "The lyrics view that takes over the window.");
    row(
        ui,
        "Open in",
        "Auto opens Dynamic Lyrics for songs that have them, Simple for the rest.",
        |ui| {
            widgets::segmented(
                ui,
                &mut app.config.lyrics_mode,
                &[
                    (LyricsMode::Dynamic, "Dynamic"),
                    (LyricsMode::Simple, "Simple"),
                    (LyricsMode::Auto, "Auto"),
                ],
                app.accent,
            );
        },
    );
    row(
        ui,
        "Open when a song starts",
        "Jumps into the lyrics whenever you press play on something new.",
        |ui| {
            widgets::toggle(ui, &mut app.config.lyrics_open_on_play, app.accent);
        },
    );
    let mut size = app.config.lyrics_size;
    row(ui, "Text size", "", |ui| {
        widgets::segmented(
            ui,
            &mut size,
            &[
                (LyricsSize::Large, "Large"),
                (LyricsSize::Medium, "Medium"),
                (LyricsSize::Small, "Small"),
            ],
            app.accent,
        );
    });
    let mut left = app.config.lyrics_align_left;
    row(ui, "Alignment", "", |ui| {
        widgets::segmented(
            ui,
            &mut left,
            &[(false, "Centre"), (true, "Left")],
            app.accent,
        );
    });
    if size != app.config.lyrics_size || left != app.config.lyrics_align_left {
        app.config.lyrics_size = size;
        app.config.lyrics_align_left = left;
        app.lyrics.apply_config(&app.config);
    }
    let mut offset = app.config.lyrics_offset_ms;
    row(
        ui,
        "Timing",
        "Moves every song's lyrics earlier or later. In the lyrics view, [ and ] adjust just the song playing.",
        |ui| {
            if widgets::button(ui, "Reset", false, app.accent).clicked() {
                offset = 0;
            }
            let mut t = (offset as f32 + 2000.0) / 4000.0;
            if widgets::slider(ui, &mut t, 160.0, app.accent).changed() {
                offset = ((t * 4000.0 - 2000.0) / 50.0).round() as i32 * 50;
            }
            ui.label(
                egui::RichText::new(match offset {
                    0 => "On time".to_string(),
                    o if o > 0 => format!("{:.2} s later", o as f32 / 1000.0),
                    o => format!("{:.2} s earlier", -o as f32 / 1000.0),
                })
                .font(theme::body(12.5))
                .color(theme::TEXT_DIM),
            );
        },
    );
    if offset != app.config.lyrics_offset_ms {
        app.config.lyrics_offset_ms = offset;
        app.lyrics.apply_config(&app.config);
        if let Some(track) = app.player.now_track() {
            let own = app.dynamic.offset(&track.id);
            app.lyrics.set_offset(offset, own);
        }
    }
    row(
        ui,
        "Hide controls after",
        "The controls fade away when the mouse rests.",
        |ui| {
            widgets::segmented(
                ui,
                &mut app.config.lyrics_hide_controls_secs,
                &[(0, "Never"), (5, "5 s"), (3, "3 s"), (2, "2 s")],
                app.accent,
            );
        },
    );
}

fn dynamic(app: &mut App, ui: &mut Ui) {
    title(
        ui,
        "Dynamic Lyrics",
        "Songs you process get a lyric video built from the artist, album art, words and timing.",
    );
    let (done, total) = app.dynamic.progress();
    if total > 0 && done < total {
        let text = format!("Processing {} of {}…", done + 1, total);
        status_line(ui, app.accent, &text);
        ui.add_space(6.0);
        if widgets::button(ui, "Stop processing", false, app.accent).clicked() {
            app.dynamic.cancel();
        }
        ui.add_space(6.0);
    } else {
        status_line(
            ui,
            theme::TEXT_FAINT,
            &format!("{} songs processed", app.dynamic.count()),
        );
    }
    group(ui, "Look");
    let look = (
        app.config.dynamic_intensity,
        app.config.dynamic_reduce_motion,
        app.config.dynamic_no_flashes,
        app.config.dynamic_grain,
    );
    row(
        ui,
        "Intensity",
        "How hard the video hits on loud parts and choruses.",
        |ui| {
            widgets::segmented(
                ui,
                &mut app.config.dynamic_intensity,
                &[
                    (Intensity::Wild, "Wild"),
                    (Intensity::Balanced, "Balanced"),
                    (Intensity::Calm, "Calm"),
                ],
                app.accent,
            );
        },
    );
    row(
        ui,
        "Reduce motion",
        "Every line is one still picture whose words light up as they're sung.",
        |ui| {
            widgets::toggle(ui, &mut app.config.dynamic_reduce_motion, app.accent);
        },
    );
    row(
        ui,
        "No flashes",
        "Turns off white flashes and fast strobing.",
        |ui| {
            widgets::toggle(ui, &mut app.config.dynamic_no_flashes, app.accent);
        },
    );
    row(ui, "Film grain", "A fine grain over everything.", |ui| {
        widgets::toggle(ui, &mut app.config.dynamic_grain, app.accent);
    });
    let changed = look
        != (
            app.config.dynamic_intensity,
            app.config.dynamic_reduce_motion,
            app.config.dynamic_no_flashes,
            app.config.dynamic_grain,
        );
    if changed {
        // The lyrics view takes the new look at once.
        app.lyrics.apply_config(&app.config);
    }
    group(ui, "Processing");
    row(
        ui,
        "Process songs as they play",
        "Builds Dynamic Lyrics for every new song you listen to.",
        |ui| {
            widgets::toggle(ui, &mut app.config.dynamic_auto_process, app.accent);
        },
    );
    if cfg!(windows) && app.voice_timing {
        row(
            ui,
            "Time words from the vocals",
            "Once a song has played through, a speech model listens to its vocals and times every word. \
             One background CPU thread, about a minute a song. Fetches the 57 MB model the first time.",
            |ui| {
                widgets::toggle(ui, &mut app.config.dynamic_voice_timing, app.accent);
            },
        );
    }
    let liked = app.lib.liked.ready().cloned();
    let left = liked
        .as_ref()
        .map(|l| {
            l.iter()
                .filter(|t| !t.is_local && !app.dynamic.has(&t.id))
                .count()
        })
        .unwrap_or(0);
    row(
        ui,
        "Process Liked Songs",
        "Runs in the background, one song at a time. Playlists and albums have their own button.",
        |ui| {
            let label = if liked.is_none() {
                "Loading…".to_string()
            } else if left == 0 {
                "All done".to_string()
            } else {
                format!("Process {left}")
            };
            if widgets::button_with_icon(ui, Some(Icon::Sparkle), &label, left > 0, app.accent)
                .clicked()
                && left > 0
            {
                if let Some(list) = &liked {
                    let list: Vec<_> = list
                        .iter()
                        .filter(|t| !t.is_local && !app.dynamic.has(&t.id))
                        .cloned()
                        .collect();
                    app.dynamic.enqueue(list, &app.jobs, &app.config);
                }
            }
        },
    );
    let mut save_dir = false;
    let mut open = false;
    row(ui, "Saved in", "Each song gets its own folder.", |ui| {
        if widgets::button(ui, "Open", false, app.accent).clicked() {
            open = true;
        }
        if widgets::button(ui, "Save", false, app.accent).clicked() {
            save_dir = true;
        }
        widgets::field(ui, &mut app.settings.dynamic_dir, "Folder", 260.0, false);
    });
    if open {
        let _ = std::fs::create_dir_all(app.dynamic.dir());
        let _ = open::that_in_background(app.dynamic.dir());
    }
    if save_dir {
        let path = PathBuf::from(app.settings.dynamic_dir.trim());
        if path.as_os_str().is_empty() {
            app.config.dynamic_dir = None;
        } else {
            app.config.dynamic_dir = Some(path);
        }
        app.dynamic = Dynamic::open(app.config.dynamic_lyrics_dir());
        app.settings.dynamic_dir = app.config.dynamic_lyrics_dir().display().to_string();
        app.toast("Dynamic Lyrics folder changed");
        app.save_now();
    }
}

fn appearance(app: &mut App, ui: &mut Ui) {
    title(ui, "Appearance", "");
    let mut dark = app.config.dark;
    row(
        ui,
        "Dark mode",
        "Black pages. The lyrics keep their colours.",
        |ui| {
            widgets::toggle(ui, &mut dark, app.accent);
        },
    );
    if dark != app.config.dark {
        app.set_dark(dark);
    }
    let mut accent = app.config.accent;
    row(
        ui,
        "Accent",
        "From artwork follows the album art of what's playing.",
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let options = [
                (Accent::Bone, theme::BONE),
                (Accent::Iris, theme::IRIS),
                (Accent::Moss, theme::MOSS),
                (Accent::Lagoon, theme::LAGOON),
                (Accent::Ember, theme::EMBER),
            ];
            for (value, color) in options {
                let (r, response) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                ui.painter().circle_filled(r.center(), 10.0, color);
                if accent == value {
                    ui.painter()
                        .circle_stroke(r.center(), 12.0, Stroke::new(1.5, theme::TEXT));
                }
                if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    accent = value;
                }
            }
            let (r, response) = ui.allocate_exact_size(vec2(96.0, 26.0), Sense::click());
            let active = accent == Accent::FromArtwork;
            ui.painter().rect_filled(
                r,
                CornerRadius::same(13),
                if active {
                    theme::SURFACE_TOP
                } else {
                    theme::SURFACE_HI
                },
            );
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                "From artwork",
                theme::medium(12.0),
                if active { theme::TEXT } else { theme::TEXT_DIM },
            );
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                accent = Accent::FromArtwork;
            }
        },
    );
    if accent != app.config.accent {
        app.config.accent = accent;
        app.apply_accent();
    }
    let mut scale = app.config.ui_scale;
    row(ui, "Interface size", "", |ui| {
        widgets::segmented(
            ui,
            &mut scale,
            &[(0.9, "90%"), (1.0, "100%"), (1.1, "110%"), (1.25, "125%")],
            app.accent,
        );
    });
    if (scale - app.config.ui_scale).abs() > f32::EPSILON {
        app.config.ui_scale = scale;
        ui.ctx().set_zoom_factor(scale);
    }
    row(ui, "Covers in song lists", "", |ui| {
        widgets::toggle(ui, &mut app.config.show_track_covers, app.accent);
    });
    row(
        ui,
        "Compact song lists",
        "Shorter rows, without the artist line.",
        |ui| {
            widgets::toggle(ui, &mut app.config.compact_rows, app.accent);
        },
    );
    let mut animations = app.config.animations;
    row(
        ui,
        "Animations",
        "Hover fades and other small motion in the interface.",
        |ui| {
            widgets::toggle(ui, &mut animations, app.accent);
        },
    );
    if animations != app.config.animations {
        app.config.animations = animations;
        app.apply_accent();
    }
    row(
        ui,
        "Spotify's suggestions on Home",
        "Made for you, mixes and the rest under your pins.",
        |ui| {
            widgets::toggle(ui, &mut app.config.home_shelves, app.accent);
        },
    );
}

fn performance(app: &mut App, ui: &mut Ui) {
    title(
        ui,
        "Performance",
        "Psst draws only when something changes, on the GPU. These keep it out of a game's way.",
    );
    row(
        ui,
        "Lyrics frame rate",
        "The lyrics animate at up to this rate. The rest of the window only redraws when it changes.",
        |ui| {
            widgets::segmented(
                ui,
                &mut app.config.fps_cap,
                &[(FpsCap::Display, "Display"), (FpsCap::Fps60, "60"), (FpsCap::Fps30, "30")],
                app.accent,
            );
        },
    );
    row(
        ui,
        "In the background",
        "The lyrics' frame rate while another window has the focus, like a game.",
        |ui| {
            widgets::segmented(
                ui,
                &mut app.config.unfocused_fps,
                &[
                    (Unfocused::Same, "Same"),
                    (Unfocused::Fps30, "30"),
                    (Unfocused::Fps15, "15"),
                ],
                app.accent,
            );
        },
    );
    let mut gpu = app.config.gpu_power;
    row(
        ui,
        "Graphics card",
        "Power saving uses the integrated GPU on laptops. Applies after a restart.",
        |ui| {
            widgets::segmented(
                ui,
                &mut gpu,
                &[
                    (GpuPower::HighPerformance, "Fast"),
                    (GpuPower::LowPower, "Power saving"),
                ],
                app.accent,
            );
        },
    );
    if gpu != app.config.gpu_power {
        app.config.gpu_power = gpu;
        app.toast("Applies after a restart");
    }
    row(
        ui,
        "Stop drawing when hidden",
        "Nothing is drawn while Psst is minimized or covered.",
        |ui| {
            widgets::toggle(ui, &mut app.config.pause_when_covered, app.accent);
        },
    );
    let mut low = app.config.low_priority;
    row(
        ui,
        "Low priority",
        "Tells the system to favour other programs, like games, over Psst.",
        |ui| {
            widgets::toggle(ui, &mut low, app.accent);
        },
    );
    if low != app.config.low_priority {
        app.config.low_priority = low;
        if low {
            crate::platform::lower_priority();
        } else {
            app.toast("Applies after a restart");
        }
    }
    row(
        ui,
        "Show what drawing costs",
        "Frames each second and why they ran, and the time they take on the GPU and CPU, \
         in the window's corner. Updates once a second.",
        |ui| {
            widgets::toggle(ui, &mut app.config.show_frame_cost, app.accent);
        },
    );
}

fn storage(app: &mut App, ui: &mut Ui) {
    title(ui, "Storage", "What Psst keeps on this computer.");
    let Some(storage) = app.settings.storage.clone() else {
        if !app.settings.measuring {
            app.settings.measure(&app.jobs, &app.dynamic);
        }
        widgets::loading(ui);
        return;
    };
    // A bar split by what takes the space.
    let parts = [
        ("Dynamic Lyrics", storage.dynamic_total, app.accent),
        ("Audio cache", storage.audio_cache, theme::LAGOON),
        ("Soloist cache", storage.soloist_cache, theme::MOSS),
        (
            "Artwork and data",
            storage.metadata_cache,
            theme::TEXT_FAINT,
        ),
    ];
    let total: u64 = parts.iter().map(|p| p.1).sum();
    ui.label(
        egui::RichText::new(widgets::bytes(total))
            .font(theme::display(34.0))
            .color(theme::TEXT),
    );
    ui.add_space(10.0);
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
    ui.painter()
        .rect_filled(bar, CornerRadius::same(5), theme::SURFACE_HI);
    let mut x = bar.left();
    for (_, size, color) in parts {
        if total == 0 || size == 0 {
            continue;
        }
        let w = bar.width() * size as f32 / total as f32;
        // The ends of the bar are round.
        let (first, last) = (x < bar.left() + 0.5, x + w > bar.right() - 0.5);
        let (west, east) = (if first { 5 } else { 0 }, if last { 5 } else { 0 });
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(x, bar.top()), pos2(x + w, bar.bottom())),
            CornerRadius { nw: west, sw: west, ne: east, se: east },
            color,
        );
        x += w;
    }
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(20.0, 6.0);
        for (label, size, color) in parts {
            // Each in one piece, so none is broken across two lines.
            let text = format!("{label}  {}", widgets::bytes(size));
            let text = ui.painter().layout_no_wrap(text, theme::body(12.5), theme::TEXT_DIM);
            let (at, _) = ui.allocate_exact_size(vec2(15.0 + text.size().x, 16.0), Sense::hover());
            ui.painter()
                .circle_filled(pos2(at.left() + 4.0, at.center().y), 4.0, color);
            let top = at.center().y - text.size().y * 0.5;
            ui.painter().galley(pos2(at.left() + 15.0, top), text, theme::TEXT_DIM);
        }
    });
    if let Some(at) = storage.measured_at {
        ui.add_space(4.0);
        let mut again = false;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("Measured {}", widgets::ago(at)))
                    .font(theme::body(12.0))
                    .color(theme::TEXT_FAINT),
            );
            ui.add_space(6.0);
            again = widgets::link(ui, "Measure again", app.accent, 12.0).clicked();
        });
        if again {
            app.settings.measure(&app.jobs, &app.dynamic);
        }
    }
    ui.add_space(8.0);

    group(ui, "Caches");
    let mut clear_audio = false;
    row(
        ui,
        "Audio cache",
        &widgets::bytes(storage.audio_cache),
        |ui| {
            if widgets::button(ui, "Clear", false, app.accent).clicked() {
                clear_audio = true;
            }
        },
    );
    let mut clear_soloist = false;
    row(
        ui,
        "Soloist cache",
        &widgets::bytes(storage.soloist_cache),
        |ui| {
            if widgets::button(ui, "Clear", false, app.accent).clicked() {
                clear_soloist = true;
            }
        },
    );
    let mut clear_meta = false;
    row(
        ui,
        "Artwork and data",
        &widgets::bytes(storage.metadata_cache),
        |ui| {
            if widgets::button(ui, "Clear", false, app.accent).clicked() {
                clear_meta = true;
            }
        },
    );
    if (clear_audio || clear_meta || clear_soloist) && !app.settings.clearing {
        // Soloist holds its cache open while it runs: it empties it itself, between a stop
        // and a start.
        let soloist_too = clear_soloist && !app.player.clear_soloist_cache();
        app.settings.clearing = true;
        app.jobs.spawn_thread("clear-cache", move || {
            let empty = |dir: &std::path::Path| {
                if let Err(err) = std::fs::remove_dir_all(dir) {
                    if err.kind() != std::io::ErrorKind::NotFound {
                        log::warn!("cannot empty {}: {err}", dir.display());
                    }
                }
                let _ = std::fs::create_dir_all(dir);
            };
            if let Some(base) = Config::cache_dir() {
                if let Ok(entries) = std::fs::read_dir(&base) {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        let audio = matches!(name.as_str(), "audio" | "key" | "track" | "episode");
                        if ((audio && clear_audio) || (!audio && clear_meta))
                            && entry.path().is_dir()
                        {
                            empty(&entry.path());
                        }
                    }
                }
            }
            if soloist_too {
                empty(&soloist::home().join("cache"));
            }
            Box::new(|app: &mut App| {
                app.settings.clearing = false;
                app.toast("Cache cleared");
                app.settings.measure(&app.jobs, &app.dynamic);
            })
        });
    }
    if app.settings.clearing {
        status_line(ui, app.accent, "Clearing…");
    }

    group(ui, "Dynamic Lyrics");
    let mut delete_all = false;
    row(
        ui,
        &format!("{} songs", storage.entries.len()),
        &format!(
            "{} in {}",
            widgets::bytes(storage.dynamic_total),
            widgets::short_path(app.dynamic.dir())
        ),
        |ui| {
            if !storage.entries.is_empty()
                && widgets::button_with_icon(ui, Some(Icon::Trash), "Delete all", false, app.accent)
                    .clicked()
            {
                delete_all = true;
            }
        },
    );
    if delete_all {
        app.dynamic.clear_all(&app.jobs);
        app.settings.forget_films(None);
        if let Some(track) = app.player.now() {
            app.lyrics.film_removed(&track.id.0.to_base62());
        }
        app.toast("Dynamic Lyrics deleted");
        return;
    }
    if storage.entries.is_empty() {
        return;
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        widgets::field(
            ui,
            &mut app.settings.storage_filter,
            "Find a song",
            240.0,
            false,
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::segmented(
                ui,
                &mut app.settings.storage_sort,
                &[
                    (StorageSort::Largest, "Largest"),
                    (StorageSort::Newest, "Newest"),
                    (StorageSort::Name, "A–Z"),
                ],
                app.accent,
            );
        });
    });
    ui.add_space(8.0);
    let needle = app.settings.storage_filter.trim().to_lowercase();
    let mut shown: Vec<&Entry> = storage
        .entries
        .iter()
        .filter(|e| {
            needle.is_empty()
                || e.title.to_lowercase().contains(&needle)
                || e.artist.to_lowercase().contains(&needle)
        })
        .collect();
    match app.settings.storage_sort {
        StorageSort::Largest => shown.sort_by_key(|e| std::cmp::Reverse(e.size)),
        StorageSort::Newest => shown.sort_by_key(|e| std::cmp::Reverse(e.processed)),
        StorageSort::Name => {
            shown.sort_by_cached_key(|e| (e.title.to_lowercase(), e.artist.to_lowercase()))
        }
    }
    let mut delete: Option<TrackId> = None;
    for entry in shown {
        let (r, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        if !ui.is_rect_visible(r) {
            continue;
        }
        if response.hovered() {
            ui.painter()
                .rect_filled(r, CornerRadius::same(6), Color32::from_white_alpha(6));
        }
        widgets::text_clipped(
            ui,
            pos2(r.left() + 10.0, r.top() + 6.0),
            &entry.title,
            theme::medium(13.0),
            theme::TEXT,
            r.width() - 220.0,
        );
        widgets::text_clipped(
            ui,
            pos2(r.left() + 10.0, r.top() + 24.0),
            &entry.artist,
            theme::body(11.5),
            theme::TEXT_DIM,
            r.width() - 220.0,
        );
        ui.painter().text(
            pos2(r.right() - 56.0, r.top() + 7.0),
            Align2::RIGHT_TOP,
            widgets::bytes(entry.size),
            theme::body(12.0),
            theme::TEXT_DIM,
        );
        let made = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(entry.processed);
        ui.painter().text(
            pos2(r.right() - 56.0, r.top() + 25.0),
            Align2::RIGHT_TOP,
            widgets::ago(made),
            theme::body(11.0),
            theme::TEXT_FAINT,
        );
        let bin = Rect::from_center_size(pos2(r.right() - 24.0, r.center().y), vec2(28.0, 28.0));
        let hit = ui.interact(
            bin,
            Id::unique(("dyn-del", entry.id.0.to_base62())),
            Sense::click(),
        );
        widgets::paint_icon_button(ui, bin, &hit, Icon::Trash, None, true);
        if hit.on_hover_text("Delete").clicked() {
            delete = Some(entry.id);
        }
    }
    if let Some(id) = delete {
        app.dynamic.remove(&id, &app.jobs);
        app.lyrics.film_removed(&id.0.to_base62());
        app.settings.forget_films(Some(&id));
    }
}

fn account(app: &mut App, ui: &mut Ui) {
    title(ui, "Account", "");
    if let Some(barred) = app.barred {
        status_line(ui, theme::DANGER, barred.why());
        ui.add_space(10.0);
    }
    let profile = app.lib.profile.ready().cloned();
    let name = profile
        .as_ref()
        .map(|p| p.display_name.to_string())
        .or_else(|| app.config.username().map(String::from))
        .unwrap_or_else(|| "Signed in".into());
    let email = profile
        .as_ref()
        .map(|p| p.email.to_string())
        .unwrap_or_default();
    row(ui, &name, &email, |ui| {
        if widgets::button(ui, "Sign out", false, app.accent).clicked() {
            app.sign_out();
        }
    });
    let mut save = false;
    row(
        ui,
        "Developer app",
        "The Client ID Psst uses for the Web API. Changing it signs you in again.",
        |ui| {
            if widgets::button(ui, "Save", false, app.accent).clicked() {
                save = true;
            }
            widgets::field(ui, &mut app.settings.client_id, "Client ID", 280.0, false);
        },
    );
    if save {
        let id = app.settings.client_id.trim().to_string();
        if id != app.config.webapi_client_id.clone().unwrap_or_default() {
            app.login.client_id = id;
            app.sign_out();
        }
    }
}

fn lastfm(app: &mut App, ui: &mut Ui) {
    title(ui, "Last.fm", "Scrobble what you play.");
    let connected = app.config.lastfm_session_key.is_some();
    if connected {
        status_line(ui, theme::OK, "Connected");
    } else {
        status_line(ui, theme::TEXT_FAINT, "Not connected");
    }
    if let Some(status) = &app.settings.lastfm_status {
        ui.label(
            egui::RichText::new(status)
                .font(theme::body(12.0))
                .color(theme::TEXT_DIM),
        );
    }
    let mut enable = app.config.lastfm_enable;
    row(
        ui,
        "Scrobble",
        "Sends each song to Last.fm after you've heard half of it.",
        |ui| {
            widgets::toggle(ui, &mut enable, app.accent);
        },
    );
    if enable != app.config.lastfm_enable {
        app.config.lastfm_enable = enable;
        app.player.configure_lastfm(&app.config);
    }
    row(ui, "API key", "From last.fm/api/account/create", |ui| {
        widgets::field(ui, &mut app.settings.lastfm_key, "API key", 280.0, false);
    });
    row(ui, "Shared secret", "", |ui| {
        widgets::field(ui, &mut app.settings.lastfm_secret, "Secret", 280.0, true);
    });
    let mut connect = false;
    let mut disconnect = false;
    row(
        ui,
        if connected { "Reconnect" } else { "Connect" },
        "Opens Last.fm in your browser to allow Psst.",
        |ui| {
            if connected && widgets::button(ui, "Disconnect", false, app.accent).clicked() {
                disconnect = true;
            }
            if widgets::button(ui, "Connect", !connected, app.accent).clicked() {
                connect = true;
            }
        },
    );
    if disconnect {
        app.config.lastfm_session_key = None;
        app.config.lastfm_enable = false;
        app.player.configure_lastfm(&app.config);
    }
    if connect {
        let key = app.settings.lastfm_key.trim().to_string();
        let secret = app.settings.lastfm_secret.trim().to_string();
        if key.is_empty() || secret.is_empty() {
            app.settings.lastfm_status = Some("Enter the API key and shared secret first.".into());
            return;
        }
        app.config.lastfm_api_key = Some(key.clone());
        app.config.lastfm_api_secret = Some(secret.clone());
        app.settings.lastfm_status = Some("Waiting for Last.fm in your browser…".into());
        let port = 8889;
        let callback = format!("http://127.0.0.1:{port}/lastfm_callback");
        match psst_core::lastfm::generate_lastfm_auth_url(&key, &callback) {
            Ok(url) => {
                let jobs = app.jobs.clone();
                std::thread::spawn(move || {
                    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
                    let result = psst_core::lastfm::get_lastfm_token_listener(
                        address,
                        std::time::Duration::from_secs(300),
                    )
                    .and_then(|token| {
                        psst_core::lastfm::exchange_token_for_session(&key, &secret, &token)
                    })
                    .map_err(|e| e.to_string());
                    jobs.send(Box::new(move |app: &mut App| match result {
                        Ok(session) => {
                            app.config.lastfm_session_key = Some(session);
                            app.config.lastfm_enable = true;
                            app.player.configure_lastfm(&app.config);
                            app.settings.lastfm_status = None;
                            app.save_now();
                            app.toast("Last.fm connected");
                        }
                        Err(err) => {
                            app.settings.lastfm_status = Some(format!("Couldn't connect: {err}"))
                        }
                    }));
                });
                let _ = open::that_in_background(url);
            }
            Err(err) => app.settings.lastfm_status = Some(err.to_string()),
        }
    }
}

fn advanced(app: &mut App, ui: &mut Ui) {
    title(ui, "Advanced", "");
    let mut save_proxy = false;
    row(
        ui,
        "SOCKS proxy",
        "For example socks5://127.0.0.1:1080. Applies after a restart.",
        |ui| {
            if widgets::button(ui, "Save", false, app.accent).clicked() {
                save_proxy = true;
            }
            widgets::field(ui, &mut app.settings.proxy, "None", 240.0, false);
        },
    );
    if save_proxy {
        let proxy = app.settings.proxy.trim().to_string();
        app.config.proxy = (!proxy.is_empty()).then_some(proxy);
        app.toast("Applies after a restart");
    }
    row(
        ui,
        "Longest list",
        "Playlists and Liked Songs stop loading after this many songs. Fewer opens huge lists faster.",
        |ui| {
            if widgets::segmented(
                ui,
                &mut app.config.paginated_limit,
                &[(2000, "2,000"), (5000, "5,000"), (10_000, "10,000")],
                app.accent,
            )
            .changed()
            {
                crate::webapi::WebApi::global().set_list_cap(app.config.paginated_limit);
            }
        },
    );
    row(
        ui,
        "Settings folder",
        &Config::config_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        |ui| {
            if widgets::button(ui, "Open", false, app.accent).clicked() {
                if let Some(dir) = Config::config_dir() {
                    let _ = open::that_in_background(dir);
                }
            }
        },
    );
    row(
        ui,
        "Psst log",
        "What Psst did this run: Dynamic Lyrics, listening and word timing.",
        |ui| {
            if widgets::button(ui, "Open", false, app.accent).clicked() {
                match Config::config_dir().map(|d| d.join(crate::LOG_FILE)) {
                    Some(log) if log.is_file() => {
                        let _ = open::that_in_background(log);
                    }
                    _ => app.toast("No log yet"),
                }
            }
        },
    );
    row(
        ui,
        "Soloist log",
        "What Soloist printed, with your key removed.",
        |ui| {
            if widgets::button(ui, "Open", false, app.accent).clicked() {
                let log = soloist::home().join("soloist.log");
                if log.is_file() {
                    let _ = open::that_in_background(log);
                } else {
                    app.toast("No Soloist log yet");
                }
            }
        },
    );
    let mut reset = false;
    row(
        ui,
        "Reset settings",
        "Everything back to how it started. You stay signed in.",
        |ui| {
            if widgets::button(ui, "Reset", false, app.accent).clicked() {
                reset = true;
            }
        },
    );
    if reset {
        app.config.reset_keeping_login();
        app.settings = SettingsUi::default();
        app.apply_accent();
        ui.ctx().set_zoom_factor(app.config.ui_scale);
        app.save_now();
        app.toast("Settings reset");
    }
}

fn shortcuts(ui: &mut Ui) {
    title(ui, "Shortcuts", "");
    let ctrl = if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl"
    };
    let rows: Vec<(String, &str)> = vec![
        ("Space".into(), "Play or pause"),
        ("← →".into(), "Seek back or forward"),
        (format!("{ctrl} ← →"), "Previous or next song"),
        (format!("{ctrl} ↑ ↓"), "Louder or quieter"),
        ("M".into(), "Mute"),
        ("Alt ← →".into(), "Back or forward a page"),
        (format!("{ctrl} F"), "Search"),
        (format!("{ctrl} L"), "Open or close the lyrics"),
        (format!("{ctrl} A"), "Select every song in a list"),
        ("Esc".into(), "Leave the lyrics, or clear a selection"),
        ("F5".into(), "Reload the page"),
        ("F".into(), "In lyrics: full screen"),
        ("↑ ↓".into(), "In lyrics: jump a line"),
        (
            "[ ]".into(),
            "In lyrics: lyrics earlier or later for this song",
        ),
        ("Wheel".into(), "In Dynamic Lyrics: louder or quieter"),
        ("Double-click".into(), "Play a song"),
        (
            "Right-click".into(),
            "Song options: playlists, radio, Dynamic Lyrics",
        ),
        (
            "Paste a link".into(),
            "In search: open a Spotify song, album, artist or playlist",
        ),
    ];
    for (keys, what) in rows {
        ui.add_space(9.0);
        ui.horizontal(|ui| {
            let font = theme::semibold(12.0);
            let size = widgets::measure(ui, &keys, font.clone());
            let (r, _) =
                ui.allocate_exact_size(vec2(size.x.max(24.0) + 18.0, 26.0), Sense::hover());
            ui.painter().rect(
                r,
                CornerRadius::same(5),
                theme::SURFACE_HI,
                Stroke::new(1.0, theme::BORDER),
                egui::StrokeKind::Inside,
            );
            ui.painter()
                .text(r.center(), Align2::CENTER_CENTER, &keys, font, theme::TEXT);
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(what)
                    .font(theme::body(13.0))
                    .color(theme::TEXT_DIM),
            );
        });
        ui.add_space(9.0);
        super::hairline(ui);
    }
}

fn about(app: &mut App, ui: &mut Ui) {
    let (mark, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
    icons::logo(ui.painter(), mark, app.accent);
    ui.add_space(14.0);
    title(
        ui,
        "Psst",
        &format!("Version {}", env!("CARGO_PKG_VERSION")),
    );
    ui.label(
        egui::RichText::new(format!("Drawing with {}", app.gpu.adapter))
            .font(theme::body(12.5))
            .color(theme::TEXT_FAINT),
    );
    ui.add_space(12.0);
    ui.label(
        egui::RichText::new(
            "A fast Spotify player, free for anyone to use, change and share, but not to sell. Built \
             on psst by Jan Pochyla and contributors, which is under the MIT license. Fonts: Inter, \
             Sofia Sans, and those of Dynamic Lyrics from Google Fonts, under the SIL Open Font \
             License or Apache 2.0. Lines of Japanese, Chinese and Thai are broken by the models of \
             BudouX, under Apache 2.0.",
        )
        .font(theme::body(13.0))
        .color(theme::TEXT_DIM),
    );
    ui.add_space(14.0);
    if widgets::link(
        ui,
        "github.com/bottlemaster-22/psst-karaoke",
        app.accent,
        13.0,
    )
    .clicked()
    {
        let _ = open::that_in_background("https://github.com/bottlemaster-22/psst-karaoke");
    }
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new("Psst isn't made by or connected with Spotify.")
            .font(theme::body(12.0))
            .color(theme::TEXT_FAINT),
    );
    ui.add_space(26.0);
    title(ui, "The singers", "Who dances in Dynamic Lyrics, and whose work that is.");
    for (text, link, to) in SINGERS {
        ui.label(egui::RichText::new(*text).font(theme::body(13.0)).color(theme::TEXT_DIM));
        ui.add_space(3.0);
        if widgets::link(ui, link, app.accent, 13.0).clicked() {
            let _ = open::that_in_background(to);
        }
        ui.add_space(12.0);
    }
}

/// The figures on stage: what is said of each, and where it comes from.
const SINGERS: &[(&str, &str, &str)] = &[
    (
        "Hatsune Miku: the model \u{201c}Hatsune Miku - Idle Animation\u{201d} by fatymazali, under CC BY 4.0. \
         Changed: joints for her hair and clothes, a mouth and eyes that move, plain dark shorts \
         under her skirt, smaller pictures and coarser cuts.",
        "sketchfab.com/fatymazali",
        "https://sketchfab.com/3d-models/hatsune-miku-idle-animation-b06131c534314462b43005a404c6e84b",
    ),
    (
        "Kasane Teto: the model \u{201c}Kasane Teto\u{201d} by xunbile, under CC BY 4.0. Changed: joints for \
         her hair and clothes, smaller pictures and coarser cuts.",
        "sketchfab.com: Kasane Teto",
        "https://sketchfab.com/3d-models/kasane-teto-c29fb90fb1dc49ca8bd750efe569be4b",
    ),
    (
        "Their dances: moves of real dancers from AIST++ by Google LLC, under CC BY 4.0. Changed: \
         fitted to the two models, smoothed, laid onto the beat and kept clear of hair and clothes.",
        "google.github.io/aistplusplus_dataset",
        "https://google.github.io/aistplusplus_dataset/",
    ),
    (
        "This app features an adaptation of Hatsune Miku, \u{a9} Crypton Future Media, Inc. 2007, \
         licensed under a CC BY-NC.",
        "piapro.net",
        "https://piapro.net/intl/en_for_creators.html",
    ),
    (
        "Kasane Teto was drawn by \u{7dda} and voiced by \u{5c0f}\u{5c71}\u{4e43}\u{821e}\u{4e16}, and is looked after by TWINDRILL. With the two \
         of them in it, this app is not for sale.",
        "kasaneteto.jp",
        "https://kasaneteto.jp/guidelines/character.html",
    ),
];
