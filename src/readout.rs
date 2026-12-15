//! What the control band of the Sync page says and does in each state, how sizes and times read, and the current copy speed.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::storage;
use crate::sync::{self, Folder, Phase, Status};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hub {
    NoPhone,
    Idle,
    Ready,
    Checking,
    Copying,
    Stopped,
    Done,
}

/// What the main button does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Sync,
    Stop,
    Resume,
    Retry,
    Recheck,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::Sync => "Sync to PC",
            Action::Stop => "Stop",
            Action::Resume => "Resume",
            Action::Retry => "Retry",
            Action::Recheck => "Check again",
        }
    }
}

pub struct View<'a> {
    pub connected: bool,
    pub ticked: usize,
    /// An estimate runs or is due.
    pub checking: bool,
    /// A storage scan or delete holds the phone.
    pub blocked: bool,
    pub status: &'a Status,
    /// Weighted bytes per second, for the time a sync will take.
    pub rate: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Readout {
    pub hub: Hub,
    pub big: String,
    pub unit: &'static str,
    pub sub: String,
    pub action: Action,
    pub enabled: bool,
    /// Offer the failed files and the log.
    pub details: bool,
}

/// Whether the numbers on screen are about to be replaced: an estimate runs, or one is `due` and nothing else runs.
pub fn checking(s: &Status, due: bool) -> bool {
    if s.running { s.dry_run } else { due }
}

pub fn readout(v: &View) -> Readout {
    let s = v.status;
    let (real, failed) = (!s.dry_run, s.failed.len() as u64);
    let out = |hub, big: &str, unit, sub: String, action| Readout { hub, big: big.into(), unit, sub, action, enabled: true, details: false };
    let off = |r: Readout| Readout { enabled: false, ..r };
    let details = |r: Readout| Readout { details: true, ..r };
    let checking = || out(Hub::Checking, "Checking", "…", format!("{} on the phone", count(v.ticked as u64, "folder")), Action::Sync);
    let broken = || details(out(Hub::Stopped, "Stopped", "", s.message.clone(), Action::Retry));

    if s.running && real && s.phase != Phase::Copying {
        out(Hub::Checking, "Starting", "…", if s.message.is_empty() { "Connecting to the phone".into() } else { s.message.clone() }, Action::Stop)
    } else if s.running && real {
        let sub = format!("{} of {} · {} of {}", s.done_files, count(s.total_files, "file"), size(s.done_bytes), size(s.total_bytes));
        match s.eta() {
            Some(left) => out(Hub::Copying, &clock(left), "left", sub, Action::Stop),
            None => out(Hub::Copying, "Copying", "…", sub, Action::Stop),
        }
    } else if !v.connected && real && s.phase == Phase::Error {
        off(broken())
    } else if !v.connected {
        off(out(Hub::NoPhone, "No phone", "", "Waiting for a USB connection".into(), Action::Sync))
    } else if v.ticked == 0 {
        off(out(Hub::Idle, "Pick folders", "", "Nothing is ticked on the phone yet".into(), Action::Sync))
    } else if v.blocked {
        off(out(Hub::Idle, "Phone is busy", "", "Waiting for the Storage page to finish".into(), Action::Sync))
    } else if v.checking {
        checking()
    } else {
        match s.phase {
            Phase::Error if real => broken(),
            Phase::Error => out(Hub::Idle, "Could not check", "", s.message.clone(), Action::Recheck),
            Phase::Stopped if real => out(Hub::Stopped, "Stopped", "", format!("{} of {} copied · the rest is still on the phone", s.done_files, count(s.total_files, "file")), Action::Resume),
            Phase::Done if failed > 0 => details(out(Hub::Stopped, &format!("{} failed", count(failed, "file")), "", format!("{} of {} copied", s.total_files.saturating_sub(failed), count(s.total_files, "file")), Action::Retry)),
            Phase::Done => out(Hub::Done, "Done", "", format!("{} · {} in {}", count(s.total_files, "file"), size(s.total_bytes), rough(s.took.unwrap_or_default())), Action::Recheck),
            Phase::Estimated if s.total_files == 0 => out(Hub::Idle, "Up to date", "", format!("Nothing new in {}", count(v.ticked as u64, "folder")), Action::Recheck),
            Phase::Estimated => out(Hub::Ready, &size(s.total_bytes), "", format!("{} · about {}", count(s.total_files, "new or changed file"), rough(sync::estimate(s.total_bytes, s.total_files, v.rate))), Action::Sync),
            _ => checking(),
        }
    }
}

