#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! RustDroidPull window: pick a phone, a phone folder and a PC folder, then copy new/changed files to the PC with progress, speed, ETA and retry.

#[macro_use]
mod theme;
mod settings_page;
mod storage_page;
mod sync_page;
mod wires;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Bounds, ClickEvent, Context, CursorStyle, Decorations, FocusHandle, FontWeight, KeyDownEvent, MouseMoveEvent, ResizeEdge, Tiling, WindowDecorations, MouseButton, MouseDownEvent, PathPromptOptions, Pixels, Role, SharedString, Subscription, Task, Toggled, WindowAppearance, WindowBackgroundAppearance, WindowControlArea, TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgba, size};
use rust_droid_pull::adb::{self, Phone};
use rust_droid_pull::paths;
use rust_droid_pull::readout::{Speed, clock};
use rust_droid_pull::settings::{self, Mode, Settings};
use rust_droid_pull::storage::{self, SharedDeletion, SharedScan};
use rust_droid_pull::sync::{self, Phase, Shared};
use storage_page::Confirm;
use sync_page::Ports;
use theme::{LINUX, t};
use wires::Wires;

/// Glyphs of the Segoe Fluent Icons font (Windows 11) for the caption buttons.
const ICONS: &str = "Segoe Fluent Icons";

/// Connection to the selected phone. While `check` runs it is being looked at again.
#[derive(Clone, PartialEq)]
enum Link {
    Searching,
    NoPhone,
    InUse,
    /// Linux only: the user may not open the phone's USB device; the Sync page explains how to allow it.
    NoPermission,
    Connected,
    Error(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Sync,
    Storage,
    Settings,
}

/// USB work waiting for the phone to be free: a sync the user asked for, or an estimate due at the given time.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    Estimate(Instant),
    Sync,
}

struct RustDroidPull {
    phones: Vec<Phone>,
    phone: usize,
    link: Link,
    /// A connection attempt in progress; dropping it cancels the attempt and frees the phone.
    check: Option<Task<()>>,
    /// Set by the attempt in `check` when the phone shows its "Allow USB debugging?" dialog.
    prompted: Arc<AtomicBool>,
    stopping_adb: bool,
    /// The USB access command was copied from the panel.
    copied: bool,
    settings: Settings,
    /// Why the last settings change was refused.
    refused: Option<String>,
    /// Listed phone folders (relative to /sdcard, `""` = /sdcard) → their subfolder names.
    children: HashMap<String, Vec<String>>,
    /// Folders expanded in the tree.
    open: HashSet<String>,
    /// Folders waiting to be listed.
    expand: Vec<String>,
    listing: bool,
    /// Subfolders that destinations have on the PC, by the phone path they stand for, and which are open.
    pc_children: HashMap<String, Vec<String>>,
    pc_open: HashSet<String>,
    /// Trace colour of each ticked folder.
    colors: BTreeMap<String, usize>,
    /// Laid out sizes and places on the Sync page, for drawing the traces.
    panel_width: f32,
    ports: Ports,
    hub_bounds: Rc<Cell<Bounds<Pixels>>>,
    phone_clip: Rc<Cell<Bounds<Pixels>>>,
    pc_clip: Rc<Cell<Bounds<Pixels>>>,
    speed: Speed,
    wires: Rc<RefCell<Wires>>,
    /// The dialog with the failed files and the log is open.
    details: bool,
    list_error: Option<String>,
    next: Option<Next>,
    /// Serial of the phone the last real sync ran with.
    synced: Option<String>,
    status: Shared,
    page: Page,
    /// The page the gear goes back to.
    back: Page,
    /// Keeps the keyboard on the window, for Escape.
    focus: FocusHandle,
    scan: SharedScan,
    /// Folder names from /sdcard down to the folder the chart shows.
    zoom: Vec<String>,
    /// Where the chart was last painted, for turning a click into a slice.
    chart_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Paths relative to /sdcard queued for deletion.
    trash: Vec<String>,
    confirm: Option<Confirm>,
    deletion: SharedDeletion,
    /// Whether the last frame showed a running sync; the poll keeps redrawing until a frame shows it finished.
    shown_running: bool,
    icon: Arc<gpui::Image>,
    /// Fixed-width font for the log and commands.
    mono: SharedString,
    /// Linux: the left button went down on a title bar drag area, so moving the mouse moves the window.
    title_press: Rc<Cell<bool>>,
    _poll: Task<()>,
    _watch: Task<()>,
    _appearance: Subscription,
    _activation: Subscription,
}

