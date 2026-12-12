#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! RustDroidPull window: pick a phone, a phone folder and a PC folder, then copy new/changed files to the PC with progress, speed, ETA and retry.

use std::path::PathBuf;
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

struct Browser {
    path: String,
    dirs: Vec<String>,
    loading: bool,
    error: Option<String>,
}

struct RustDroidPull {
    phones: Vec<Phone>,
    phone: usize,
    phones_note: Option<String>,
    busy: bool,
    phone_dir: String,
    pc_dir: Option<PathBuf>,
    browser: Option<Browser>,
    status: Shared,
    /// Whether the last frame showed a running sync; the poll keeps redrawing until a frame shows it finished.
    shown_running: bool,
    _poll: Task<()>,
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
                    if this.running() || this.shown_running {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        let mut this = Self { phones: vec![], phone: 0, phones_note: None, busy: false, phone_dir, pc_dir, browser: None, status: Arc::new(Mutex::new(sync::Status::default())), shown_running: false, _poll: poll };
        this.refresh(cx);
        this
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

    /// Find phones on USB, then connect to each once to read its name and surface a busy adb server early.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.busy = true;
        self.phones_note = None;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let mut phones = adb::list_phones()?;
                    let mut note = None;
                    for p in &mut phones {
                        match adb::connect(&p.serial).await {
                            Ok(mut conn) => p.label = format!("{} ({})", adb::device_name(&mut conn).await, p.serial),
                            Err(e) => note = Some(e),
                        }
                    }
                    Ok::<_, String>((phones, note))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok((phones, note)) => {
                        this.phones_note = note.or_else(|| phones.is_empty().then(|| "No phone found. Connect it with USB debugging enabled, then press Refresh.".into()));
                        this.phones = phones;
                        this.phone = 0;
                    }
                    Err(e) => this.phones_note = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn stop_adb_server(&mut self, cx: &mut Context<Self>) {
        self.busy = true;
        cx.spawn(async move |this, cx| {
            let out = cx.background_spawn(async { std::process::Command::new("adb").arg("kill-server").output() }).await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match out {
                    Ok(_) => this.refresh(cx),
                    Err(e) => this.phones_note = Some(format!("Could not run adb kill-server ({e}). Run it yourself, then press Refresh.")),
                }
                cx.notify();
            });
        })
        .detach();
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
                        Err(e) => b.error = Some(e),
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
        self.shown_running = running;
        let idle = s.phase == Phase::Idle;
        let can_use_phone = !running && !self.busy && !self.phones.is_empty();
        let can_sync = can_use_phone && self.pc_dir.is_some();
        let adb_busy = self.phones_note.as_deref().is_some_and(|n| n.contains("adb kill-server"));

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
                    if !this.running() {
                        this.phone = i;
                        this.browser = None;
                        cx.notify();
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
                    .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child("RustDroidPull"))
                    .child(
                        card()
                            .child(label("Phone"))
                            .child(
                                div()
                                    .flex()
                                    .items_start()
                                    .gap_2()
                                    .child(div().flex_1().child(if self.phones.is_empty() { div().text_color(rgb(MUTED)).child(if self.busy { "Looking for phones…" } else { "No phone" }) } else { phones }))
                                    .when(adb_busy, |d| d.child(button("stop-adb", "Stop adb server", false, !self.busy).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        if !this.busy {
                                            this.stop_adb_server(cx)
                                        }
                                    }))))
                                    .child(button("refresh", "Refresh", false, !running && !self.busy).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        if !this.running() && !this.busy {
                                            this.refresh(cx)
                                        }
                                    }))),
                            )
                            .when_some(self.phones_note.clone(), |d, n| d.child(div().text_sm().text_color(rgb(BAD)).child(n)))
                            .child(label("Phone folder"))
                            .child(div().flex().gap_2().child(field(self.phone_dir.clone(), false)).child(button("browse", if self.browser.is_some() { "Close" } else { "Browse" }, false, can_use_phone).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                if this.browser.take().is_none() && !this.running() && !this.busy && !this.phones.is_empty() {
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
                                        if !this.running() && !this.busy {
                                            this.sync(cx)
                                        }
                                    })))
                                    .when(!running && (!s.failed.is_empty() || s.phase == Phase::Error), |d| {
                                        // Sync is incremental, so retrying is just syncing again: only what is still missing gets copied.
                                        d.child(button("retry", "Retry", false, can_sync).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                            if !this.running() && !this.busy {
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
