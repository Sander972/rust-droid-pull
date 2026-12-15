#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! RustDroidPull window: pick a phone, a phone folder and a PC folder, then copy new/changed files to the PC with progress, speed, ETA and retry.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{Animation, AnimationExt, App, AppContext, Bounds, ClickEvent, ClipboardItem, Context, CursorStyle, Decorations, Hsla, MouseMoveEvent, ResizeEdge, Tiling, WindowDecorations, MouseButton, MouseDownEvent, PathBuilder, PathPromptOptions, Pixels, Point, Role, SharedString, Subscription, Task, WindowAppearance, WindowControlArea, TitlebarOptions, Window, WindowBounds, WindowOptions, canvas, div, hsla, point, prelude::*, px, rgb, size};
use rust_droid_pull::adb::{self, Phone};
use rust_droid_pull::paths;
use rust_droid_pull::storage::{self, Node, SharedDeletion, SharedScan};
use rust_droid_pull::sync::{self, Phase, Shared};
use rust_droid_pull::{tree, udev};

/// Colours of one theme. Roles: `sync` (green) for copying to the PC, `storage` (blue) for the Storage page, `bad` (red) for deleting and errors.
#[derive(Clone, Copy)]
struct Theme {
    bg: u32,
    surface: u32,
    line: u32,
    fg: u32,
    muted: u32,
    sync: u32,
    storage: u32,
    bad: u32,
    warn: u32,
}

const DARK: Theme = Theme { bg: 0x15171a, surface: 0x1e2125, line: 0x2e3237, fg: 0xe8eaed, muted: 0x9aa0a6, sync: 0x4caf7a, storage: 0x5b9cf5, bad: 0xf97066, warn: 0xf5b942 };
const LIGHT: Theme = Theme { bg: 0xffffff, surface: 0xf3f4f6, line: 0xdde1e6, fg: 0x1f2328, muted: 0x5f6873, sync: 0x1f8a4c, storage: 0x0b6bd6, bad: 0xcf2f2f, warn: 0x9a6700 };

thread_local! {
    /// The theme of the frame being drawn, set at the top of `render`; the UI runs on one thread.
    static THEME: Cell<Theme> = const { Cell::new(DARK) };
}

fn t() -> Theme {
    THEME.with(Cell::get)
}

/// The theme switch in the title bar; saved as line 4 of settings.txt.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    System,
    Light,
    Dark,
}

/// Glyphs of the Segoe Fluent Icons font (Windows 11) for the caption buttons and the theme switch.
const ICONS: &str = "Segoe Fluent Icons";
/// GPUI ignores `window_control_area` on Linux and the Windows icon font is missing there, so the title bar handles its own clicks and draws SVG icons.
const LINUX: bool = cfg!(target_os = "linux");
/// The icons for Linux, where neither the Windows icon font nor an emoji font can be counted on.
macro_rules! svg_icon {
    ($name:literal) => {
        gpui::svg().data(include_bytes!(concat!("../assets/icons/", $name, ".svg")).as_slice())
    };
}
const CHART: f32 = 440.;
/// Radius of the centre disc, then the width of each ring.
const R0: f32 = 64.;
const RING: f32 = 36.;
const RINGS: usize = 4;
/// One hue per top-level slice in size order, purple through yellow to blue, like SquirrelDisk; beyond these the slices are grey.
const HUES: [f32; 14] = [285., 305., 325., 345., 8., 22., 35., 45., 52., 215., 228., 240., 252., 195.];

/// Connection state shown in the title-row badge. While `check` runs it reads as "Connecting", or "Accept the prompt" once the phone shows its USB debugging dialog.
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
}

/// The open delete confirmation; `backup` arrives from a background check.
struct Confirm {
    items: Vec<String>,
    size: u64,
    backup: Option<storage::Backup>,
}

type BadgeAction = fn(&mut RustDroidPull, &mut Context<RustDroidPull>);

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
    /// Phone folders to sync, relative to /sdcard.
    selection: Vec<String>,
    pc_dir: Option<PathBuf>,
    /// The folder dialog could not open.
    pick_failed: bool,
    /// Listed phone folders (relative to /sdcard, `""` = /sdcard) → their subfolder names.
    children: HashMap<String, Vec<String>>,
    /// Folders expanded in the tree.
    open: HashSet<String>,
    /// Folders waiting to be listed.
    expand: Vec<String>,
    listing: bool,
    list_error: Option<String>,
    next: Option<Next>,
    /// Weighted bytes per second measured by the last long enough sync.
    rate: Option<f64>,
    status: Shared,
    page: Page,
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
    mode: Mode,
    icon: Arc<gpui::Image>,
    /// Fixed-width font for the log and commands.
    mono: SharedString,
    /// Linux: the left button went down on a title bar drag area, so moving the mouse moves the window.
    title_press: Rc<Cell<bool>>,
    _poll: Task<()>,
    _watch: Task<()>,
    _appearance: Subscription,
}

/// Last folders, kept in settings.txt in the settings folder (%APPDATA%\RustDroidPull, on Linux ~/.config/RustDroidPull; line 1: phone folders relative to /sdcard, tab-separated; line 2: PC folder; line 3: measured sync rate; line 4: theme).
fn settings_file() -> Option<PathBuf> {
    Some(paths::config_dir()?.join("settings.txt"))
}

