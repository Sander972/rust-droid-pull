//! The Sync page: the phone's folders on top, the control band in the middle, the PC folders below.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gpui::{Animation, AnimationExt, AnyElement, Bounds, ClickEvent, ClipboardItem, Context, FontWeight, Hsla, Pixels, Role, SharedString, Transformation, Window, canvas, div, ease_out_quint, hsla, percentage, prelude::*, pulsating_between, px, rgba};
use rust_droid_pull::readout::{self, Action, Hub, Note, Readout, View};
use rust_droid_pull::storage;
use rust_droid_pull::sync::{self, Phase, Status};
use rust_droid_pull::tree::{self, Row, Tick};
use rust_droid_pull::udev;

use crate::storage_page::ring_path;
use crate::theme::{self, accent, button, dest_button, fade_in, panel, t, tint, tnum};
use crate::wires::{Layout, Plan};
use crate::{Link, Next, RustDroidPull};

const BAND: f32 = 112.;
pub const HUB: f32 = 132.;
/// Space around the panels.
const EDGE: f32 = 14.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Phone,
    Pc,
}

/// Where each ticked folder's port is on each side, for the traces; filled while the page is laid out.
pub type Ports = Rc<RefCell<HashMap<(Side, String), Bounds<Pixels>>>>;

/// Remembers where its parent is.
fn probe(cell: &Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    let cell = cell.clone();
    canvas(move |b, _, _| cell.set(b), |_, _, _, _| {}).absolute().size_full()
}

/// The dot at the end of a row where the traces of `rels` start or end.
fn port(side: Side, rels: Vec<String>, color: u32, live: bool, ports: &Ports) -> impl IntoElement {
    let ports = ports.clone();
    div()
        .relative()
        .flex_none()
        .size(px(14.))
        .mx(px(-3.))
        .flex()
        .items_center()
        .justify_center()
        .child(if live {
            let pulse = Animation::new(Duration::from_millis(900)).repeat().with_easing(pulsating_between(0., 1.));
            div().absolute().rounded_full().bg(tint(color, 0.28)).with_animation("pulse", pulse, |d, t| d.inset(px(-2. * t))).into_any_element()
        } else {
            div().absolute().inset_0().rounded_full().bg(tint(color, 0.2)).into_any_element()
        })
        .child(div().size(px(8.)).rounded_full().bg(rgba(color)))
        .child(canvas(move |b, _, _| ports.borrow_mut().extend(rels.into_iter().map(|rel| ((side, rel), b))), |_, _, _, _| {}).absolute().size_full())
}

fn note(note: Note, color: u32) -> gpui::Div {
    let base = div().flex_none().text_size(px(12.)).font_features(tnum()).whitespace_nowrap();
    match note {
        Note::None => base,
        Note::Text(text) => base.text_color(rgba(color)).child(text),
        Note::Muted(text) => base.max_w(px(200.)).overflow_hidden().text_ellipsis().text_color(rgba(t().ink3)).child(text),
        Note::Bad(text) => base.text_color(rgba(t().bad)).child(text),
        Note::New => base.px(px(5.)).rounded(px(4.)).border_1().border_dashed().border_color(rgba(t().line2)).text_size(px(10.)).text_color(rgba(t().ink3)).child("NEW"),
    }
}

/// The arrow that opens a row, or an empty space of the same width when there is nothing to open.
fn chevron(name: &str, expandable: bool, open: bool, click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static) -> gpui::Stateful<gpui::Div> {
    let base = div().id("chevron").flex_none().size(px(20.)).mx(px(-2.)).flex().items_center().justify_center();
    if !expandable {
        return base;
    }
    base.group("chevron")
        .role(Role::Button)
        .aria_label(SharedString::from(format!("{} {name}", if open { "Close" } else { "Open" })))
        .aria_expanded(open)
        .cursor_pointer()
        .child(icon!("chevron").size(px(12.)).text_color(rgba(t().ink3)).group_hover("chevron", |s| s.text_color(rgba(t().ink))).with_transformation(Transformation::rotate(percentage(if open { 0.25 } else { 0. }))))
        .on_click(click)
}

