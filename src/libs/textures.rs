//! Decoded pictures: a byte-budgeted cache with one load per key, and the decoders that
//! turn a file or bytes into a texture of an exact size. Knows nothing about TDLib: callers
//! pass the loading (download included) as a future.

use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::hash::Hash;
use std::rc::Rc;

use relm4::gtk::gdk_pixbuf::{InterpType, Pixbuf};
use relm4::gtk::{gdk, gio, glib, prelude::*};

type Waiter = Box<dyn FnOnce()>;

/// Textures by key, least recently used dropped first once over the byte budget. Cloning
/// shares the cache.
pub struct TextureCache<K>(Rc<State<K>>);

struct State<K> {
    textures: RefCell<Lru<K, gdk::Texture>>,
    /// Loads in flight and the callbacks waiting for each.
    loading: RefCell<HashMap<K, Vec<Waiter>>>,
}

impl<K> Clone for TextureCache<K> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: Hash + Eq + Clone + 'static> TextureCache<K> {
    pub fn new(limit_bytes: usize) -> Self {
        Self(Rc::new(State {
            textures: RefCell::new(Lru::new(limit_bytes)),
            loading: RefCell::default(),
        }))
    }

    pub fn get(&self, key: &K) -> Option<gdk::Texture> {
        self.0.textures.borrow_mut().get(key)
    }

    /// One load per key: the first caller's `decode` runs, later callers only queue their
    /// `on_ready`, which runs once the texture is cached. A failed decode drops the waiters.
    pub fn load(
        &self,
        key: K,
        decode: impl Future<Output = Option<gdk::Texture>> + 'static,
        on_ready: impl FnOnce() + 'static,
    ) {
        let is_first = {
            let mut loading = self.0.loading.borrow_mut();
            let waiters = loading.entry(key.clone()).or_default();
            waiters.push(Box::new(on_ready));
            waiters.len() == 1
        };
        if !is_first {
            return;
        }

        let state = self.0.clone();
        relm4::spawn_local(async move {
            let texture = decode.await;
            let waiters = state.loading.borrow_mut().remove(&key).unwrap_or_default();
            let Some(texture) = texture else {
                return;
            };

            let bytes = texture_bytes((texture.width(), texture.height()));
            state.textures.borrow_mut().insert(key, texture, bytes);
            waiters.into_iter().for_each(|notify| notify());
        });
    }

    pub fn clear(&self) {
        self.0.textures.borrow_mut().clear();
        self.0.loading.borrow_mut().clear();
    }
}

/// Memory a decoded texture of `size` takes.
fn texture_bytes(size: (i32, i32)) -> usize {
    usize::try_from(size.0).unwrap_or_default() * usize::try_from(size.1).unwrap_or_default() * 4
}

/// A cache with a byte budget that drops the least recently used entries first.
struct Lru<K, V> {
    entries: HashMap<K, LruEntry<V>>,
    bytes: usize,
    limit: usize,
    tick: u64,
}

struct LruEntry<V> {
    value: V,
    bytes: usize,
    used: u64,
}

impl<K: Hash + Eq + Clone, V: Clone> Lru<K, V> {
    fn new(limit: usize) -> Self {
        Self {
            entries: HashMap::new(),
            bytes: 0,
            limit,
            tick: 0,
        }
    }

    /// The value, now the most recently used.
    fn get(&mut self, key: &K) -> Option<V> {
        self.tick += 1;
        let entry = self.entries.get_mut(key)?;
        entry.used = self.tick;
        Some(entry.value.clone())
    }

