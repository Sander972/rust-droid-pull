//! Colours, fonts and the controls every page shares.

use std::borrow::Cow;
use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui::{Animation, AnimationExt, AnyElement, App, ElementId, FontFeatures, FontWeight, Hsla, Role, SharedString, Styled, div, ease_in_out, prelude::*, px, rgba};
use rust_droid_pull::settings::Accent;

/// Text font, and the display font for the app name, panel titles, the big number, the hub and the main button.
pub const UI: &str = "Onest";
pub const DISPLAY: &str = "Unbounded";
pub const LINUX: bool = cfg!(target_os = "linux");

/// Colours of one theme as `0xRRGGBBAA`, by role.
#[derive(Clone, Copy)]
pub struct Theme {
    /// Text, from strongest to disabled.
    pub ink: u32,
    pub ink2: u32,
    pub ink3: u32,
    pub ink4: u32,
    pub line: u32,
    pub line2: u32,
    pub hover: u32,
    /// Window background, see-through and solid. Everything on top of it is opaque.
    pub glass: u32,
    pub glass_off: u32,
    pub panel: u32,
    pub band: u32,
    /// The tick or text on a coloured fill.
    pub check: u32,
    pub bad: u32,
    pub warn: u32,
    /// One colour per ticked folder, shared by its box, row, trace and PC row.
    pub traces: [u32; 6],
    /// Fills, the text on them, and the accent as text on a panel.
    pub accent: u32,
    pub on_accent: u32,
    pub accent_text: u32,
}

fn theme(dark: bool, accent: Accent) -> Theme {
    let (fill, on_accent, light_text) = match accent {
        Accent::Lime => (0xb6f259ff, 0x172401ff, 0x4b7100ff),
        Accent::Amber => (0xffbc36ff, 0x2e1b00ff, 0x885800ff),
        Accent::Coral => (0xff866eff, 0x37120cff, 0x9c4535ff),
        Accent::Pink => (0xff88bcff, 0x341121ff, 0x964267ff),
        Accent::Violet => (0xc4a4feff, 0x241737ff, 0x6c5592ff),
        Accent::Blue => (0x71bfffff, 0x002139ff, 0x326893ff),
    };
    if dark {
        Theme {
            ink: 0xeaf0edff,
            ink2: 0xc1cac5ff,
            ink3: 0x959e99ff,
            ink4: 0x666e69ff,
            line: 0xe9f1ec17,
            line2: 0xe9f1ec2e,
            hover: 0xe9f1ec12,
            glass: 0x101815b2,
            glass_off: 0x151e1bff,
            panel: 0x09100dff,
            band: 0x040907ff,
            check: 0x061a14ff,
            bad: 0xfd736dff,
            warn: 0xf5b942ff,
            traces: [0xffb33cff, 0xff6cbcff, 0x5cc9f9ff, 0xc197ffff, 0xff9173ff, 0x76ebc5ff],
            accent: fill,
            on_accent,
            accent_text: fill,
        }
    } else {
        Theme {
            ink: 0x18221eff,
            ink2: 0x333d39ff,
            ink3: 0x535e59ff,
            ink4: 0x7a837fff,
            line: 0x1218151f,
            line2: 0x1218153d,
            hover: 0x12181512,
            glass: 0xe7f1edcc,
            glass_off: 0xdde5e2ff,
            panel: 0xf8fbfaff,
            band: 0xf0f5f3ff,
            check: 0xf8fbfaff,
            bad: 0xc51e21ff,
            warn: 0x9a6700ff,
            traces: [0xa76100ff, 0xc22182ff, 0x0073afff, 0x7c44c3ff, 0xc0401fff, 0x007b66ff],
            accent: fill,
            on_accent,
            accent_text: light_text,
        }
    }
}

thread_local! {
    /// The theme of the frame being drawn, set at the top of `render`; the UI runs on one thread.
    static THEME: Cell<Theme> = Cell::new(theme(true, Accent::default()));
}

pub fn t() -> Theme {
    THEME.with(Cell::get)
}

pub fn set(dark: bool, accent: Accent) {
    THEME.with(|c| c.set(theme(dark, accent)));
}