/// `id` is the side and the folder; [`appear`] fades the finished row in.
fn row(id: String, depth: usize) -> gpui::Stateful<gpui::Div> {
    div().id(SharedString::from(id)).relative().flex_none().h(px(30.)).flex().items_center().gap(px(8.)).pl(px(4. + depth as f32 * 18.)).pr(px(10.)).rounded(px(6.))
}

fn appear(row: gpui::Stateful<gpui::Div>, side: &str, rel: &str) -> AnyElement {
    fade_in(row, SharedString::from(format!("{side}-in:{rel}")), 200)
}

fn header() -> gpui::Div {
    div().flex_none().h(px(42.)).flex().items_center().gap(px(10.)).px(px(10.))
}

fn title(text: String) -> gpui::Div {
    div().flex_none().font_family(theme::DISPLAY).font_weight(FontWeight::MEDIUM).child(text)
}

fn scroll(id: &'static str) -> gpui::Stateful<gpui::Div> {
    // GPUI bubbles wheel events to every scroll container under the cursor, so stop here.
    div().id(id).size_full().flex().flex_col().overflow_y_scroll().on_scroll(|_, _, cx| cx.stop_propagation()).pt(px(4.)).pb(px(12.))
}

/// The folder names below a PC folder, hidden ones left out.
fn pc_folders(dir: &Path) -> Vec<String> {
    let hidden = |e: &std::fs::DirEntry| {
        #[cfg(windows)]
        if e.metadata().is_ok_and(|m| std::os::windows::fs::MetadataExt::file_attributes(&m) & 2 != 0) {
            return true;
        }
        e.file_name().to_string_lossy().starts_with('.')
    };
    let mut names: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !hidden(e)).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

impl RustDroidPull {
    /// A phone's name without its serial number.
    fn phone_name(&self, i: usize) -> Option<String> {
        self.phones.get(i).map(|p| p.label.strip_suffix(&format!(" ({})", p.serial)).unwrap_or(&p.label).to_string())
    }

    /// The trace colour of a ticked folder.
    pub fn color_of(&self, rel: &str) -> u32 {
        t().traces[self.colors.get(rel).copied().unwrap_or(0)]
    }

