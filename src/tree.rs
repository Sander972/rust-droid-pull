//! Sync folder selection: tick states, the rows of the lazy phone folder tree, and the settings line that stores the selection.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use crate::storage::{self, ROOT};

/// How a folder's checkbox looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tick {
    Off,
    On,
    /// A folder above it is ticked: shown ticked, not clickable.
    Covered,
    /// Some folder below it is ticked.
    Partial,
}

/// Whether `rel` is `dir` or inside it.
fn inside(rel: &str, dir: &str) -> bool {
    rel == dir || rel.strip_prefix(dir).is_some_and(|r| r.starts_with('/'))
}

pub fn tick(selection: &[String], rel: &str) -> Tick {
    if selection.iter().any(|s| s == rel) {
        Tick::On
    } else if storage::covered(selection, rel) {
        Tick::Covered
    } else if selection.iter().any(|s| inside(s, rel)) {
        Tick::Partial
    } else {
        Tick::Off
    }
}

/// Click on a checkbox: untick a ticked folder, tick an unticked or partial one (dropping the ticked folders inside it); covered folders stay as they are.
pub fn toggle(selection: &mut Vec<String>, rel: &str) {
    match tick(selection, rel) {
        Tick::On => selection.retain(|s| s != rel),
        Tick::Off | Tick::Partial => storage::add_to_list(selection, rel),
        Tick::Covered => {}
    }
}

/// One visible tree row; `depth` 0 is a folder directly in /sdcard.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub rel: String,
    pub name: String,
    pub depth: usize,
}

/// Visible rows, depth first from /sdcard (key `""`), going into the `open` folders only; `children` maps a listed folder to its subfolder names.
pub fn rows(children: &HashMap<String, Vec<String>>, open: &HashSet<String>) -> Vec<Row> {
    rows_under("", 0, children, open)
}

/// Like [`rows`], for what is below `dir`, starting at `depth`.
pub fn rows_under(dir: &str, depth: usize, children: &HashMap<String, Vec<String>>, open: &HashSet<String>) -> Vec<Row> {
    let mut out = vec![];
    for name in children.get(dir).into_iter().flatten() {
        let rel = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
        out.push(Row { rel: rel.clone(), name: name.clone(), depth });
        if open.contains(&rel) {
            out.extend(rows_under(&rel, depth + 1, children, open));
        }
    }
    out
}

/// The row that stands for `rel`: its own, or that of the nearest folder above it.
pub fn shown_at(rows: &[Row], rel: &str) -> Option<usize> {
    (0..rows.len()).filter(|&i| inside(rel, &rows[i].rel)).max_by_key(|&i| rows[i].rel.len())
}

/// Give every ticked folder the least used of `n` colours; it keeps its colour until it is unticked.
pub fn assign_colors(colors: &mut BTreeMap<String, usize>, selection: &[String], n: usize) {
    colors.retain(|rel, _| selection.contains(rel));
    for rel in selection {
        if !colors.contains_key(rel) {
            let color = (0..n).min_by_key(|i| colors.values().filter(|c| *c == i).count()).unwrap_or(0);
            colors.insert(rel.clone(), color);
        }
    }
}

/// Settings line 1 → selection: tab-separated paths relative to /sdcard, or an old single absolute phone folder (kept only if it lies inside /sdcard, and /sdcard itself becomes nothing).
pub fn parse_selection(line: &str) -> Vec<String> {
    if line.starts_with('/') {
        return match line.strip_prefix(ROOT).filter(|r| r.is_empty() || r.starts_with('/')).map(|r| r.trim_matches('/')) {
            Some(r) if !r.is_empty() => vec![r.to_string()],
            _ => vec![],
        };
    }
    line.split('\t').map(|p| p.trim_matches('/')).filter(|p| !p.is_empty()).map(String::from).collect()
}

pub fn join_selection(selection: &[String]) -> String {
    selection.join("\t")
}

/// A ticked phone folder (relative to /sdcard) and the PC folder that receives what is inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub rel: String,
    pub dest: PathBuf,
}

/// PC path of a phone path: the covering route's dest plus the rest; the dest itself for the route's own folder.
pub fn local(routes: &[Route], rel: &str) -> Option<PathBuf> {
    let route = routes.iter().find(|r| inside(rel, &r.rel))?;
    Some(join(&route.dest, &rel[route.rel.len()..]))
}

/// `dir` plus a phone path, which always uses `/`.
pub fn join(dir: &Path, rel: &str) -> PathBuf {
    rel.split('/').filter(|p| !p.is_empty()).fold(dir.to_path_buf(), |p, part| p.join(part))
}

/// Whether two PC folders are equal or one lies inside the other, ignoring case on Windows.
fn overlap(a: &Path, b: &Path) -> bool {
    let same = |a: Component, b: Component| if cfg!(windows) { a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase() } else { a == b };
    a.components().zip(b.components()).all(|(a, b)| same(a, b))
}

