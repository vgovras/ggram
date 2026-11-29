use gettextrs::gettext;
use relm4::adw;
use relm4::adw::prelude::*;
use relm4::gtk::{self, gdk};

use crate::features::chat::wallpaper;
use crate::modules::preferences::{self, Accent, Preferences, Theme};

fn theme_labels() -> [String; 3] {
    [gettext("System"), gettext("Light"), gettext("Dark")]
}

fn accent_labels() -> [String; 5] {
    [
        gettext("Blue"),
        gettext("Teal"),
        gettext("Purple"),
        gettext("Pink"),
        gettext("Orange"),
    ]
}

thread_local! {
    /// Overrides the accent and wallpaper tokens; replaced on every change.
    static ACCENT_PROVIDER: gtk::CssProvider = {
        let provider = gtk::CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        provider
    };
}

pub fn group() -> adw::PreferencesGroup {
    let preferences = preferences::load();
    let theme = combo_row(
        &gettext("Theme"),
        &theme_labels(),
        Theme::ALL.iter().position(|t| *t == preferences.theme),
    );
    theme.connect_selected_notify(|row| {
        if let Some(&theme) = Theme::ALL.get(row.selected() as usize) {
            change(|preferences| preferences.theme = theme);
        }
    });

    let accent = combo_row(
        &gettext("Accent Color"),
        &accent_labels(),
        Accent::ALL.iter().position(|a| *a == preferences.accent),
    );
    accent.connect_selected_notify(|row| {
        if let Some(&accent) = Accent::ALL.get(row.selected() as usize) {
            change(|preferences| preferences.accent = accent);
        }
    });

    let wallpaper = adw::SwitchRow::builder()
        .title(gettext("Chat Wallpaper"))
        .active(preferences.wallpaper)
        .build();
    wallpaper.connect_active_notify(|row| {
        let is_on = row.is_active();
        change(|preferences| preferences.wallpaper = is_on);
    });

    let group = adw::PreferencesGroup::builder()
        .title(gettext("Appearance"))
        .build();
    group.add(&theme);
    group.add(&accent);
    group.add(&wallpaper);
    group
}

/// Applies the color scheme, accent override and wallpaper: at startup and after every change.
pub fn apply(preferences: &Preferences) {
    adw::StyleManager::default().set_color_scheme(match preferences.theme {
        Theme::System => adw::ColorScheme::Default,
        Theme::Light => adw::ColorScheme::ForceLight,
        Theme::Dark => adw::ColorScheme::ForceDark,
    });
    let css = format!(
        "{}\n{}",
        accent_css(preferences.accent),
        wallpaper::css(preferences.wallpaper)
    );
    ACCENT_PROVIDER.with(|provider| provider.load_from_string(&css));
}

fn change(change: impl FnOnce(&mut Preferences)) {
    apply(&preferences::update(change));
}

fn combo_row(title: &str, labels: &[String], selected: Option<usize>) -> adw::ComboRow {
    let items: Vec<&str> = labels.iter().map(String::as_str).collect();
    adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(&items))
        .selected(selected.unwrap_or_default() as u32)
        .build()
}

/// One accent theme of the design (`renderVals` in mockups/Main.dc.html): the accent and its
/// gradient partner, the accent text for each theme, and the two wallpaper tints.
struct Palette {
    accent: &'static str,
    second: &'static str,
    text_light: &'static str,
    text_dark: &'static str,
    wallpaper: [&'static str; 2],
    wallpaper_dark: [&'static str; 2],
}

fn palette(accent: Accent) -> Palette {
    match accent {
        Accent::Blue => Palette {
            accent: "#1c71d8",
            second: "#4a3fc4",
            text_light: "#1560b0",
            text_dark: "#78baf7",
            wallpaper: ["#d3e3f6", "#e6ddf6"],
            wallpaper_dark: ["#18212e", "#1a1a23"],
        },
        Accent::Teal => Palette {
            accent: "#0e7a86",
            second: "#1a6e9e",
            text_light: "#0b6670",
            text_dark: "#6fd4de",
            wallpaper: ["#d0ebe8", "#d9e6f3"],
            wallpaper_dark: ["#172226", "#181c22"],
        },
        Accent::Purple => Palette {
            accent: "#813d9c",
            second: "#b02f6c",
            text_light: "#6f2f8a",
            text_dark: "#d7a6ec",
            wallpaper: ["#e9dbf2", "#f6dbe6"],
            wallpaper_dark: ["#221c28", "#20191f"],
        },
        Accent::Pink => Palette {
            accent: "#b02f6c",
            second: "#b8341e",
            text_light: "#9a2a5e",
            text_dark: "#f5a3c7",
            wallpaper: ["#f6dbe6", "#fbe3d4"],
            wallpaper_dark: ["#271a23", "#20191b"],
        },
        Accent::Orange => Palette {
            accent: "#c04a00",
            second: "#b8341e",
            text_light: "#a33c00",
            text_dark: "#ffb380",
            wallpaper: ["#fbe4cf", "#f7dbd4"],
            wallpaper_dark: ["#291d18", "#20191b"],
        },
    }
}

/// The accent tokens for both themes. Light values sit on `window`, dark ones on `window.dark`.
fn accent_css(accent: Accent) -> String {
    let p = palette(accent);
    format!(
        "window {{ --accent-bg: {a}; --accent-2: {second}; --accent: {light}; \
         --accent-tint: {a}24; --wp1: {w0}; --wp2: {w1}; }}\n\
         window.dark {{ --accent: {dark}; --accent-tint: {dark}33; --wp1: {d0}; --wp2: {d1}; }}",
        a = p.accent,
        second = p.second,
        light = p.text_light,
        dark = p.text_dark,
        w0 = p.wallpaper[0],
        w1 = p.wallpaper[1],
        d0 = p.wallpaper_dark[0],
        d1 = p.wallpaper_dark[1],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blue_is_the_design_default_accent() {
        assert_eq!(Preferences::default().accent, Accent::Blue);
        assert!(accent_css(Accent::Blue).contains("--accent-bg: #1c71d8"));
    }

    #[test]
    fn accent_overrides_the_tokens_with_its_palette() {
        let css = accent_css(Accent::Teal);

        assert!(css.contains("window { --accent-bg: #0e7a86; --accent-2: #1a6e9e;"));
        assert!(css.contains("window.dark { --accent: #6fd4de;"));
    }
}