    /// What stands in place of the phone's content while it cannot be used, or nothing when it can.
    pub fn phone_notice(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        type Act = fn(&mut RustDroidPull, &mut Context<RustDroidPull>);
        if self.blocked() {
            return Some(self.usb_access_panel(cx).into_any_element());
        }
        let prompted = self.check.is_some() && self.prompted.load(Ordering::Relaxed);
        let (title, text, act): (&str, String, Option<(&'static str, Act)>) = match &self.link {
            _ if self.stopping_adb => ("Stopping adb", "The other program lets go of the phone in a moment.".into(), None),
            // Asking again sends the key again, which brings the dialog back if it was dismissed.
            _ if prompted => ("Tap Allow on your phone", "It asks whether this PC may use USB debugging.".into(), Some(("Show the prompt again", Self::check_connection))),
            Link::Connected => return None,
            // The short check after a failed sync or listing: the folders are still right.
            Link::Searching if !self.children.is_empty() => return None,
            Link::Searching if self.check.is_some() => ("Connecting", "Talking to the phone…".into(), None),
            Link::Searching => ("Looking for phones", "One moment…".into(), None),
            Link::NoPhone | Link::NoPermission => ("Plug in your phone", "Turn on USB debugging, then connect the cable.".into(), None),
            Link::InUse => ("Another program is using the phone", "Usually that is the adb server of Android Studio or scrcpy.".into(), Some(("Stop adb", Self::stop_adb_server))),
            Link::Error(e) => ("Could not connect", e.clone(), Some(("Try again", Self::check_connection))),
        };
        let title = title.to_string();
        Some(
            div()
                .id("notice")
                .role(Role::Status)
                .aria_label(SharedString::from(title.clone()))
                .size_full()
                .flex()
                .flex_col()
                .items_start()
                .justify_center()
                .gap(px(6.))
                .px(px(10.))
                .pb(px(30.))
                .child(div().font_family(theme::DISPLAY).font_weight(FontWeight::MEDIUM).text_size(px(20.)).child(title))
                .child(div().text_color(rgba(t().ink3)).text_ellipsis().line_clamp(4).child(text))
                .children(act.map(|(name, act)| button("notice-action", name, true).mt(px(8.)).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| act(this, cx)))))
                .into_any_element(),
        )
    }

    /// Why Linux blocks the phone and the command that allows it. The app never runs the command itself: it needs the administrator password.
    fn usb_access_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = |text: String| div().flex_none().child(text);
        let muted = |words: String| text(words).text_color(rgba(t().ink3));
        div()
            .id("usb-access")
            .size_full()
            .overflow_y_scroll()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(10.))
            .pb(px(10.))
            .child(text("Linux is blocking access to your phone".into()).font_weight(FontWeight::SEMIBOLD).text_color(rgba(t().warn)))
            .child(text("Your phone is plugged in, but Linux only lets the administrator talk to USB devices directly. RustDroidPull needs that access to copy files.".into()))
            .child(text("Run this once in a terminal (it asks for your password):".into()))
            .child(text(udev::INSTALL.into()).p(px(10.)).rounded(px(6.)).bg(rgba(t().hover)).text_size(px(12.)).font_family(self.mono.clone()))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(px(8.))
                    .child(accent(button("copy-command", if self.copied { "Copied ✓" } else { "Copy command" }, true), t().accent, true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(udev::INSTALL.into()));
                        this.copied = true;
                        cx.notify();
                    })))
                    .child(button("check-again", "Check again", true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.check_connection(cx)))),
            )
            .child(muted("What it does: adds a small rule file that lets the person logged in at this computer use Android phones with USB debugging on, then reloads the rules so it works right away. It changes nothing on the phone.".into()))
            .child(muted("This message goes away by itself once it worked. If it stays, unplug the phone and plug it back in.".into()))
            .child(muted(format!("To undo it: {}", udev::UNDO)))
    }

    /// List the open PC folders again: the disk or the destinations changed.
    pub fn refresh_pc(&mut self, cx: &mut Context<Self>) {
        self.pc_children.clear();
        for rel in &self.pc_open {
            self.list_pc(rel.clone(), cx);
        }
    }

    /// Read the real subfolders of a destination, or of a folder inside it, in the background. `rel` is the phone path it stands for.
    fn list_pc(&self, rel: String, cx: &mut Context<Self>) {
        let Some(dir) = tree::local(&self.settings.routes(), &rel) else { return };
        cx.spawn(async move |this, cx| {
            let folder = dir.clone();
            let names = cx.background_spawn(async move { pc_folders(&folder) }).await;
            let _ = this.update(cx, |this, cx| {
                // The destination may have changed meanwhile.
                if tree::local(&this.settings.routes(), &rel) == Some(dir) {
                    this.pc_children.insert(rel, names);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn toggle_pc(&mut self, rel: &str, cx: &mut Context<Self>) {
        if !self.pc_open.remove(rel) {
            self.pc_open.insert(rel.into());
            self.list_pc(rel.into(), cx);
        }
        cx.notify();
    }

    fn toggle_phone(&mut self, rel: &str, cx: &mut Context<Self>) {
        let listed = self.children.contains_key(rel);
        if !self.open.remove(rel) && (listed || !self.locked()) {
            self.open.insert(rel.into());
            if !listed && !self.expand.iter().any(|r| r == rel) {
                self.expand.push(rel.into());
                let estimating = {
                    let s = self.status.lock().unwrap();
                    s.running && s.dry_run
                };
                if estimating {
                    self.schedule_estimate(); // stop it so the listing can run, then estimate again
                }
            }
        }
        cx.notify();
    }

    fn tick_folder(&mut self, rel: &str, cx: &mut Context<Self>) {
        if !self.locked() {
            let changed = self.settings.toggled(rel);
            self.apply(changed, cx);
        }
    }

    /// Back to the default PC folder.
    fn undo_dest(&mut self, rel: &str, cx: &mut Context<Self>) {
        if !self.syncing() {
            let changed = self.settings.changed(|s| drop(s.dests.remove(rel)));
            self.apply(changed, cx);
        }
    }

    /// A click handler that passes on the folder of its row.
    fn on_folder(rel: &str, f: fn(&mut Self, &str, &mut Context<Self>), cx: &mut Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        let rel = rel.to_string();
        cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| f(this, &rel, cx))
    }

    /// `ends` are the ticked folders whose traces start here: the folder itself, or those hidden inside it.
    fn phone_row(&self, r: &Row, ends: Vec<String>, s: &Status, checking: bool, cx: &mut Context<Self>) -> AnyElement {
        let locked = self.locked();
        let tick = tree::tick(&self.settings.selection, &r.rel);
        let owner = ends.first().or_else(|| self.settings.selection.iter().find(|s| storage::covered(std::slice::from_ref(*s), &r.rel)));
        let color = owner.map_or(t().ink3, |rel| self.color_of(rel));
        let mark = |color: u32| icon!("check").text_color(rgba(color)).with_animation("mark", Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()), |d, t| d.size(px(12. * t)));
        let check = div()
            .id("tick")
            .role(Role::CheckBox)
            .aria_label(SharedString::from(format!("Back up {}", r.name)))
            .flex_none()
            .size(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .border(px(1.5));
        let check = match tick {
            Tick::On => check.bg(rgba(color)).border_color(rgba(color)).child(mark(t().check)),
            Tick::Covered => check.bg(tint(color, 0.16)).border_color(tint(color, 0.55)).child(mark(color)),
            Tick::Partial => check.border_color(rgba(t().ink2)).child(div().w(px(8.)).h(px(2.)).rounded_full().bg(rgba(t().ink2))),
            Tick::Off => check.border_color(rgba(t().ink3)),
        };
        let check = match (locked, tick) {
            (true, _) => check.cursor_not_allowed(),
            (_, Tick::Covered) => check,
            _ => check.cursor_pointer().when(tick == Tick::Off, |d| d.hover(|s| s.border_color(rgba(t().ink)))).on_click(Self::on_folder(&r.rel, Self::tick_folder, cx)),
        };
        let expandable = self.children.get(&r.rel).is_none_or(|c| !c.is_empty());
        let live = s.live.is_some_and(|i| ends.contains(&s.folders[i].rel));
        let row = row(format!("phone:{}", r.rel), r.depth)
            .when(tick == Tick::On, |d| d.bg(tint(color, 0.13)))
            .when(tick != Tick::On, |d| d.hover(|s| s.bg(rgba(t().hover))))
            .child(chevron(&r.name, expandable, self.open.contains(&r.rel), Self::on_folder(&r.rel, Self::toggle_phone, cx)))
            .child(check)
            .child(div().id("name").flex_1().min_w_0().whitespace_nowrap().overflow_hidden().text_ellipsis().child(r.name.clone()).when(expandable, |d| d.cursor_pointer().on_click(Self::on_folder(&r.rel, Self::toggle_phone, cx))))
            .when_some(ends.first().filter(|_| !checking), |d, rel| d.child(note(readout::phone_note(s, rel), color)))
            .when(!ends.is_empty(), |d| d.child(port(Side::Phone, ends, color, live, &self.ports)));
        appear(row, "phone", &r.rel)
    }

    /// One chip per phone, when there is a choice.
    fn phone_chips(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let names: Vec<String> = (0..self.phones.len()).filter_map(|i| self.phone_name(i)).collect();
        let chip = |(i, p): (usize, &rust_droid_pull::adb::Phone)| {
            let on = i == self.phone;
            // Of two phones of the same model only the serial tells which is which.
            let twin = names.iter().filter(|n| **n == names[i]).count() > 1;
            div()
                .id(("phone", i))
                .role(Role::RadioButton)
                .aria_selected(on)
                .flex_none()
                .px(px(10.))
                .py(px(2.))
                .rounded_full()
                .border_1()
                .border_color(rgba(if on { t().accent_text } else { t().line2 }))
                .text_color(rgba(if on { t().ink } else { t().ink2 }))
                .when(!self.running(), |d| d.cursor_pointer().hover(|s| s.bg(rgba(t().hover))))
                .child(if twin { p.label.clone() } else { names[i].clone() })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if !this.running() && this.phone != i {
                        this.phone = i;
                        this.clear_tree();
                        this.reset_scan();
                        this.link = Link::Searching;
                        this.check_connection(cx);
                    }
                }))
                .into_any_element()
        };
        self.phones.iter().enumerate().map(chip).collect()
    }

    fn phone_panel(&mut self, s: &Status, checking: bool, cx: &mut Context<Self>) -> gpui::Div {
        let notice = self.phone_notice(cx);
        let usable = notice.is_none();
        let header = header()
            .child(div().flex_none().size(px(7.)).rounded_full().bg(rgba(if usable { t().accent_text } else { t().ink4 })))
            .map(|d| if self.phones.len() > 1 { d.children(self.phone_chips(cx)) } else { d.child(title(self.phone_name(0).unwrap_or_else(|| "No phone".into()))) })
            .when(usable, |d| d.child(div().text_color(rgba(t().ink3)).child("/sdcard")));
        let body = notice.unwrap_or_else(|| {
            let rows = tree::rows(&self.children, &self.open);
            let mut ends = vec![vec![]; rows.len()];
            for route in self.settings.routes() {
                if let Some(i) = tree::shown_at(&rows, &route.rel) {
                    ends[i].push(route.rel);
                }
            }
            let message = |text: String, color: u32| div().flex_none().px(px(10.)).py(px(4.)).text_color(rgba(color)).child(text);
            scroll("phone-tree")
                .when(!self.children.contains_key(""), |d| d.child(message("Loading…".into(), t().ink3)))
                .children(self.list_error.clone().map(|e| message(e, t().bad)))
                .children(rows.iter().zip(ends).map(|(r, ends)| self.phone_row(r, ends, s, checking, cx)))
                .into_any_element()
        });
        self.zone(header, body, &self.phone_clip)
    }

    /// The row of one destination.
    fn pc_row(&self, i: usize, route: &tree::Route, s: &Status, checking: bool, cx: &mut Context<Self>) -> AnyElement {
        let rel = route.rel.as_str();
        let color = self.color_of(rel);
        let syncing = self.syncing();
        let folder = s.folders.iter().find(|f| f.rel == rel);
        let live = folder.filter(|_| s.live.is_some_and(|i| s.folders[i].rel == rel));
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let renamed = route.dest.file_name().is_none_or(|n| n != name);
        let expandable = folder.is_none_or(|f| f.exists) && self.pc_children.get(rel).is_none_or(|c| !c.is_empty());
        let undo = || {
            div()
                .id("undo")
                .group("undo")
                .role(Role::Button)
                .aria_label("Back to the default folder")
                .flex_none()
                .w(px(24.))
                .h(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(5.))
                .cursor_pointer()
                .hover(|s| s.bg(rgba(t().hover)))
                .child(icon!("undo").size(px(14.)).text_color(rgba(t().ink3)).group_hover("undo", |s| s.text_color(rgba(t().ink))))
        };
        let row = row(format!("pc:{rel}"), 0)
            .hover(|s| s.bg(rgba(t().hover)))
            .child(chevron(name, expandable, self.pc_open.contains(rel), Self::on_folder(rel, Self::toggle_pc, cx)))
            .child(dest_button(("dest", i), &route.dest, !syncing).ml(px(-4.)).when(!syncing, |d| d.on_click(Self::on_folder(rel, |this, rel, cx| this.choose_dir(Some(rel.into()), cx), cx))))
            .when(!syncing && self.settings.dests.contains_key(rel), |d| d.child(undo().on_click(Self::on_folder(rel, Self::undo_dest, cx))))
            .when(renamed, |d| d.child(div().flex_none().text_size(px(12.)).text_color(rgba(t().ink3)).child(format!("from {name}"))))
            .child(div().flex_1())
            .when(!checking, |d| d.child(note(readout::pc_note(s, rel), color)))
            .child(port(Side::Pc, vec![rel.to_string()], color, live.is_some(), &self.ports))
            .when_some(live, |d, f| {
                let done = f.done_bytes as f32 / f.bytes.max(1) as f32;
                d.child(div().absolute().left(px(26.)).right(px(22.)).bottom(px(2.)).h(px(2.)).child(div().h_full().w(gpui::relative(done.clamp(0., 1.))).rounded_full().bg(tint(color, 0.85))))
            });
        appear(row, "pc", rel)
    }

    fn pc_panel(&self, s: &Status, checking: bool, cx: &mut Context<Self>) -> gpui::Div {
        let header = header().child(title("This PC".into())).children(self.refused.clone().map(|why| div().flex_1().min_w_0().text_ellipsis().line_clamp(2).line_height(gpui::relative(1.2)).text_size(px(12.)).text_color(rgba(t().warn)).child(why)));
        let routes = self.settings.routes();
        let mut rows: Vec<AnyElement> = vec![];
        for (i, route) in routes.iter().enumerate() {
            rows.push(self.pc_row(i, route, s, checking, cx));
            if self.pc_open.contains(&route.rel) {
                rows.extend(tree::rows_under(&route.rel, 1, &self.pc_children, &self.pc_open).into_iter().map(|r| {
                    let expandable = self.pc_children.get(&r.rel).is_none_or(|c| !c.is_empty());
                    let row = row(format!("pc:{}", r.rel), r.depth)
                        .hover(|s| s.bg(rgba(t().hover)))
                        .child(chevron(&r.name, expandable, self.pc_open.contains(&r.rel), Self::on_folder(&r.rel, Self::toggle_pc, cx)))
                        .child(div().min_w_0().whitespace_nowrap().overflow_hidden().text_ellipsis().child(r.name));
                    appear(row, "pc", &r.rel)
                }));
            }
        }
        let body = if routes.is_empty() {
            div().size_full().flex().items_center().px(px(10.)).pb(px(30.)).text_color(rgba(t().ink3)).child("Tick a phone folder above, then choose where it goes.").into_any_element()
        } else {
            scroll("pc-tree").children(rows).into_any_element()
        };
        self.zone(header, body, &self.pc_clip)
    }

    /// One half of the page: a solid panel with a header and a body.
    fn zone(&self, header: gpui::Div, body: AnyElement, clip: &Rc<Cell<Bounds<Pixels>>>) -> gpui::Div {
        div().flex_1().min_h_0().p(px(EDGE)).child(panel().w(px(self.panel_width)).h_full().px(px(8.)).pb(px(6.)).child(header).child(div().relative().flex_1().min_h_0().child(probe(clip)).child(body)))
    }

    fn act(&mut self, action: Action, cx: &mut Context<Self>) {
        match action {
            Action::Stop => sync::stop(&self.status),
            // Sync is incremental: Resume and Retry are just another sync, only what is still missing gets copied.
            Action::Sync | Action::Resume | Action::Retry => {
                if self.link == Link::Connected {
                    self.request_sync();
                }
            }
            Action::Recheck => {
                sync::drop_estimate(&self.status);
                self.next = Some(Next::Estimate(Instant::now()));
            }
        }
        cx.notify();
    }

    fn band(&self, r: &Readout, free: f32, cx: &mut Context<Self>) -> gpui::Div {
        let action = r.action;
        let main = div()
            .id("main-action")
            .role(Role::Button)
            .aria_label(action.label())
            .flex_none()
            .h(px(46.))
            .min_w(px(150.))
            .px(px(22.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.))
            .border_1()
            .border_color(gpui::transparent_black())
            .font_family(theme::DISPLAY)
            .font_weight(FontWeight::MEDIUM)
            .child(action.label())
            .map(|d| match (r.enabled, action) {
                (false, _) => d.bg(rgba(t().hover)).text_color(rgba(t().ink4)),
                (true, Action::Stop) => d.border_color(rgba(t().line2)).cursor_pointer().hover(|s| s.border_color(rgba(t().bad)).text_color(rgba(t().bad))),
                (true, _) => d.bg(rgba(t().accent)).text_color(rgba(t().on_accent)).cursor_pointer().hover(|s| s.bg(tint(t().accent, 0.85))),
            })
            .when(r.enabled, |d| d.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.act(action, cx))));
        let details = || {
            div().id("details").role(Role::Button).aria_label("Details").flex_none().text_color(rgba(t().ink)).underline().cursor_pointer().hover(|s| s.text_color(rgba(t().accent_text))).child("Details").on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.details = true;
                cx.notify();
            }))
        };
        let big = div().font_family(theme::DISPLAY).font_weight(FontWeight::MEDIUM).text_size(px(30.)).line_height(gpui::relative(1.1)).child(r.big.clone());
        let words = div()
            .relative()
            .flex_1()
            .min_w_0()
            .font_features(tnum())
            .child(div().flex().items_baseline().gap(px(8.)).whitespace_nowrap().child(big).when(!r.unit.is_empty(), |d| d.child(div().font_weight(FontWeight::MEDIUM).text_color(rgba(t().ink3)).child(r.unit))))
            .child(div().mt(px(6.)).flex().items_end().gap(px(12.)).text_color(rgba(t().ink3)).child(div().min_w_0().text_ellipsis().line_clamp(2).child(r.sub.clone())).when(r.details, |d| d.child(details())));
        div().flex_none().h(px(BAND)).flex().items_center().gap(px(28.)).pl(px(32.)).pr(px(free)).bg(rgba(t().band)).border_y_1().border_color(rgba(t().line)).child(main).child(
            // A new state slides in; numbers that change within one do not.
            words.with_animation(SharedString::from(format!("{:?} {:?}", r.hub, r.action)), Animation::new(Duration::from_millis(300)).with_easing(ease_out_quint()), |d, t| d.opacity(t).top(px(7. * (1. - t)))),
        )
    }

    /// A ring that spreads from behind the hub: again and again while data arrives, once when all is done.
    fn hub_pulse(&self, hub: Hub, s: &Status) -> Option<AnyElement> {
        let animation = match hub {
            Hub::Copying if self.speed.rate() != Some(0.) => Animation::new(Duration::from_millis(1100)).repeat(),
            Hub::Done => Animation::new(Duration::from_millis(1400)),
            _ => return None,
        };
        let color = s.live.map_or(t().accent_text, |i| self.color_of(&s.folders[i].rel));
        let ease = ease_out_quint();
        Some(div().absolute().rounded_full().with_animation(("hub-pulse", hub as u64), animation, move |d, t| d.inset(px(-22. * ease(t))).bg(tint(color, 0.3 * (1. - ease(t))))).into_any_element())
    }

    /// The circle where every trace meets: an arrow, a spinning arc, the speed with the progress around it, a percentage or a tick.
    fn hub(&self, hub: Hub, s: &Status) -> gpui::Div {
        // Every file was tried, but the failed ones are not on the PC.
        let failed = s.phase == Phase::Done && hub == Hub::Stopped;
        let done = if failed { 1. - s.failed.len() as f32 / s.total_files.max(1) as f32 } else { s.progress().clamp(0., 1.) };
        let color = s.live.map_or(t().accent_text, |i| self.color_of(&s.folders[i].rel));
        let arc = |from: f32, to: f32, color: u32| {
            let paint = move |b: Bounds<Pixels>, _, window: &mut Window, _: &mut gpui::App| {
                if let Some(p) = ring_path(b.center(), HUB / 2. - 6.25, HUB / 2. - 3.75, from * TAU, to * TAU) {
                    window.paint_path(p, rgba(color));
                }
            };
            canvas(|_, _, _| {}, paint).absolute().size_full()
        };
        let value = |big: String, small: &'static str| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(3.))
                .child(div().font_family(theme::DISPLAY).font_weight(FontWeight::MEDIUM).font_features(tnum()).text_size(px(24.)).line_height(gpui::relative(1.)).child(big))
                .child(div().text_size(px(11.)).line_height(gpui::relative(1.2)).text_color(rgba(t().ink3)).child(small))
                .into_any_element()
        };
        let arrow = |color: Hsla| icon!("arrow-down").size(px(28.)).text_color(color).into_any_element();
        let face = match hub {
            Hub::Copying => value(format!("{:.1}", self.speed.rate().or(s.speed()).unwrap_or(0.) / 1e6), "MB/s"),
            Hub::Stopped => value(format!("{:.0}%", (done * 100.).floor()), if failed { "copied" } else { "stopped" }),
            Hub::Done => icon!("check").size(px(32.)).text_color(rgba(t().accent_text)).into_any_element(),
            Hub::Ready => arrow(rgba(t().accent_text).into()),
            Hub::NoPhone => arrow(tint(t().ink3, 0.3)),
            Hub::Idle | Hub::Checking => arrow(rgba(t().ink3).into()),
        };
        div()
            .size(px(HUB))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(rgba(t().band))
            .border_1()
            .border_color(rgba(t().line2))
            .shadow_lg()
            .child(probe(&self.hub_bounds))
            .child(arc(0., 1., t().line))
            .when(matches!(hub, Hub::Copying | Hub::Stopped | Hub::Done), |d| d.child(arc(0., if hub == Hub::Done { 1. } else { done }, color)))
            .when(hub == Hub::Checking, |d| {
                let ink = t().ink2;
                d.child(div().absolute().size_full().with_animation("spin", Animation::new(Duration::from_millis(1100)).repeat(), move |d, turn| d.child(arc(turn, turn + 0.16, ink))))
            })
            .child(face)
    }

    /// The failed files and the log.
    pub fn details_dialog(&self, s: &Status, cx: &mut Context<Self>) -> Option<gpui::Stateful<gpui::Div>> {
        if !self.details {
            return None;
        }
        let list = |id: &'static str, lines: Vec<String>| div().id(id).flex().flex_col().max_h(px(200.)).overflow_y_scroll().p(px(10.)).rounded(px(6.)).bg(rgba(t().hover)).text_size(px(12.)).children(lines.into_iter().map(|l| div().flex_none().child(l)));
        let muted = |text: String| div().text_color(rgba(t().ink3)).child(text);
        Some(
            div().id("details-backdrop").occlude().absolute().top_0().left_0().size_full().flex().items_center().justify_center().bg(hsla(0., 0., 0., 0.6)).child(
                panel()
                    .id("details-dialog")
                    .role(Role::Dialog)
                    .shadow_lg()
                    .w(px(640.))
                    .gap(px(12.))
                    .p(px(22.))
                    .child(title("What went wrong".into()).text_size(px(15.)))
                    .when(s.phase == Phase::Error, |d| d.child(div().child(s.message.clone())))
                    .when(!s.failed.is_empty(), |d| d.child(muted(format!("Not copied after {} attempts each:", sync::RETRIES))).child(list("failed", s.failed.clone())))
                    .child(muted("Log".into()))
                    .child(list("log", s.log.iter().rev().cloned().collect()).font_family(self.mono.clone()))
                    .child(div().flex().justify_end().child(button("close-details", "Close", true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.details = false;
                        cx.notify();
                    })))),
            ),
        )
    }

    /// The layer the traces are drawn on: over the panels and the band, under the hub. It takes no mouse events.
    fn traces(&self, s: &Status, checking: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let plans: Vec<Plan> = self.settings.routes().into_iter().map(|r| Plan { color: self.color_of(&r.rel), state: readout::trace(s, &r.rel, checking), rel: r.rel }).collect();
        let (ports, hub, phone, pc) = (self.ports.clone(), self.hub_bounds.clone(), self.phone_clip.clone(), self.pc_clip.clone());
        let (wires, view, edge) = (self.wires.clone(), cx.weak_entity(), EDGE + self.panel_width);
        let mb_per_s = self.speed.rate().map(|r| (r / 1e6) as f32);
        // Everything is laid out before anything is painted, so the ports are known by now.
        canvas(|_, _, _| {}, move |_, _, window, cx| wires.borrow_mut().paint(&plans, &Layout { ports, hub: hub.get(), clips: [phone.get(), pc.get()], edge }, mb_per_s, view, window, cx)).absolute().top_0().left_0().size_full()
    }

    pub fn sync_page(&mut self, s: &Status, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        tree::assign_colors(&mut self.colors, &self.settings.selection, t().traces.len());
        self.ports.borrow_mut().clear();
        let width = f32::from(window.viewport_size().width);
        self.panel_width = (width * 0.52).clamp(480., 720.);
        // The middle of the free space right of the panels.
        let hub_x = (EDGE + self.panel_width + width) / 2.;
        let checking = self.next.is_some() || (s.running && s.dry_run);
        let blocked = self.scan.lock().unwrap().running || self.deletion.lock().unwrap().running;
        let r = readout::readout(&View { connected: self.link == Link::Connected, ticked: self.settings.selection.len(), checking, blocked, status: s, rate: self.settings.rate.unwrap_or(sync::DEFAULT_RATE) });
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(self.phone_panel(s, checking, cx))
            .child(self.band(&r, width - hub_x + HUB / 2. + 20., cx))
            .child(self.pc_panel(s, checking, cx))
            .child(self.traces(s, checking, cx))
            .child(div().absolute().top(gpui::relative(0.5)).mt(px(-HUB / 2.)).left(px(hub_x - HUB / 2.)).children(self.hub_pulse(r.hub, s)).child(self.hub(r.hub, s)))
    }
}
