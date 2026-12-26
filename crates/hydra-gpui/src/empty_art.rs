//! Dev-OS fork: wide art with nothing in its middle. Some heroes keep their
//! characters at both ends, for a page as wide as they are (Longshot), and
//! the first cell of the home path only shows the middle: one flat color.
//! The game's cover stands there instead. Behind a whole page of Big Picture,
//! it is the catalog's other hero, else the cover, blurred.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::RenderImage;
use image::{DynamicImage, GenericImageView, Rgba};

/// How far a color may be from the usual one, on each channel.
const NEAR: i32 = 14;
/// The share of the picture that is this color when nothing is there.
const FLAT: f32 = 0.985;
/// Points looked at along a side.
const POINTS: u32 = 96;

fn flat(seen: &[[i32; 3]]) -> bool {
    if seen.is_empty() {
        return false;
    }
    let mut usual = [0; 3];
    for (channel, value) in usual.iter_mut().enumerate() {
        let mut values: Vec<i32> = seen.iter().map(|color| color[channel]).collect();
        values.sort_unstable();
        *value = values[values.len() / 2];
    }
    let same = seen
        .iter()
        .filter(|color| (0..3).all(|i| (color[i] - usual[i]).abs() <= NEAR))
        .count();
    same as f32 >= seen.len() as f32 * FLAT
}

/// Whether the middle square of a wide picture is empty.
pub fn empty_middle(image: &impl GenericImageView<Pixel = Rgba<u8>>) -> bool {
    let (w, h) = image.dimensions();
    if h == 0 || w <= h {
        return false;
    }
    let left = (w - h) / 2;
    let step = (h / POINTS).max(1) as usize;
    let seen: Vec<[i32; 3]> = (0..h)
        .step_by(step)
        .flat_map(|y| (left..left + h).step_by(step).map(move |x| (x, y)))
        .map(|(x, y)| {
            let [r, g, b, _] = image.get_pixel(x, y).0;
            [r.into(), g.into(), b.into()]
        })
        .collect();
    flat(&seen)
}

/// The picture to show behind a whole page for `image`, found at `url`:
/// itself, unless its middle is empty and `load` gives another one of the
/// same port. Worker thread.
pub fn backdrop(
    url: &str,
    image: DynamicImage,
    load: impl Fn(&str) -> Option<DynamicImage>,
) -> DynamicImage {
    if !empty_middle(&image) {
        return image;
    }
    let Some((hero, cover)) = others(url) else {
        return image;
    };
    hero.and_then(|url| load(&url))
        .filter(|other| !empty_middle(other))
        .or_else(|| Some(blurred(&load(&cover?)?)))
        .unwrap_or(image)
}

/// The other hero and the cover of the port whose hero is at `url`.
fn others(url: &str) -> Option<(Option<String>, Option<String>)> {
    let (catalog, _) = hydra_recomp::fetch::shared_or_disk(&hydra_recomp::default_cache_dir())?;
    let item = catalog
        .items
        .iter()
        .find(|item| item.hero_url.as_deref() == Some(url))?;
    Some((item.other_hero_url.clone(), item.cover_url.clone()))
}

/// A cover is too small and too tall to fill a screen: only its colors do.
fn blurred(cover: &DynamicImage) -> DynamicImage {
    cover.thumbnail(160, 240).blur(6.)
}

/// `empty_middle` of a picture on screen.
pub fn empty_middle_shown(url: &str, image: &RenderImage) -> bool {
    empty_shown(&format!("middle:{url}"), image, true)
}

/// The same for a picture already cut to its cell.
pub fn empty_cell(url: &str, image: &RenderImage) -> bool {
    empty_shown(url, image, false)
}

/// Asked at each frame: the answer is kept by `key`.
fn empty_shown(key: &str, image: &RenderImage, middle: bool) -> bool {
    thread_local! {
        static KNOWN: RefCell<HashMap<String, bool>> = RefCell::default();
    }
    if let Some(known) = KNOWN.with_borrow(|known| known.get(key).copied()) {
        return known;
    }
    let size = image.size(0);
    let (w, h) = (size.width.0.max(0) as usize, size.height.0.max(0) as usize);
    let step = (h / POINTS as usize).max(1);
    let (left, right) = match middle {
        true if w <= h => (0, 0),
        true => ((w - h) / 2, (w + h) / 2),
        false => (0, w),
    };
    let empty = image.as_bytes(0).is_some_and(|bytes| {
        let seen: Vec<[i32; 3]> = (0..h)
            .step_by(step)
            .flat_map(|y| (left..right).step_by(step).map(move |x| (y * w + x) * 4))
            .filter_map(|at| bytes.get(at..at + 4))
            // its rounded corners aren't part of it
            .filter(|pixel| pixel[3] == 255)
            .map(|pixel| [pixel[0].into(), pixel[1].into(), pixel[2].into()])
            .collect();
        flat(&seen)
    });
    KNOWN.with_borrow_mut(|known| known.insert(key.to_string(), empty));
    empty
}

#[cfg(test)]
mod tests {
    use image::{DynamicImage, Rgba, RgbaImage};

    use super::{backdrop, empty_middle};

    const GREY: Rgba<u8> = Rgba([171, 171, 171, 255]);

    #[test]
    fn characters_at_both_ends_leave_the_middle_empty() {
        let mut image = RgbaImage::from_pixel(1200, 388, GREY);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            if !(300..900).contains(&x) {
                *pixel = Rgba([(x % 255) as u8, (y % 255) as u8, 40, 255]);
            }
        }
        assert!(empty_middle(&image));
    }

    #[test]
    fn a_picture_with_something_there_stays() {
        let mut image = RgbaImage::from_pixel(1200, 388, GREY);
        for y in 150..250 {
            for x in 550..650 {
                image.put_pixel(x, y, Rgba([20, 90, 30, 255]));
            }
        }
        assert!(!empty_middle(&image));
        // A cover is shown nearly whole
        assert!(!empty_middle(&RgbaImage::from_pixel(600, 900, GREY)));
    }

    #[test]
    fn a_picture_of_no_known_port_stays_behind_the_page() {
        let image = DynamicImage::from(RgbaImage::from_pixel(1200, 388, GREY));
        let shown = backdrop("nowhere", image, |_| panic!("nothing else to load"));
        assert_eq!((shown.width(), shown.height()), (1200, 388));
    }

    /// HYDRA_HERO=<picture>: what is said of a real one.
    #[test]
    #[ignore]
    fn real_hero() {
        let path = std::env::var("HYDRA_HERO").unwrap();
        println!(
            "{path}: {}",
            empty_middle(&image::open(&path).unwrap().to_rgba8())
        );
    }
}
