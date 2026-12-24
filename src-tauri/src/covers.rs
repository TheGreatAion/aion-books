//! Cover thumbnails. Book covers are often several megabytes; decoding 100+ of
//! them for a grid of small cards wastes hundreds of MB, so a ~360px JPEG copy
//! is kept for display.
use crate::app::Dirs;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::Path;

const WIDTH: u32 = 360;
const QUALITY: u8 = 84;

/// A picture's shape (width / height), so a cover can be shown whole.
fn shape(width: u32, height: u32) -> Option<f64> {
    (width > 0 && height > 0).then(|| (width as f64 / height as f64 * 1000.0).round() / 1000.0)
}

fn load(file: &Path) -> Option<DynamicImage> {
    // By what's in the file: covers are often named .jpg whatever they are.
    ImageReader::open(file).ok()?.with_guessed_format().ok()?.decode().ok()
}

/// See-through parts of a picture on white, as JPEG has no transparency.
fn on_white(img: DynamicImage) -> image::RgbImage {
    if !img.color().has_alpha() {
        return img.into_rgb8();
    }
    let rgba = img.into_rgba8();
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let over = |c: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8;
        image::Rgb([over(r), over(g), over(b)])
    })
}

/// Makes a cover's thumbnail and returns the cover's shape.
pub fn make_thumb(dirs: &Dirs, cover: &str) -> Option<f64> {
    let img = load(&dirs.covers.join(cover))?;
    let (w, h) = (img.width(), img.height());
    let small = if w > WIDTH {
        let height = (h as f64 * WIDTH as f64 / w as f64).round().max(1.0) as u32;
        img.resize_exact(WIDTH, height, FilterType::CatmullRom)
    } else {
        img
    };
    let mut out = BufWriter::new(fs::File::create(dirs.thumb(cover)).ok()?);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, QUALITY).encode_image(&on_white(small)).ok()?;
    out.flush().ok()?;
    shape(w, h)
}

/// A cover's shape, from its thumbnail (or the cover itself).
pub fn aspect(dirs: &Dirs, cover: &str) -> Option<f64> {
    [dirs.thumb(cover), dirs.covers.join(cover)].iter().find_map(|f| {
        let (w, h) = ImageReader::open(f).ok()?.with_guessed_format().ok()?.into_dimensions().ok()?;
        shape(w, h)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumbnail_is_small_and_keeps_the_covers_shape() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = Dirs::new(dir.path().to_path_buf()).unwrap();
        // A PNG with see-through pixels, wrongly named .jpg.
        let img = image::RgbaImage::from_pixel(800, 1200, image::Rgba([200, 0, 0, 0]));
        DynamicImage::from(img).save_with_format(dirs.covers.join("a.jpg"), image::ImageFormat::Png).unwrap();
        assert_eq!(make_thumb(&dirs, "a.jpg"), Some(0.667));
        let thumb = load(&dirs.thumb("a.jpg")).unwrap().into_rgb8();
        assert_eq!(thumb.dimensions(), (360, 540));
        assert!(thumb.get_pixel(10, 10).0.iter().all(|c| *c > 250));
        assert_eq!(aspect(&dirs, "a.jpg"), Some(0.667));
        assert_eq!(make_thumb(&dirs, "missing.jpg"), None);
    }
}
