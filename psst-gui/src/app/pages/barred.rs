//! What to do when Spotify turns the account away from everything. Nobody could guess it from
//! a song that does not play.

use egui::{vec2, RichText, Ui};

use super::{
    super::{login, widgets, App},
    TOP,
};
use crate::{error::Barred, icons::Icon, theme};

type Step = (&'static str, &'static str);

/// What it says in large, what that means, and how to put it right.
fn advice(barred: Barred) -> (&'static str, &'static str, &'static [Step]) {
    match barred {
        Barred::NotListed => (
            "You're not on the list yet",
            "The Client ID Psst signed in with belongs to a developer app, and Spotify only lets \
             the people on that app's list use it. This account isn't on it, so nothing plays.",
            &[
                (
                    "Open the app",
                    "Whoever made it goes to developer.spotify.com/dashboard, picks the app, \
                     then Settings and User Management.",
                ),
                (
                    "Add this account",
                    "A name, and the exact email address of its Spotify account. An app takes up \
                     to five people.",
                ),
                (
                    "Check again",
                    "Often it works at once. Spotify can also take a few hours.",
                ),
            ],
        ),
        Barred::OwnerWithoutPremium => (
            "This Client ID is switched off",
            "It belongs to a developer app made by an account without Premium, and Spotify \
             switches those off. Until it is back, nothing plays.",
            &[
                (
                    "Get Premium for the account that made the app",
                    "Spotify can take a few hours to switch the app back on after that.",
                ),
                (
                    "Or use another Client ID",
                    "One from an app made by an account with Premium. If that isn't yours, its \
                     owner has to add you under Settings and User Management first.",
                ),
            ],
        ),
    }
}

/// Stands on Home in place of the song while the account is turned away.
pub fn notice(app: &mut App, ui: &mut Ui, barred: Barred) {
    let (title, detail, steps) = advice(barred);
    let width = ui.available_width();
    ui.add_space(TOP + 10.0);
    widgets::Poster::fit(ui, title, vec2(width, 200.0), 2, 40.0..=104.0).show(ui, theme::TEXT);
    ui.add_space(20.0);
    ui.scope(|ui| {
        ui.set_max_width(width.min(620.0));
        let say = |ui: &mut Ui, text: &str, size: f32| {
            ui.label(RichText::new(text).font(theme::body(size)).color(theme::TEXT_DIM));
        };
        say(ui, detail, 15.0);
        ui.add_space(26.0);
        for (i, (title, detail)) in steps.iter().enumerate() {
            login::step_title(ui, &(i + 1).to_string(), title);
            say(ui, detail, 13.5);
            ui.add_space(18.0);
        }
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        let again = if app.checking { "Checking…" } else { "Check again" };
        let mut button = |icon, label, first| {
            widgets::button_with_icon(ui, Some(icon), label, first, app.accent).clicked()
        };
        let again = button(Icon::Refresh, again, true);
        let open = button(Icon::Link, "Open the dashboard", false);
        let other = button(Icon::User, "Use another Client ID", false);
        if again {
            app.check_access();
        }
        if open {
            let _ = open::that_in_background(login::DASHBOARD);
        }
        if other {
            app.sign_out();
        }
    });
    ui.add_space(34.0);
}
