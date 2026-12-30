//! Checks the generated icon files. Run `scripts/generate-icons.sh` to renew them.

use std::io::Cursor;
use std::path::Path;

/// Width, height and alpha channel.
struct Bitmap(u32, u32, Vec<u8>);

fn asset(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    std::fs::read(dir.join(name)).unwrap()
}

fn png(content: &[u8]) -> Bitmap {
    let mut reader = png::Decoder::new(Cursor::new(content)).read_info().unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgba).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    let alpha = rgba.chunks(4).map(|pixel| pixel[3]).collect();
    Bitmap(info.width, info.height, alpha)
}

/// The icon has the right size, a transparent background and is not empty.
fn check(Bitmap(width, height, alpha): &Bitmap, size: u32) {
    assert_eq!((*width, *height), (size, size));
    assert_eq!(alpha[0], 0, "the corner of {size} must be transparent");
    assert!(alpha.contains(&255), "{size} is empty");
}

#[test]
fn bitmaps_have_the_right_size_and_background() {
    check(&png(&asset("icon-256.png")), 256);
    check(&png(&asset("tray-active.png")), 64);
    check(&png(&asset("tray-paused.png")), 64);
}

#[test]
fn tray_states_differ_in_shape_and_not_only_in_color() {
    let Bitmap(_, _, active) = png(&asset("tray-active.png"));
    let Bitmap(_, _, paused) = png(&asset("tray-paused.png"));
    let visible = |alpha: u8| alpha >= 128;
    let different = active
        .iter()
        .zip(&paused)
        .filter(|(a, b)| visible(**a) != visible(**b))
        .count();
    let share = different as f32 / active.len() as f32;
    assert!(share > 0.2, "only {share} of the pixels differ");
}

#[test]
fn windows_icon_has_every_size() {
    let ico = asset("icon.ico");
    let short = |at: usize| u16::from_le_bytes(ico[at..at + 2].try_into().unwrap());
    let long = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let sizes = [16, 24, 32, 48, 64, 256];
    assert_eq!([short(0), short(2), short(4)], [0, 1, sizes.len() as u16]);
    for (index, size) in sizes.into_iter().enumerate() {
        let entry = 6 + 16 * index;
        assert_eq!(u32::from(ico[entry]), size % 256);
        assert_eq!(u32::from(ico[entry + 1]), size % 256);
        let (length, offset) = (long(entry + 8), long(entry + 12));
        check(&png(&ico[offset..offset + length]), size);
    }
}

/// Decodes the alpha channel, the first one in an ARGB image.
fn argb(data: &[u8], size: u32) -> Bitmap {
    let mut data = data.strip_prefix(b"ARGB").unwrap();
    let pixels = (size * size) as usize;
    let mut planes = Vec::new();
    while let [control, rest @ ..] = data {
        let control = usize::from(*control);
        if control < 128 {
            planes.extend(&rest[..=control]);
            data = &rest[control + 1..];
        } else {
            planes.extend(std::iter::repeat_n(rest[0], control - 125));
            data = &rest[1..];
        }
    }
    assert_eq!(planes.len(), pixels * 4);
    planes.truncate(pixels);
    Bitmap(size, size, planes)
}

#[test]
fn macos_icon_has_every_size() {
    let icns = asset("icon.icns");
    let long = |at: usize| u32::from_be_bytes(icns[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(&icns[..4], b"icns");
    assert_eq!(long(4), icns.len());
    let mut found = Vec::new();
    let mut offset = 8;
    while offset < icns.len() {
        let kind = std::str::from_utf8(&icns[offset..offset + 4]).unwrap();
        let end = offset + long(offset + 4);
        let data = &icns[offset + 8..end];
        let size = match kind {
            "ic04" => 16,
            "ic05" | "ic11" => 32,
            "ic12" => 64,
            "ic07" => 128,
            "ic08" | "ic13" => 256,
            "ic09" | "ic14" => 512,
            "ic10" => 1024,
            _ => panic!("unexpected image {kind}"),
        };
        let image = if data.starts_with(b"ARGB") {
            argb(data, size)
        } else {
            png(data)
        };
        check(&image, size);
        found.push(kind);
        offset = end;
    }
    found.sort_unstable();
    let expected = [
        "ic04", "ic05", "ic07", "ic08", "ic09", "ic10", "ic11", "ic12", "ic13", "ic14",
    ];
    assert_eq!(found, expected);
}

#[test]
fn vector_icons_use_only_simple_shapes() {
    for name in ["icon.svg", "icon-paused.svg"] {
        let svg = String::from_utf8(asset(name)).unwrap();
        assert!(svg.contains(r#"viewBox="0 0 128 128""#), "{name}");
        for element in [
            "<text", "<image", "<filter", "<style", "<use", "href", "url(",
        ] {
            assert!(!svg.contains(element), "{name} contains {element}");
        }
    }
}
