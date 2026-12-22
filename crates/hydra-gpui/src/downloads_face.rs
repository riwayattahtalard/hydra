//! Dev-OS fork: what the two Downloads pages (Marelle's, in the window and in
//! Big Picture) draw the same way: sizes as the interface writes them, the
//! speed's bars and the progress.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, canvas, div, px, relative};

use crate::marelle;
use crate::theme::hex;

/// Whether the pages wear Marelle's layout (a custom CSS theme keeps
/// upstream's).
pub fn on() -> bool {
    crate::custom_theme::current().is_none()
}

/// "28.5 GB" as the interface writes it: "28,5 Go" in French.
pub fn units(text: &str) -> String {
    if !marelle::french() {
        return text.to_string();
    }
    text.split(' ')
        .map(|word| {
            let (unit, rest) = match word.split_once('/') {
                Some((unit, rest)) => (unit, format!("/{rest}")),
                None => (word, String::new()),
            };
            let unit = match unit {
                "B" => "o",
                "KB" => "Ko",
                "MB" => "Mo",
                "GB" => "Go",
                "TB" => "To",
                number if number.parse::<f64>().is_ok() => return number.replace('.', ","),
                other => other,
            };
            format!("{unit}{rest}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn size(bytes: f64) -> String {
    units(&crate::data::format_bytes(bytes))
}

/// "5,7 sur 28,5 Go".
pub fn transfer(done: f64, whole: Option<f64>) -> String {
    let done = size(done);
    let Some(whole) = whole.filter(|w| *w > 0.) else {
        return done;
    };
    let whole = size(whole);
    // the unit once when both share it
    let done = match (done.rsplit_once(' '), whole.rsplit_once(' ')) {
        (Some((number, a)), Some((_, b))) if a == b => number.to_string(),
        _ => done,
    };
    format!("{done} {} {whole}", marelle::say("of", "sur"))
}

/// Whole percents, rounded down: 100 only once it is done.
fn whole_percent(progress: f64) -> i64 {
    (progress.clamp(0., 1.) * 100.).floor() as i64
}

pub fn percent(progress: f64) -> String {
    let whole = whole_percent(progress);
    if marelle::french() {
        format!("{whole} %")
    } else {
        format!("{whole}%")
    }
}

/// The last speeds as bars, the newest at the right.
pub fn bars(history: Vec<f64>, height: f32) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            const GAP: f32 = 4.;
            let w = f32::from(b.size.width);
            let count = ((w / 26.) as usize).clamp(12, 40);
            let bar_w = (w - GAP * (count - 1) as f32) / count as f32;
            let shown = &history[history.len().saturating_sub(count)..];
            let max = shown.iter().copied().fold(1., f64::max);
            let empty = count - shown.len();
            for i in 0..count {
                let v = i
                    .checked_sub(empty)
                    .and_then(|i| shown.get(i))
                    .map_or(0., |s| (s / max) as f32);
                let h = (height * v).max(4.);
                let at = gpui::Bounds {
                    origin: gpui::point(
                        b.origin.x + px(i as f32 * (bar_w + GAP)),
                        b.origin.y + px(height - h),
                    ),
                    size: gpui::size(px(bar_w), px(h)),
                };
                window.paint_quad(
                    gpui::PaintQuad::new(at)
                        .background(hex(if v > 0. {
                            marelle::CITRON
                        } else {
                            marelle::RAISED
                        }))
                        .corner_radii(gpui::Corners::all(px(3.).min(px(h / 2.)))),
                );
            }
        },
    )
    .w_full()
    .h(px(height))
    .into_any_element()
}

/// A progress bar.
pub fn progress(fraction: f32, height: f32) -> AnyElement {
    div()
        .w_full()
        .h(px(height))
        .rounded(px(height / 2.))
        .overflow_hidden()
        .bg(hex(marelle::RAISED))
        .child(
            div()
                .h_full()
                .w(relative(fraction.clamp(0., 1.)))
                .rounded(px(height / 2.))
                .bg(hex(marelle::CITRON)),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_never_says_done_too_early() {
        assert_eq!(whole_percent(0.999), 99);
        assert_eq!(whole_percent(1.), 100);
    }
}
