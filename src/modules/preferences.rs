use std::path::PathBuf;

use gettextrs::gettext;
use relm4::gtk::glib::{KeyFile, KeyFileFlags};

use crate::libs::paths::data_file;

const APPEARANCE: &str = "appearance";
const NOTIFICATIONS: &str = "notifications";
const WINDOW: &str = "window";
pub const SIDEBAR_WIDTH: i32 = 340;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

    pub fn key(self) -> &'static str {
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

/// The accent theme: the design's five palettes, Blue by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    Blue,
    Teal,
    Purple,
    Pink,
    Orange,
}

impl Accent {
    pub const ALL: [Accent; 5] = [
        Accent::Blue,
        Accent::Teal,
        Accent::Purple,
        Accent::Pink,
        Accent::Orange,
    ];

    pub fn key(self) -> &'static str {
        match self {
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
            .unwrap_or(Accent::Blue)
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

    pub(crate) fn key(self) -> &'static str {
        match self {
            Language::System => "system",
            Language::English => "en",
            Language::Ukrainian => "uk",
        }
    }

    pub(crate) fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|language| language.key() == key)
            .unwrap_or(Language::System)
    }

    pub fn label(self) -> String {
        match self {
            Language::System => gettext("System"),
            Language::English => "English".to_owned(),
            Language::Ukrainian => "Українська".to_owned(),
        }
    }

    /// The `LANGUAGE` value gettext reads before the locale; `None` keeps the environment's.
    pub fn gettext_language(self) -> Option<&'static str> {
        match self {
            Language::System => None,
            Language::English => Some("en"),
            Language::Ukrainian => Some("uk"),
        }
    }

    /// A real locale for the messages of the chosen language. gettext ignores `LANGUAGE`
    /// under the C locale, which a host locale missing from the system (en_US.UTF-8 in the
    /// container) falls back to; the catalog is then never read.
    pub fn messages_locale(self) -> Option<&'static str> {
        match self {
            Language::System | Language::English => None,
            Language::Ukrainian => Some("uk_UA.UTF-8"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub theme: Theme,
    pub accent: Accent,
    pub wallpaper: bool,
    pub show_notifications: bool,
    pub show_preview: bool,
    pub language: Language,
    /// The chat list's width in a window wide enough for two panes.
    pub sidebar_width: i32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            accent: Accent::Blue,
            wallpaper: true,
            show_notifications: true,
            show_preview: true,
            language: Language::Ukrainian,
            sidebar_width: SIDEBAR_WIDTH,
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
        show_preview: file
            .boolean(NOTIFICATIONS, "preview")
            .unwrap_or(defaults.show_preview),
        language: file
            .string(APPEARANCE, "language")
            .map_or(defaults.language, |key| Language::from_key(&key)),
        sidebar_width: file
            .integer(WINDOW, "sidebar-width")
            .unwrap_or(defaults.sidebar_width),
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
    file.set_boolean(NOTIFICATIONS, "preview", preferences.show_preview);
    file.set_string(APPEARANCE, "language", preferences.language.key());
    file.set_integer(WINDOW, "sidebar-width", preferences.sidebar_width);
    let _ = file.save_to_file(path());
}