impl RustDroidPull {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved = settings_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        let mut lines = saved.lines();
        let selection = tree::parse_selection(lines.next().unwrap_or_default());
        let pc_dir = lines.next().filter(|l| !l.is_empty()).map(PathBuf::from);
        let rate = lines.next().and_then(|l| l.parse::<f64>().ok());
        let mode = match lines.next() {
            Some("light") => Mode::Light,
            Some("dark") => Mode::Dark,
            _ => Mode::System,
        };
        // Redraw while a sync runs; the engine works on its own thread and only writes the shared status.
        let poll = cx.spawn(async move |this, cx| {
            // One more redraw after a sync or scan stops, so the end state shows.
            let mut was_busy = false;
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let alive = this.update(cx, |this, cx| {
                    this.tick(cx);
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
        Self { phones: vec![], phone: 0, link: Link::Searching, check: None, prompted: Arc::default(), stopping_adb: false, copied: false, selection, pc_dir, pick_failed: false, children: HashMap::new(), open: HashSet::new(), expand: vec![], listing: false, list_error: None, next: None, rate, status: Arc::new(Mutex::new(sync::Status::default())), page: Page::Sync, scan: SharedScan::default(), zoom: vec![], chart_bounds: Rc::default(), trash: vec![], confirm: None, deletion: SharedDeletion::default(), shown_running: false, mode, mono: mono_font(cx), title_press: Rc::default(), icon: Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, include_bytes!("../assets/icon.png").to_vec())), _poll: poll, _watch: watch, _appearance: cx.observe_window_appearance(window, |_, _, cx| cx.notify()) }
    }

    fn save(&self) {
        if let Some(f) = settings_file() {
            let _ = std::fs::create_dir_all(f.parent().unwrap());
            let pc = self.pc_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            let rate = self.rate.map(|r| r.to_string()).unwrap_or_default();
            let mode = match self.mode {
                Mode::System => "system",
                Mode::Light => "light",
                Mode::Dark => "dark",
            };
            let _ = std::fs::write(f, format!("{}\n{pc}\n{rate}\n{mode}\n", tree::join_selection(&self.selection)));
        }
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
        if self.selection.is_empty() {
            *self.status.lock().unwrap() = sync::Status::default();
        } else {
            sync::start(sync::Job { serial, dirs: self.selection.clone(), pc_dir: self.pc_dir.clone(), dry_run: true }, self.status.clone());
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
                        this.schedule_estimate();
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

    /// Why Linux blocks the phone and the command that allows it. The app never runs the command itself: it needs the administrator password.
    fn usb_access_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        section()
            .id("usb-access")
            .gap_3()
            .p_4()
            .rounded_md()
            .border_1()
            .border_color(rgb(t().warn))
            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).text_color(rgb(t().warn)).child("Linux is blocking access to your phone"))
            .child("Your phone is plugged in, but Linux only lets the administrator talk to USB devices directly. RustDroidPull needs that access to copy files.")
            .child("Run this once in a terminal (it asks for your password):")
            .child(div().p_3().rounded_md().bg(rgb(t().surface)).text_sm().font_family(self.mono.clone()).child(udev::INSTALL))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(accent(button("copy-command", if self.copied { "Copied ✓" } else { "Copy command" }, true), t().sync, true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(udev::INSTALL.into()));
                        this.copied = true;
                        cx.notify();
                    })))
                    .child(button("check-again", "Check again", true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.check_connection(cx)))),
            )
            .child(label("What it does: adds a small rule file that lets the person logged in at this computer use Android phones with USB debugging on, then reloads the rules so it works right away. It changes nothing on the phone."))
            .child(label("This message goes away by itself once it worked. If it stays, unplug the phone and plug it back in."))
            .child(label_text(format!("To undo it: {}", udev::UNDO)))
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

    /// Text, color and click action of the connection badge.
    fn badge(&self) -> (String, u32, Option<BadgeAction>) {
        let name = || self.phones.get(self.phone).map(|p| p.label.clone()).unwrap_or_default();
        if self.stopping_adb {
            return ("Stopping the adb server…".into(), t().muted, None);
        }
        if self.check.is_some() && !self.blocked() {
            return if self.prompted.load(Ordering::Relaxed) {
                // Clicking re-sends the key, which shows the dialog again if it was dismissed.
                ("Tap Allow on the phone's USB debugging prompt".into(), t().warn, Some(Self::check_connection))
            } else {
                ("Connecting…".into(), t().muted, None)
            };
        }
        match &self.link {
            Link::Searching => ("Looking for phones…".into(), t().muted, None),
            Link::NoPhone => ("No phone detected".into(), t().muted, None),
            Link::InUse => ("adb server is using the phone · click to stop it".into(), t().bad, Some(Self::stop_adb_server)),
            Link::NoPermission => {
                let show_panel: BadgeAction = |this, cx| {
                    this.page = Page::Sync;
                    cx.notify();
                };
                ("Linux is blocking USB access".into(), t().warn, Some(show_panel))
            }
            Link::Connected => (format!("Connected · {}", name()), t().sync, None),
            Link::Error(_) => ("Connection error · click to retry".into(), t().bad, Some(Self::check_connection)),
        }
    }

    /// What the app is doing now, for the title bar and the bar under it: text, fraction done (`None` = unknown, the bar sweeps) and colour.
    fn activity(&self, s: &sync::Status) -> Option<(String, Option<f32>, u32)> {
        let del = self.deletion.lock().unwrap();
        if del.running {
            return Some((format!("Deleting {} of {}", (del.done + 1).min(del.total), del.total), Some(del.done as f32 / del.total.max(1) as f32), t().bad));
        }
        drop(del);
        let scan = self.scan.lock().unwrap();
        if scan.running {
            let text = if scan.tree.is_none() { "Measuring the phone…".into() } else { format!("Measuring folders · {} done", scan.folders) };
            return Some((text, None, t().storage));
        }
        drop(scan);
        if s.running {
            return Some(if s.phase == Phase::Copying {
                let left = s.eta().map_or_else(|| " · estimating time".into(), |e| format!(" · {} left", dur(e)));
                (format!("Copying {} / {} files{left}", s.done_files, s.total_files), Some(s.progress()), t().sync)
            } else {
                (if s.message.is_empty() { "Connecting…".into() } else { s.message.clone() }, None, t().sync)
            });
        }
        if self.listing {
            return Some(("Loading folders…".into(), None, t().sync));
        }
        if self.stopping_adb || (self.check.is_some() && !self.blocked()) {
            return Some((if self.stopping_adb { "Stopping the adb server…" } else { "Connecting…" }.into(), None, t().muted));
        }
        None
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

    fn choose_pc_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Copy phone files into this folder".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(answer) = rx.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.pick_failed = answer.is_err();
                if let Ok(Some(mut paths)) = answer
                    && let Some(path) = paths.pop()
                {
                    this.pc_dir = Some(path);
                    this.save();
                    this.schedule_estimate();
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn scan_phone(&mut self, cx: &mut Context<Self>) {
        let Some(serial) = self.serial() else { return };
        if self.busy() || self.link != Link::Connected {
            return;
        }
        self.zoom.clear();
        self.trash.clear();
        *self.deletion.lock().unwrap() = storage::Deletion::default();
        storage::start(serial, self.scan.clone());
        cx.notify();
    }

    /// Zoom into the folder under the click, or one level up when the centre is clicked.
    fn chart_click(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let scan = self.scan.lock().unwrap().clone();
        let Some(tree) = scan.tree.as_deref() else { return };
        let c = self.chart_bounds.get().center();
        let (dx, dy) = (f32::from(pos.x - c.x), f32::from(pos.y - c.y));
        let r = dx.hypot(dy);
        if r < R0 {
            self.zoom.pop();
            cx.notify();
            return;
        }
        let mut zoom = self.zoom.clone();
        let node = shown(tree, &mut zoom);
        let slices = storage::slices(node, chart_full(&scan, node, zoom.is_empty()), RINGS);
        let angle = (dy.atan2(dx) + FRAC_PI_2).rem_euclid(TAU);
        if let Some(hit) = storage::hit(&slices, ((r - R0) / RING) as usize, angle) {
            let mut n = node;
            for &i in &hit.path {
                n = &n.children[i];
                if !n.is_dir {
                    break; // a file: show its folder
                }
                zoom.push(n.name.clone());
            }
            self.zoom = zoom;
            cx.notify();
        }
    }

    /// Add the folder the chart shows to the sync selection.
    fn add_to_sync(&mut self, cx: &mut Context<Self>) {
        storage::add_to_list(&mut self.selection, &self.zoom.join("/"));
        self.save();
        self.schedule_estimate();
        self.page = Page::Sync;
        cx.notify();
    }

    /// Open the confirmation for the whole delete list and check the PC copies in the background.
    fn open_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(tree) = self.scan.lock().unwrap().tree.clone() else { return };
        let items = self.trash.clone();
        let size = items.iter().filter_map(|p| tree.find(p)).map(|n| n.size).sum();
        self.confirm = Some(Confirm { items: items.clone(), size, backup: None });
        let (selection, pc_dir) = (self.selection.clone(), self.pc_dir.clone());
        cx.spawn(async move |this, cx| {
            let backup = cx.background_spawn(async move { storage::backup(&tree, &items, &selection, pc_dir.as_deref()) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(c) = this.confirm.as_mut() {
                    c.backup = Some(backup);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn delete_now(&mut self, cx: &mut Context<Self>) {
        let Some(serial) = self.serial() else { return };
        if self.busy() || self.link != Link::Connected {
            return;
        }
        if let Some(c) = self.confirm.take() {
            storage::delete(serial, c.items, self.deletion.clone(), self.scan.clone());
        }
        cx.notify();
    }

    fn confirm_dialog(&self, cx: &mut Context<Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let c = self.confirm.as_ref()?;
        let n = c.items.len();
        let backup = match &c.backup {
            None => div().text_color(rgb(t().muted)).child("Checking which files are already on the PC…"),
            Some(b) if b.missing == 0 => div().text_color(rgb(t().sync)).child(format!("All {} files are on the PC ✓", b.files)),
            Some(_) if self.pc_dir.is_none() => div().text_color(rgb(t().warn)).child("No PC folder is chosen on the Sync page, so none of these files is known to be on the PC."),
            Some(b) => div()
                .flex()
                .flex_col()
                .gap_1()
                .text_color(rgb(t().warn))
                .child(format!("{} of {} files ({}) are only on the phone, not in the PC folder of the Sync page:", b.missing, b.files, human(b.missing_bytes)))
                .children(b.examples.iter().map(|e| div().pl_3().text_sm().whitespace_nowrap().overflow_hidden().text_ellipsis_start().child(e.clone())))
                .when(b.missing > b.examples.len() as u64, |d| d.child(div().pl_3().text_sm().child("…"))),
        };
        let unsafe_delete = c.backup.as_ref().is_some_and(|b| b.missing > 0);
        let can_delete = c.backup.is_some() && !self.busy() && self.link == Link::Connected;
        Some(
            div().id("confirm-backdrop").occlude().absolute().top_0().left_0().size_full().flex().items_center().justify_center().bg(hsla(0., 0., 0., 0.6)).child(
                section()
                    .id("confirm")
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(t().line))
                    .bg(rgb(t().surface))
                    .shadow_lg()
                    .role(Role::AlertDialog)
                    .w(px(520.))
                    .gap_3()
                    .p_6()
                    .child(div().text_lg().font_weight(gpui::FontWeight::SEMIBOLD).child(format!("Delete {n} item{} ({}) from the phone?", if n == 1 { "" } else { "s" }, human(c.size))))
                    .child(div().text_sm().text_color(rgb(t().muted)).child("They are removed for good: deleting over USB skips the phone's recycle bin."))
                    .child(backup)
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .pt_2()
                            .child(button("cancel-delete", "Cancel", true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.confirm = None;
                                cx.notify();
                            })))
                            .child(accent(button("confirm-delete", if unsafe_delete { "Delete anyway" } else { "Delete" }, can_delete), t().bad, true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                if this.confirm.as_ref().is_some_and(|c| c.backup.is_some()) {
                                    this.delete_now(cx)
                                }
                            }))),
                    ),
            ),
        )
    }

    /// The delete list under the chart: queued items, the running deletion with Stop, and the last result.
    fn delete_card(&self, tree: &Node, can_use_phone: bool, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let del = self.deletion.lock().unwrap().clone();
        if self.trash.is_empty() && del.total == 0 {
            return None;
        }
        let total: u64 = self.trash.iter().filter_map(|p| tree.find(p)).map(|n| n.size).sum();
        let rows = self.trash.iter().enumerate().map(|(i, rel)| {
            let reason = del.failed.iter().find(|(p, _)| p == rel).map(|(_, r)| r.clone());
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(rgb(t().line))
                .child(div().flex_1().min_w_0().flex().flex_col().child(div().whitespace_nowrap().overflow_hidden().text_ellipsis_start().child(rel.clone())).when_some(reason, |d, r| d.child(div().text_xs().text_color(rgb(t().bad)).child(r))))
                .child(div().flex_none().text_sm().text_color(rgb(t().muted)).child(tree.find(rel).map(|n| human(n.size)).unwrap_or_default()))
                .child(
                    div()
                        .id(("unqueue", i))
                        .role(Role::Button)
                        .aria_label("Remove from the delete list")
                        .flex_none()
                        .px_2()
                        .rounded_md()
                        .text_color(rgb(t().muted))
                        .when(!del.running, |d| {
                            d.cursor_pointer().hover(|st| st.text_color(rgb(t().fg)).bg(rgb(t().surface))).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                if !this.deletion.lock().unwrap().running && i < this.trash.len() {
                                    this.trash.remove(i);
                                    cx.notify();
                                }
                            }))
                        })
                        .child("×"),
                )
        });
        let summary = if del.running {
            Some(div().text_sm().text_color(rgb(t().muted)).whitespace_nowrap().overflow_hidden().text_ellipsis_start().child(format!("Deleting {} of {}: {}", del.done + 1, del.total, del.current)))
        } else if let Some(e) = &del.error {
            Some(div().text_sm().text_color(rgb(t().bad)).child(format!("Deleting stopped: {e}")))
        } else if del.total > 0 {
            let deleted = del.done - del.failed.len().min(del.done);
            let text = if del.stopped { format!("Stopped: {deleted} of {} items deleted.", del.total) } else { format!("{deleted} of {} items deleted.", del.total) };
            Some(div().text_sm().text_color(rgb(if del.failed.is_empty() { t().muted } else { t().bad })).child(text))
        } else {
            None
        };
        let actions = if del.running {
            div().flex().gap_2().child(button("stop-delete", "Stop", true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                storage::stop_delete(&this.deletion);
                cx.notify();
            })))
        } else {
            div()
                .flex()
                .gap_2()
                .child(button("clear-trash", "Clear", !self.trash.is_empty()).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.trash.clear();
                    cx.notify();
                })))
                .child(accent(button("delete-all", "Delete all…", can_use_phone && !self.trash.is_empty()), t().bad, true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    if !this.trash.is_empty() && !this.running() {
                        this.open_confirm(cx)
                    }
                })))
        };
        Some(
            section()
                .pt_4()
                .border_t_1()
                .border_color(rgb(t().line))
                .child(div().flex().items_center().gap_3().child(heading(format!("Delete list · {} item{}", self.trash.len(), if self.trash.len() == 1 { "" } else { "s" }), t().bad).flex_1()).child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(human(total))))
                .child(div().id("trash-list").flex().flex_col().max_h(px(220.)).overflow_y_scroll().children(rows))
                .children(summary)
                .child(div().flex().justify_end().child(actions)),
        )
    }

    fn storage_page(&mut self, can_use_phone: bool, cx: &mut Context<Self>) -> gpui::Div {
        let scan = self.scan.lock().unwrap().clone();
        let scan_button = if scan.running {
            button("scan", "Stop", true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                storage::stop(&this.scan);
                cx.notify();
            }))
        } else {
            accent(button("scan", if scan.tree.is_some() { "Rescan" } else { "Scan phone" }, can_use_phone), t().storage, scan.tree.is_none()).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.scan_phone(cx)))
        };
        let status = match (&scan.error, scan.running) {
            (Some(e), _) => Some(div().text_sm().text_color(rgb(t().bad)).child(e.clone())),
            (None, true) if scan.tree.is_none() => Some(div().text_sm().text_color(rgb(t().muted)).child("Measuring the phone…")),
            (None, true) => Some(div().text_sm().text_color(rgb(t().muted)).child(format!("Quick estimate shown · measuring every folder for exact sizes: {} folders so far", scan.folders))),
            (None, false) if scan.stopped => Some(div().text_sm().text_color(rgb(t().muted)).child("Stopped: sizes are the quick estimate and files are not listed. Rescan for exact sizes.")),
            (None, false) => None,
        };
        let Some(tree) = scan.tree.clone() else {
            return section().items_start().gap_3().child(heading("Storage", t().storage)).child(div().child("See which folders and files take space on the phone, then pick one to sync.")).children(status).child(scan_button);
        };
        let mut zoom = std::mem::take(&mut self.zoom);
        let node = shown(&tree, &mut zoom);
        self.zoom = zoom.clone();
        if scan.exact {
            self.trash.retain(|p| tree.find(p).is_some()); // deleted items leave the list
        }
        let here = zoom.join("/");
        let rel_of = |name: &str| if here.is_empty() { name.to_string() } else { format!("{here}/{name}") };
        let at_root = zoom.is_empty();
        let full = chart_full(&scan, node, at_root);
        let per_angle = TAU / full.max(1) as f32;
        // At the top only: what adb cannot see (apps, their data, the system) and the free space, from df.
        let (system, free) = match scan.disk {
            Some((total, free)) if at_root => (total.saturating_sub(free).saturating_sub(node.size), free),
            _ => (0, 0),
        };
        let slices = storage::slices(node, full, RINGS);
        // Queued slices are drawn faded.
        let faded: Vec<bool> = slices
            .iter()
            .map(|sl| {
                let mut n = node;
                let names: Vec<&str> = sl.path.iter().map(|&i| {
                    n = &n.children[i];
                    n.name.as_str()
                }).collect();
                storage::covered(&self.trash, &rel_of(&names.join("/")))
            })
            .collect();
        let system_arc = (node.size as f32 * per_angle, (node.size + system) as f32 * per_angle);
        let free_from = (free > 0).then_some(TAU - free as f32 * per_angle);
        let bounds_cell = self.chart_bounds.clone();
        let chart = canvas(
            move |b, _, _| bounds_cell.set(b),
            move |b, _, window, _| {
                let c = b.center();
                if let Some(a) = free_from
                    && let Some(p) = ring_path(c, R0, R0 + RING * RINGS as f32, a, TAU)
                {
                    window.paint_path(p, rgb(t().surface));
                }
                if system > 0
                    && let Some(p) = ring_path(c, R0 + 1., R0 + RING - 1., system_arc.0 + 0.004, system_arc.1 - 0.004)
                {
                    window.paint_path(p, hsla(260. / 360., 0.12, 0.32, 1.));
                }
                for (s, &faded) in slices.iter().zip(&faded) {
                    let pad = ((s.a1 - s.a0) * 0.1).min(0.004);
                    let r0 = R0 + s.depth as f32 * RING + 1.;
                    if let Some(p) = ring_path(c, r0, r0 + RING - 2., s.a0 + pad, s.a1 - pad) {
                        let mut color = slice_color(s.path[0], s.depth);
                        if faded {
                            color.a = 0.22;
                        }
                        window.paint_path(p, color);
                    }
                }
                if let Some(p) = ring_path(c, 0., R0 - 4., 0., TAU) {
                    window.paint_path(p, rgb(t().bg));
                }
            },
        )
        .absolute()
        .size_full();
        let chart = div()
            .id("chart")
            .role(Role::Image)
            .aria_label(SharedString::from(format!("{} uses {}", node.name, human(node.size))))
            .relative()
            .flex_none()
            .size(px(CHART))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, _, cx| this.chart_click(e.position, cx)))
            .child(chart)
            .child(
                div()
                    .absolute()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child(human(node.size)))
                    .child(div().max_w(px(2. * R0 - 16.)).text_xs().text_color(rgb(t().muted)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(node.name.clone())),
            );

        let crumbs = div().flex_1().min_w_0().flex().flex_wrap().items_center().gap_1().children(std::iter::once(tree.name.clone()).chain(zoom.iter().cloned()).enumerate().map(|(i, name)| {
            let last = i == zoom.len();
            div()
                .id(("crumb", i))
                .role(Role::Link)
                .text_color(rgb(if last { t().fg } else { t().muted }))
                .when(!last, |d| d.cursor_pointer().hover(|st| st.text_color(rgb(t().fg))))
                .child(if i == 0 { name } else { format!("/  {name}") })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.zoom.truncate(i);
                    cx.notify();
                }))
        }));

        // ponytail: the list stops at the 300 biggest items (sorted biggest first), enough to pick what is worth deleting; a virtual list if whole huge folders must be browsed file by file.
        const SHOWN: usize = 300;
        let rows = node.children.iter().take(SHOWN).enumerate().map(|(i, c)| {
            let name = c.name.clone();
            let rel = rel_of(&c.name);
            let queued = storage::covered(&self.trash, &rel);
            div()
                .id(("item", i))
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_md()
                .when(c.is_dir, |d| {
                    d.role(Role::Button).cursor_pointer().hover(|st| st.bg(rgb(t().surface))).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.zoom.push(name.clone());
                        cx.notify();
                    }))
                })
                .child(div().flex_none().size(px(10.)).rounded_full().bg(slice_color(i, 0)))
                .child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().text_ellipsis().child(c.name.clone()))
                .child(div().flex_none().text_sm().text_color(rgb(t().muted)).child(human(c.size)))
                .when(scan.exact, |d| {
                    d.child(
                        div()
                            .id(("queue", i))
                            .role(Role::Button)
                            .aria_label(if queued { "In the delete list" } else { "Add to the delete list" })
                            .flex_none()
                            .w(px(24.))
                            .flex()
                            .justify_center()
                            .rounded_md()
                            .text_color(rgb(if queued { t().bad } else { t().muted }))
                            .when(!queued, |d| d.cursor_pointer().hover(|st| st.text_color(rgb(t().fg)).bg(rgb(t().surface))))
                            .child(if queued { "✓" } else { "+" })
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                cx.stop_propagation(); // do not also open the folder
                                storage::add_to_list(&mut this.trash, &rel);
                                cx.notify();
                            })),
                    )
                })
        });
        let rest = &node.children[node.children.len().min(SHOWN)..];
        let line = |name: String, size: u64| div().flex().gap_2().px_2().text_sm().text_color(rgb(t().muted)).child(div().flex_1().child(name)).child(human(size));
        let panel = section()
            .flex_1()
            .min_w_0()
            .child(div().flex().items_start().gap_3().child(div().flex_1().min_w_0().text_lg().font_weight(gpui::FontWeight::SEMIBOLD).whitespace_nowrap().overflow_hidden().text_ellipsis().child(node.name.clone())).child(div().text_lg().font_weight(gpui::FontWeight::SEMIBOLD).child(human(node.size))))
            .child(label_text(if scan.exact { format!("{} files · {} item{}", node.files, node.children.len(), if node.children.len() == 1 { "" } else { "s" }) } else { format!("{} folders · quick estimate", node.children.len()) }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .pb_2()
                    .child({
                        let in_sync = storage::covered(&self.selection, &here);
                        accent(button("add-to-sync", if in_sync { "In sync selection" } else { "Add to sync" }, !at_root && !in_sync), t().sync, false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            let here = this.zoom.join("/");
                            if !here.is_empty() && !storage::covered(&this.selection, &here) {
                                this.add_to_sync(cx)
                            }
                        }))
                    })
                    .when(scan.exact && !at_root, |d| {
                        let queued = storage::covered(&self.trash, &here);
                        let here = here.clone();
                        d.child(accent(button("queue-folder", if queued { "In the delete list" } else { "Add folder to delete list" }, !queued), t().bad, false).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            storage::add_to_list(&mut this.trash, &here);
                            cx.notify();
                        })))
                    }),
            )
            .child(div().id("items").flex().flex_col().max_h(px(360.)).overflow_y_scroll().children(rows))
            .when(!rest.is_empty(), |d| d.child(line(format!("{} more items", rest.len()), rest.iter().map(|c| c.size).sum())))
            .when(at_root && scan.disk.is_some(), |d| d.child(div().mt_2().border_t_1().border_color(rgb(t().line))).child(line("System and apps".into(), system)).child(line("Free space".into(), free)));

        let delete_card = self.delete_card(&tree, can_use_phone, cx);
        div().flex().flex_col().gap_4().child(div().flex().items_center().gap_4().child(crumbs).child(scan_button)).children(status).child(div().flex().items_start().gap_6().child(chart).child(panel)).children(delete_card)
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let (Some(serial), Some(pc_dir)) = (self.serial(), self.pc_dir.clone()) else { return };
        if self.selection.is_empty() {
            return;
        }
        sync::start(sync::Job { serial, dirs: self.selection.clone(), pc_dir: Some(pc_dir), dry_run: false }, self.status.clone());
        cx.notify();
    }

    /// Sync now, or as soon as the phone is free: a running estimate is stopped first.
    fn request_sync(&mut self) {
        if self.pc_dir.is_none() || self.selection.is_empty() || self.locked() {
            return;
        }
        sync::drop_estimate(&self.status);
        self.next = Some(Next::Sync);
    }

    /// The phone folder tree of the Sync page.
    fn folder_tree(&self, locked: bool, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let rows = tree::rows(&self.children, &self.open).into_iter().enumerate().map(|(i, r)| {
            let tick = tree::tick(&self.selection, &r.rel);
            let expandable = self.children.get(&r.rel).is_none_or(|c| !c.is_empty());
            let is_open = self.open.contains(&r.rel);
            // A drawn box, not ☑/☐ glyphs: Windows renders ☑ as a colour emoji that ignores the text colour, so ticked and covered looked the same.
            let (filled, mark) = match tick {
                tree::Tick::On | tree::Tick::Covered => (true, "✓"),
                tree::Tick::Partial => (false, "–"),
                tree::Tick::Off => (false, ""),
            };
            let (arrow_rel, tick_rel) = (r.rel.clone(), r.rel.clone());
            div()
                .flex()
                .items_center()
                .gap_1()
                .pr_2()
                .py(px(2.))
                .pl(px(8. + r.depth as f32 * 16.))
                .child(div().id(("arrow", i)).flex_none().w(px(18.)).text_color(rgb(t().muted)).when(expandable, |d| {
                    d.role(Role::Button)
                        .aria_label(SharedString::from(format!("{} {}", if is_open { "Collapse" } else { "Expand" }, r.name)))
                        .aria_expanded(is_open)
                        .child(if is_open { "▾" } else { "▸" })
                        .when(!locked, |d| {
                            d.cursor_pointer().hover(|st| st.text_color(rgb(t().fg))).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                if this.locked() {
                                    return;
                                }
                                if !this.open.remove(&arrow_rel) {
                                    this.open.insert(arrow_rel.clone());
                                    if !this.children.contains_key(&arrow_rel) && !this.expand.contains(&arrow_rel) {
                                        this.expand.push(arrow_rel.clone());
                                        let dry_running = {
                                            let s = this.status.lock().unwrap();
                                            s.running && s.dry_run
                                        };
                                        if dry_running {
                                            this.schedule_estimate(); // stop it so the listing can run, then estimate again
                                        }
                                    }
                                }
                                cx.notify();
                            }))
                        })
                }))
                .child(
                    div()
                        .id(("tick", i))
                        .role(Role::CheckBox)
                        .aria_label(SharedString::from(format!("Sync {}", r.name)))
                        .flex_none()
                        .size(px(16.))
                        .mx_0p5()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .border_1()
                        .border_color(rgb(if tick == tree::Tick::Off { t().muted } else { t().sync }))
                        .when(filled, |d| d.bg(rgb(t().sync)))
                        .when(tick == tree::Tick::Covered, |d| d.opacity(0.4))
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(if filled { 0xffffff } else { t().sync }))
                        .child(mark)
                        .when(!locked && tick != tree::Tick::Covered, |d| {
                            d.cursor_pointer().hover(|st| st.border_color(rgb(t().fg))).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                if !this.locked() {
                                    tree::toggle(&mut this.selection, &tick_rel);
                                    this.save();
                                    this.schedule_estimate();
                                    cx.notify();
                                }
                            }))
                        }),
                )
                .child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().text_ellipsis().when(LINUX, |d| d.flex().items_center().gap_2().child(svg_icon!("folder").flex_none().size(px(15.)).text_color(rgb(t().warn))).child(r.name.clone())).when(!LINUX, |d| d.child(format!("📁  {}", r.name))))
        });
        div()
            .id("folder-tree")
            .flex()
            .flex_col()
            .max_h(px(280.))
            .overflow_y_scroll()
            // GPUI bubbles wheel events to every scroll container under the cursor, so stop here or the page scrolls too.
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(t().line))
            .bg(rgb(t().bg))
            .when(!self.children.contains_key(""), |d| d.child(div().px_3().py_1().text_color(rgb(t().muted)).child(if self.link == Link::Connected { "Loading…" } else { "Connect the phone to see its folders." })))
            .when_some(self.list_error.clone(), |d, e| d.child(div().px_3().py_1().text_color(rgb(t().bad)).child(e)))
            .children(rows)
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

