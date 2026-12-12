#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! RustDroidPull window: pick a phone, a phone folder and a PC folder, then copy new/changed files to the PC with progress, speed, ETA and retry.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{App, AppContext, Bounds, ClickEvent, Context, Hsla, PathPromptOptions, Role, SharedString, Task, TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size};
use rust_droid_pull::adb::{self, Phone};
use rust_droid_pull::sync::{self, Phase, Shared};

const BG: u32 = 0x15171a;
const CARD: u32 = 0x1e2125;
const LINE: u32 = 0x2e3237;
const FG: u32 = 0xe8eaed;
const MUTED: u32 = 0x9aa0a6;
const ACCENT: u32 = 0x4caf7a;
const BAD: u32 = 0xf97066;
const WARN: u32 = 0xf5b942;

struct Browser {
    path: String,
    dirs: Vec<String>,
    loading: bool,
    error: Option<String>,
}

/// Connection state shown in the title-row badge. While `check` runs it reads as "Connecting", or "Accept the prompt" once the phone shows its USB debugging dialog.
#[derive(Clone, PartialEq)]
enum Link {
    Searching,
    NoPhone,
    InUse,
    Connected,
    Error(String),
}

type BadgeAction = fn(&mut RustDroidPull, &mut Context<RustDroidPull>);

struct RustDroidPull {
    phones: Vec<Phone>,
    phone: usize,
    link: Link,
    /// A connection attempt in progress; dropping it cancels the attempt and frees the phone.
    check: Option<Task<()>>,
    /// Set by the attempt in `check` when the phone shows its "Allow USB debugging?" dialog.
    prompted: Arc<AtomicBool>,
    stopping_adb: bool,
    phone_dir: String,
    pc_dir: Option<PathBuf>,
    browser: Option<Browser>,
    status: Shared,
    /// Whether the last frame showed a running sync; the poll keeps redrawing until a frame shows it finished.
    shown_running: bool,
    _poll: Task<()>,
    _watch: Task<()>,
}

/// Last folders, kept in %APPDATA%\RustDroidPull\settings.txt (line 1: phone folder, line 2: PC folder).
fn settings_file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"))?).join("RustDroidPull").join("settings.txt"))
}

