use gettextrs::gettext;
use relm4::adw;
use relm4::adw::prelude::*;
use relm4::gtk::{self, gdk};

use crate::features::chat::wallpaper;
use crate::modules::preferences::{self, Accent, Preferences, Theme};

fn theme_labels() -> [String; 3] {
    [gettext("System"), gettext("Light"), gettext("Dark")]
}

fn accent_labels() -> [String; 6] {
    [
        gettext("System"),
        gettext("Blue"),
        gettext("Teal"),
        gettext("Purple"),
        gettext("Pink"),
        gettext("Orange"),
    ]
}

thread_local! {
    /// Overrides the libadwaita accent variables; replaced on every change.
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

/// Empty for the system accent, which libadwaita's own variables already provide.
fn accent_css(accent: Accent) -> String {
    let Some(palette) = palette_name(accent) else {
        return String::new();
    };
    format!(
        ":root {{ --accent-bg-color: var(--{palette}-4); --accent-color: var(--{palette}-4); }}\n\
         @media (prefers-color-scheme: dark) {{ :root {{ --accent-bg-color: var(--{palette}-2); --accent-color: var(--{palette}-2); }} }}"
    )
}

fn palette_name(accent: Accent) -> Option<&'static str> {
    match accent {
        Accent::System => None,
        Accent::Blue => Some("blue"),
        Accent::Teal => Some("teal"),
        Accent::Purple => Some("purple"),
        Accent::Pink => Some("pink"),
        Accent::Orange => Some("orange"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_accent_leaves_libadwaita_alone() {
        assert!(accent_css(Accent::System).is_empty());
    }

    #[test]
    fn accent_overrides_the_accent_variables_with_its_palette() {
        let css = accent_css(Accent::Teal);

        assert!(css.contains("--accent-bg-color: var(--teal-4)"));
        assert!(css.contains("--accent-color: var(--teal-4)"));
    }
}
