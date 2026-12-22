//! Signing in: Spotify's own login in the browser for playback, then the user's developer app
//! for the Web API.

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    time::Duration,
};

use egui::{vec2, Align2, CornerRadius, Id, Sense, Stroke, StrokeKind, Ui};
use psst_core::{connection::Credentials, oauth, session::SessionConfig};

use super::{widgets, App};
use crate::{
    data::{config::authenticate_and_get_credentials, Config},
    theme,
};

const PORT: u16 = 8888;
pub const REDIRECT: &str = "http://127.0.0.1:8888/login";
pub const DASHBOARD: &str = "https://developer.spotify.com/dashboard";

#[derive(Default)]
pub struct Login {
    pub client_id: String,
    pub busy: bool,
    pub step: Option<String>,
    pub error: Option<String>,
    filled: bool,
}

fn valid_client_id(id: &str) -> bool {
    id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn start(app: &mut App) {
    let client_id = app.login.client_id.trim().to_string();
    if !valid_client_id(&client_id) {
        app.login.error = Some(
            "That doesn't look like a Client ID. It's the 32 letters and numbers on your app's page."
                .into(),
        );
        return;
    }
    app.login.busy = true;
    app.login.error = None;
    app.login.step = Some("Finish logging in to Spotify in your browser…".into());
    let (auth_url, verifier) = oauth::generate_session_auth_url(PORT);
    if open::that(&auth_url).is_err() {
        app.login.busy = false;
        app.login.error = Some("Couldn't open your browser.".into());
        return;
    }
    let proxy_url = app.config.proxy_url();
    let jobs = app.jobs.clone();
    std::thread::Builder::new()
        .name("login".into())
        .spawn(move || {
            let step = |text: &'static str| {
                jobs.send(Box::new(move |app: &mut App| {
                    app.login.step = Some(text.into());
                }));
            };
            let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), PORT);
            let result = (|| -> Result<_, String> {
                let code = oauth::get_authcode_listener(address, Duration::from_secs(300))
                    .map_err(|e| format!("Spotify's login didn't come back: {e}"))?;
                step("Connecting to Spotify…");
                let token = oauth::exchange_session_code_for_token(PORT, code, verifier)
                    .map_err(|e| e.to_string())?;
                let mut tries = 3;
                let credentials = loop {
                    match authenticate_and_get_credentials(SessionConfig {
                        login_creds: Credentials::from_access_token(token.clone()),
                        proxy_url: proxy_url.clone(),
                    }) {
                        Ok(credentials) => break credentials,
                        Err(err) if tries > 1 => {
                            log::warn!("login failed, retrying: {err}");
                            tries -= 1;
                            std::thread::sleep(Duration::from_millis(600));
                        }
                        Err(err) => return Err(err),
                    }
                };
                step("Now allow your own app in the browser…");
                let (url, verifier) = oauth::generate_webapi_auth_url(&client_id, PORT);
                open::that(&url).map_err(|e| e.to_string())?;
                let webapi = oauth::get_authcode_listener(address, Duration::from_secs(300))
                    .and_then(|code| {
                        oauth::exchange_webapi_code_for_token(&client_id, PORT, code, verifier)
                    })
                    .map_err(|e| {
                        format!(
                            "Your app didn't sign in ({e}). Check that Web API is turned on for it and that {REDIRECT} is one of its redirect URIs."
                        )
                    })?;
                Ok((client_id, credentials, webapi))
            })();
            jobs.send(Box::new(move |app: &mut App| {
                app.login.busy = false;
                app.login.step = None;
                match result {
                    Ok((client_id, credentials, token)) => {
                        app.config.webapi_client_id = Some(client_id);
                        app.config.store_credentials(credentials);
                        app.config.store_webapi_token(token);
                        app.save_now();
                        app.sign_in();
                    }
                    Err(err) => app.login.error = Some(err),
                }
            }));
        })
        .ok();
}

pub fn page(app: &mut App, ui: &mut Ui) {
    if !app.login.filled {
        app.login.filled = true;
        if let Some(id) = app.config.webapi_client_id_value() {
            app.login.client_id = id.to_string();
        }
    }
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let width = 460.0_f32.min(ui.available_width() - 48.0);
            let top = ((ui.available_height() - 600.0) * 0.42).max(theme::TITLE_BAR + 12.0);
            ui.add_space(top);
            ui.vertical_centered(|ui| {
                ui.set_max_width(width);
                ui.allocate_ui_with_layout(
                    vec2(width, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| form(app, ui, width),
                );
            });
            ui.add_space(40.0);
        });
}

