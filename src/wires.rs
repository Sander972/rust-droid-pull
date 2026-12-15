//! Draws the traces from the phone tree through the hub to the PC tree, and owns their clock: a frame is only asked for while something moves.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use gpui::{App, Bounds, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, StrokeOptions, Task, WeakEntity, Window, point, px};
use rust_droid_pull::readout::Trace;
use rust_droid_pull::trace::{P, cut, flow, lanes, length, packets, wire};

use crate::RustDroidPull;
use crate::sync_page::{Ports, Side};
use crate::theme::tint;

/// Seconds a trace takes to draw itself in or to leave.
const DRAW: f32 = 0.95;
/// Dots of an idle trace: how long, how far apart, and how fast they drift.
const DOT: (f32, f32, f32) = (1.5, 6., 9.);
/// The pulse that runs along while checking.
const PULSE: (f32, f32, f32) = (26., 900., 380.);

/// A ticked folder to draw a trace for.
pub struct Plan {
    pub rel: String,
    pub color: u32,
    pub state: Trace,
}

/// Where things are on the page, known once it is laid out.
pub struct Layout {
    pub ports: Ports,
    pub hub: Bounds<Pixels>,
    /// The visible parts of the phone tree and the PC tree.
    pub clips: [Bounds<Pixels>; 2],
    /// The right edge of the panels.
    pub edge: f32,
}

struct Wire {
    color: u32,
    state: Trace,
    lane: (f32, f32),
    line: Vec<P>,
    /// Seconds since it appeared, and since it was unticked.
    age: f32,
    gone: Option<f32>,
    /// How far the dots or the pulse have moved.
    offset: f32,
    /// How far the packets have moved, in periods: the period changes with the speed, and packets must not jump then.
    phase: f32,
    /// One of its ports is scrolled out of view.
    faint: bool,
}

/// One end of a trace: a port, or a point on the panel's edge when the port is scrolled out of view.
#[derive(Clone, Copy)]
struct End {
    at: P,
    hidden: bool,
}

#[derive(Default)]
pub struct Wires {
    wires: BTreeMap<String, Wire>,
    last: Option<Instant>,
    /// The copy speed in MB/s, smoothed.
    speed: f32,
    /// The next frame of the idle drift.
    wake: Option<Task<()>>,
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(4)
}

/// Stroke pieces of a line as one path.
fn stroke(line: &[P], pieces: impl IntoIterator<Item = (f32, f32)>, width: f32, color: u32, alpha: f32, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions { line_width: width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }));
    let mut empty = true;
    for (from, to) in pieces {
        for (i, (x, y)) in cut(line, from, to).into_iter().enumerate() {
            let p = point(px(x), px(y));
            if i == 0 { path.move_to(p) } else { path.line_to(p) }
            empty = false;
        }
    }
    if !empty && let Ok(path) = path.build() {
        window.paint_path(path, tint(color, alpha));
    }
}