/// settings.txt in the settings folder (%APPDATA%\RustDroidPull, on Linux ~/.config/RustDroidPull).
fn settings_file() -> Option<PathBuf> {
    Some(paths::config_dir()?.join("settings.txt"))
}

impl RustDroidPull {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved = settings_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        let settings = Settings::parse(&saved, settings::defaults());
        window.set_background_appearance(background(&settings));
        cx.set_reduce_motion(!settings.motion);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        // Redraw while a sync runs; the engine works on its own thread and only writes the shared status.
        let poll = cx.spawn(async move |this, cx| {
            // One more redraw after a sync or scan stops, so the end state shows.
            let mut was_busy = false;
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let alive = this.update(cx, |this, cx| {
                    this.tick(cx);
                    if this.syncing() {
                        let done = this.status.lock().unwrap().done_bytes;
                        this.speed.push(Instant::now(), done);
                    }
                    let busy = this.running() || this.check.is_some();
                    if busy || was_busy || this.shown_running {
                        cx.notify();
                    }
                    was_busy = busy;
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        // Every 2 s while idle, look at USB (cheap, never claims the phone) and connect when phones change or the last attempt did not succeed.
        let watch = cx.spawn(async move |this, cx| {
            loop {
                let Ok(idle) = this.update(cx, |this, _| !this.running() && this.check.is_none() && !this.stopping_adb && !this.listing) else {
                    break;
                };
                if idle {
                    let (phones, adb_up) = cx.background_spawn(async { (adb::list_phones(), adb::adb_server_running()) }).await;
                    if this.update(cx, |this, cx| this.phones_seen(phones, adb_up, cx)).is_err() {
                        break;
                    }
                }
                cx.background_executor().timer(Duration::from_secs(2)).await;
            }
        });
        Self { phones: vec![], phone: 0, link: Link::Searching, check: None, prompted: Arc::default(), stopping_adb: false, copied: false, settings, refused: None, children: HashMap::new(), open: HashSet::new(), expand: vec![], listing: false, pc_children: HashMap::new(), pc_open: HashSet::new(), colors: BTreeMap::new(), panel_width: 0., ports: Ports::default(), hub_bounds: Rc::default(), phone_clip: Rc::default(), pc_clip: Rc::default(), speed: Speed::default(), wires: Rc::default(), details: false, list_error: None, next: None, synced: None, status: Arc::new(Mutex::new(sync::Status::default())), page: Page::Sync, back: Page::Sync, focus, scan: SharedScan::default(), zoom: vec![], chart_bounds: Rc::default(), trash: vec![], confirm: None, deletion: SharedDeletion::default(), shown_running: false, mono: mono_font(cx), title_press: Rc::default(), icon: Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, include_bytes!("../assets/icon.png").to_vec())), _poll: poll, _watch: watch, _appearance: cx.observe_window_appearance(window, |_, _, cx| cx.notify()), _activation: cx.observe_window_activation(window, |_, _, cx| cx.notify()) }
    }

    fn save(&self) {
        if let Some(f) = settings_file() {
            let _ = std::fs::create_dir_all(f.parent().unwrap());
            let _ = std::fs::write(f, self.settings.to_text());
        }
    }

    /// Use and save changed settings, or keep the old ones and remember why the change was refused. New destinations are estimated again.
    fn apply(&mut self, changed: Result<Settings, String>, cx: &mut Context<Self>) {
        self.refused = changed.as_ref().err().cloned();
        if let Ok(settings) = changed {
            let moved = settings.routes() != self.settings.routes();
            self.settings = settings;
            self.save();
            if moved {
                self.refresh_pc(cx);
                self.schedule_estimate();
            }
        }
        cx.notify();
    }

    /// Whether a sync, a storage scan or a deletion holds the phone.
    fn running(&self) -> bool {
        self.status.lock().unwrap().running || self.scan.lock().unwrap().running || self.deletion.lock().unwrap().running
    }

    /// Whether anything holds the phone: an engine, a folder listing or a connection check.
    fn busy(&self) -> bool {
        self.running() || self.listing || self.check.is_some()
    }

    /// Whether a real sync, a storage scan or a deletion runs: the tree is frozen then (an estimate does not count).
    fn locked(&self) -> bool {
        let s = self.status.lock().unwrap();
        (s.running && !s.dry_run) || self.scan.lock().unwrap().running || self.deletion.lock().unwrap().running
    }

    /// Whether a real sync runs: nothing it uses may change.
    fn syncing(&self) -> bool {
        let s = self.status.lock().unwrap();
        s.running && !s.dry_run
    }

    /// Show a page; a refusal shown on the old one is done with.
    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != Page::Settings {
            self.back = self.page;
        }
        self.page = page;
        self.refused = None;
        cx.notify();
    }

