//! A controller button's name (LB, RB, Y, B). Dev-OS fork: a bumper is a
//! raised cell with a rounder top, a face button (`round`) a white disc.

use gpui::{Div, FontWeight, ParentElement, SharedString, Styled, div, px};

use crate::big_picture::theme;

/// A bumper badge showing `label`; `round` is `.bumper-badge--round`.
pub fn bumper_badge(label: impl Into<SharedString>, round: bool) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(24.))
        .map(|d| {
            if round {
                d.w(px(24.)).rounded_full()
            } else {
                d.min_w(px(28.))
                    .px(px(theme::spacing(2.)))
                    .rounded_t(px(8.))
                    .rounded_b(px(4.))
            }
        })
        .bg(if round {
            theme::primary()
        } else {
            crate::theme::hex(crate::marelle::RAISED)
        })
        .text_color(if round {
            theme::background()
        } else {
            theme::text()
        })
        .text_size(px(11.))
        .line_height(theme::normal_line_height(11.))
        .font_weight(FontWeight::BOLD)
        // letter-spacing: 0.04em
        .letter_spacing(px(11. * 0.04))
        .whitespace_nowrap()
        .child(label.into())
}

use gpui::prelude::FluentBuilder;
