//! Sync folder selection: tick states, the rows of the lazy phone folder tree, and the settings line that stores the selection.

use std::collections::{HashMap, HashSet};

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
    fn add(dir: &str, depth: usize, children: &HashMap<String, Vec<String>>, open: &HashSet<String>, out: &mut Vec<Row>) {
        for name in children.get(dir).into_iter().flatten() {
            let rel = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
            out.push(Row { rel: rel.clone(), name: name.clone(), depth });
            if open.contains(&rel) {
                add(&rel, depth + 1, children, open, out);
            }
        }
    }
    let mut out = vec![];
    add("", 0, children, open, &mut out);
    out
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

#[cfg(test)]
mod tests {
    use super::*;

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