/// A neutral (outline) button; `accent` gives it the colour of what it does.
fn button(id: &'static str, label: impl Into<SharedString>, enabled: bool) -> gpui::Stateful<gpui::Div> {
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
        .border_color(rgb(t().line))
        .text_color(rgb(t().fg))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.opacity(0.75)))
        .when(!enabled, |d| d.opacity(0.45))
        .child(label)
}

/// Colour a button by its role (`t().sync`, `t().storage`, `t().bad`): filled for the main action of a section, outlined for the others.
fn accent(b: gpui::Stateful<gpui::Div>, color: u32, filled: bool) -> gpui::Stateful<gpui::Div> {
    let b = b.border_color(rgb(color)).font_weight(gpui::FontWeight::SEMIBOLD);
    if filled { b.bg(rgb(color)).text_color(rgb(0xffffff)) } else { b.text_color(rgb(color)) }
}

/// A section title with a bar in the colour of its function.
fn heading(text: impl Into<SharedString>, color: u32) -> gpui::Div {
    div().flex().items_center().gap_2().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).child(div().w(px(3.)).h(px(14.)).rounded_full().bg(rgb(color))).child(text.into())
}

fn label_text(text: String) -> gpui::Div {
    div().text_sm().text_color(rgb(t().muted)).child(text)
}

