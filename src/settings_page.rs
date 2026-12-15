//! The Settings page: every change applies at once and is saved.

use gpui::{AnimationExt, App, ClickEvent, Context, FontWeight, Hsla, Role, SharedString, SpringAnimation, SpringConfig, Toggled, Window, div, prelude::*, px, rgba};
use rust_droid_pull::settings::{Accent, Mode, Settings};

use crate::theme::{self, dest_button, panel, t};
use crate::{RustDroidPull, background};

/// A setting: what it is, a muted line of explanation, and its control.
fn row(name: &'static str, about: Option<&'static str>, control: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(24.))
        .min_h(px(68.))
        .child(div().flex_none().child(div().font_weight(FontWeight::SEMIBOLD).child(name)).children(about.map(|a| div().text_color(rgba(t().ink3)).child(a))))
        .child(control)
}

fn switch(id: &'static str, name: &'static str, on: bool, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> impl IntoElement {
    let t = t();
    div()
        .id(id)
        .role(Role::Switch)
        .aria_label(name)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .relative()
        .flex_none()
        .w(px(42.))
        .h(px(24.))
        .rounded_full()
        .cursor_pointer()
        .bg(rgba(if on { t.accent } else { t.line2 }))
        .child(
            div()
                .absolute()
                .top(px(4.))
                .size(px(16.))
                .rounded_full()
                .bg(rgba(if on { t.on_accent } else { t.ink }))
                .with_spring("knob", SpringAnimation::new(SpringConfig::new(420., 38., 1.)).to(if on { 22_f32 } else { 4. }), |d, x| d.left(px(x))),
        )
        .on_click(click)
}

impl RustDroidPull {
    /// Change settings that cannot be refused.
    fn set(&mut self, edit: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let changed = self.settings.changed(edit);
        self.apply(changed);
        cx.notify();
    }

    pub fn settings_page(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let modes = div().flex().p(px(3.)).rounded(px(8.)).bg(rgba(t().hover)).children(Mode::ALL.map(|(mode, id)| {
            let on = self.settings.mode == mode;
            let name = match mode {
                Mode::System => "System",
                Mode::Light => "Light",
                Mode::Dark => "Dark",
            };
            div()
                .id(id)
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_selected(on)
                .px(px(14.))
                .py(px(5.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(on, |d| d.bg(rgba(t().accent)).text_color(rgba(t().on_accent)).font_weight(FontWeight::SEMIBOLD))
                .when(!on, |d| d.text_color(rgba(t().ink2)).hover(|s| s.text_color(rgba(t().ink))))
                .child(name)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set(|s| s.mode = mode, cx)))
        }));
        let accents = div().flex().gap(px(6.)).children(Accent::ALL.map(|(accent, name)| {
            let on = self.settings.accent == accent;
            // The ring is a second circle around the swatch, with the panel showing in between.
            div()
                .id(name)
                .role(Role::RadioButton)
                .aria_label(SharedString::from(format!("{name} accent")))
                .aria_selected(on)
                .p(px(3.))
                .rounded_full()
                .border_2()
                .border_color(if on { Hsla::from(rgba(t().ink)) } else { gpui::transparent_black() })
                .cursor_pointer()
                .when(!on, |d| d.hover(|s| s.border_color(rgba(t().line2))))
                .child(div().size(px(24.)).rounded_full().bg(rgba(theme::accent_of(accent))))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set(|s| s.accent = accent, cx)))
        }));
        let glass = switch(
            "glass",
            "Window transparency",
            self.settings.glass,
            cx.listener(|this, _: &ClickEvent, window, cx| {
                this.set(|s| s.glass = !s.glass, cx);
                window.set_background_appearance(background(&this.settings));
            }),
        );
        let motion = switch(
            "motion",
            "Animations",
            self.settings.motion,
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.set(|s| s.motion = !s.motion, cx);
                cx.set_reduce_motion(!this.settings.motion);
            }),
        );
        let syncing = self.syncing();
        let root = dest_button("root", &self.settings.root, !syncing).when(!syncing, |d| d.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.choose_dir(None, cx))));
        let group = || panel().px(px(20.));
        let line = || div().h(px(1.)).bg(rgba(t().line));
        div()
            .id("settings")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .items_start()
            .px(px(32.))
            .py(px(40.))
            .child(div().flex_none().w(px(236.)).pt(px(4.)).font_family(theme::DISPLAY).font_weight(FontWeight::MEDIUM).text_size(px(24.)).child("Settings"))
            .child(
                div()
                    .w(px(620.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(
                        group()
                            .child(row("Theme", None, modes))
                            .child(line())
                            .child(row("Accent color", None, accents))
                            .child(line())
                            .child(row("Window transparency", Some("Frosted glass around the panels"), glass))
                            .child(line())
                            .child(row("Animations", Some("When off, traces stay still and changes are instant"), motion)),
                    )
                    .child(
                        group()
                            .child(row("Default PC folder", Some("For phone folders without their own destination"), root))
                            .children(self.refused.clone().map(|why| div().pb(px(14.)).text_color(rgba(t().warn)).child(why))),
                    )
                    .child(div().px(px(20.)).text_color(rgba(t().ink2)).child(concat!("RustDroidPull ", env!("CARGO_PKG_VERSION")))),
            )
    }
}
