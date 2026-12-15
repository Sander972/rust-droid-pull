//! What takes space on the phone: a quick `du` estimate first, then an exact walk of every folder, plus the sunburst layout the chart draws and hit-tests.

use std::f64::consts::TAU;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::adb::{self, Conn, Result};
use crate::sync;
use crate::tree::{self, Route};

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
    /// Modification time of a file (only known after the exact walk).
    pub mtime: i64,
    pub children: Vec<Node>,
}

impl Node {
    fn sort(&mut self) {
        self.children.sort_by_key(|c| std::cmp::Reverse(c.size));
        self.children.iter_mut().for_each(Node::sort);
    }

    /// The node at `rel` ("DCIM/Camera/x.jpg"), relative to this one.
    pub fn find(&self, rel: &str) -> Option<&Node> {
        rel.split('/').filter(|p| !p.is_empty()).try_fold(self, |n, part| n.children.iter().find(|c| c.name == part))
    }

    /// Take the node at `rel` out of the tree, subtracting its size and file count from every folder above it.
    pub fn remove(&mut self, rel: &str) -> Option<Node> {
        let (first, rest) = rel.split_once('/').map_or((rel, None), |(a, b)| (a, Some(b)));
        let i = self.children.iter().position(|c| c.name == first)?;
        let gone = match rest {
            None => self.children.remove(i),
            Some(rest) => self.children[i].remove(rest)?,
        };
        self.size = self.size.saturating_sub(gone.size);
        self.files = self.files.saturating_sub(gone.files);
        Some(gone)
    }

    /// Call `f(rel, file)` for every file at or below this node, `rel` being this node's path.
    fn each_file(&self, rel: &str, f: &mut impl FnMut(&str, &Node)) {
        if !self.is_dir {
            return f(rel, self);
        }
        for c in &self.children {
            c.each_file(&format!("{rel}/{}", c.name), f);
        }
    }
}

/// Whether `rel` is `dir` or lies inside it (paths relative to /sdcard).
fn inside(rel: &str, dir: &str) -> bool {
    rel == dir || rel.strip_prefix(dir).is_some_and(|r| r.starts_with('/'))
}

/// Whether `rel` is already in the delete list, itself or through a folder above it.
pub fn covered(list: &[String], rel: &str) -> bool {
    list.iter().any(|p| inside(rel, p))
}

/// Add `rel` to the delete list; a folder replaces the queued items inside it. /sdcard itself is never added.
pub fn add_to_list(list: &mut Vec<String>, rel: &str) {
    if rel.is_empty() || covered(list, rel) {
        return;
    }
    list.retain(|p| !inside(p, rel));
    list.push(rel.into());
}

/// What the delete confirmation says about the PC copy.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Backup {
    pub files: u64,
    /// Files with no matching copy on the PC.
    pub missing: u64,
    pub missing_bytes: u64,
    /// The first few missing files, for the dialog.
    pub examples: Vec<String>,
}

/// Which files under `items` (paths relative to /sdcard) are not on the PC, judged like a sync: covered by one of the `routes`, with a copy of the same size and mtime where it sends them.
pub fn backup(tree: &Node, items: &[String], routes: &[Route]) -> Backup {
    let mut b = Backup::default();
    for item in items {
        let Some(node) = tree.find(item) else { continue };
        node.each_file(item, &mut |rel, file| {
            b.files += 1;
            let on_pc = tree::local(routes, rel).is_some_and(|pc| !sync::needs_pull(&pc, file.size, file.mtime));
            if !on_pc {
                b.missing += 1;
                b.missing_bytes += file.size;
                if b.examples.len() < 5 {
                    b.examples.push(rel.to_string());
                }
            }
        });
    }
    b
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
    /// The user pressed Stop: the tree is the quick estimate.
    pub stopped: bool,
    pub cancel: Arc<AtomicBool>,
}

pub type SharedScan = Arc<Mutex<Scan>>;

pub fn stop(status: &SharedScan) {
    status.lock().unwrap().cancel.store(true, Ordering::Relaxed);
}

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
            s.stopped = result.is_err() && s.cancel.load(Ordering::Relaxed);
            s.error = if s.stopped { None } else { result.err() };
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
        if with(status, |s| s.cancel.load(Ordering::Relaxed)) {
            return Err("stopped".into());
        }
        let entries = adb::list_dir(conn, &path).await?;
        with(status, |s| s.folders += 1);
        let mut node = Node { name, is_dir: true, ..Default::default() };
        for e in entries {
            let child = if e.is_dir { walk(conn, format!("{path}/{}", e.name), e.name, status).await? } else { Node { name: e.name, size: e.size, files: 1, mtime: e.mtime, ..Default::default() } };
            node.size += child.size;
            node.files += child.files;
            node.children.push(child);
        }
        Ok(node)
    })
}

#[derive(Clone, Debug, Default)]
pub struct Deletion {
    pub running: bool,
    pub total: usize,
    pub done: usize,
    pub current: String,
    /// (path, reason) of items that are still on the phone.
    pub failed: Vec<(String, String)>,
    pub error: Option<String>,
    pub stopped: bool,
    pub cancel: Arc<AtomicBool>,
}

pub type SharedDeletion = Arc<Mutex<Deletion>>;

pub fn stop_delete(status: &SharedDeletion) {
    status.lock().unwrap().cancel.store(true, Ordering::Relaxed);
}