fn label(text: &'static str) -> gpui::Div {
    div().text_sm().text_color(rgb(t().muted)).child(text)
}

/// A flat section: no box, just a column; sections are told apart by headings and dividers.
fn section() -> gpui::Div {
    div().flex().flex_col().gap_2()
}

fn divider() -> gpui::Div {
    div().flex_none().h(px(1.)).bg(rgb(t().line))
}

fn field(text: String, placeholder: bool) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .px_3()
        .py_1p5()
        .rounded_md()
        .border_1()
        .border_color(rgb(t().line))
        .bg(rgb(t().bg))
        .text_color(rgb(if placeholder { t().muted } else { t().fg }))
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis_start()
        .child(text)
}

fn mb(bytes: f64) -> String {
    if bytes >= 1e9 { format!("{:.2} GB", bytes / 1e9) } else { format!("{:.1} MB", bytes / 1e6) }
}

fn human(bytes: u64) -> String {
    match bytes as f64 {
        b if b >= 1e9 => format!("{:.1} GB", b / 1e9),
        b if b >= 1e6 => format!("{:.1} MB", b / 1e6),
        b if b >= 1e3 => format!("{:.0} KB", b / 1e3),
        b => format!("{b} B"),
    }
}

/// The folder the chart shows; zoom names that no longer exist (the exact walk replaced the estimate) are dropped.
fn shown<'a>(tree: &'a Node, zoom: &mut Vec<String>) -> &'a Node {
    let mut node = tree;
    let mut keep = zoom.len();
    for (i, name) in zoom.iter().enumerate() {
        match node.children.iter().find(|c| c.is_dir && &c.name == name) {
            Some(c) => node = c,
            None => {
                keep = i;
                break;
            }
        }
    }
    zoom.truncate(keep);
    node
}

