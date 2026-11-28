use qrcode::{Color, QrCode};
use relm4::gtk::{gdk, glib, prelude::*};

const QR_QUIET_ZONE: usize = 4;
const QR_MODULE_PX: usize = 6;

pub(super) fn render_qr(link: &str) -> Option<gdk::Texture> {
    let code = QrCode::new(link).ok()?;
    let modules = code.width();
    let colors = code.to_colors();
    let size = (modules + 2 * QR_QUIET_ZONE) * QR_MODULE_PX;

    let module_at = |x: usize, y: usize| -> Option<Color> {
        let x = (x / QR_MODULE_PX).checked_sub(QR_QUIET_ZONE)?;
        let y = (y / QR_MODULE_PX).checked_sub(QR_QUIET_ZONE)?;
        (x < modules && y < modules).then(|| colors[y * modules + x])
    };
    let pixels: Vec<u8> = (0..size * size)
        .map(|i| match module_at(i % size, i / size) {
            Some(Color::Dark) => 0,
            _ => 255,
        })
        .collect();

    let side = i32::try_from(size).ok()?;
    let texture = gdk::MemoryTexture::new(
        side,
        side,
        gdk::MemoryFormat::G8,
        &glib::Bytes::from_owned(pixels),
        size,
    );
    Some(texture.upcast())
}