    fn toggle_settings(&mut self, cx: &mut Context<Self>) {
        self.go(if self.page == Page::Settings { self.back } else { Page::Settings }, cx);
    }

    /// Start the next queued USB job once the phone is free: folder listings first, then a requested sync, then a due estimate.
    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.link != Link::Connected {
            return;
        }
        if let Some(rel) = self.expand.pop() {
            self.list(rel, cx);
        } else if self.next == Some(Next::Sync) {
            self.next = None;
            self.sync(cx);
        } else if let Some(Next::Estimate(at)) = self.next
            && Instant::now() >= at
        {
            self.next = None;
            self.estimate(cx);
        }
    }

    /// Forget the folder tree (no phone, or another phone).
    fn clear_tree(&mut self) {
        self.children.clear();
        self.open.clear();
        self.expand.clear();
        self.list_error = None;
    }

    /// Estimate again in 1 s, stopping or clearing the current estimate; a queued sync wins.
    fn schedule_estimate(&mut self) {
        sync::drop_estimate(&self.status);
        if self.next != Some(Next::Sync) {
            self.next = Some(Next::Estimate(Instant::now() + Duration::from_secs(1)));
        }
    }

    fn estimate(&mut self, cx: &mut Context<Self>) {
        let Some(serial) = self.serial() else { return };
        if self.settings.selection.is_empty() {
            *self.status.lock().unwrap() = sync::Status::default();
        } else {
            sync::start(sync::Job { serial, routes: self.settings.routes(), dry_run: true }, self.status.clone());
        }
        cx.notify();
    }

    fn reset_scan(&mut self) {
        if !self.running() {
            *self.scan.lock().unwrap() = storage::Scan::default();
            *self.deletion.lock().unwrap() = storage::Deletion::default();
            self.zoom.clear();
            self.trash.clear();
            self.confirm = None;
        }
    }

    fn serial(&self) -> Option<String> {
        self.phones.get(self.phone).map(|p| p.serial.clone())
    }

    fn phones_seen(&mut self, found: Result<Vec<Phone>, String>, adb_up: bool, cx: &mut Context<Self>) {
        let mut found = match found {
            Ok(found) => found,
            Err(e) => {
                self.link = Link::Error(e);
                cx.notify();
                return;
            }
        };
        if found.is_empty() {
            if self.link != Link::NoPhone {
                self.phones.clear();
                self.clear_tree();
                self.link = Link::NoPhone;
                cx.notify();
            }
            return;
        }
        let changed = !found.iter().map(|p| &p.serial).eq(self.phones.iter().map(|p| &p.serial));
        if changed {
            let selected = self.serial();
            for p in &mut found {
                if let Some(known) = self.phones.iter().find(|k| k.serial == p.serial) {
                    p.label = known.label.clone();
                }
            }
            self.phone = found.iter().position(|p| Some(&p.serial) == selected.as_ref()).unwrap_or(0);
            self.phones = found;
            if self.serial() != selected {
                self.clear_tree();
            }
            self.reset_scan();
        }
        // A Connected phone is not touched again unless the adb server shows up, since it would have taken the phone.
        if changed || self.link != Link::Connected || adb_up {
            self.check_connection(cx);
        }
    }

    /// Connect to the selected phone once to learn its state and name, then let it go so browsing and syncing can claim it.
    fn check_connection(&mut self, cx: &mut Context<Self>) {
        let Some(serial) = self.serial() else { return };
        let prompted = Arc::new(AtomicBool::new(false));
        self.prompted = prompted.clone();
        self.check = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let mut conn = adb::connect_watched(&serial, prompted).await?;
                    Ok::<_, adb::ConnectError>(adb::device_name(&mut conn).await)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.check = None;
                this.link = match result {
                    Ok(name) => {
                        if let Some(p) = this.phones.get_mut(this.phone) {
                            p.label = format!("{name} ({})", p.serial);
                        }
                        if !this.children.contains_key("") && !this.expand.iter().any(|r| r.is_empty()) {
                            this.expand.push(String::new());
                        }
                        // After a sync that failed with this phone, its message and Retry stay.
                        let failed = this.synced == this.serial() && {
                            let s = this.status.lock().unwrap();
                            s.phase == Phase::Error && !s.dry_run
                        };
                        if !failed {
                            this.schedule_estimate();
                        }
                        Link::Connected
                    }
                    Err(adb::ConnectError::InUse) => Link::InUse,
                    Err(adb::ConnectError::NoPermission) => Link::NoPermission,
                    Err(e) => Link::Error(e.to_string()),
                };
                this.copied &= this.link == Link::NoPermission;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Whether Linux keeps the user from opening the phone. Stays true while the watcher retries, so the panel does not flicker, until the phone answers with its prompt.
    fn blocked(&self) -> bool {
        self.link == Link::NoPermission && !(self.check.is_some() && self.prompted.load(Ordering::Relaxed))
    }

    fn stop_adb_server(&mut self, cx: &mut Context<Self>) {
        self.stopping_adb = true;
        cx.spawn(async move |this, cx| {
            let out = cx.background_spawn(async { std::process::Command::new("adb").arg("kill-server").output() }).await;
            let _ = this.update(cx, |this, cx| {
                this.stopping_adb = false;
                match out {
                    Ok(_) => {
                        this.link = Link::Searching;
                        this.check_connection(cx);
                    }
                    Err(e) => this.link = Link::Error(format!("Could not run adb kill-server ({e}). Run it yourself.")),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// What the app is doing now, for the title bar of the pages that do not show it themselves.
    fn activity(&self, s: &sync::Status) -> Option<String> {
        let del = self.deletion.lock().unwrap();
        if del.running {
            return Some(format!("Deleting {} of {}", (del.done + 1).min(del.total), del.total));
        }
        let scan = self.scan.lock().unwrap();
        if scan.running {
            return Some(if scan.tree.is_none() { "Measuring the phone…".into() } else { format!("Measuring folders · {} done", scan.folders) });
        }
        if s.running {
            return Some(match s.eta() {
                Some(left) => format!("Copying · {} left", clock(left)),
                None if s.phase == Phase::Copying => "Copying…".into(),
                None if s.message.is_empty() => "Connecting…".into(),
                None => s.message.clone(),
            });
        }
        if self.listing {
            return Some("Loading folders…".into());
        }
        if self.stopping_adb {
            return Some("Stopping the adb server…".into());
        }
        if self.check.is_some() && !self.blocked() {
            return Some("Connecting…".into());
        }
        (s.phase == Phase::Done).then(|| if s.failed.is_empty() { "Sync done".into() } else { "Sync done, some files failed".into() })
    }

    /// List the subfolders of `rel` (relative to /sdcard) into the tree; hidden folders are left out, since the sync skips them anyway.
    fn list(&mut self, rel: String, cx: &mut Context<Self>) {
        let Some(serial) = self.serial() else { return };
        self.listing = true;
        let path = if rel.is_empty() { storage::ROOT.to_string() } else { format!("{}/{rel}", storage::ROOT) };
        cx.spawn(async move |this, cx| {
            let s = serial.clone();
            let result = cx
                .background_spawn(async move {
                    let mut conn = adb::connect(&s).await?;
                    adb::list_dir(&mut conn, &path).await
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.listing = false;
                if this.serial().as_ref() == Some(&serial) {
                    match result {
                        Ok(entries) => {
                            this.list_error = None;
                            this.children.insert(rel, entries.into_iter().filter(|e| e.is_dir && !e.name.starts_with('.')).map(|e| e.name).collect());
                        }
                        Err(e) => {
                            this.list_error = Some(e);
                            this.link = Link::Searching;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Ask for the PC folder of one phone folder, or for the default one.
    fn choose_dir(&mut self, rel: Option<String>, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Copy phone files into this folder".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(answer) = rx.await else { return };
            let _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(paths) => {
                        // A sync may have started while the dialog was open.
                        if let Some(path) = paths.and_then(|mut p| p.pop()).filter(|_| !this.syncing()) {
                            let changed = this.settings.changed(|s| match rel {
                                Some(rel) => drop(s.dests.insert(rel, path)),
                                None => s.root = path,
                            });
                            this.apply(changed, cx);
                        }
                    }
                    // Without a portal Linux has no folder dialog, and the button would seem dead.
                    Err(_) => this.refused = Some(if LINUX { "The folder dialog could not open. Install a desktop portal such as xdg-desktop-portal-gtk, then log out and in again." } else { "The folder dialog could not open." }.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let Some(serial) = self.serial() else { return };
        if self.settings.selection.is_empty() {
            return;
        }
        self.synced = Some(serial.clone());
        sync::start(sync::Job { serial, routes: self.settings.routes(), dry_run: false }, self.status.clone());
        cx.notify();
    }

    /// Sync now, or as soon as the phone is free: a running estimate is stopped first.
    fn request_sync(&mut self) {
        if self.settings.selection.is_empty() || self.locked() {
            return;
        }
        sync::drop_estimate(&self.status);
        self.next = Some(Next::Sync);
    }

    /// The bar at the top: name, pages, what runs, Settings and the window buttons.
    fn titlebar(&self, s: &sync::Status, own_frame: bool, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let tab = |id: &'static str, text: &'static str, page: Page| {
            let on = self.page == page;
            div()
                .id(id)
                .role(Role::Tab)
                .aria_label(text)
                .aria_selected(on)
                .relative()
                .h_full()
                .flex()
                .items_center()
                .px(px(12.))
                .cursor_pointer()
                .text_color(rgba(if on { t().ink } else { t().ink2 }))
                .hover(|st| st.text_color(rgba(t().ink)))
                .child(text)
                .when(on, |d| d.child(div().absolute().left(px(12.)).right(px(12.)).bottom(px(7.)).h(px(2.)).rounded_full().bg(rgba(t().accent_text))))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.go(page, cx)))
        };
        let caption = |id: &'static str, glyph: &'static str, svg: gpui::Svg, area: WindowControlArea| {
            let close = area == WindowControlArea::Close;
            div()
                .id(id)
                .w(px(46.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .font_family(ICONS)
                .text_size(px(10.))
                .text_color(rgba(t().ink2))
                .window_control_area(area)
                .hover(move |st| if close { st.bg(rgba(0xc42b1cff)).text_color(rgba(0xffffffff)) } else { st.bg(rgba(t().hover)) })
                .when(!LINUX, |d| d.child(glyph))
                // An SVG does not inherit the text colour, so it follows the button's hover through the group.
                .when(LINUX, |d| {
                    d.group(id).child(svg.size(px(14.)).text_color(rgba(t().ink2)).group_hover(id, move |st| if close { st.text_color(rgba(0xffffffff)) } else { st })).on_click(move |_: &ClickEvent, window, _| match area {
                        WindowControlArea::Min => window.minimize_window(),
                        WindowControlArea::Max => window.zoom_window(),
                        _ => window.remove_window(),
                    })
                })
        };
        let set = self.page == Page::Settings;
        let gear = div()
            .id("gear")
            .group("gear")
            .role(Role::Button)
            .aria_label("Settings")
            .aria_toggled(if set { Toggled::True } else { Toggled::False })
            .w(px(46.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|st| st.bg(rgba(t().hover)))
            .child(icon!("gear").size(px(16.)).text_color(rgba(if set { t().accent_text } else { t().ink2 })))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_settings(cx)));
        let activity = self.activity(s).filter(|_| self.page != Page::Sync);
        let maximized = window.is_maximized();
        // Only the parts without a click action are drag areas: GPUI hands Windows the first control area under the mouse, so a drag area over a tab would take its clicks.
        div()
            .flex_none()
            .h(px(40.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(rgba(t().line))
            .child(drag_area(div().h_full().flex().items_center().gap(px(10.)).pl(px(14.)).pr(px(18.)), &self.title_press).child(gpui::img(self.icon.clone()).size(px(18.))).child(div().font_family(theme::DISPLAY).font_weight(FontWeight::MEDIUM).text_size(px(12.)).child("RustDroidPull")))
            .child(tab("tab-sync", "Sync", Page::Sync))
            .child(tab("tab-storage", "Storage", Page::Storage))
            .child(drag_area(div().flex_1().min_w_0().h_full().flex().items_center().justify_end().px(px(12.)), &self.title_press).children(activity.map(|text| div().id("activity").role(Role::Status).aria_label(SharedString::from(text.clone())).text_color(rgba(t().ink2)).font_features(theme::tnum()).whitespace_nowrap().overflow_hidden().text_ellipsis().child(text))))
            .child(gear)
            .when(own_frame, |d| {
                d.child(caption("minimize", "\u{E921}", icon!("minimize"), WindowControlArea::Min))
                    .child(caption("maximize", if maximized { "\u{E923}" } else { "\u{E922}" }, if maximized { icon!("restore") } else { icon!("maximize") }, WindowControlArea::Max))
                    .child(caption("close", "\u{E8BB}", icon!("close"), WindowControlArea::Close))
            })
    }
}

/// The fixed-width font to use. GPUI does not know the generic name "monospace", so on Linux take the first common one that is installed.
fn mono_font(cx: &App) -> SharedString {
    if !LINUX {
        return "Consolas".into();
    }
    let installed = cx.text_system().all_font_names();
    let common = ["DejaVu Sans Mono", "Noto Sans Mono", "Liberation Mono", "Ubuntu Mono", "Ubuntu Sans Mono", "Adwaita Mono", "Source Code Pro", "Hack", "FreeMono"];
    common.into_iter().find(|f| installed.iter().any(|i| i == f)).unwrap_or("monospace").into()
}

fn background(settings: &Settings) -> WindowBackgroundAppearance {
    if settings.glass { WindowBackgroundAppearance::Blurred } else { WindowBackgroundAppearance::Opaque }
}

/// Make a title bar part move the window when dragged and toggle maximize on double-click: Windows does it by itself for a `Drag` area, on Linux the app has to.
fn drag_area<E: InteractiveElement>(el: E, press: &Rc<Cell<bool>>) -> E {
    let el = el.window_control_area(WindowControlArea::Drag);
    if !LINUX {
        return el;
    }
    let (down, up, moved) = (press.clone(), press.clone(), press.clone());
    el.on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, _| {
        down.set(e.click_count == 1);
        if e.click_count == 2 {
            window.zoom_window();
        }
    })
    .on_mouse_up(MouseButton::Left, move |_, _, _| up.set(false))
    .on_mouse_move(move |e: &MouseMoveEvent, window, _| {
        if moved.replace(false) && e.dragging() {
            window.start_window_move();
        }
    })
}

/// The window edges that can be dragged to resize: none on a side that touches the screen edge or another tiled window.
fn resize_edges(tiled: Tiling) -> Vec<ResizeEdge> {
    let Tiling { top, left, right, bottom } = tiled;
    // Corners come last, so they lie over the ends of the sides.
    [(ResizeEdge::Top, top), (ResizeEdge::Left, left), (ResizeEdge::Right, right), (ResizeEdge::Bottom, bottom), (ResizeEdge::TopLeft, top || left), (ResizeEdge::TopRight, top || right), (ResizeEdge::BottomLeft, bottom || left), (ResizeEdge::BottomRight, bottom || right)]
        .into_iter()
        .filter_map(|(edge, blocked)| (!blocked).then_some(edge))
        .collect()
}

/// An invisible strip along a window edge (or a square in a corner) that resizes the window.
fn resize_handle(edge: ResizeEdge) -> impl IntoElement {
    let (side, corner) = (px(5.), px(10.));
    let strip = div().absolute().occlude().on_mouse_down(MouseButton::Left, move |_, window, _| window.start_window_resize(edge));
    match edge {
        ResizeEdge::Top => strip.top_0().left_0().w_full().h(side).cursor(CursorStyle::ResizeUpDown),
        ResizeEdge::Bottom => strip.bottom_0().left_0().w_full().h(side).cursor(CursorStyle::ResizeUpDown),
        ResizeEdge::Left => strip.top_0().left_0().h_full().w(side).cursor(CursorStyle::ResizeLeftRight),
        ResizeEdge::Right => strip.top_0().right_0().h_full().w(side).cursor(CursorStyle::ResizeLeftRight),
        ResizeEdge::TopLeft => strip.top_0().left_0().size(corner).cursor(CursorStyle::ResizeUpLeftDownRight),
        ResizeEdge::BottomRight => strip.bottom_0().right_0().size(corner).cursor(CursorStyle::ResizeUpLeftDownRight),
        ResizeEdge::TopRight => strip.top_0().right_0().size(corner).cursor(CursorStyle::ResizeUpRightDownLeft),
        ResizeEdge::BottomLeft => strip.bottom_0().left_0().size(corner).cursor(CursorStyle::ResizeUpRightDownLeft),
    }
}

impl Render for RustDroidPull {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = match self.settings.mode {
            Mode::Dark => true,
            Mode::Light => false,
            Mode::System => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        };
        theme::set(dark, self.settings.accent);
        let s = self.status.lock().unwrap().clone();
        let running = s.running;
        if self.shown_running && !running && s.phase == Phase::Error && !s.dry_run {
            self.link = Link::Searching; // a failed sync may mean the phone went away or got claimed: let the watcher look again
        }
        if self.shown_running && !running && s.phase == Phase::Done && !s.dry_run && s.rate.is_some() {
            self.settings.rate = s.rate;
            self.save();
        }
        if self.shown_running && !running && !s.dry_run {
            self.refresh_pc(cx);
        }
        self.shown_running = running;
        let can_use_phone = !self.busy() && self.link == Link::Connected;
        let dialog = self.confirm_dialog(cx).or_else(|| self.details_dialog(&s, cx));

        let page = match self.page {
            Page::Sync => self.sync_page(&s, window, cx).into_any_element(),
            Page::Storage => self.storage_page(can_use_phone, cx).into_any_element(),
            Page::Settings => self.settings_page(cx).into_any_element(),
        };
        // On Linux the desktop may insist on its own title bar (X11 without a compositor): then leave the window buttons and resizing to it.
        let tiling = match window.window_decorations() {
            Decorations::Client { tiling } if LINUX => Some(tiling),
            _ => None,
        };
        let titlebar = self.titlebar(&s, !LINUX || tiling.is_some(), window, cx);

        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    if this.details {
                        this.details = false;
                        cx.notify();
                    } else if this.page == Page::Settings {
                        this.toggle_settings(cx);
                    }
                }
            }))
            .relative()
            .size_full()
            .bg(rgba(if self.settings.glass { t().glass } else { t().glass_off }))
            .font_family(theme::UI)
            .text_color(rgba(t().ink))
            .text_size(px(13.))
            .line_height(gpui::relative(1.45))
            .flex()
            .flex_col()
            .child(titlebar)
            .child(theme::fade_in(if self.page == Page::Storage { div().id("page").flex_1().min_h_0().overflow_y_scroll().child(page) } else { div().id("page").flex_1().min_h_0().child(page) }, ("page-in", self.page as u64), 250))
            .children(dialog)
            .when_some(tiling.filter(|_| !window.is_maximized() && !window.is_fullscreen()), |d, tiling| d.border_1().border_color(rgba(t().line)).children(resize_edges(tiling).into_iter().map(resize_handle)))
    }
}

fn main() {
    // Without a display GPUI would run on with no window and no message.
    if LINUX && ["WAYLAND_DISPLAY", "DISPLAY"].iter().all(|v| std::env::var_os(v).is_none_or(|d| d.is_empty())) {
        eprintln!("RustDroidPull needs a desktop: neither WAYLAND_DISPLAY nor DISPLAY is set.");
        std::process::exit(1);
    }
    gpui_platform::application().run(|cx: &mut App| {
        theme::load_fonts(cx);
        let bounds = Bounds::centered(None, size(px(1120.), px(816.)), cx);
        let opened = cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), window_min_size: Some(size(px(940.), px(660.))), titlebar: Some(TitlebarOptions { title: Some("RustDroidPull".into()), appears_transparent: true, ..Default::default() }), app_id: LINUX.then(|| "rustdroidpull".into()), window_decorations: LINUX.then_some(WindowDecorations::Client), ..Default::default() },
            |window, cx| cx.new(|cx| RustDroidPull::new(window, cx)),
        );
        cx.spawn(async move |cx| {
            // Nothing is on screen yet, so a terminal is the only place to say why.
            if let Err(e) = opened.await {
                eprintln!("RustDroidPull could not open its window: {e:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiled_sides_cannot_be_resized() {
        let none = Tiling::default();
        assert_eq!(resize_edges(none).len(), 8);
        assert!(resize_edges(Tiling::tiled()).is_empty());
        let left_half = Tiling { top: true, left: true, bottom: true, right: false };
        assert!(matches!(resize_edges(left_half)[..], [ResizeEdge::Right]));
    }
}
