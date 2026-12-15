//! What the app remembers between runs: ticked phone folders, where each one goes on the PC, and the look of the window.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::storage;
use crate::tree::{self, Route};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    System,
    Light,
    Dark,
}

impl Mode {
    pub const ALL: [(Mode, &str); 3] = [(Mode::System, "system"), (Mode::Light, "light"), (Mode::Dark, "dark")];
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Accent {
    #[default]
    Lime,
    Amber,
    Coral,
    Pink,
    Violet,
    Blue,
}

impl Accent {
    pub const ALL: [(Accent, &str); 6] = [(Accent::Lime, "lime"), (Accent::Amber, "amber"), (Accent::Coral, "coral"), (Accent::Pink, "pink"), (Accent::Violet, "violet"), (Accent::Blue, "blue")];
}

/// The name a value has in the settings file.
fn name<T: PartialEq>(all: &[(T, &'static str)], value: &T) -> &'static str {
    all.iter().find(|(v, _)| v == value).map_or("", |(_, n)| n)
}

fn named<T: Copy>(all: &[(T, &'static str)], name: &str) -> Option<T> {
    all.iter().find(|(_, n)| *n == name).map(|(v, _)| *v)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Phone folders to sync, relative to /sdcard.
    pub selection: Vec<String>,
    /// Where phone folders without their own PC folder go, at their phone path.
    pub root: PathBuf,
    /// Weighted bytes per second measured by the last long enough sync.
    pub rate: Option<f64>,
    pub mode: Mode,
    pub accent: Accent,
    /// See-through, blurred window background.
    pub glass: bool,
    pub motion: bool,
    /// Phone folder → its own PC folder; kept when the folder is unticked.
    pub dests: BTreeMap<String, PathBuf>,
}

pub fn defaults() -> Settings {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default();
    Settings { selection: vec![], root: home.join("PhoneBackup"), rate: None, mode: Mode::System, accent: Accent::default(), glass: !cfg!(target_os = "linux"), motion: system_motion(), dests: BTreeMap::new() }
}

/// The "Animation effects" switch of the Windows settings.
#[cfg(windows)]
pub fn system_motion() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, out: *mut i32, flags: u32) -> i32;
    }
    let mut on = 1;
    unsafe { SystemParametersInfoW(0x1042, 0, &mut on, 0) }; // SPI_GETCLIENTAREAANIMATION
    on != 0
}

#[cfg(not(windows))]
pub fn system_motion() -> bool {
    true
}

impl Settings {
    /// Read settings.txt. Lines 1 to 4 are those of version 0.2.0: phone folders (tab-separated), PC folder, measured sync rate, theme. Then come `key=value` lines, with one `dest=<phone path><TAB><PC path>` per folder; unknown keys are ignored.
    pub fn parse(text: &str, defaults: Settings) -> Settings {
        let mut s = defaults;
        let mut lines = text.lines();
        for rel in tree::parse_selection(lines.next().unwrap_or_default()) {
            storage::add_to_list(&mut s.selection, &rel); // a folder inside another ticked one would clash with it
        }
        if let Some(root) = lines.next().filter(|l| !l.is_empty()) {
            s.root = root.into();
        }
        s.rate = lines.next().and_then(|l| l.parse().ok()).filter(|r: &f64| r.is_normal() && *r > 0.).or(s.rate);
        s.mode = lines.next().and_then(|l| named(&Mode::ALL, l)).unwrap_or(s.mode);
        for (key, value) in lines.filter_map(|l| l.split_once('=')) {
            match key {
                "accent" => s.accent = named(&Accent::ALL, value).unwrap_or(s.accent),
                "glass" => s.glass = value == "on",
                "motion" => s.motion = value == "on",
                "dest" => {
                    if let Some((rel, dest)) = value.split_once('\t').filter(|(rel, dest)| !rel.is_empty() && !dest.is_empty()) {
                        s.dests.insert(rel.into(), dest.into());
                    }
                }
                _ => {}
            }
        }
        // Only a file edited by hand can hold a clash: those folders go back to the default.
        while let Some((a, b)) = tree::first_clash(&s.routes()).map(|(a, b)| (a.rel.clone(), b.rel.clone())) {
            if s.dests.remove(&a).is_none() & s.dests.remove(&b).is_none() {
                break;
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let on = |v| if v { "on" } else { "off" };
        let rate = self.rate.map(|r| r.to_string()).unwrap_or_default();
        let dests: String = self.dests.iter().map(|(rel, dest)| format!("dest={rel}\t{}\n", dest.display())).collect();
        format!("{}\n{}\n{rate}\n{}\naccent={}\nglass={}\nmotion={}\n{dests}", tree::join_selection(&self.selection), self.root.display(), name(&Mode::ALL, &self.mode), name(&Accent::ALL, &self.accent), on(self.glass), on(self.motion))
    }

    /// One route per ticked folder, sorted by phone path.
    pub fn routes(&self) -> Vec<Route> {
        let mut routes: Vec<Route> = self.selection.iter().map(|rel| Route { rel: rel.clone(), dest: self.dests.get(rel).cloned().unwrap_or_else(|| tree::join(&self.root, rel)) }).collect();
        routes.sort_by(|a, b| a.rel.cmp(&b.rel));
        routes
    }

    /// Apply an edit, or say why not: the error names the folder and who already uses it.
    pub fn changed(&self, edit: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
        let mut new = self.clone();
        edit(&mut new);
        if let Some((a, b)) = tree::first_clash(&new.routes()) {
            let (taken, by) = if self.routes().contains(b) { (a, b) } else { (b, a) };
            return Err(if taken.dest == by.dest { format!("{} is already used for {}", taken.dest.display(), by.rel) } else { format!("{} overlaps with {}, used for {}", taken.dest.display(), by.dest.display(), by.rel) });
        }
        Ok(new)
    }

    /// Tick or untick. If a remembered destination now clashes it is dropped; if the default clashes too, that is the error.
    pub fn toggled(&self, rel: &str) -> Result<Settings, String> {
        self.changed(|s| {
            tree::toggle(&mut s.selection, rel);
            if tree::first_clash(&s.routes()).is_some() {
                s.dests.remove(rel);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn with(selection: &[&str], dests: &[(&str, &str)]) -> Settings {
        Settings { selection: selection.iter().map(|s| s.to_string()).collect(), dests: dests.iter().map(|(rel, dest)| (rel.to_string(), dest.into())).collect(), root: "D:/B".into(), ..defaults() }
    }

    #[test]
    fn version_0_2_0_settings_keep_their_destinations() {
        let s = Settings::parse("DCIM/Camera\tDownload\nD:\\B\n41000000\ndark\n", defaults());
        assert_eq!(s.routes(), [Route { rel: "DCIM/Camera".into(), dest: Path::new("D:\\B").join("DCIM").join("Camera") }, Route { rel: "Download".into(), dest: Path::new("D:\\B").join("Download") }]);
        assert!(s.mode == Mode::Dark && s.rate == Some(41e6) && s.accent == Accent::Lime);
        assert_eq!(Settings::parse("", defaults()), defaults(), "a first run");
    }

    #[test]
    fn settings_round_trip() {
        let s = Settings { rate: Some(36279329.98404049), mode: Mode::Light, accent: Accent::Violet, glass: !defaults().glass, motion: !defaults().motion, ..with(&["DCIM", "città è"], &[("DCIM", "E:/My Photos"), ("città è", "E:/città è"), ("Movies", "E:/Videos")]) };
        assert_eq!(Settings::parse(&format!("{}future=1\n", s.to_text()), defaults()), s);
    }

    #[test]
    fn a_taken_folder_is_refused() {
        let s = with(&["DCIM", "Movies"], &[("DCIM", "E:/Photos")]);
        let e = s.changed(|s| drop(s.dests.insert("Movies".into(), "E:/Photos".into()))).unwrap_err();
        assert!(e.contains("Photos") && e.contains("DCIM"), "{e}");
        let e = s.changed(|s| s.root = "E:/Photos/Phone".into()).unwrap_err();
        assert!(e.contains("Phone") && e.contains("DCIM"), "the default of Movies would land inside: {e}");
        assert!(s.changed(|s| s.root = "E:/Phone".into()).is_ok());
    }

    #[test]
    fn ticking_drops_a_remembered_clash() {
        let s = with(&["DCIM"], &[("DCIM", "E:/Photos"), ("Movies", "E:/Photos")]).toggled("Movies").unwrap();
        assert_eq!(s.routes(), [Route { rel: "DCIM".into(), dest: "E:/Photos".into() }, Route { rel: "Movies".into(), dest: Path::new("D:/B").join("Movies") }]);
        let e = with(&["DCIM"], &[("DCIM", "D:/B/Movies")]).toggled("Movies").unwrap_err();
        assert!(e.contains("DCIM"), "the default is taken too: {e}");
        let s = with(&["DCIM"], &[("DCIM", "E:/Photos")]).toggled("DCIM").unwrap();
        assert!(s.routes().is_empty() && s.dests.contains_key("DCIM"), "unticking keeps the destination");
    }

    #[test]
    fn a_clashing_file_loads_with_defaults() {
        let s = Settings::parse("DCIM\tMovies\tMusic\nD:/B\n\nsystem\ndest=DCIM\tE:/X\ndest=Movies\tE:/X\ndest=Music\tE:/Music\n", defaults());
        assert_eq!(s.dests.keys().collect::<Vec<_>>(), ["Music"]);
        assert_eq!(Settings::parse("DCIM/Camera\tDCIM\nD:/B\n", defaults()).selection, ["DCIM"], "a folder inside another ticked one would clash with it");
    }
}