impl Wires {
    /// `mb_per_s` is `None` until the speed is known.
    pub fn paint(&mut self, plans: &[Plan], layout: &Layout, mb_per_s: Option<f32>, view: WeakEntity<RustDroidPull>, window: &mut Window, cx: &mut App) {
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(0., |last| now.duration_since(last).as_secs_f32()).min(0.1);
        let still = cx.reduce_motion();
        let ease = if still { 1. } else { (dt * 10.).min(1.) };
        // Nothing arrived for a while: the packets disappear instead of pretending.
        let stalled = mb_per_s == Some(0.);
        self.speed += (mb_per_s.unwrap_or(0.) - self.speed) * (dt * 2.5).min(1.);
        let mut moving = false;

        let ports = layout.ports.borrow();
        let end = |side: Side, rel: &str| -> Option<End> {
            let c = ports.get(&(side, rel.to_string()))?.center();
            let clip = layout.clips[side as usize];
            let (x, y) = (f32::from(c.x), f32::from(c.y));
            let (top, bottom) = (f32::from(clip.top()) + 10., f32::from(clip.bottom()) - 10.);
            let inside = y.max(top).min(bottom.max(top));
            Some(if inside == y { End { at: (x, y), hidden: false } } else { End { at: (layout.edge, inside), hidden: true } })
        };
        let ends: Vec<(&Plan, End, End)> = plans.iter().filter_map(|p| Some((p, end(Side::Phone, &p.rel)?, end(Side::Pc, &p.rel)?))).collect();
        let (phone_y, pc_y): (Vec<f32>, Vec<f32>) = ends.iter().map(|(_, a, b)| (a.at.1, b.at.1)).unzip();
        let hub = layout.hub.center();
        let (hub_x, hub_y) = (f32::from(hub.x), f32::from(hub.y));
        let targets = lanes(&phone_y, &pc_y, hub_x);

        // Without a port on both sides (no phone) a trace is not there at all; an unticked one leaves toward the PC.
        self.wires.retain(|rel, w| !plans.iter().any(|p| &p.rel == rel) || ends.iter().any(|(p, ..)| &p.rel == rel && w.gone.is_none()));
        for (rel, w) in &mut self.wires {
            if !plans.iter().any(|p| &p.rel == rel) {
                w.gone = Some(w.gone.map_or(0., |t| t + dt));
            }
        }
        self.wires.retain(|_, w| w.gone.is_none_or(|t| t < DRAW && !still));
        for (i, (&(plan, a, b), target)) in ends.iter().zip(targets).enumerate() {
            let w = self.wires.entry(plan.rel.clone()).or_insert_with(|| Wire { color: plan.color, state: plan.state, lane: target, line: vec![], age: if still { DRAW } else { -dt }, gone: None, offset: 0., phase: 0., faint: false });
            w.age += dt;
            if w.state != plan.state {
                w.offset = 0.;
            }
            if w.offset == 0. && plan.state == Trace::Checking {
                w.offset = 250. * i as f32; // not all in step
            }
            (w.color, w.state, w.faint) = (plan.color, plan.state, a.hidden || b.hidden);
            let (da, db) = (target.0 - w.lane.0, target.1 - w.lane.1);
            w.lane = if da.abs().max(db.abs()) < 0.1 { target } else { (w.lane.0 + da * ease, w.lane.1 + db * ease) };
            moving |= w.lane != target;
            w.line = wire(a.at, b.at, w.lane, hub_y);
        }

        for w in self.wires.values_mut() {
            let len = length(&w.line);
            let (from, to) = match w.gone {
                Some(t) => (len * ease_out(t / DRAW), len),
                None => (0., len * ease_out(w.age / DRAW)),
            };
            moving |= w.gone.is_some() || w.age < DRAW;
            let visible = |pieces: Vec<(f32, f32)>| pieces.into_iter().map(move |(a, b)| (a.max(from), b.min(to)));
            let faint = if w.faint && w.state != Trace::Copying { 0.35 } else { 1. };
            let step = if still { 0. } else { dt };
            match w.state {
                Trace::Planned | Trace::Checking => {
                    let drift = if w.state == Trace::Planned { w.offset } else { 0. };
                    stroke(&w.line, visible(packets(len, drift, DOT.0, DOT.1)), 1.5, w.color, 0.7 * faint, window);
                }
                Trace::Copying => stroke(&w.line, [(from, to)], 1.5, w.color, 0.9, window),
                Trace::Finished => stroke(&w.line, [(from, to)], 1.5, w.color, 0.45 * faint, window),
            }
            match w.state {
                Trace::Planned => w.offset = (w.offset + DOT.2 * step) % (DOT.0 + DOT.1),
                Trace::Checking => {
                    stroke(&w.line, visible(packets(len, w.offset, PULSE.0, PULSE.1)), 2.6, w.color, 0.75 * faint, window);
                    w.offset = (w.offset + PULSE.2 * step) % (PULSE.0 + PULSE.1);
                    moving = true;
                }
                Trace::Copying if !stalled => {
                    let (dash, gap, speed) = flow(self.speed);
                    let pieces = packets(len, w.phase * (dash + gap), dash, gap);
                    stroke(&w.line, visible(pieces.clone()), 7., w.color, 0.25, window);
                    stroke(&w.line, visible(pieces), 2.6, w.color, 1., window);
                    w.phase = (w.phase + speed * step / (dash + gap)).fract();
                    moving = true;
                }
                _ => {}
            }
        }

        if still || !window.is_visible() {
            return;
        }
        if moving {
            window.request_animation_frame();
        } else if self.wake.is_none() && window.is_window_active() && self.wires.values().any(|w| w.state == Trace::Planned) {
            self.wake = Some(cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let _ = view.update(cx, |this, cx| {
                    this.wires.borrow_mut().wake = None;
                    cx.notify();
                });
            }));
        }
    }
}
