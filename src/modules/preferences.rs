use std::path::PathBuf;

use relm4::gtk::glib::{KeyFile, KeyFileFlags};

use crate::libs::paths::data_file;

const APPEARANCE: &str = "appearance";
const NOTIFICATIONS: &str = "notifications";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

    fn key(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|theme| theme.key() == key)
            .unwrap_or(Theme::System)
    }
}

/// The accent override. `System` keeps the desktop's accent color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    System,
    Blue,
    Teal,
    Purple,
    Pink,
    Orange,
}

impl Accent {
    pub const ALL: [Accent; 6] = [
        Accent::System,
        Accent::Blue,
        Accent::Teal,
        Accent::Purple,
        Accent::Pink,
        Accent::Orange,
    ];

    fn key(self) -> &'static str {
        match self {
            Accent::System => "system",
            Accent::Blue => "blue",
            Accent::Teal => "teal",
            Accent::Purple => "purple",
            Accent::Pink => "pink",
            Accent::Orange => "orange",
        }
    }

    fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|accent| accent.key() == key)
            .unwrap_or(Accent::System)
    }
}

/// The interface language. `System` leaves the choice to the environment's locale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    System,
    English,
    Ukrainian,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::System, Language::English, Language::Ukrainian];

    fn key(self) -> &'static str {
        match self {
            Language::System => "system",
            Language::English => "en",
            Language::Ukrainian => "uk",
        }
    }

    fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|language| language.key() == key)
            .unwrap_or(Language::System)
    }

    /// The `LANGUAGE` value gettext reads before the locale; `None` keeps the environment's.
    pub fn gettext_language(self) -> Option<&'static str> {
        match self {
            Language::System => None,
            Language::English => Some("en"),
            Language::Ukrainian => Some("uk"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub theme: Theme,
    pub accent: Accent,
    pub wallpaper: bool,
    pub show_notifications: bool,
    pub language: Language,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            accent: Accent::System,
            wallpaper: true,
            show_notifications: true,
            language: Language::System,
        }
    }
}

fn path() -> PathBuf {
    data_file("preferences.ini")
}

pub fn load() -> Preferences {
    let file = KeyFile::new();
    let _ = file.load_from_file(path(), KeyFileFlags::NONE);
    let defaults = Preferences::default();

    Preferences {
        theme: file
            .string(APPEARANCE, "theme")
            .map_or(defaults.theme, |key| Theme::from_key(&key)),
        accent: file
            .string(APPEARANCE, "accent")
            .map_or(defaults.accent, |key| Accent::from_key(&key)),
        wallpaper: file
            .boolean(APPEARANCE, "wallpaper")
            .unwrap_or(defaults.wallpaper),
        show_notifications: file
            .boolean(NOTIFICATIONS, "show")
            .unwrap_or(defaults.show_notifications),
        language: file
            .string(APPEARANCE, "language")
            .map_or(defaults.language, |key| Language::from_key(&key)),
    }
}

/// Loads, changes and saves the preferences; returns the stored result.
pub fn update(change: impl FnOnce(&mut Preferences)) -> Preferences {
    let mut preferences = load();
    change(&mut preferences);
    save(&preferences);
    preferences
}

pub fn save(preferences: &Preferences) {
    let file = KeyFile::new();
    file.set_string(APPEARANCE, "theme", preferences.theme.key());
    file.set_string(APPEARANCE, "accent", preferences.accent.key());
    file.set_boolean(APPEARANCE, "wallpaper", preferences.wallpaper);
    file.set_boolean(NOTIFICATIONS, "show", preferences.show_notifications);
    file.set_string(APPEARANCE, "language", preferences.language.key());
    let _ = file.save_to_file(path());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_keys_fall_back_to_the_defaults() {
        assert_eq!(Theme::from_key("sepia"), Theme::System);
        assert_eq!(Accent::from_key("green"), Accent::System);
    }

    #[test]
    fn the_wallpaper_is_on_by_default() {
        assert!(Preferences::default().wallpaper);
    }

    #[test]
    fn every_choice_survives_its_key() {
        for theme in Theme::ALL {
            assert_eq!(Theme::from_key(theme.key()), theme);
        }
        for accent in Accent::ALL {
            assert_eq!(Accent::from_key(accent.key()), accent);
        }
        for language in Language::ALL {
            assert_eq!(Language::from_key(language.key()), language);
        }
    }

    #[test]
    fn the_language_is_the_system_s_unless_chosen() {
        assert_eq!(Preferences::default().language, Language::System);
        assert_eq!(Language::System.gettext_language(), None);
        assert_eq!(Language::Ukrainian.gettext_language(), Some("uk"));
    }
}