pub fn load_fonts(cx: &App) {
    let fonts: [&'static [u8]; 4] = [include_bytes!("../assets/fonts/Onest-Regular.ttf"), include_bytes!("../assets/fonts/Onest-Medium.ttf"), include_bytes!("../assets/fonts/Onest-SemiBold.ttf"), include_bytes!("../assets/fonts/Unbounded-Medium.ttf")];
    // Without them the system font is used, which still works.
    if let Err(e) = cx.text_system().add_fonts(fonts.map(Cow::Borrowed).to_vec()) {
        eprintln!("fonts: {e:#}");
    }
}

/// Digits of equal width, for numbers that change.
pub fn tnum() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// A colour with its opacity reduced to `alpha`.
pub fn tint(color: u32, alpha: f32) -> Hsla {
    Hsla::from(rgba(color)).opacity(alpha)
}

/// An icon from assets/icons. An SVG does not inherit the text colour: set size and colour on it.
macro_rules! icon {
    ($name:literal) => {
        gpui::svg().data(include_bytes!(concat!("../assets/icons/", $name, ".svg")).as_slice()).flex_none()
    };
}

/// Fade an element in when it appears. The id must be its own among its siblings.
pub fn fade_in(el: impl Styled + IntoElement + 'static, id: impl Into<ElementId>, ms: u64) -> AnyElement {
    el.with_animation(id, Animation::new(Duration::from_millis(ms)).with_easing(ease_in_out), |d, t| d.opacity(t)).into_any_element()
}

/// The solid box everything readable sits on: the glass of the window is never behind text in a list.
pub fn panel() -> gpui::Div {
    div().flex().flex_col().rounded(px(10.)).border_1().border_color(rgba(t().line)).bg(rgba(t().panel))
}

/// The fill of an accent, whatever the current one is.
pub fn accent_of(accent: Accent) -> u32 {
    theme(true, accent).accent
}

/// A PC folder with the folder icon: one button that opens the folder dialog.
pub fn dest_button(id: impl Into<ElementId>, path: &Path, enabled: bool) -> gpui::Stateful<gpui::Div> {
    let full = path.display().to_string();
    let last = path.file_name().map_or_else(|| full.clone(), |n| n.to_string_lossy().into_owned());
    let parent = full.strip_suffix(&last).unwrap_or_default().to_string();
    let id: ElementId = id.into();
    let group = SharedString::from(format!("dest-{id}"));
    div()
        .id(id)
        .group(group.clone())
        .role(Role::Button)
        .aria_label(SharedString::from(format!("{full}. Change folder")))
        .flex()
        .items_center()
        .min_w_0()
        .h(px(24.))
        .pl(px(6.))
        .pr(px(3.))
        .rounded(px(6.))
        .whitespace_nowrap()
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(rgba(t().hover))))
        .child(div().min_w_0().overflow_hidden().text_ellipsis().text_color(rgba(t().ink3)).child(parent))
        .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child(last))
        .child(
            div()
                .flex_none()
                .ml(px(8.))
                .w(px(24.))
                .h(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(5.))
                .bg(rgba(t().hover))
                .when(enabled, |d| d.group_hover(group.clone(), |s| s.bg(rgba(t().accent))))
                .when(!enabled, |d| d.opacity(0.35))
                .child(icon!("folder-open").size(px(14.)).text_color(rgba(t().ink2)).when(enabled, |d| d.group_hover(group, |s| s.text_color(rgba(t().on_accent))))),
        )
}

/// A neutral (outline) button; `accent` gives it the colour of what it does.
pub fn button(id: &'static str, label: impl Into<SharedString>, enabled: bool) -> gpui::Stateful<gpui::Div> {
    let label = label.into();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .px_3()
        .py_1p5()
        .rounded_md()
        .border_1()
        .border_color(rgba(t().line))
        .text_color(rgba(t().ink))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.opacity(0.75)))
        .when(!enabled, |d| d.opacity(0.45))
        .child(label)
}

/// Colour a button by its role (`t().accent_text`, `t().accent_text`, `t().bad`): filled for the main action of a section, outlined for the others.
pub fn accent(b: gpui::Stateful<gpui::Div>, color: u32, filled: bool) -> gpui::Stateful<gpui::Div> {
    let b = b.border_color(rgba(color)).font_weight(FontWeight::SEMIBOLD);
    if filled { b.bg(rgba(color)).text_color(rgba(if color == t().accent { t().on_accent } else { t().check })) } else { b.text_color(rgba(color)) }
}

pub fn label_text(text: String) -> gpui::Div {
    div().text_sm().text_color(rgba(t().ink3)).child(text)
}

/// A flat section: no box, just a column; sections are told apart by headings and dividers.
pub fn section() -> gpui::Div {
    div().flex().flex_col().gap_2()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast of two opaque colours.
    fn contrast(a: u32, b: u32) -> f32 {
        let luminance = |c: u32| {
            let [r, g, b, alpha] = c.to_be_bytes();
            assert_eq!(alpha, 0xff);
            let linear = |v: u8| {
                let v = v as f32 / 255.;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_is_readable() {
        let mut low = vec![];
        for dark in [true, false] {
            for (accent, name) in Accent::ALL {
                let t = theme(dark, accent);
                let on_panel = [("ink", t.ink), ("ink2", t.ink2), ("ink3", t.ink3), ("bad", t.bad), ("warn", t.warn), ("accent_text", t.accent_text)].into_iter().chain(t.traces.map(|c| ("trace", c)));
                for (role, text, back) in on_panel.map(|(role, c)| (role, c, t.panel)).chain([("ink3 on band", t.ink3, t.band), ("on_accent", t.on_accent, t.accent), ("on bad", t.check, t.bad)]) {
                    let c = contrast(text, back);
                    if c < 4.5 {
                        low.push(format!("{} {name} {role} {text:08x}: {c:.2}", if dark { "dark" } else { "light" }));
                    }
                }
            }
        }
        assert!(low.is_empty(), "{low:#?}");
        assert!((contrast(0x000000ff, 0xffffffff) - 21.).abs() < 0.01);
    }
}