    fn insert(&mut self, key: K, value: V, bytes: usize) {
        self.tick += 1;
        let entry = LruEntry {
            value,
            bytes,
            used: self.tick,
        };
        if let Some(old) = self.entries.insert(key, entry) {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;

        // The newest entry stays even when it alone is over the budget.
        while self.bytes > self.limit && self.entries.len() > 1 {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| key.clone())
            else {
                return;
            };
            if let Some(old) = self.entries.remove(&oldest) {
                self.bytes -= old.bytes;
            }
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }
}

/// Scale and crop that make a `src` picture cover `dst`: the scaled size, then the crop
/// offset, which centers it.
pub fn cover_rect(src: (i32, i32), dst: (i32, i32)) -> ((i32, i32), (i32, i32)) {
    let (sw, sh) = (f64::from(src.0.max(1)), f64::from(src.1.max(1)));
    let scale = (f64::from(dst.0) / sw).max(f64::from(dst.1) / sh);
    let scaled = (
        ((sw * scale).ceil() as i32).max(dst.0),
        ((sh * scale).ceil() as i32).max(dst.1),
    );
    (scaled, ((scaled.0 - dst.0) / 2, (scaled.1 - dst.1) / 2))
}

/// The picture in `path`, scaled to cover `size` and cropped to it, on GIO's blocking pool.
pub async fn decode_file(path: String, size: (i32, i32)) -> Option<gdk::Texture> {
    gio::spawn_blocking(move || {
        let (width, height) = Pixbuf::file_info(&path).map(|(_, w, h)| (w, h))?;
        let (scaled, offset) = cover_rect((width, height), size);
        let pixbuf = Pixbuf::from_file_at_scale(&path, scaled.0, scaled.1, false).ok()?;
        crop_to_texture(&pixbuf, scaled, offset, size)
    })
    .await
    .ok()
    .flatten()
}

/// The same for an encoded picture in memory.
pub async fn decode_bytes(bytes: Vec<u8>, size: (i32, i32)) -> Option<gdk::Texture> {
    gio::spawn_blocking(move || {
        let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
        let pixbuf = Pixbuf::from_stream(&stream, gio::Cancellable::NONE).ok()?;
        let (scaled, offset) = cover_rect((pixbuf.width(), pixbuf.height()), size);
        let pixbuf = pixbuf.scale_simple(scaled.0, scaled.1, InterpType::Bilinear)?;
        crop_to_texture(&pixbuf, scaled, offset, size)
    })
    .await
    .ok()
    .flatten()
}

/// Crops a pixbuf that was scaled to cover `size` to exactly `size`.
fn crop_to_texture(
    pixbuf: &Pixbuf,
    scaled: (i32, i32),
    offset: (i32, i32),
    size: (i32, i32),
) -> Option<gdk::Texture> {
    let width = pixbuf.width().min(scaled.0);
    let height = pixbuf.height().min(scaled.1);
    let (x, y) = (offset.0.min(width - 1), offset.1.min(height - 1));
    let cropped = pixbuf.new_subpixbuf(x, y, size.0.min(width - x), size.1.min(height - y));

    Some(texture_from_pixbuf(&cropped))
}

pub fn texture_from_pixbuf(pixbuf: &Pixbuf) -> gdk::Texture {
    let format = if pixbuf.has_alpha() {
        gdk::MemoryFormat::R8g8b8a8
    } else {
        gdk::MemoryFormat::R8g8b8
    };
    gdk::MemoryTexture::new(
        pixbuf.width(),
        pixbuf.height(),
        format,
        &pixbuf.read_pixel_bytes(),
        usize::try_from(pixbuf.rowstride()).unwrap_or_default(),
    )
    .upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_drops_the_least_recently_used_over_budget() {
        let mut cache = Lru::new(100);
        cache.insert("a", 1, 40);
        cache.insert("b", 2, 40);
        // Reading "a" makes "b" the oldest.
        assert_eq!(cache.get(&"a"), Some(1));
        cache.insert("c", 3, 40);

        assert_eq!(cache.get(&"b"), None);
        assert_eq!(cache.get(&"a"), Some(1));
        assert_eq!(cache.get(&"c"), Some(3));
        assert_eq!(cache.bytes, 80);
    }

    #[test]
    fn cache_keeps_a_single_entry_over_the_budget_and_replaces_by_key() {
        let mut cache = Lru::new(10);
        cache.insert("a", 1, 50);
        assert_eq!(cache.get(&"a"), Some(1));

        cache.insert("a", 2, 20);
        assert_eq!(cache.get(&"a"), Some(2));
        assert_eq!(cache.bytes, 20);
    }

    #[test]
    fn texture_size_counts_four_bytes_a_pixel() {
        assert_eq!(texture_bytes((432, 324)), 432 * 324 * 4);
    }

    #[test]
    fn cover_scales_to_the_larger_ratio_and_centers_the_crop() {
        assert_eq!(cover_rect((800, 600), (400, 300)), ((400, 300), (0, 0)));
        assert_eq!(cover_rect((800, 400), (200, 200)), ((400, 200), (100, 0)));
        assert_eq!(cover_rect((400, 800), (200, 200)), ((200, 400), (0, 100)));
        assert_eq!(cover_rect((40, 40), (96, 96)), ((96, 96), (0, 0)));
    }
}