/// What a row says about its folder.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    None,
    /// In the colour of the folder.
    Text(String),
    Muted(String),
    Bad(String),
    /// The PC folder does not exist yet.
    New,
}

/// The status of a ticked folder, and how many of its files failed.
fn folder<'a>(s: &'a Status, rel: &str) -> Option<(&'a Folder, u64)> {
    let failed = || s.failed.iter().filter(|f| storage::covered(&[rel.to_string()], f)).count() as u64;
    s.folders.iter().find(|f| f.rel == rel).map(|f| (f, failed()))
}

/// At the phone end: what is new there, or how far copying is.
pub fn phone_note(s: &Status, rel: &str) -> Note {
    let Some((f, failed)) = folder(s, rel) else { return Note::None };
    if s.dry_run {
        if f.files == 0 { Note::Muted("up to date".into()) } else { Note::Text(format!("{} new · {}", f.files, size(f.bytes))) }
    } else if failed > 0 {
        Note::Bad(format!("{failed} failed"))
    } else if f.done_files == f.files {
        Note::Text("✓".into())
    } else if f.done_files > 0 || f.done_bytes > 0 {
        Note::Text(format!("{} / {}", f.done_files, f.files))
    } else {
        Note::Text(format!("{} new", f.files))
    }
}

/// At the PC end: the file arriving, how many have arrived, or that the folder is new.
pub fn pc_note(s: &Status, rel: &str) -> Note {
    let Some((f, failed)) = folder(s, rel) else { return Note::None };
    if s.live.is_some_and(|i| s.folders[i].rel == rel) {
        Note::Muted(s.current.rsplit('/').next().unwrap_or_default().into())
    } else if f.files > 0 && f.done_files == f.files {
        Note::Text(format!("+{}", f.files - failed.min(f.files)))
    } else if !f.exists {
        Note::New
    } else {
        Note::None
    }
}

/// How the line of a folder is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trace {
    Planned,
    Checking,
    /// Data flows through it now.
    Copying,
    /// Copied, or nothing to copy.
    Finished,
}

pub fn trace(s: &Status, rel: &str, checking: bool) -> Trace {
    if checking || (s.running && s.phase != Phase::Copying) {
        return Trace::Checking;
    }
    match folder(s, rel) {
        Some((f, _)) if s.running && s.live.is_some_and(|i| s.folders[i].rel == f.rel) => Trace::Copying,
        Some((f, _)) if f.done_files == f.files => Trace::Finished,
        _ => Trace::Planned,
    }
}