fn form(app: &mut App, ui: &mut Ui, width: f32) {
    widgets::Poster::fit(ui, "Sign in to Spotify", vec2(width, 80.0), 1, 40.0..=92.0)
        .show(ui, theme::TEXT);
    ui.add_space(16.0);
    ui.label(
        egui::RichText::new(
            "Psst needs a Spotify Premium account, plus a free developer app of your own so the \
             Web API doesn't rate limit you.",
        )
        .font(theme::body(14.0))
        .color(theme::TEXT_DIM),
    );
    ui.add_space(30.0);

    step_title(ui, "1", "Make a Spotify app");
    ui.label(
        egui::RichText::new(
            "On developer.spotify.com/dashboard, create an app, tick Web API, and add this \
             redirect URI:",
        )
        .font(theme::body(13.0))
        .color(theme::TEXT_DIM),
    );
    ui.add_space(8.0);
    let (row, response) = ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
    let hover = response.hovered();
    ui.painter().rect(
        row,
        CornerRadius::same(8),
        theme::SURFACE,
        Stroke::new(
            1.0,
            if hover {
                theme::BORDER
            } else {
                theme::HAIRLINE
            },
        ),
        StrokeKind::Inside,
    );
    ui.painter().text(
        row.left_center() + vec2(12.0, 0.0),
        Align2::LEFT_CENTER,
        REDIRECT,
        theme::body(13.0),
        theme::TEXT,
    );
    let copied_id = Id::unique("redirect-copied");
    let copied = ui
        .data(|d| d.get_temp::<f64>(copied_id))
        .is_some_and(|t| ui.input(|i| i.time) - t < 1.5);
    ui.painter().text(
        row.right_center() - vec2(12.0, 0.0),
        Align2::RIGHT_CENTER,
        if copied { "Copied" } else { "Copy" },
        theme::medium(12.0),
        if copied { app.accent } else { theme::TEXT_DIM },
    );
    if response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        ui.ctx().copy_text(REDIRECT.to_string());
        let now = ui.input(|i| i.time);
        ui.data_mut(|d| d.insert_temp(copied_id, now));
        ui.ctx().request_repaint_after(Duration::from_millis(1600));
    }
    ui.add_space(8.0);
    if widgets::link(ui, "Open the Spotify dashboard", app.accent, 12.5).clicked() {
        let _ = open::that_in_background(DASHBOARD);
    }
    ui.add_space(24.0);

    step_title(ui, "2", "Paste its Client ID");
    let (field, paste) = widgets::field_with_action(
        ui,
        &mut app.login.client_id,
        "Client ID",
        width,
        false,
        "Paste",
        app.accent,
    );
    if field.changed() {
        app.login.error = None;
    }
    if paste {
        match widgets::clipboard_text() {
            Ok(text) => {
                app.login.client_id = text;
                app.login.error = None;
            }
            Err(err) => app.login.error = Some(err),
        }
    }
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(
            "A friend's works too, once they have added your Spotify email to their app, under \
             Settings and User Management.",
        )
        .font(theme::body(12.5))
        .color(theme::TEXT_FAINT),
    );
    ui.add_space(24.0);

    step_title(ui, "3", "Sign in");
    ui.add_space(2.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 46.0), Sense::click());
    let busy = app.login.busy;
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered() && !busy);
    let fill = if busy {
        theme::SURFACE_HI
    } else {
        theme::mix(app.accent, egui::Color32::WHITE, hover * 0.1)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(23), fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        if busy {
            "Waiting for Spotify…"
        } else {
            "Sign in with Spotify"
        },
        theme::semibold(14.0),
        if busy {
            theme::TEXT_DIM
        } else {
            theme::on(app.accent)
        },
    );
    if (response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
        || enter)
        && !busy
    {
        start(app);
    }
    ui.add_space(14.0);
    if let Some(step) = &app.login.step {
        ui.label(
            egui::RichText::new(step)
                .font(theme::body(13.0))
                .color(theme::TEXT_DIM),
        );
    }
    if let Some(error) = &app.login.error {
        ui.label(
            egui::RichText::new(error)
                .font(theme::body(13.0))
                .color(theme::DANGER),
        );
    }
    ui.add_space(28.0);
    ui.label(
        egui::RichText::new(format!(
            "Settings are kept in {}",
            Config::config_dir()
                .map(|p| widgets::short_path(&p))
                .unwrap_or_default()
        ))
        .font(theme::body(11.5))
        .color(theme::TEXT_FAINT),
    );
}

pub(super) fn step_title(ui: &mut Ui, number: &str, title: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let at = rect.left_center();
    let number = widgets::poster_text(ui.painter(), at, egui::Align::Min, number, 30.0, theme::TEXT_FAINT);
    ui.painter().text(
        egui::pos2(number.right() + 12.0, at.y),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(16.0),
        theme::TEXT,
    );
    ui.add_space(8.0);
}
