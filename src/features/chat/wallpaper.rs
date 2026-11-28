//! Chat wallpaper. The gradient and the pattern are CSS on the message list's overlay
//! (`history.css`): GTK loads `data/pattern.svg` from the gresource once and tiles the
//! texture, so resizes and scrolling only move a cached texture. The Settings switch
//! hides the image through `css`; the plain chat colour stays.

/// Hides the wallpaper image, the overlay keeps the plain chat colour.
const HIDDEN: &str = ".chat-wallpaper { background-image: none; }";

/// Extra CSS for the wallpaper switch, appended to the accent override.
pub fn css(enabled: bool) -> &'static str {
    if enabled { "" } else { HIDDEN }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wallpaper_is_drawn_unless_switched_off() {
        assert!(css(true).is_empty());
        assert!(css(false).contains("background-image: none"));
    }
}
