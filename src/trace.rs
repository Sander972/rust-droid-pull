//! The shape of the traces between the phone tree, the hub and the PC tree, as plain points: lanes, rounded lines and the packets moving on them. Distances are in pixels from the phone end.

pub type P = (f32, f32);

/// Distance between lanes, and the width all of them must fit in to enter the hub.
const LANE: f32 = 12.;
const LANES: f32 = 104.;
const CORNER: f32 = 10.;

/// Per route, the x of its vertical part above and below the hub. Above, the topmost row takes the rightmost lane, below the leftmost, so traces only cross inside the hub.
pub fn lanes(phone_y: &[f32], pc_y: &[f32], hub_x: f32) -> Vec<(f32, f32)> {
    let last = phone_y.len().saturating_sub(1) as f32;
    let step = LANE.min(LANES / last.max(1.));
    // How far each row is from the middle of the pack, counted from the top.
    let ranks = |y: &[f32]| {
        let mut order: Vec<usize> = (0..y.len()).collect();
        order.sort_by(|&i, &j| y[i].total_cmp(&y[j]));
        let mut ranks = vec![0.; y.len()];
        for (rank, i) in order.into_iter().enumerate() {
            ranks[i] = (rank as f32 - last / 2.) * step;
        }
        ranks
    };
    ranks(phone_y).into_iter().zip(ranks(pc_y)).map(|(a, b)| (hub_x - a, hub_x + b)).collect()
}

/// The line of one route: right to its lane, down into the hub, across, down, left to the PC port.
pub fn wire(phone: P, pc: P, lane: (f32, f32), hub_y: f32) -> Vec<P> {
    /// Points of a rounded corner at `at`, coming from and leaving to the given directions.
    fn corner(line: &mut Vec<P>, at: P, from: P, to: P, r: f32) {
        line.extend((0..6).map(|i| {
            let t = i as f32 / 5.;
            let (a, b) = (r * (1. - t) * (1. - t), r * t * t);
            (at.0 + from.0 * a + to.0 * b, at.1 + from.1 * a + to.1 * b)
        }));
    }
    let room = |dx: f32, dy: f32| CORNER.min(dx / 2.).min(dy / 2.).max(0.);
    let mut line = vec![phone];
    corner(&mut line, (lane.0, phone.1), (-1., 0.), (0., 1.), room(lane.0 - phone.0, hub_y - phone.1));
    line.extend([(lane.0, hub_y), (lane.1, hub_y)]);
    corner(&mut line, (lane.1, pc.1), (0., -1.), (-1., 0.), room(lane.1 - pc.0, pc.1 - hub_y));
    line.push(pc);
    line
}

fn dist(a: P, b: P) -> f32 {
    (b.0 - a.0).hypot(b.1 - a.1)
}

