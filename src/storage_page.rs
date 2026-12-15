//! The Storage page: a scan of what takes space on the phone, drawn as a sunburst, and the delete list.

use std::f32::consts::{FRAC_PI_2, TAU};

use gpui::{ClickEvent, Context, FontWeight, Hsla, MouseButton, MouseDownEvent, PathBuilder, Pixels, Point, Role, SharedString, canvas, div, hsla, point, prelude::*, px, rgba};
use rust_droid_pull::storage::{self, Node};

use crate::sync_page::EDGE;
use crate::theme::{self, accent, button, panel, t, title, tnum};
use crate::{Link, Page, RustDroidPull};

const CHART: f32 = 440.;
/// Radius of the centre disc, then the width of each ring.
const R0: f32 = 64.;
const RING: f32 = 36.;
const RINGS: usize = 4;
/// One hue per top-level slice in size order, purple through yellow to blue, like SquirrelDisk; beyond these the slices are grey.
const HUES: [f32; 14] = [285., 305., 325., 345., 8., 22., 35., 45., 52., 215., 228., 240., 252., 195.];

/// The open delete confirmation; `backup` arrives from a background check.
pub struct Confirm {
    pub items: Vec<String>,
    pub size: u64,
    pub backup: Option<storage::Backup>,
}

impl RustDroidPull {
    pub fn scan_phone(&mut self, cx: &mut Context<Self>) {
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
    pub fn chart_click(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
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
    pub fn add_to_sync(&mut self, cx: &mut Context<Self>) {
        let changed = self.settings.toggled(&self.zoom.join("/"));
        self.page = Page::Sync; // which also says why, if it was refused
        self.apply(changed, cx);
    }

    /// Open the confirmation for the whole delete list and check the PC copies in the background.
    pub fn open_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(tree) = self.scan.lock().unwrap().tree.clone() else { return };
        let items = self.trash.clone();
        let size = items.iter().filter_map(|p| tree.find(p)).map(|n| n.size).sum();
        self.confirm = Some(Confirm { items: items.clone(), size, backup: None });
        let routes = self.settings.routes();
        cx.spawn(async move |this, cx| {
            let backup = cx.background_spawn(async move { storage::backup(&tree, &items, &routes) }).await;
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

    pub fn delete_now(&mut self, cx: &mut Context<Self>) {
        let Some(serial) = self.serial() else { return };
        if self.busy() || self.link != Link::Connected {
            return;
        }
        if let Some(c) = self.confirm.take() {
            storage::delete(serial, c.items, self.deletion.clone(), self.scan.clone());
        }
        cx.notify();
    }

    pub fn confirm_dialog(&self, cx: &mut Context<Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let c = self.confirm.as_ref()?;
        let n = c.items.len();
        let backup = match &c.backup {
            None => div().text_color(rgba(t().ink3)).child("Checking which files are already on the PC…"),
            Some(b) if b.missing == 0 => div().text_color(rgba(t().accent_text)).child(if b.files == 1 { "The file is on the PC ✓".into() } else { format!("All {} files are on the PC ✓", b.files) }),
            Some(b) => div()
                .flex()
                .flex_col()
                .gap_1()
                .text_color(rgba(t().warn))
                .child(format!("{} of {} files ({}) are only on the phone, not in their PC folder on the Sync page:", b.missing, b.files, human(b.missing_bytes)))
                .children(b.examples.iter().map(|e| div().pl_3().whitespace_nowrap().overflow_hidden().text_ellipsis_start().child(e.clone())))
                .when(b.missing > b.examples.len() as u64, |d| d.child(div().pl_3().child("…"))),
        };
        let unsafe_delete = c.backup.as_ref().is_some_and(|b| b.missing > 0);
        let can_delete = c.backup.is_some() && !self.busy() && self.link == Link::Connected;
        Some(
            div().id("confirm-backdrop").occlude().absolute().top_0().left_0().size_full().flex().items_center().justify_center().bg(hsla(0., 0., 0., 0.6)).child(
                panel()
                    .id("confirm")
                    .shadow_lg()
                    .role(Role::AlertDialog)
                    .w(px(520.))
                    .gap(px(12.))
                    .p(px(22.))
                    .child(title(format!("Delete {n} item{} ({}) from the phone?", if n == 1 { "" } else { "s" }, human(c.size))).text_size(px(15.)))
                    .child(div().text_color(rgba(t().ink3)).child("They are removed for good: deleting over USB skips the phone's recycle bin."))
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
    pub fn delete_card(&self, tree: &Node, can_use_phone: bool, cx: &mut Context<Self>) -> Option<gpui::Div> {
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
                .border_color(rgba(t().line))
                .child(div().flex_1().min_w_0().flex().flex_col().child(div().whitespace_nowrap().overflow_hidden().text_ellipsis_start().child(rel.clone())).when_some(reason, |d, r| d.child(div().text_size(px(11.)).text_color(rgba(t().bad)).child(r))))
                .child(div().flex_none().text_color(rgba(t().ink3)).child(tree.find(rel).map(|n| human(n.size)).unwrap_or_default()))
                .child(
                    div()
                        .id(("unqueue", i))
                        .role(Role::Button)
                        .aria_label("Remove from the delete list")
                        .flex_none()
                        .px_2()
                        .rounded_md()
                        .text_color(rgba(t().ink3))
                        .when(!del.running, |d| {
                            d.cursor_pointer().hover(|st| st.text_color(rgba(t().ink)).bg(rgba(t().hover))).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                if !this.deletion.lock().unwrap().running && i < this.trash.len() {
                                    this.trash.remove(i);
                                    cx.notify();
                                }
                            }))
                        })
                        .text_size(px(16.))
                        .line_height(gpui::relative(1.2))
                        .child("×"),
                )
        });
        let summary = if del.running {
            Some(div().text_color(rgba(t().ink3)).whitespace_nowrap().overflow_hidden().text_ellipsis_start().child(format!("Deleting {} of {}: {}", del.done + 1, del.total, del.current)))
        } else if let Some(e) = &del.error {
            Some(div().text_color(rgba(t().bad)).child(format!("Deleting stopped: {e}")))
        } else if del.total > 0 {
            let deleted = del.done - del.failed.len().min(del.done);
            let text = if del.stopped { format!("Stopped: {deleted} of {} items deleted.", del.total) } else { format!("{deleted} of {} items deleted.", del.total) };
            Some(div().text_color(rgba(if del.failed.is_empty() { t().ink3 } else { t().bad })).child(text))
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
            panel()
                .gap(px(8.))
                .p(px(18.))
                .child(div().flex().items_center().justify_between().child(title(format!("Delete list · {} item{}", self.trash.len(), if self.trash.len() == 1 { "" } else { "s" }))).child(div().font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(human(total))))
                .child(div().id("trash-list").flex().flex_col().max_h(px(220.)).overflow_y_scroll().children(rows))
                .children(summary)
                .child(div().flex().justify_end().child(actions)),
        )
    }

    pub fn storage_page(&mut self, can_use_phone: bool, cx: &mut Context<Self>) -> gpui::Div {
        let scan = self.scan.lock().unwrap().clone();
        let scan_button = if scan.running {
            button("scan", "Stop", true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                storage::stop(&this.scan);
                cx.notify();
            }))
        } else {
            accent(button("scan", if scan.tree.is_some() { "Rescan" } else { "Scan phone" }, can_use_phone), if scan.tree.is_none() { t().accent } else { t().accent_text }, scan.tree.is_none()).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.scan_phone(cx)))
        };
        let status = match (&scan.error, scan.running) {
            (Some(e), _) => Some(div().text_color(rgba(t().bad)).child(e.clone())),
            (None, true) if scan.tree.is_none() => Some(div().text_color(rgba(t().ink3)).child("Measuring the phone…")),
            (None, true) => Some(div().text_color(rgba(t().ink3)).child(format!("Quick estimate shown · measuring every folder for exact sizes: {} folders so far", scan.folders))),
            (None, false) if scan.stopped => Some(div().text_color(rgba(t().ink3)).child("Stopped: sizes are the quick estimate and files are not listed. Rescan for exact sizes.")),
            (None, false) => None,
        };
        let Some(tree) = scan.tree.clone() else {
            let body = match self.phone_notice(cx) {
                Some(notice) if !scan.running => notice,
                _ => div().flex().flex_col().items_start().gap(px(14.)).px(px(10.)).pt(px(4.)).child("See which folders and files take space on the phone, then pick one to sync.").children(status).child(scan_button).into_any_element(),
            };
            return div().size_full().p(px(EDGE)).child(panel().h(px(304.)).px(px(8.)).pb(px(6.)).child(div().flex_none().h(px(42.)).flex().items_center().px(px(10.)).child(title("Storage".into()))).child(div().flex_1().min_h_0().child(body)));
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
                    window.paint_path(p, rgba(t().hover));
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
                    window.paint_path(p, rgba(t().panel));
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
                    .child(div().font_family(theme::DISPLAY).font_weight(FontWeight::MEDIUM).text_size(px(17.)).child(human(node.size)))
                    .child(div().max_w(px(2. * R0 - 16.)).text_size(px(11.)).text_color(rgba(t().ink3)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(node.name.clone())),
            );

        let crumbs = div().flex_1().min_w_0().flex().flex_wrap().items_center().gap_1().children(std::iter::once(tree.name.clone()).chain(zoom.iter().cloned()).enumerate().map(|(i, name)| {
            let last = i == zoom.len();
            div()
                .id(("crumb", i))
                .role(Role::Link)
                .text_color(rgba(if last { t().ink } else { t().ink3 }))
                .when(!last, |d| d.cursor_pointer().hover(|st| st.text_color(rgba(t().ink))))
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
                    d.role(Role::Button).cursor_pointer().hover(|st| st.bg(rgba(t().hover))).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.zoom.push(name.clone());
                        cx.notify();
                    }))
                })
                .child(div().flex_none().size(px(10.)).rounded_full().bg(slice_color(i, 0)))
                .child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().text_ellipsis().child(c.name.clone()))
                .child(div().flex_none().text_size(px(12.)).font_features(tnum()).text_color(rgba(t().ink3)).child(human(c.size)))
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
                            .text_color(rgba(if queued { t().bad } else { t().ink3 }))
                            .when(!queued, |d| d.cursor_pointer().hover(|st| st.text_color(rgba(t().ink)).bg(rgba(t().hover))))
                            .text_size(px(16.))
                            .line_height(gpui::relative(1.2))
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
        let line = |name: String, size: u64| div().flex().gap_2().px_2().text_color(rgba(t().ink3)).child(div().flex_1().child(name)).child(human(size));
        let list = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .flex_1()
            .min_w_0()
            .child(div().flex().items_start().gap_3().child(div().flex_1().min_w_0().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().overflow_hidden().text_ellipsis().child(node.name.clone())).child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(human(node.size))))
            .child(div().text_color(rgba(t().ink3)).child(if scan.exact { format!("{} files · {} item{}", node.files, node.children.len(), if node.children.len() == 1 { "" } else { "s" }) } else { format!("{} folders · quick estimate", node.children.len()) }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .pb_2()
                    .child({
                        let in_sync = storage::covered(&self.settings.selection, &here);
                        accent(button("add-to-sync", if in_sync { "In sync selection" } else { "Add to sync" }, !at_root && !in_sync), t().accent_text, false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            let here = this.zoom.join("/");
                            if !here.is_empty() && !storage::covered(&this.settings.selection, &here) {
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
            .when(at_root && scan.disk.is_some(), |d| d.child(div().mt_2().border_t_1().border_color(rgba(t().line))).child(line("System and apps".into(), system)).child(line("Free space".into(), free)));

        let delete_card = self.delete_card(&tree, can_use_phone, cx);
        let overview = panel().gap(px(14.)).p(px(18.)).child(div().flex().items_center().gap(px(16.)).child(crumbs).child(scan_button)).children(status).child(div().flex().items_start().gap(px(24.)).child(chart).child(list));
        div().flex().flex_col().gap(px(EDGE)).p(px(EDGE)).child(overview).children(delete_card)
    }
}

pub fn human(bytes: u64) -> String {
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
pub fn ring_path(c: Point<Pixels>, r0: f32, r1: f32, a0: f32, a1: f32) -> Option<gpui::Path> {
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