/// Bytes the whole circle stands for: at the top the phone's whole storage (so free space and system show), below it the folder.
fn chart_full(scan: &storage::Scan, node: &Node, at_root: bool) -> u64 {
    match scan.disk {
        Some((total, _)) if at_root => total.max(node.size),
        _ => node.size,
    }
}

fn slice_color(top: usize, depth: usize) -> Hsla {
    let light = depth as f32 * 0.07;
    match HUES.get(top) {
        Some(h) => hsla(h / 360., 0.72, 0.58 + light, 1.),
        None => hsla(0., 0., 0.42 + light, 1.),
    }
}

/// A ring segment between radii `r0..r1` and angles `a0..a1` (clockwise from 12 o'clock), as a polygon.
fn ring_path(c: Point<Pixels>, r0: f32, r1: f32, a0: f32, a1: f32) -> Option<gpui::Path> {
    if a1 <= a0 {
        return None;
    }
    let at = |r: f32, a: f32| point(c.x + px(r * (a - FRAC_PI_2).cos()), c.y + px(r * (a - FRAC_PI_2).sin()));
    let steps = ((a1 - a0) * r1 / 4.).ceil().max(1.) as usize;
    let angle = |i: usize| a0 + (a1 - a0) * i as f32 / steps as f32;
    let mut points: Vec<_> = (0..=steps).map(|i| at(r1, angle(i))).collect();
    points.extend((0..=steps).rev().map(|i| at(r0, angle(i))));
    let mut b = PathBuilder::fill();
    b.add_polygon(&points, true);
    b.build().ok()
}

