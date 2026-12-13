//! What takes space on the phone: a quick `du` estimate first, then an exact walk of every folder, plus the sunburst layout the chart draws and hit-tests.

use std::f64::consts::TAU;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use crate::adb::{self, Conn, Result};

pub const ROOT: &str = "/sdcard";
/// Slices narrower than this (radians, about 1°) are not drawn; the side panel still counts them.
const MIN_ANGLE: f64 = TAU / 360.0;

/// A file or folder with its total size; children are sorted biggest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    /// Files inside (only known after the exact walk).
    pub files: u64,
    pub children: Vec<Node>,
}

impl Node {
    fn sort(&mut self) {
        self.children.sort_by_key(|c| std::cmp::Reverse(c.size));
        self.children.iter_mut().for_each(Node::sort);
    }
}

#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub running: bool,
    pub tree: Option<Arc<Node>>,
    /// Whether `tree` comes from the exact walk rather than the `du` estimate.
    pub exact: bool,
    pub folders: u64,
    /// (total, free) bytes of the storage `/sdcard` lives on.
    pub disk: Option<(u64, u64)>,
    pub error: Option<String>,
}

pub type SharedScan = Arc<Mutex<Scan>>;

fn with<R>(status: &SharedScan, f: impl FnOnce(&mut Scan) -> R) -> R {
    f(&mut status.lock().unwrap())
}

/// Build a folder tree from `du -k` output (`KiB<TAB>path` per line, any order).
pub fn parse_du(text: &str, root: &str) -> Node {
    let root = root.trim_end_matches('/');
    let mut tree = Node { name: root.rsplit('/').next().unwrap_or(root).into(), is_dir: true, ..Default::default() };
    for line in text.lines() {
        let Some((kib, path)) = line.split_once('\t') else { continue };
        let Ok(kib) = kib.trim().parse::<u64>() else { continue };
        let mut node = &mut tree;
        for part in path.strip_prefix(root).unwrap_or(path).split('/').filter(|p| !p.is_empty()) {
            let i = match node.children.iter().position(|c| c.name == part) {
                Some(i) => i,
                None => {
                    node.children.push(Node { name: part.into(), is_dir: true, ..Default::default() });
                    node.children.len() - 1
                }
            };
            node = &mut node.children[i];
        }
        node.size = kib * 1024;
    }
    tree.sort();
    tree
}

/// (total, free) bytes from `df -k` output: a header, then `fs 1K-blocks used available …`.
pub fn parse_df(text: &str) -> Option<(u64, u64)> {
    let cols: Vec<&str> = text.lines().nth(1)?.split_whitespace().collect();
    Some((cols.get(1)?.parse::<u64>().ok()? * 1024, cols.get(3)?.parse::<u64>().ok()? * 1024))
}

/// One drawn arc: `path` holds child indices from the shown folder, `depth` 0 is the innermost ring, angles run clockwise from 12 o'clock.
#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    pub path: Vec<usize>,
    pub depth: usize,
    pub a0: f32,
    pub a1: f32,
}

/// Arcs for `rings` levels below `node`, with the whole circle standing for `full` bytes.
pub fn slices(node: &Node, full: u64, rings: usize) -> Vec<Slice> {
    fn add(node: &Node, path: &mut Vec<usize>, depth: usize, start: f64, per_byte: f64, rings: usize, out: &mut Vec<Slice>) {
        let mut a = start;
        for (i, c) in node.children.iter().enumerate() {
            let span = c.size as f64 * per_byte;
            if span < MIN_ANGLE {
                break; // sorted biggest first: the rest are smaller still
            }
            path.push(i);
            out.push(Slice { path: path.clone(), depth, a0: a as f32, a1: (a + span) as f32 });
            if depth + 1 < rings {
                add(c, path, depth + 1, a, per_byte, rings, out);
            }
            path.pop();
            a += span;
        }
    }
    let mut out = vec![];
    if full > 0 {
        add(node, &mut vec![], 0, 0.0, TAU / full as f64, rings, &mut out);
    }
    out
}

pub fn hit(slices: &[Slice], depth: usize, angle: f32) -> Option<&Slice> {
    slices.iter().find(|s| s.depth == depth && (s.a0..s.a1).contains(&angle))
}