impl RustDroidPull {
    fn new(cx: &mut Context<Self>) -> Self {
        let saved = settings_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        let mut lines = saved.lines();
        let phone_dir = lines.next().filter(|l| !l.is_empty()).unwrap_or("/sdcard/DCIM").to_string();
        let pc_dir = lines.next().filter(|l| !l.is_empty()).map(PathBuf::from);
        // Redraw while a sync runs; the engine works on its own thread and only writes the shared status.
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let alive = this.update(cx, |this, cx| {
                    if this.running() || this.shown_running || this.check.is_some() {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        // Every 2 s while idle, look at USB (cheap, never claims the phone) and connect when phones change or the last attempt did not succeed.
        let watch = cx.spawn(async move |this, cx| {
            loop {
                let Ok(idle) = this.update(cx, |this, _| !this.running() && this.check.is_none() && !this.stopping_adb && !this.browser.as_ref().is_some_and(|b| b.loading)) else {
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
        Self { phones: vec![], phone: 0, link: Link::Searching, check: None, prompted: Arc::default(), stopping_adb: false, phone_dir, pc_dir, browser: None, status: Arc::new(Mutex::new(sync::Status::default())), shown_running: false, _poll: poll, _watch: watch }
    }

    fn save(&self) {
        if let Some(f) = settings_file() {
            let _ = std::fs::create_dir_all(f.parent().unwrap());
            let pc = self.pc_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            let _ = std::fs::write(f, format!("{}\n{pc}\n", self.phone_dir));
        }
    }

    fn running(&self) -> bool {
        self.status.lock().unwrap().running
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
                self.browser = None;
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
                        Link::Connected
                    }
                    Err(adb::ConnectError::InUse) => Link::InUse,
                    Err(e) => Link::Error(e.to_string()),
                };
                cx.notify();
            });
        }));
        cx.notify();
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
            return ("Stopping the adb server…".into(), MUTED, None);
        }
        if self.check.is_some() {
            return if self.prompted.load(Ordering::Relaxed) {
                // Clicking re-sends the key, which shows the dialog again if it was dismissed.
                ("Tap Allow on the phone's USB debugging prompt".into(), WARN, Some(Self::check_connection))
            } else {
                ("Connecting…".into(), MUTED, None)
            };
        }
        match &self.link {
            Link::Searching => ("Looking for phones…".into(), MUTED, None),
            Link::NoPhone => ("No phone detected".into(), MUTED, None),
            Link::InUse => ("adb server is using the phone · click to stop it".into(), BAD, Some(Self::stop_adb_server)),
            Link::Connected => (format!("Connected · {}", name()), ACCENT, None),
            Link::Error(_) => ("Connection error · click to retry".into(), BAD, Some(Self::check_connection)),
        }
    }

    fn browse(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(serial) = self.serial() else { return };
        self.browser = Some(Browser { path: path.clone(), dirs: vec![], loading: true, error: None });
        cx.spawn(async move |this, cx| {
            let p = path.clone();
            let result = cx
                .background_spawn(async move {
                    let mut conn = adb::connect(&serial).await?;
                    adb::list_dir(&mut conn, &p).await
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(b) = this.browser.as_mut().filter(|b| b.path == path) {
                    b.loading = false;
                    match result {
                        Ok(entries) => b.dirs = entries.into_iter().filter(|e| e.is_dir).map(|e| e.name).collect(),
                        Err(e) => {
                            b.error = Some(e);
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
            if let Ok(Ok(Some(mut paths))) = rx.await
                && let Some(path) = paths.pop()
            {
                let _ = this.update(cx, |this, cx| {
                    this.pc_dir = Some(path);
                    this.save();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let (Some(serial), Some(pc_dir)) = (self.serial(), self.pc_dir.clone()) else { return };
        self.browser = None;
        sync::start(sync::Job { serial, phone_dir: self.phone_dir.clone(), pc_dir }, self.status.clone());
        cx.notify();
    }
}

fn button(id: &'static str, label: impl Into<SharedString>, primary: bool, enabled: bool) -> gpui::Stateful<gpui::Div> {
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
        .border_color(rgb(if primary { ACCENT } else { LINE }))
        .bg(rgb(if primary { ACCENT } else { CARD }))
        .text_color(rgb(if primary { 0xffffff } else { FG }))
        .when(primary, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.opacity(0.85)))
        .when(!enabled, |d| d.opacity(0.45))
        .child(label)
}

fn label(text: &'static str) -> gpui::Div {
    div().text_sm().text_color(rgb(MUTED)).child(text)
}

fn field(text: String, placeholder: bool) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .px_3()
        .py_1p5()
        .rounded_md()
        .border_1()
        .border_color(rgb(LINE))
        .bg(rgb(BG))
        .text_color(rgb(if placeholder { MUTED } else { FG }))
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis_start()
        .child(text)
}

fn card() -> gpui::Div {
    div().flex().flex_col().gap_2().p_4().rounded_lg().border_1().border_color(rgb(LINE)).bg(rgb(CARD))
}

fn mb(bytes: f64) -> String {
    if bytes >= 1e9 { format!("{:.2} GB", bytes / 1e9) } else { format!("{:.1} MB", bytes / 1e6) }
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
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.status.lock().unwrap().clone();
        let running = s.running;
        if self.shown_running && !running && s.phase == Phase::Error {
            self.link = Link::Searching; // a failed sync may mean the phone went away or got claimed: let the watcher look again
        }
        self.shown_running = running;
        let idle = s.phase == Phase::Idle;
        let can_use_phone = !running && self.link == Link::Connected && self.check.is_none();
        let can_sync = can_use_phone && self.pc_dir.is_some();
        let (badge_text, badge_color, badge_action) = self.badge();
        let badge = div()
            .id("connection")
            .role(if badge_action.is_some() { Role::Button } else { Role::Status })
            .aria_label(SharedString::from(badge_text.clone()))
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .rounded_full()
            .border_1()
            .border_color(rgb(badge_color))
            .text_sm()
            .child(div().size(px(8.)).rounded_full().bg(rgb(badge_color)))
            .child(badge_text)
            .when_some(badge_action, |d, action| d.cursor_pointer().hover(|st| st.bg(rgb(CARD))).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| action(this, cx))));

        let phones = div().flex().flex_wrap().gap_2().children(self.phones.iter().enumerate().map(|(i, p)| {
            let selected = i == self.phone;
            div()
                .id(("phone", i))
                .role(Role::Button)
                .px_3()
                .py_1p5()
                .rounded_md()
                .border_1()
                .border_color(rgb(if selected { ACCENT } else { LINE }))
                .bg(rgb(BG))
                .when(!running, |d| d.cursor_pointer())
                .child(p.label.clone())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if !this.running() && this.phone != i {
                        this.phone = i;
                        this.browser = None;
                        this.link = Link::Searching;
                        this.check_connection(cx);
                    }
                }))
        }));

        let browser = self.browser.as_ref().map(|b| {
            let parent = match b.path.trim_end_matches('/').rsplit_once('/') {
                Some(("", _)) | None => "/".to_string(),
                Some((p, _)) => p.to_string(),
            };
            let at_root = b.path.trim_end_matches('/').is_empty();
            let row = |id: (&'static str, usize), text: String| div().id(id).role(Role::Button).px_3().py_1().border_b_1().border_color(rgb(LINE)).cursor_pointer().hover(|s| s.bg(rgb(BG))).child(text);
            let path = b.path.clone();
            div()
                .flex()
                .flex_col()
                .border_1()
                .border_color(rgb(LINE))
                .rounded_md()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_1()
                        .border_b_1()
                        .border_color(rgb(LINE))
                        .child(div().flex_1().min_w_0().text_sm().text_color(rgb(MUTED)).whitespace_nowrap().overflow_hidden().text_ellipsis_start().child(b.path.clone()))
                        .child(button("use-folder", "Use this folder", false, true).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.phone_dir = path.clone();
                            this.browser = None;
                            this.save();
                            cx.notify();
                        }))),
                )
                .child(
                    div()
                        .id("browser-list")
                        .flex()
                        .flex_col()
                        .max_h(px(240.))
                        .overflow_y_scroll()
                        .when(b.loading, |d| d.child(div().px_3().py_1().text_color(rgb(MUTED)).child("Loading…")))
                        .when_some(b.error.clone(), |d, e| d.child(div().px_3().py_1().text_color(rgb(BAD)).child(e)))
                        .when(!b.loading && !at_root, |d| {
                            d.child(row(("up", 0), "⬑  ..".into()).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.browse(parent.clone(), cx))))
                        })
                        .children(b.dirs.iter().enumerate().map(|(i, name)| {
                            let child = format!("{}/{name}", b.path.trim_end_matches('/'));
                            row(("dir", i), format!("📁  {name}")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.browse(child.clone(), cx)))
                        })),
                )
        });

        let progress = s.progress().clamp(0.0, 1.0);
        let pc_text = self.pc_dir.as_ref().map(|p| p.display().to_string());

        div()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(FG))
            .text_base()
            .child(
                div()
                    .id("page")
                    .size_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_6()
                    .child(div().flex().items_center().justify_between().gap_4().child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child("RustDroidPull")).child(badge))
                    .child(
                        card()
                            .child(label("Phone"))
                            .child(if self.phones.is_empty() { div().text_color(rgb(MUTED)).child("Connect a phone with USB debugging enabled.") } else { phones })
                            .when_some(if let Link::Error(e) = &self.link { Some(e.clone()) } else { None }, |d, e| d.child(div().text_sm().text_color(rgb(BAD)).child(e)))
                            .child(label("Phone folder"))
                            .child(div().flex().gap_2().child(field(self.phone_dir.clone(), false)).child(button("browse", if self.browser.is_some() { "Close" } else { "Browse" }, false, can_use_phone).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                if this.browser.take().is_none() && !this.running() && this.link == Link::Connected && this.check.is_none() {
                                    let start = this.phone_dir.clone();
                                    this.browse(start, cx);
                                }
                                cx.notify();
                            }))))
                            .children(browser)
                            .child(label("PC folder"))
                            .child(div().flex().gap_2().child(field(pc_text.clone().unwrap_or_else(|| "Choose where the files go".into()), pc_text.is_none())).child(button("choose-pc", "Choose…", false, !running).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                if !this.running() {
                                    this.choose_pc_dir(cx)
                                }
                            }))))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .pt_2()
                                    .child(button("sync", "Sync to PC", true, can_sync).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        if !this.running() && this.link == Link::Connected && this.check.is_none() {
                                            this.sync(cx)
                                        }
                                    })))
                                    .when(!running && (!s.failed.is_empty() || s.phase == Phase::Error), |d| {
                                        // Sync is incremental, so retrying is just syncing again: only what is still missing gets copied.
                                        d.child(button("retry", "Retry", false, can_sync).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                            if !this.running() && this.link == Link::Connected && this.check.is_none() {
                                                this.sync(cx)
                                            }
                                        })))
                                    })
                                    .child(div().flex_1().min_w_0().text_sm().text_color(rgb(MUTED)).child("One-way: copies new and changed files from the phone. Nothing on the phone is changed or deleted.")),
                            ),
                    )
                    .child(
                        card()
                            .child(
                                div()
                                    .id("progress")
                                    .role(Role::ProgressIndicator)
                                    .aria_label(SharedString::from(format!("{:.0}%", progress * 100.0)))
                                    .h(px(12.))
                                    .w_full()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(rgb(LINE))
                                    .bg(rgb(BG))
                                    .overflow_hidden()
                                    .child(div().h_full().w(gpui::relative(progress)).bg(rgb(ACCENT))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_4()
                                    .child(stat("Files", if idle { "–".into() } else { format!("{} / {}", s.done_files, s.total_files) }))
                                    .child(stat("Data", if idle { "–".into() } else { format!("{} / {}", mb(s.done_bytes as f64), mb(s.total_bytes as f64)) }))
                                    .child(stat("Speed", s.speed().map(|v| format!("{}/s", mb(v))).unwrap_or_else(|| "–".into())))
                                    .child(stat("ETA", match (s.eta(), s.phase) {
                                        (Some(eta), _) => dur(eta),
                                        (None, Phase::Done) => "done".into(),
                                        _ => "–".into(),
                                    })),
                            )
                            .when(!s.current.is_empty(), |d| d.child(div().text_sm().text_color(rgb(MUTED)).whitespace_nowrap().overflow_hidden().text_ellipsis_start().child(format!("⇣ {}", s.current))))
                            .when(!s.message.is_empty(), |d| d.child(div().text_sm().text_color(Hsla::from(rgb(if s.phase == Phase::Error { BAD } else { MUTED }))).child(s.message.clone())))
                            .when(!s.failed.is_empty(), |d| d.child(div().text_sm().text_color(rgb(BAD)).child(format!("Failed after {} attempts ({}): {}", sync::RETRIES, s.failed.len(), s.failed.join(", ")))))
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
                                        .bg(rgb(BG))
                                        .text_xs()
                                        .font_family("Consolas")
                                        .children(s.log.iter().rev().map(|l| div().child(l.clone()))),
                                )
                            }),
                    ),
            )
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(780.), px(760.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), titlebar: Some(TitlebarOptions { title: Some("RustDroidPull".into()), ..Default::default() }), ..Default::default() },
            |_, cx| cx.new(RustDroidPull::new),
        )
        .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}
