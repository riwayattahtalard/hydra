//! Dev-OS fork: wide art with nothing in its middle. Some heroes keep their
//! characters at both ends, for a page as wide as they are (Longshot), and
//! the first cell of the home path only shows the middle: one flat color.
//! The game's cover stands there instead.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::RenderImage;
use image::RgbaImage;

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
pub fn empty_middle(image: &RgbaImage) -> bool {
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

/// The same for a picture already cut to its cell. Asked at each frame: the
/// answer is kept by address.
pub fn empty_cell(url: &str, image: &RenderImage) -> bool {
    thread_local! {
        static KNOWN: RefCell<HashMap<String, bool>> = RefCell::default();
    }
    if let Some(known) = KNOWN.with_borrow(|known| known.get(url).copied()) {
        return known;
    }
    let size = image.size(0);
    let (w, h) = (size.width.0.max(0) as usize, size.height.0.max(0) as usize);
    let step = (h / POINTS as usize).max(1);
    let empty = image.as_bytes(0).is_some_and(|bytes| {
        let seen: Vec<[i32; 3]> = (0..h)
            .step_by(step)
            .flat_map(|y| (0..w).step_by(step).map(move |x| (y * w + x) * 4))
            .filter_map(|at| bytes.get(at..at + 4))
            // its rounded corners aren't part of it
            .filter(|pixel| pixel[3] == 255)
            .map(|pixel| [pixel[0].into(), pixel[1].into(), pixel[2].into()])
            .collect();
        flat(&seen)
    });
    KNOWN.with_borrow_mut(|known| known.insert(url.to_string(), empty));
    empty
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::empty_middle;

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