pub fn length(line: &[P]) -> f32 {
    line.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// The part of a line between two distances, which are clamped to it; empty if nothing is left.
pub fn cut(line: &[P], from: f32, to: f32) -> Vec<P> {
    let from = from.max(0.);
    let mut out = vec![];
    let mut at = 0.;
    for w in line.windows(2) {
        let len = dist(w[0], w[1]);
        let (a, b) = (from.max(at), to.min(at + len));
        if a < b {
            let point = |d: f32| (w[0].0 + (w[1].0 - w[0].0) * (d - at) / len, w[0].1 + (w[1].1 - w[0].1) * (d - at) / len);
            if out.is_empty() {
                out.push(point(a));
            }
            out.push(if b == at + len { w[1] } else { point(b) });
        }
        at += len;
    }
    out
}

/// The visible pieces of a dash pattern moved `offset` toward the PC, clipped to the line.
pub fn packets(len: f32, offset: f32, dash: f32, gap: f32) -> Vec<(f32, f32)> {
    let period = dash + gap;
    let first = offset.rem_euclid(period) - period;
    (0..).map(|i| first + i as f32 * period).take_while(|&a| a < len).map(|a| (a.max(0.), (a + dash).min(len))).filter(|(a, b)| a < b).collect()
}

/// How data flows at a speed in MB/s: packet length, gap between packets, px per second.
pub fn flow(mb_per_s: f32) -> (f32, f32, f32) {
    (4. + 0.06 * mb_per_s, (62. - mb_per_s).max(10.), 60. + 6. * mb_per_s)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUB: P = (860., 400.);

    /// Whether segments a and b cross or touch.
    fn crosses(a: (P, P), b: (P, P)) -> bool {
        let side = |(p, q): (P, P), r: P| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
        // Pieces far apart on one straight line are on neither side of each other, so their boxes must meet too.
        let meet = |a: (f32, f32), b: (f32, f32)| a.0.min(a.1) <= b.0.max(b.1) && b.0.min(b.1) <= a.0.max(a.1);
        meet((a.0.0, a.1.0), (b.0.0, b.1.0)) && meet((a.0.1, a.1.1), (b.0.1, b.1.1)) && side(a, b.0) * side(a, b.1) <= 0. && side(b, a.0) * side(b, a.1) <= 0.
    }

    fn all(phone_y: &[f32], pc_y: &[f32]) -> Vec<Vec<P>> {
        lanes(phone_y, pc_y, HUB.0).into_iter().zip(phone_y.iter().zip(pc_y)).map(|(lane, (&a, &b))| wire((560., a), (560., b), lane, HUB.1)).collect()
    }

    fn assert_apart(phone_y: &[f32], pc_y: &[f32]) {
        let outside = |s: &(P, P)| [s.0, s.1].iter().any(|p| (p.0 - HUB.0).hypot(p.1 - HUB.1) > 66.);
        // Cut into short pieces so that "outside the hub" is exact enough.
        let piece = |l: &[P], i: usize| {
            let c = cut(l, i as f32 * 4., i as f32 * 4. + 4.);
            (c[0], c[c.len() - 1])
        };
        let lines: Vec<Vec<(P, P)>> = all(phone_y, pc_y).iter().map(|l| (0..(length(l) / 4.) as usize).map(|i| piece(l, i)).filter(outside).collect()).collect();
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                let hit = a.iter().flat_map(|&s| b.iter().map(move |&t| (s, t))).find(|&(s, t)| crosses(s, t));
                assert_eq!(hit, None, "{phone_y:?} {pc_y:?}");
            }
        }
    }

    #[test]
    fn lanes_never_cross() {
        assert_apart(&[100., 160., 190.], &[640., 520., 580.]);
        let ten: Vec<f32> = (0..10).map(|i| 60. + i as f32 * 24.).collect();
        let mixed: Vec<f32> = (0..10).map(|i| 500. + (i * 7 % 10) as f32 * 24.).collect();
        assert_apart(&ten, &mixed);
    }

    #[test]
    fn ten_lanes_fit_the_hub() {
        let y: Vec<f32> = (0..10).map(|i| i as f32).collect();
        let l = lanes(&y, &y, HUB.0);
        assert!(l.iter().all(|l| (l.0 - HUB.0).abs() <= 52.01 && (l.1 - HUB.0).abs() <= 52.01), "{l:?}");
        assert!((l[0].0 - l[9].0 - 104.).abs() < 0.01 && l[0].1 < l[9].1, "topmost: rightmost above the hub, leftmost below");
        let two = lanes(&[1., 2.], &[1., 2.], HUB.0);
        assert_eq!(two[0].0 - two[1].0, 12.);
        assert_eq!(lanes(&[1.], &[1.], HUB.0), [(HUB.0, HUB.0)]);
    }

    #[test]
    fn wires_join_the_ports() {
        let w = wire((560., 100.), (500., 640.), (872., 848.), HUB.1);
        assert_eq!((w[0], w[w.len() - 1]), ((560., 100.), (500., 640.)));
        assert!(w.contains(&(872., HUB.1)) && w.contains(&(848., HUB.1)), "both lanes meet in the hub");
        let tight = wire((560., 396.), (560., 403.), (860., 860.), HUB.1);
        assert!(tight.iter().all(|p| (396.0..=403.).contains(&p.1)), "no room: smaller corners, no loops");
    }

    #[test]
    fn cut_keeps_length() {
        let l = [(0., 0.), (30., 0.), (30., 100.)];
        assert_eq!(length(&l), 130.);
        let c = cut(&l, 10., 60.);
        assert!((length(&c) - 50.).abs() < 0.1 && c.contains(&(30., 0.)), "across the corner: {c:?}");
        assert!((length(&cut(&l, -20., 500.)) - 130.).abs() < 0.1);
        assert!(cut(&l, 60., 60.).is_empty() && cut(&l, 70., 60.).is_empty() && cut(&l, 200., 300.).is_empty());
    }

    #[test]
    fn packets_move_forward() {
        let (a, b) = (packets(200., 15., 5., 45.), packets(200., 25., 5., 45.));
        assert_eq!(a, [(15., 20.), (65., 70.), (115., 120.), (165., 170.)]);
        assert_eq!(b, [(25., 30.), (75., 80.), (125., 130.), (175., 180.)]);
        for offset in 0..500 {
            for (from, to) in packets(203., offset as f32, 26., 10.) {
                assert!(0. <= from && from < to && to <= 203.);
            }
        }
        assert_eq!(packets(200., 48., 5., 45.)[0], (0., 3.), "entering: clipped, not missing");
    }

    #[test]
    fn faster_means_quicker_and_denser() {
        let (slow, fast) = (flow(5.), flow(40.));
        assert!(fast.0 > slow.0 && fast.1 < slow.1 && fast.2 > slow.2);
        assert_eq!(flow(500.).1, 10.);
    }
}