/// The first two routes whose dests are equal or nested: files with equal names would overwrite each other.
pub fn first_clash(routes: &[Route]) -> Option<(&Route, &Route)> {
    routes.iter().enumerate().find_map(|(i, a)| Some((a, routes[i + 1..].iter().find(|b| overlap(&a.dest, &b.dest))?)))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn local_follows_the_route() {
        let r = [Route { rel: "DCIM".into(), dest: "E:/Photos".into() }, Route { rel: "Download".into(), dest: "D:/B/Download".into() }];
        assert_eq!(local(&r, "DCIM/Camera/a.jpg"), Some(Path::new("E:/Photos").join("Camera").join("a.jpg")));
        // Compared as text: `Path` equality ignores the trailing separator this must not have.
        assert_eq!(local(&r, "DCIM").unwrap().as_os_str(), "E:/Photos");
        assert_eq!(local(&r, "DCIMX/a.jpg"), None);
    }

    #[test]
    fn clashes_are_equal_or_nested_folders() {
        let clash = |a: &str, b: &str| first_clash(&[Route { rel: "A".into(), dest: a.into() }, Route { rel: "B".into(), dest: b.into() }]).is_some();
        assert!(clash("E:/Photos", "E:/Photos") && clash("E:/Photos", "E:/Photos/Sub") && clash("E:/Photos/Sub", "E:/Photos"));
        assert!(!clash("E:/Photos", "E:/Photos 2"));
        assert_eq!(clash("E:/Photos", "e:/photos"), cfg!(windows));
    }

    #[test]
    fn tick_and_toggle() {
        let mut sel = vec!["DCIM/Camera".to_string()];
        assert_eq!(tick(&sel, "DCIM"), Tick::Partial);
        assert_eq!(tick(&sel, "DCIM/Camera"), Tick::On);
        assert_eq!(tick(&sel, "DCIM/Camera/2024"), Tick::Covered);
        assert_eq!(tick(&sel, "DCIMX"), Tick::Off);
        toggle(&mut sel, "DCIM/Camera/2024");
        assert_eq!(sel, ["DCIM/Camera"], "covered rows do nothing");
        toggle(&mut sel, "DCIM");
        assert_eq!(sel, ["DCIM"], "ticking a partial folder replaces what is inside");
        toggle(&mut sel, "Download");
        toggle(&mut sel, "DCIM");
        assert_eq!(sel, ["Download"]);
    }

    #[test]
    fn rows_follow_open_folders() {
        let children = HashMap::from([("".to_string(), vec!["DCIM".to_string(), "Music".to_string()]), ("DCIM".to_string(), vec!["Camera".to_string()]), ("Music".to_string(), vec!["Rock".to_string()])]);
        let open = HashSet::from(["DCIM".to_string()]);
        let r: Vec<(String, usize)> = rows(&children, &open).into_iter().map(|r| (r.rel, r.depth)).collect();
        assert_eq!(r, [("DCIM".into(), 0), ("DCIM/Camera".into(), 1), ("Music".into(), 0)]);
    }

    #[test]
    fn rows_under_one_folder() {
        let children = HashMap::from([("".to_string(), vec!["DCIM".to_string(), "Music".to_string()]), ("DCIM".to_string(), vec!["Camera".to_string(), "Raw".to_string()]), ("DCIM/Camera".to_string(), vec!["2024".to_string()])]);
        let open = HashSet::from(["DCIM".to_string(), "DCIM/Camera".to_string()]);
        let r: Vec<(String, usize)> = rows_under("DCIM", 1, &children, &open).into_iter().map(|r| (r.rel, r.depth)).collect();
        assert_eq!(r, [("DCIM/Camera".into(), 1), ("DCIM/Camera/2024".into(), 2), ("DCIM/Raw".into(), 1)]);
    }

    #[test]
    fn a_hidden_folder_shows_at_its_nearest_row() {
        let row = |rel: &str| Row { rel: rel.into(), name: rel.into(), depth: 0 };
        let rows = [row("DCIM"), row("DCIM/Camera"), row("Music")];
        assert_eq!(shown_at(&rows, "DCIM/Camera/2024"), Some(1));
        assert_eq!(shown_at(&rows, "DCIM/Raw"), Some(0));
        assert_eq!(shown_at(&rows, "DCIMX"), None, "deleted on the phone");
    }

    #[test]
    fn colors_stay_until_unticked() {
        let sel = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let mut colors = BTreeMap::new();
        assign_colors(&mut colors, &sel(&["B", "A", "C"]), 2);
        assert_eq!(colors, BTreeMap::from([("B".into(), 0), ("A".into(), 1), ("C".into(), 0)]), "least used first");
        assign_colors(&mut colors, &sel(&["A", "C"]), 2);
        assign_colors(&mut colors, &sel(&["A", "C", "D", "E"]), 2);
        assert_eq!(colors, BTreeMap::from([("A".into(), 1), ("C".into(), 0), ("D".into(), 0), ("E".into(), 1)]));
    }

    #[test]
    fn parse_selection_reads_old_and_new() {
        assert_eq!(parse_selection("/sdcard/DCIM"), ["DCIM"]);
        assert_eq!(parse_selection("/sdcard/DCIM/"), ["DCIM"]);
        assert!(parse_selection("/sdcard").is_empty());
        assert!(parse_selection("/storage/emulated/0/DCIM").is_empty());
        assert!(parse_selection("").is_empty());
        let sel = vec!["DCIM/Camera".to_string(), "Download".to_string(), "città è".to_string()];
        assert_eq!(parse_selection(&join_selection(&sel)), sel);
    }
}