/// "1 file", "303 files".
fn count(n: u64, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

pub fn size(bytes: u64) -> String {
    match bytes as f64 {
        0. => "0 B".into(),
        b if b >= 999.5e6 => format!("{:.2} GB", b / 1e9),
        b if b >= 999.5e3 => format!("{:.0} MB", b / 1e6),
        b => format!("{:.0} KB", (b / 1e3).max(1.)),
    }
}

/// Time left, rounded up: "0:40", "12:05", "1:02:05".
pub fn clock(d: Duration) -> String {
    let s = d.as_secs_f64().ceil() as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// A duration in one unit: "45 s", "12 min".
fn rough(d: Duration) -> String {
    let s = d.as_secs_f64();
    if s < 59.5 { format!("{:.0} s", s.max(1.)) } else { format!("{:.0} min", s / 60.) }
}

/// Bytes per second over the last 2 s, so the traces follow the real speed and not the average since the start.
#[derive(Default)]
pub struct Speed(VecDeque<(Instant, u64)>);

impl Speed {
    const WINDOW: Duration = Duration::from_secs(2);

    pub fn push(&mut self, now: Instant, done_bytes: u64) {
        if self.0.back().is_some_and(|&(_, last)| done_bytes < last) {
            self.0.clear(); // a new sync
        }
        self.0.push_back((now, done_bytes));
        while self.0.front().is_some_and(|&(at, _)| now.duration_since(at) > Self::WINDOW) {
            self.0.pop_front();
        }
    }

    pub fn rate(&self) -> Option<f64> {
        let (&(t0, b0), &(t1, b1)) = (self.0.front()?, self.0.back()?);
        let secs = t1.duration_since(t0).as_secs_f64();
        (secs > 0.).then(|| (b1 - b0) as f64 / secs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1_910_000_000;

    /// (hub, big, unit, sub, action, enabled, details) for a connected phone with 3 ticked folders, unless `change` says otherwise.
    fn says(status: Status, change: impl FnOnce(&mut View)) -> (Hub, String, &'static str, String, Action, bool, bool) {
        let mut v = View { connected: true, ticked: 3, checking: false, blocked: false, status: &status, rate: 40e6 };
        change(&mut v);
        let r = readout(&v);
        (r.hub, r.big, r.unit, r.sub, r.action, r.enabled, r.details)
    }

    fn real(phase: Phase) -> Status {
        Status { phase, total_files: 303, total_bytes: GB, ..Default::default() }
    }

    fn estimate(phase: Phase, files: u64, bytes: u64) -> Status {
        Status { dry_run: true, phase, total_files: files, total_bytes: bytes, ..Default::default() }
    }

    #[test]
    fn every_state_has_its_words() {
        use Action::*;
        let same = |_: &mut View| {};
        let started = |secs| Instant::now().checked_sub(Duration::from_secs_f64(secs));
        let row = |hub, big: &str, unit, sub: &str, action, enabled, details| (hub, big.to_string(), unit, sub.to_string(), action, enabled, details);

        let s = Status { running: true, message: "Scanning 3 folders ...".into(), ..real(Phase::Scanning) };
        assert_eq!(says(s, same), row(Hub::Checking, "Starting", "…", "Scanning 3 folders ...", Stop, true, false));
        let s = Status { running: true, done_files: 4, done_bytes: 20_000_000, started: started(0.5), ..real(Phase::Copying) };
        assert_eq!(says(s, same), row(Hub::Copying, "Copying", "…", "4 of 303 files · 20 MB of 1.91 GB", Stop, true, false));
        // A third done after 19.8 s: 39.6 s to go.
        let s = Status { running: true, done_files: 101, done_bytes: GB / 3, started: started(19.8), ..real(Phase::Copying) };
        assert_eq!(says(s, same), row(Hub::Copying, "0:40", "left", "101 of 303 files · 637 MB of 1.91 GB", Stop, true, false));
        assert_eq!(says(Status { message: "Lost the phone.".into(), ..real(Phase::Error) }, |v| v.connected = false), row(Hub::Stopped, "Stopped", "", "Lost the phone.", Retry, false, true));
        assert_eq!(says(real(Phase::Done), |v| v.connected = false), row(Hub::NoPhone, "No phone", "", "Waiting for a USB connection", Sync, false, false));
        assert_eq!(says(real(Phase::Done), |v| v.ticked = 0), row(Hub::Idle, "Pick folders", "", "Nothing is ticked on the phone yet", Sync, false, false));
        assert_eq!(says(Status::default(), |v| v.blocked = true), row(Hub::Idle, "Phone is busy", "", "Waiting for the Storage page to finish", Sync, false, false));
        assert_eq!(says(real(Phase::Done), |v| v.checking = true), row(Hub::Checking, "Checking", "…", "3 folders on the phone", Sync, true, false));
        assert_eq!(says(Status { message: "Cannot use X.".into(), ..real(Phase::Error) }, same), row(Hub::Stopped, "Stopped", "", "Cannot use X.", Retry, true, true));
        assert_eq!(says(Status { done_files: 40, ..real(Phase::Stopped) }, same), row(Hub::Stopped, "Stopped", "", "40 of 303 files copied · the rest is still on the phone", Resume, true, false));
        assert_eq!(says(Status { done_files: 303, failed: vec!["a".into(), "b".into(), "c".into()], ..real(Phase::Done) }, same), row(Hub::Stopped, "3 files failed", "", "300 of 303 files copied", Retry, true, true));
        assert_eq!(says(Status { done_files: 303, took: Some(Duration::from_secs(45)), ..real(Phase::Done) }, same), row(Hub::Done, "Done", "", "303 files · 1.91 GB in 45 s", Recheck, true, false));
        assert_eq!(says(estimate(Phase::Estimated, 0, 0), same), row(Hub::Idle, "Up to date", "", "Nothing new in 3 folders", Recheck, true, false));
        assert_eq!(says(estimate(Phase::Estimated, 5000, GB), same), row(Hub::Ready, "1.91 GB", "", "5000 new or changed files · about 56 s", Sync, true, false));
        assert_eq!(says(Status { message: "device not found".into(), ..estimate(Phase::Error, 0, 0) }, same), row(Hub::Idle, "Could not check", "", "device not found", Recheck, true, false));
        assert_eq!(says(Status::default(), same), row(Hub::Checking, "Checking", "…", "3 folders on the phone", Sync, true, false));
    }

    #[test]
    fn one_file_is_singular() {
        assert_eq!(says(estimate(Phase::Estimated, 1, 5_000_000), |_| {}).3, "1 new or changed file · about 1 s");
        assert_eq!(says(Status { total_files: 2, failed: vec!["a".into()], ..real(Phase::Done) }, |_| {}).1, "1 file failed");
        assert_eq!(says(estimate(Phase::Estimated, 0, 0), |v| v.ticked = 1).3, "Nothing new in 1 folder");
        assert_eq!(says(Status { total_files: 1, took: Some(Duration::ZERO), ..real(Phase::Done) }, |_| {}).3, "1 file · 1.91 GB in 1 s");
    }

    #[test]
    fn a_lost_phone_stops_the_show() {
        let s = Status { done_files: 4, message: "Lost the phone. Reconnect it and press Retry: files already copied are skipped.".into(), ..real(Phase::Error) };
        let (hub, _, _, sub, _, enabled, _) = says(s, |v| v.connected = false);
        assert!(hub == Hub::Stopped && !enabled && sub.starts_with("Lost the phone"));
    }

    #[test]
    fn folders_say_how_far_they_are() {
        let folder = |rel: &str, files, done_files, exists| Folder { rel: rel.into(), files, bytes: files * 1_000_000, done_files, exists, ..Default::default() };
        let folders = vec![folder("A", 254, 254, true), folder("B", 254, 40, true), folder("C", 3, 0, false), folder("D", 0, 0, true)];
        let notes = |s: &Status| folders.iter().map(|f| (phone_note(s, &f.rel), pc_note(s, &f.rel))).collect::<Vec<_>>();
        let text = |t: &str| Note::Text(t.into());
        let muted = |t: &str| Note::Muted(t.into());

        let s = Status { folders: folders.iter().map(|f| Folder { done_files: 0, ..f.clone() }).collect(), ..estimate(Phase::Estimated, 511, 1) };
        assert_eq!(notes(&s), [(text("254 new · 254 MB"), Note::None), (text("254 new · 254 MB"), Note::None), (text("3 new · 3 MB"), Note::New), (muted("up to date"), Note::None)]);
        let s = Status { running: true, live: Some(1), current: "/sdcard/B/x/IMG 1.jpg".into(), folders: folders.clone(), ..real(Phase::Copying) };
        assert_eq!(notes(&s), [(text("✓"), text("+254")), (text("40 / 254"), muted("IMG 1.jpg")), (text("3 new"), Note::New), (text("✓"), Note::None)]);
        let s = Status { folders: folders.clone(), failed: vec!["A/x.jpg".into(), "A/y.jpg".into(), "AA/z".into()], ..real(Phase::Done) };
        assert_eq!(notes(&s)[0], (Note::Bad("2 failed".into()), text("+252")));
        assert_eq!(phone_note(&s, "not in this sync"), Note::None);
        assert_eq!(phone_note(&Status::default(), "A"), Note::None);
    }

    #[test]
    fn a_queued_estimate_does_not_hide_a_running_sync() {
        assert!(!checking(&Status { running: true, ..real(Phase::Copying) }, true), "a folder was added on the Storage page meanwhile");
        assert!(checking(&Status { running: true, ..estimate(Phase::Scanning, 0, 0) }, false));
        assert!(checking(&real(Phase::Done), true) && !checking(&real(Phase::Done), false));
    }

    #[test]
    fn traces_move_only_while_data_flows() {
        let folder = |rel: &str, files, done_files| Folder { rel: rel.into(), files, done_files, exists: true, ..Default::default() };
        let folders = vec![folder("A", 2, 2), folder("B", 2, 1), folder("C", 2, 0)];
        let traces = |s: &Status, checking| ["A", "B", "C"].map(|rel| trace(s, rel, checking));
        use Trace::*;
        let copying = Status { running: true, live: Some(1), folders: folders.clone(), ..real(Phase::Copying) };
        assert_eq!(traces(&copying, false), [Finished, Copying, Planned]);
        for phase in [Phase::Error, Phase::Stopped] {
            assert_eq!(traces(&Status { folders: folders.clone(), ..real(phase) }, false), [Finished, Planned, Planned]);
        }
        assert_eq!(traces(&Status { running: true, ..real(Phase::Scanning) }, false), [Checking; 3]);
        assert_eq!(traces(&real(Phase::Done), true), [Checking; 3]);
        let estimated = Status { folders: vec![folder("A", 0, 0), folder("B", 2, 0)], ..estimate(Phase::Estimated, 2, 1) };
        assert_eq!(traces(&estimated, false), [Finished, Planned, Planned]);
        assert_eq!(traces(&Status::default(), false), [Planned; 3]);
    }

    #[test]
    fn sizes_and_times() {
        assert_eq!([GB, 235_400_000, 12_300, 400, 0].map(size), ["1.91 GB", "235 MB", "12 KB", "1 KB", "0 B"]);
        assert_eq!(size(999_700_000), "1.00 GB", "never 1000 MB");
        assert_eq!([39.6, 725., 3725.].map(|s| clock(Duration::from_secs_f64(s))), ["0:40", "12:05", "1:02:05"]);
    }

    #[test]
    fn speed_is_recent() {
        let t0 = Instant::now();
        let mut s = Speed::default();
        let mut done = 0;
        s.push(t0, done);
        assert_eq!(s.rate(), None, "one sample");
        for i in 1..=48 {
            done += if i <= 40 { 10_000_000 } else { 1_250_000 }; // 10 s at 40 MB/s, then 2 s at 5 MB/s
            s.push(t0 + Duration::from_millis(250 * i), done);
        }
        let rate = s.rate().unwrap();
        assert!((4.5e6..5.5e6).contains(&rate), "{rate}");
        s.push(t0 + Duration::from_secs(13), 1000);
        assert_eq!(s.rate(), None, "a new sync starts over");
    }
}