/// Measure the phone on its own thread: `df` and `du` first, then the exact walk. Returns false if a scan is already running.
pub fn start(serial: String, status: SharedScan) -> bool {
    {
        let mut s = status.lock().unwrap();
        if s.running {
            return false;
        }
        *s = Scan { running: true, ..Default::default() };
    }
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
        let result = rt.block_on(run(&serial, &status));
        with(&status, |s| {
            s.error = result.err();
            s.running = false;
        });
    });
    true
}

async fn run(serial: &str, status: &SharedScan) -> Result<()> {
    let mut conn = adb::connect(serial).await?;
    let disk = parse_df(&adb::shell(&mut conn, &format!("df -k {ROOT}/")).await?);
    with(status, |s| s.disk = disk);
    let quick = parse_du(&adb::shell(&mut conn, &format!("du -k -d 3 {ROOT}/")).await?, ROOT);
    if quick.size > 0 {
        with(status, |s| s.tree = Some(Arc::new(quick)));
    }
    let mut exact = walk(&mut conn, ROOT.into(), "sdcard".into(), status).await?;
    exact.sort();
    with(status, |s| {
        s.tree = Some(Arc::new(exact));
        s.exact = true;
    });
    Ok(())
}

/// Every file and folder below `path`, sizes summed upwards. Hidden folders and thumbnails are included: they take real space.
fn walk<'a>(conn: &'a mut Conn, path: String, name: String, status: &'a SharedScan) -> Pin<Box<dyn Future<Output = Result<Node>> + 'a>> {
    Box::pin(async move {
        let entries = adb::list_dir(conn, &path).await?;
        with(status, |s| s.folders += 1);
        let mut node = Node { name, is_dir: true, ..Default::default() };
        for e in entries {
            let child = if e.is_dir { walk(conn, format!("{path}/{}", e.name), e.name, status).await? } else { Node { name: e.name, size: e.size, files: 1, ..Default::default() } };
            node.size += child.size;
            node.files += child.files;
            node.children.push(child);
        }
        Ok(node)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn du_builds_tree() {
        let du = "4\t/sdcard//DCIM/.thumbnails\n100\t/sdcard//DCIM/Camera\n104\t/sdcard//DCIM\n30\t/sdcard//città è/中文 dir\n30\t/sdcard//città è\n200\t/sdcard//Movies\n334\t/sdcard/\n";
        let t = parse_du(du, "/sdcard");
        assert_eq!((t.name.as_str(), t.size), ("sdcard", 334 * 1024));
        let names: Vec<&str> = t.children.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Movies", "DCIM", "città è"]);
        assert_eq!(t.children[1].children.iter().map(|c| (c.name.as_str(), c.size)).collect::<Vec<_>>(), [("Camera", 100 * 1024), (".thumbnails", 4 * 1024)]);
        assert_eq!(t.children[2].children[0].name, "中文 dir");
    }

    #[test]
    fn df_parses() {
        let df = "Filesystem     1K-blocks     Used Available Use% Mounted on\n/dev/fuse      240000000 90000000 150000000  38% /storage/emulated\n";
        assert_eq!(parse_df(df), Some((240000000 * 1024, 150000000 * 1024)));
        assert_eq!(parse_df("garbage"), None);
    }

    #[test]
    fn slices_and_hit() {
        let leaf = |name: &str, size| Node { name: name.into(), size, ..Default::default() };
        let big = Node { name: "big".into(), size: 3000, is_dir: true, children: vec![leaf("a", 2000), leaf("tiny", 1)], ..Default::default() };
        let root = Node { name: "r".into(), size: 4000, is_dir: true, children: vec![big, leaf("small", 1000)], ..Default::default() };
        let s = slices(&root, 4000, 4);
        let q = std::f32::consts::FRAC_PI_2;
        assert_eq!(s.len(), 3, "tiny (under 1°) is dropped: {s:?}");
        assert_eq!((s[0].path.as_slice(), s[0].depth), (&[0][..], 0));
        assert!((s[0].a1 - 3.0 * q).abs() < 1e-5 && (s[2].a0 - 3.0 * q).abs() < 1e-5);
        assert_eq!((s[1].path.as_slice(), s[1].depth), (&[0, 0][..], 1));
        assert!((s[1].a1 - 2.0 * q).abs() < 1e-5);
        assert_eq!(hit(&s, 0, 3.5 * q).unwrap().path, [1]);
        assert_eq!(hit(&s, 1, 0.5 * q).unwrap().path, [0, 0]);
        assert_eq!(hit(&s, 1, 2.5 * q), None);
        assert!(slices(&root, 0, 4).is_empty());
    }
}
