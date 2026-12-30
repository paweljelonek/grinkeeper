//! Icons built into the program.

use std::io::Cursor;

pub const APP: &[u8] = include_bytes!("../assets/icon-256.png");

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The large app icon.
pub fn app() -> Result<Image, png::DecodingError> {
    decode(APP)
}

/// The tray icon.
pub fn tray(active: bool) -> Result<Image, png::DecodingError> {
    decode(if active {
        include_bytes!("../assets/tray-active.png")
    } else {
        include_bytes!("../assets/tray-paused.png")
    })
}

fn decode(content: &[u8]) -> Result<Image, png::DecodingError> {
    let mut decoder = png::Decoder::new(Cursor::new(content));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let mut rgba = vec![0; reader.output_buffer_size().unwrap_or_default()];
    let info = reader.next_frame(&mut rgba)?;
    rgba.truncate(info.buffer_size());
    Ok(Image {
        width: info.width,
        height: info.height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_icon_is_a_large_rgba_square() {
        let image = app().unwrap();
        assert_eq!((image.width, image.height), (256, 256));
        assert_eq!(image.rgba.len(), 256 * 256 * 4);
    }

    #[test]
    fn tray_icons_are_rgba_and_differ() {
        let active = tray(true).unwrap();
        let paused = tray(false).unwrap();
        for image in [&active, &paused] {
            assert_eq!(image.rgba.len() as u32, image.width * image.height * 4);
        }
        assert_ne!(active.rgba, paused.rgba);
    }
}