/// A string as one single-quoted shell word.
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Delete `items` (paths relative to /sdcard) from the phone on their own thread, one by one; each deleted item leaves `scan`'s tree. Returns false if a deletion is already running.
pub fn delete(serial: String, items: Vec<String>, status: SharedDeletion, scan: SharedScan) -> bool {
    {
        let mut s = status.lock().unwrap();
        if s.running {
            return false;
        }
        *s = Deletion { running: true, total: items.len(), ..Default::default() };
    }
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
        let result = rt.block_on(run_delete(&serial, &items, &status, &scan));
        let mut s = status.lock().unwrap();
        s.error = result.err();
        s.stopped = s.cancel.load(Ordering::Relaxed);
        s.running = false;
        s.current.clear();
    });
    true
}

async fn run_delete(serial: &str, items: &[String], status: &SharedDeletion, scan: &SharedScan) -> Result<()> {
    let mut conn = adb::connect(serial).await?;
    for (i, rel) in items.iter().enumerate() {
        {
            let mut s = status.lock().unwrap();
            if s.cancel.load(Ordering::Relaxed) {
                break;
            }
            s.done = i;
            s.current = rel.clone();
        }
        // Never let an empty or relative-looking path turn into `rm -rf /sdcard` or a path outside it.
        if rel.is_empty() || rel.split('/').any(|p| p.is_empty() || p == "." || p == "..") {
            status.lock().unwrap().failed.push((rel.clone(), "not a path inside /sdcard".into()));
            continue;
        }
        let q = quote(&format!("{ROOT}/{rel}"));
        if adb::shell(&mut conn, &format!("rm -rf -- {q}; [ -e {q} ] && echo left")).await?.is_empty() {
            with(scan, |s| {
                if let Some(tree) = s.tree.as_mut()
                    && let Some(gone) = Arc::make_mut(tree).remove(rel)
                {
                    s.disk = s.disk.map(|(total, free)| (total, free + gone.size));
                }
            });
        } else {
            status.lock().unwrap().failed.push((rel.clone(), "the phone refused to delete it".into()));
        }
        status.lock().unwrap().done = i + 1;
    }
    Ok(())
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

    fn leaf(name: &str, size: u64) -> Node {
        Node { name: name.into(), size, files: 1, mtime: 1_700_000_000, ..Default::default() }
    }

    fn dir(name: &str, children: Vec<Node>) -> Node {
        Node { name: name.into(), size: children.iter().map(|c| c.size).sum(), files: children.iter().map(|c| c.files).sum(), is_dir: true, children, ..Default::default() }
    }

    #[test]
    fn delete_list_and_tree_removal() {
        let mut list = vec![];
        add_to_list(&mut list, "DCIM/Camera/a.jpg");
        add_to_list(&mut list, "DCIM/Cam");
        add_to_list(&mut list, "");
        assert_eq!(list, ["DCIM/Camera/a.jpg", "DCIM/Cam"]);
        add_to_list(&mut list, "DCIM/Camera");
        assert_eq!(list, ["DCIM/Cam", "DCIM/Camera"], "the folder replaces the file inside it");
        add_to_list(&mut list, "DCIM/Camera/b.jpg");
        assert_eq!(list.len(), 2, "already covered by its folder");
        assert!(covered(&list, "DCIM/Camera/x/y.jpg") && !covered(&list, "DCIM") && !covered(&list, "DCIM/Camera2"));

        let mut root = dir("sdcard", vec![dir("DCIM", vec![dir("Camera", vec![leaf("a.jpg", 10), leaf("b.jpg", 5)])]), leaf("x.bin", 7)]);
        assert_eq!(root.find("DCIM/Camera/b.jpg").map(|n| n.size), Some(5));
        assert_eq!(root.remove("DCIM/Camera/a.jpg").map(|n| n.size), Some(10));
        assert_eq!((root.size, root.files), (12, 2));
        assert_eq!(root.find("DCIM").map(|n| (n.size, n.files)), Some((5, 1)));
        assert_eq!(root.remove("DCIM/nope"), None);
        assert_eq!(root.size, 12, "a missing path changes nothing");
        assert_eq!(quote("/sdcard/it's here"), r"'/sdcard/it'\''s here'");
    }

    #[test]
    fn backup_compares_with_the_sync_folder() {
        let pc = std::env::temp_dir().join(format!("rdp-backup-{}", std::process::id()));
        std::fs::create_dir_all(pc.join("DCIM").join("Camera")).unwrap();
        let f = std::fs::File::create(pc.join("DCIM").join("Camera").join("a.jpg")).unwrap();
        f.set_len(10).unwrap();
        f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000)).unwrap();
        drop(f);
        let root = dir("sdcard", vec![dir("DCIM", vec![dir("Camera", vec![leaf("a.jpg", 10), leaf("b.jpg", 5)])]), leaf("x.bin", 7)]);
        let items = ["DCIM".to_string(), "x.bin".to_string()];
        let to = |rel: &str, dest: std::path::PathBuf| Route { rel: rel.into(), dest };
        let dcim = to("DCIM", pc.join("DCIM"));
        let b = backup(&root, &items, std::slice::from_ref(&dcim));
        assert_eq!((b.files, b.missing, b.missing_bytes), (3, 2, 12));
        assert_eq!(b.examples, ["DCIM/Camera/b.jpg", "x.bin"]);
        assert_eq!(backup(&root, &items, &[]).missing, 3, "nothing ticked: nothing counts as copied");
        assert_eq!(backup(&root, &items, &[to("DCIMX", pc.join("DCIM"))]).missing, 3);
        assert_eq!(backup(&root, &items, &[to("DCIM/Camera", pc.join("DCIM").join("Camera")), to("x.bin", pc.join("x.bin"))]).missing, 2, "x.bin is selected but not on the PC");
        assert_eq!(backup(&root, &items, &[to("DCIM", pc.join("empty"))]).missing, 3, "the destination changed: copies in the old one do not count");
        std::fs::remove_dir_all(pc).unwrap();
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