fn dur(d: Duration) -> String {
    let s = d.as_secs();
    match (s / 3600, s / 60 % 60) {
        (0, 0) => format!("{s}s"),
        (0, m) => format!("{m}m {}s", s % 60),
        (h, m) => format!("{h}h {m}m"),
    }
}

fn stat(name: &'static str, value: String) -> gpui::Div {
    div().flex_1().flex().flex_col().child(label(name)).child(div().text_lg().font_weight(gpui::FontWeight::SEMIBOLD).child(value))
}

impl Render for RustDroidPull {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = match self.mode {
            Mode::Dark => true,
            Mode::Light => false,
            Mode::System => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        };
        THEME.with(|c| c.set(if dark { DARK } else { LIGHT }));
        let s = self.status.lock().unwrap().clone();
        let running = s.running;
        if self.shown_running && !running && s.phase == Phase::Error && !s.dry_run {
            self.link = Link::Searching; // a failed sync may mean the phone went away or got claimed: let the watcher look again
        }
        if self.shown_running && !running && s.phase == Phase::Done && !s.dry_run && s.rate.is_some() {
            self.rate = s.rate;
            self.save();
        }
        self.shown_running = running;
        let estimated = s.phase == Phase::Estimated;
        // An estimate shows numbers only once it has them.
        let blank = s.phase == Phase::Idle || (s.dry_run && !estimated);
        let message = match (estimated, s.total_files) {
            (true, 0) => "Up to date".to_string(),
            (true, n) => format!("Ready: {n} new or changed file{}", if n == 1 { "" } else { "s" }),
            _ => s.message.clone(),
        };
        let can_use_phone = !self.busy() && self.link == Link::Connected;
        let copying = running && !s.dry_run;
        let locked = self.locked();
        // During an estimate Sync stays available: it stops the estimate and starts once the phone is free.
        let can_sync = !locked && self.link == Link::Connected && self.check.is_none() && self.pc_dir.is_some() && !self.selection.is_empty();
        let (badge_text, badge_color, badge_action) = self.badge();
        let activity = self.activity(&s);
        let storage_page = (self.page == Page::Storage).then(|| self.storage_page(can_use_phone, cx));
        let tab = |id: &'static str, text: &'static str, page: Page, color: u32| {
            let on = self.page == page;
            div()
                .id(id)
                .role(Role::Tab)
                .aria_label(text)
                .px_3()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .when(on, |d| d.bg(rgb(t().surface)).text_color(rgb(color)).font_weight(gpui::FontWeight::SEMIBOLD))
                .when(!on, |d| d.text_color(rgb(t().muted)).hover(|st| st.text_color(rgb(t().fg))))
                .child(text)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.page = page;
                    cx.notify();
                }))
        };
        // Only the parts without a click action are drag areas: GPUI hands Windows the first control area under the mouse, so a drag area over a tab would take its clicks.
        let drag = || drag_area(div().flex_1().h_full(), &self.title_press);
        let status = div()
            .id("connection")
            .role(if badge_action.is_some() { Role::Button } else { Role::Status })
            .aria_label(SharedString::from(badge_text.clone()))
            .flex_none()
            .max_w(px(420.))
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_0p5()
            .rounded_full()
            .border_1()
            .border_color(gpui::transparent_black())
            .text_sm()
            .child(div().flex_none().size(px(8.)).rounded_full().bg(rgb(badge_color)))
            .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis().child(badge_text))
            .when(badge_action.is_none(), |d| drag_area(d, &self.title_press))
            .when_some(badge_action, |d, action| d.border_color(rgb(badge_color)).cursor_pointer().hover(|st| st.bg(rgb(t().surface))).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| action(this, cx))));
        let theme_button = |id: &'static str, glyph: &'static str, svg: gpui::Svg, name: &'static str, mode: Mode| {
            let on = self.mode == mode;
            div()
                .id(id)
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_selected(on)
                .w(px(28.))
                .h(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .font_family(ICONS)
                .text_xs()
                .cursor_pointer()
                .when(on, |d| d.bg(rgb(t().surface)).text_color(rgb(t().fg)))
                .when(!on, |d| d.text_color(rgb(t().muted)).hover(|st| st.text_color(rgb(t().fg))))
                .when(!LINUX, |d| d.child(glyph))
                // An SVG does not inherit the text colour, so it follows the button's hover through the group.
                .when(LINUX, |d| d.group(id).child(svg.size(px(14.)).text_color(rgb(if on { t().fg } else { t().muted })).group_hover(id, |st| st.text_color(rgb(t().fg)))))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.mode = mode;
                    this.save();
                    cx.notify();
                }))
        };
        let caption = |id: &'static str, glyph: &'static str, svg: gpui::Svg, area: WindowControlArea, hover: u32| {
            div()
                .id(id)
                .w(px(46.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .font_family(ICONS)
                .text_size(px(10.))
                .window_control_area(area)
                .hover(move |st| if area == WindowControlArea::Close { st.bg(rgb(hover)).text_color(rgb(0xffffff)) } else { st.bg(rgb(hover)) })
                .when(!LINUX, |d| d.child(glyph))
                .when(LINUX, |d| {
                    d.group(id).child(svg.size(px(14.)).text_color(rgb(t().fg)).group_hover(id, move |st| if area == WindowControlArea::Close { st.text_color(rgb(0xffffff)) } else { st })).on_click(move |_: &ClickEvent, window, _| match area {
                        WindowControlArea::Min => window.minimize_window(),
                        WindowControlArea::Max => window.zoom_window(),
                        _ => window.remove_window(),
                    })
                })
        };
        // On Linux the desktop may insist on its own title bar (X11 without a compositor): then leave the window buttons and resizing to it.
        let tiling = match window.window_decorations() {
            Decorations::Client { tiling } if LINUX => Some(tiling),
            _ => None,
        };
        let own_frame = !LINUX || tiling.is_some();
        let titlebar = div()
            .flex_none()
            .h(px(40.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(rgb(t().line))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(drag_area(div().h_full().flex().items_center().gap_2().pl_3().pr_4(), &self.title_press).child(gpui::img(self.icon.clone()).size(px(18.))).child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("RustDroidPull")).child(div().text_xs().text_color(rgb(t().muted)).child(concat!("v", env!("CARGO_PKG_VERSION")))))
                    .child(div().flex().gap_1().child(tab("tab-sync", "Sync", Page::Sync, t().sync)).child(tab("tab-storage", "Storage", Page::Storage, t().storage)))
                    .child(drag()),
            )
            .child(status)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(drag())
                    .when_some(activity.clone(), |d, (text, _, _)| d.child(drag_area(div().id("activity").role(Role::Status).aria_label(SharedString::from(text.clone())).min_w_0().mr_3().text_xs().text_color(rgb(t().muted)).whitespace_nowrap().overflow_hidden().text_ellipsis(), &self.title_press).child(text)))
                    .child(div().flex().gap_0p5().p_0p5().mr_2().rounded_lg().border_1().border_color(rgb(t().line)).child(theme_button("theme-system", "\u{E7F4}", svg_icon!("system"), "System theme", Mode::System)).child(theme_button("theme-light", "\u{E706}", svg_icon!("light"), "Light theme", Mode::Light)).child(theme_button("theme-dark", "\u{E708}", svg_icon!("dark"), "Dark theme", Mode::Dark)))
                    .when(own_frame, |d| {
                        d.child(caption("minimize", "\u{E921}", svg_icon!("minimize"), WindowControlArea::Min, t().surface))
                            .child(caption("maximize", if window.is_maximized() { "\u{E923}" } else { "\u{E922}" }, if window.is_maximized() { svg_icon!("restore") } else { svg_icon!("maximize") }, WindowControlArea::Max, t().surface))
                            .child(caption("close", "\u{E8BB}", svg_icon!("close"), WindowControlArea::Close, 0xc42b1c))
                    }),
            );

        let phones = div().flex().flex_wrap().gap_2().children(self.phones.iter().enumerate().map(|(i, p)| {
            let selected = i == self.phone;
            div()
                .id(("phone", i))
                .role(Role::Button)
                .px_3()
                .py_1p5()
                .rounded_md()
                .border_1()
                .border_color(rgb(if selected { t().sync } else { t().line }))
                .when(!running, |d| d.cursor_pointer())
                .child(p.label.clone())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if !this.running() && this.phone != i {
                        this.phone = i;
                        this.clear_tree();
                        this.reset_scan();
                        this.link = Link::Searching;
                        this.check_connection(cx);
                    }
                }))
        }));

        let progress = s.progress().clamp(0.0, 1.0);
        let pc_text = self.pc_dir.as_ref().map(|p| p.display().to_string());
        let folder_tree = if self.blocked() { self.usb_access_panel(cx).into_any_element() } else { self.folder_tree(locked, cx).into_any_element() };
        let n = self.selection.len();
        let example = paths::show(self.selection.first().map_or("DCIM/Camera", |r| r));
        let tree_hint = format!("{n} folder{} selected · copied into the PC folder with the same paths, e.g. {example}", if n == 1 { "" } else { "s" });
        let dialog = self.confirm_dialog(cx);

        div()
            .relative()
            .size_full()
            .bg(rgb(t().bg))
            .text_color(rgb(t().fg))
            .text_base()
            .flex()
            .flex_col()
            .child(titlebar)
            // Thin bar under the title bar for whatever runs; it sweeps when the amount of work is unknown. Always 3 px tall so the page does not jump.
            .child(div().flex_none().relative().h(px(3.)).overflow_hidden().when_some(activity, |d, (_, fraction, color)| {
                d.bg(rgb(t().surface)).child(match fraction {
                    Some(f) => div().h_full().w(gpui::relative(f.clamp(0.0, 1.0))).bg(rgb(color)).into_any_element(),
                    None => div().absolute().top_0().h_full().w(gpui::relative(0.3)).bg(rgb(color)).with_animation("sweep", Animation::new(Duration::from_millis(1400)).repeat(), |d, delta| d.left(gpui::relative(delta * 1.3 - 0.3))).into_any_element(),
                })
            }))
            .child(
                div()
                    .id("page")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .px_6()
                    .py_5()
                    .children(storage_page)
                    .when(self.page == Page::Sync, |d| d.child(
                        section()
                            // The title bar names the connected phone, so the picker only shows when there is a choice.
                            .when(self.phones.len() > 1, |d| d.child(label("Phone")).child(phones))
                            .when(self.phones.is_empty(), |d| d.child(div().text_color(rgb(t().muted)).child("Connect a phone with USB debugging enabled.")))
                            .when_some(if let Link::Error(e) = &self.link { Some(e.clone()) } else { None }, |d, e| d.child(div().text_sm().text_color(rgb(t().bad)).child(e)))
                            .child(heading("Phone folders", t().sync))
                            .child(folder_tree)
                            .when(!self.blocked(), |d| d.child(label_text(tree_hint)))
                            .child(heading("PC folder", t().sync).pt_2())
                            .child(div().flex().gap_2().child(field(pc_text.clone().unwrap_or_else(|| "Choose where the files go".into()), pc_text.is_none())).child(button("choose-pc", "Choose…", !copying).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                if !this.locked() {
                                    this.choose_pc_dir(cx)
                                }
                            }))))
                            // Without a portal Linux has no folder dialog, and the button would seem dead.
                            .when(self.pick_failed, |d| d.child(div().text_sm().text_color(rgb(t().bad)).child(if LINUX { "The folder dialog could not open. Install a desktop portal such as xdg-desktop-portal-gtk, then log out and in again." } else { "The folder dialog could not open." })))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .pt_2()
                                    .child(if copying {
                                        button("stop-sync", "Stop", true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                            sync::stop(&this.status);
                                            cx.notify();
                                        }))
                                    } else {
                                        accent(button("sync", "Sync to PC", can_sync), t().sync, true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                            if this.link == Link::Connected && this.check.is_none() {
                                                this.request_sync();
                                                cx.notify();
                                            }
                                        }))
                                    })
                                    .when(!running && !s.dry_run && (!s.failed.is_empty() || matches!(s.phase, Phase::Error | Phase::Stopped)), |d| {
                                        // Sync is incremental, so retrying is just syncing again: only what is still missing gets copied.
                                        d.child(button("retry", "Retry", can_sync).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                            if this.link == Link::Connected && this.check.is_none() {
                                                this.request_sync();
                                                cx.notify();
                                            }
                                        })))
                                    })
                                    .child(div().flex_1().min_w_0().text_sm().text_color(rgb(t().muted)).child("One-way: copies new and changed files from the phone. Nothing on the phone is changed or deleted.")),
                            ),
                    )
                    .child(divider())
                    .child(
                        section()
                            .child(
                                div()
                                    .id("progress")
                                    .role(Role::ProgressIndicator)
                                    .aria_label(SharedString::from(format!("{:.0}%", progress * 100.0)))
                                    .h(px(12.))
                                    .w_full()
                                    .rounded_full()
                                    .bg(rgb(t().surface))
                                    .overflow_hidden()
                                    .child(div().h_full().w(gpui::relative(progress)).bg(rgb(t().sync))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_4()
                                    .child(stat("Files", if blank { "–".into() } else if estimated { s.total_files.to_string() } else { format!("{} / {}", s.done_files, s.total_files) }))
                                    .child(stat("Data", if blank { "–".into() } else if estimated { human(s.total_bytes) } else { format!("{} / {}", mb(s.done_bytes as f64), mb(s.total_bytes as f64)) }))
                                    .child(stat("Speed", s.speed().map(|v| format!("{}/s", mb(v))).unwrap_or_else(|| "–".into())))
                                    .child(stat("ETA", match (s.eta(), s.phase) {
                                        (Some(eta), _) => dur(eta),
                                        (None, Phase::Done) => "done".into(),
                                        (None, Phase::Estimated) => format!("~{}", dur(sync::estimate(s.total_bytes, s.total_files, self.rate.unwrap_or(sync::DEFAULT_RATE)))),
                                        _ => "–".into(),
                                    })),
                            )
                            .when(!s.current.is_empty(), |d| d.child(div().text_sm().text_color(rgb(t().muted)).whitespace_nowrap().overflow_hidden().text_ellipsis_start().child(format!("⇣ {}", s.current))))
                            .when(!message.is_empty(), |d| d.child(div().text_sm().text_color(Hsla::from(rgb(if s.phase == Phase::Error { t().bad } else { t().muted }))).child(message)))
                            .when(!s.failed.is_empty(), |d| d.child(div().text_sm().text_color(rgb(t().bad)).child(format!("Failed after {} attempts ({}): {}", sync::RETRIES, s.failed.len(), s.failed.join(", ")))))
                            .when(!s.log.is_empty(), |d| {
                                d.child(
                                    div()
                                        .id("log")
                                        .flex()
                                        .flex_col()
                                        .max_h(px(180.))
                                        .overflow_y_scroll()
                                        .p_2()
                                        .rounded_md()
                                        .bg(rgb(t().surface))
                                        .text_xs()
                                        .font_family(self.mono.clone())
                                        .children(s.log.iter().rev().map(|l| div().child(l.clone()))),
                                )
                            }),
                    )),
            )
            .children(dialog)
            .when_some(tiling.filter(|_| !window.is_maximized() && !window.is_fullscreen()), |d, tiling| d.border_1().border_color(rgb(t().line)).children(resize_edges(tiling).into_iter().map(resize_handle)))
    }
}

fn main() {
    // Without a display GPUI would run on with no window and no message.
    if LINUX && ["WAYLAND_DISPLAY", "DISPLAY"].iter().all(|v| std::env::var_os(v).is_none_or(|d| d.is_empty())) {
        eprintln!("RustDroidPull needs a desktop: neither WAYLAND_DISPLAY nor DISPLAY is set.");
        std::process::exit(1);
    }
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1120.), px(816.)), cx);
        let opened = cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), titlebar: Some(TitlebarOptions { title: Some("RustDroidPull".into()), appears_transparent: true, ..Default::default() }), app_id: LINUX.then(|| "rustdroidpull".into()), window_decorations: LINUX.then_some(WindowDecorations::Client), ..Default::default() },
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
