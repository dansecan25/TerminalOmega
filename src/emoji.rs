//! Color emoji in terminals.
//!
//! egui only draws outline glyphs, so the system's color emoji font, which
//! stores its emoji as pictures, is read directly: Apple Color Emoji (sbix) on
//! macOS and Noto Color Emoji (CBDT) on Linux. Each emoji becomes a texture the
//! first time it's shown. Without such a font, emoji keep the plain outline
//! look from the bundled fonts.

use std::collections::HashMap;
use std::fs::File;
use std::sync::{LazyLock, Mutex, OnceLock};

use egui::{ColorImage, Context, TextureFilter, TextureHandle, TextureId, TextureOptions, Vec2};
use memmap2::Mmap;
use ttf_parser::{Face, RasterImageFormat};

/// The first one that exists and has color pictures is used.
const EMOJI_FONTS: &[&str] = &[
    "/System/Library/Fonts/Apple Color Emoji.ttc",
    "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
    "/usr/share/fonts/noto-emoji/NotoColorEmoji.ttf",
    "/usr/share/fonts/TTF/NotoColorEmoji.ttf",
    "/usr/share/fonts/truetype/noto-color-emoji/NotoColorEmoji.ttf",
    "/usr/local/share/fonts/NotoColorEmoji.ttf",
];
/// Pictures are taken from the strike closest to this size, then scaled down.
const RASTER_SIZE: u16 = 96;
/// Asks for the emoji look of a character that also has a text look.
const EMOJI_PRESENTATION: char = '\u{FE0F}';
/// Asks for the text look.
const TEXT_PRESENTATION: char = '\u{FE0E}';
const TEXTURE_OPTIONS: TextureOptions = TextureOptions {
    mipmap_mode: Some(TextureFilter::Linear),
    ..TextureOptions::LINEAR
};

/// Emoji are wide characters, or narrow ones followed by the emoji selector,
/// such as ❤️. Plain narrow characters like © or # stay text.
pub fn wants_color(wide: bool, extra: Option<&[char]>) -> bool {
    let extra = extra.unwrap_or_default();
    if extra.contains(&TEXT_PRESENTATION) {
        return false;
    }
    wide || extra.contains(&EMOJI_PRESENTATION)
}

fn has_pictures(face: &Face<'_>) -> bool {
    face.tables().sbix.is_some() || face.tables().cbdt.is_some()
}

fn open_font(path: &str) -> Option<Face<'static>> {
    let file = File::open(path).ok()?;
    // SAFETY: system font files aren't rewritten while programs use them; a
    // font package update replaces the file, which leaves this mapping intact.
    // Mapping instead of reading matters because Apple Color Emoji is about
    // 200 MB, of which only the emoji actually shown are ever loaded.
    let map = unsafe { Mmap::map(&file) }.ok()?;
    if !Face::parse(&map, 0).is_ok_and(|face| has_pictures(&face)) {
        return None;
    }
    // Kept for the life of the program, like the font itself.
    let data: &'static Mmap = Box::leak(Box::new(map));
    Face::parse(data, 0).ok()
}

fn font() -> Option<&'static Face<'static>> {
    static FONT: OnceLock<Option<Face<'static>>> = OnceLock::new();
    FONT.get_or_init(|| EMOJI_FONTS.iter().find_map(|path| open_font(path)))
        .as_ref()
}

fn rasterize(face: &Face<'_>, c: char) -> Option<ColorImage> {
    let glyph = face.glyph_index(c)?;
    let picture = face.glyph_raster_image(glyph, RASTER_SIZE)?;
    match picture.format {
        RasterImageFormat::PNG => {
            let decoded =
                image::load_from_memory_with_format(picture.data, image::ImageFormat::Png).ok()?;
            let rgba = decoded.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
        }
        RasterImageFormat::BitmapPremulBgra32 => {
            let size = [picture.width as usize, picture.height as usize];
            let rgba: Vec<u8> = picture
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|[b, g, r, a]| [*r, *g, *b, *a])
                .collect();
            (rgba.len() == size[0] * size[1] * 4)
                .then(|| ColorImage::from_rgba_premultiplied(size, &rgba))
        }
        _ => None,
    }
}

/// The color picture for `c`, and its size in pixels, if the emoji font has one.
pub fn texture(ctx: &Context, c: char) -> Option<(TextureId, Vec2)> {
    // `None` is remembered too, so characters without a picture, such as
    // Chinese ones, are only looked up once.
    static CACHE: LazyLock<Mutex<HashMap<char, Option<TextureHandle>>>> =
        LazyLock::new(Mutex::default);
    let mut cache = CACHE.lock().ok()?;
    let handle = cache.entry(c).or_insert_with(|| {
        let image = rasterize(font()?, c)?;
        let name = format!("emoji-{:x}", u32::from(c));
        Some(ctx.load_texture(name, image, TEXTURE_OPTIONS))
    });
    handle
        .as_ref()
        .map(|handle| (handle.id(), handle.size_vec2()))
}

/// The largest rectangle with the picture's proportions that fits in `cell`.
pub fn fit(cell: egui::Rect, picture: Vec2) -> egui::Rect {
    if picture.x <= 0.0 || picture.y <= 0.0 {
        return cell;
    }
    let scale = (cell.width() / picture.x).min(cell.height() / picture.y);
    egui::Rect::from_center_size(cell.center(), picture * scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    #[test]
    fn wide_characters_and_the_emoji_selector_ask_for_color() {
        assert!(wants_color(true, None));
        assert!(wants_color(false, Some(&[EMOJI_PRESENTATION])));
        assert!(!wants_color(false, None));
        assert!(!wants_color(true, Some(&[TEXT_PRESENTATION])));
    }

    #[test]
    fn pictures_keep_their_proportions() {
        let cell = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(20.0, 16.0));
        let fitted = fit(cell, vec2(136.0, 128.0));
        assert!(fitted.height() <= 16.0 && fitted.width() <= 20.0);
        assert!((fitted.width() / fitted.height() - 136.0 / 128.0).abs() < 0.01);
        assert_eq!(fitted.center(), cell.center());
    }

    #[test]
    fn this_systems_emoji_font_has_pictures_if_installed() {
        // Only checks anything on machines with one of the fonts installed.
        if let Some(face) = font() {
            assert!(rasterize(face, '😀').is_some());
            assert!(rasterize(face, 'A').is_none());
        }
    }
}
