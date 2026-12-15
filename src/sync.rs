//! One-way incremental copy of a phone folder into a PC folder: new or changed files (by size and mtime) are pulled, nothing is ever deleted or written on the phone.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::adb::{self, Conn, ConnectError, Result};
use crate::paths;
use crate::storage::ROOT;

pub const RETRIES: u32 = 3;
/// How often and how far apart to try connecting when a run starts: about 14 s, since a phone that dropped off USB took up to 6 tries to come back.
const CONNECT_TRIES: u32 = 10;
const CONNECT_WAIT: Duration = Duration::from_millis(1500);
/// Same defaults as android-backup's exclude.txt; an `exclude.txt` next to the executable replaces them.
pub const DEFAULT_EXCLUDES: &str = "node_modules/\nbuild/\nlogs/\n*.tmp\n*.log\n**/.*\n**/.trashed-*\n**/.thumbnails/\n";
// ponytail: fixed per-file overhead (bytes) weighting progress/ETA so folders of tiny files don't read as 0%; calibrate if ETA drifts.
const FILE_COST: u64 = 64 * 1024;
const PART_SUFFIX: &str = ".rdp-part";
/// Weighted bytes per second assumed before any sync was measured (OnePlus 8 Pro over USB).
pub const DEFAULT_RATE: f64 = 40e6;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Connecting,
    Scanning,
    Copying,
    /// A dry run finished: `total_files` / `total_bytes` are what a sync would copy.
    Estimated,
    Done,
    Error,
    Stopped,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub running: bool,
    pub phase: Phase,
    pub message: String,
    pub total_files: u64,
    pub done_files: u64,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub current: String,
    pub failed: Vec<String>,
    pub log: Vec<String>,
    pub started: Option<Instant>,
    /// When the job began, for the log's elapsed-time stamps.
    pub t0: Option<Instant>,
    /// Set by `stop`; the job checks it per folder and per chunk.
    pub cancel: Arc<AtomicBool>,
    /// The job only estimates: it stops after comparing with the PC.
    pub dry_run: bool,
    /// Measured weighted bytes per second of the copy, set at Done when copying took at least 5 s.
    pub rate: Option<f64>,
}

impl Status {
    /// 0..=1, weighting each file by a fixed overhead on top of its bytes.
    pub fn progress(&self) -> f32 {
        let total = self.total_bytes + self.total_files * FILE_COST;
        if total == 0 {
            return if self.phase == Phase::Done { 1.0 } else { 0.0 };
        }
        ((self.done_bytes + self.done_files * FILE_COST) as f64 / total as f64) as f32
    }

    /// Bytes per second since copying started.
    pub fn speed(&self) -> Option<f64> {
        let secs = self.started?.elapsed().as_secs_f64();
        (self.phase == Phase::Copying && secs > 1.0).then(|| self.done_bytes as f64 / secs)
    }

    pub fn eta(&self) -> Option<Duration> {
        let secs = self.started?.elapsed().as_secs_f64();
        let p = self.progress() as f64;
        (self.phase == Phase::Copying && secs > 2.0 && p > 0.0).then(|| Duration::from_secs_f64(secs * (1.0 - p) / p))
    }

    fn log(&mut self, msg: impl Into<String>) {
        let secs = self.t0.map(|t| t.elapsed().as_secs()).unwrap_or(0);
        self.log.push(format!("[{:02}:{:02}] {}", secs / 60, secs % 60, msg.into()));
        if self.log.len() > 300 {
            self.log.remove(0);
        }
    }
}

pub type Shared = Arc<Mutex<Status>>;

/// How long copying `files` files of `bytes` bytes takes at `rate` weighted bytes per second.
pub fn estimate(bytes: u64, files: u64, rate: f64) -> Duration {
    Duration::from_secs_f64((bytes + files * FILE_COST) as f64 / rate)
}

/// The end state of a job the user stopped; a stopped estimate says nothing, since a new one follows.
fn stopped(mut s: Status) -> Status {
    s.phase = Phase::Stopped;
    if !s.dry_run {
        s.message = format!("Stopped. {} of {} files copied; Retry carries on.", s.done_files, s.total_files);
        let m = s.message.clone();
        s.log(m);
    }
    s
}

pub fn stop(status: &Shared) {
    status.lock().unwrap().cancel.store(true, Ordering::Relaxed);
}

/// The selection changed: a running estimate is stopped (it ends silently), a finished one is cleared so its numbers never show for the new selection. A real sync's status is left alone.
pub fn drop_estimate(status: &Shared) {
    let mut s = status.lock().unwrap();
    if s.dry_run && s.running {
        s.cancel.store(true, Ordering::Relaxed);
    } else if s.dry_run {
        *s = Status::default();
    }
}

fn stopping(status: &Shared) -> bool {
    status.lock().unwrap().cancel.load(Ordering::Relaxed)
}

fn with<R>(status: &Shared, f: impl FnOnce(&mut Status) -> R) -> R {
    f(&mut status.lock().unwrap())
}

pub fn load_excludes() -> Gitignore {
    let text = std::env::current_exe()
        .ok()
        .and_then(|exe| fs::read_to_string(exe.with_file_name("exclude.txt")).ok())
        // An installed Linux program sits in /usr/bin, where users cannot put files.
        .or_else(|| cfg!(target_os = "linux").then(|| fs::read_to_string(paths::config_dir()?.join("exclude.txt")).ok())?)
        .unwrap_or_else(|| DEFAULT_EXCLUDES.to_string());
    excludes_from(&text)
}

pub fn excludes_from(text: &str) -> Gitignore {
    let mut b = GitignoreBuilder::new("");
    for line in text.lines() {
        let _ = b.add_line(None, line);
    }
    b.build().unwrap_or_else(|_| Gitignore::empty())
}

/// Phone file → (size, mtime), keyed by path relative to /sdcard ("DCIM/Camera/a.jpg").
pub type Remote = BTreeMap<String, (u64, i64)>;

/// Every file below the `dirs` (paths relative to /sdcard), minus the excludes.
async fn scan(conn: &mut Conn, dirs: &[String], excludes: &Gitignore, status: &Shared) -> Result<Remote> {
    let mut files = Remote::new();
    let mut stack = dirs.to_vec();
    while let Some(rel_dir) = stack.pop() {
        if stopping(status) {
            return Err("stopped".into());
        }
        for e in adb::list_dir(conn, &format!("{ROOT}/{rel_dir}")).await? {
            let rel = format!("{rel_dir}/{}", e.name);
            if excludes.matched(&rel, e.is_dir).is_ignore() {
                continue;
            }
            if e.is_dir {
                stack.push(rel);
            } else {
                files.insert(rel, (e.size, e.mtime));
            }
        }
    }
    Ok(files)
}

pub fn local_path(pc_dir: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(pc_dir.to_path_buf(), |p, part| p.join(part))
}

/// A file needs pulling unless the PC copy has the same size and an mtime within 2 s (FAT/exFAT store 2 s steps).
pub fn needs_pull(local: &Path, size: u64, mtime: i64) -> bool {
    let Ok(meta) = fs::metadata(local) else { return true };
    let local_mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
    meta.len() != size || local_mtime.is_none_or(|t| (t - mtime).abs() > 2)
}

/// Stream one file into `<name>.rdp-part`, then rename it into place and stamp the phone's mtime, so a broken transfer never leaves a half file that looks complete.
async fn pull_file(conn: &mut Conn, remote: &str, local: &Path, mtime: i64, status: &Shared, base: u64) -> Result<()> {
    if let Some(parent) = local.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let mut part_name = local.file_name().unwrap_or_default().to_os_string();
    part_name.push(PART_SUFFIX);
    let part = local.with_file_name(part_name);
    let result = async {
        let mut file = fs::File::create(&part).map_err(|e| format!("create {}: {e}", part.display()))?;
        let mut buf = vec![0u8; 256 * 1024];
        let mut session = libadb::sync::open(conn, &mut buf).await.map_err(|e| format!("sync: {e}"))?;
        session.recv_start(remote).await.map_err(|e| format!("read {remote}: {e}"))?;
        let mut got = 0u64;
        while let Some(chunk) = session.recv_next().await.map_err(|e| format!("read {remote}: {e}"))? {
            if stopping(status) {
                return Err("stopped".into());
            }
            file.write_all(chunk).map_err(|e| format!("write {}: {e}", part.display()))?;
            got += chunk.len() as u64;
            with(status, |s| s.done_bytes = base + got);
        }
        session.quit().await.map_err(|e| format!("sync quit: {e}"))?;
        file.set_modified(UNIX_EPOCH + Duration::from_secs(mtime.max(0) as u64)).map_err(|e| format!("set time: {e}"))?;
        drop(file);
        fs::rename(&part, local).map_err(|e| format!("rename to {}: {e}", local.display()))
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

pub struct Job {
    pub serial: String,
    /// Phone folders relative to /sdcard; each lands at the same path under `pc_dir`.
    pub dirs: Vec<String>,
    /// `None` only for a dry run: everything counts as new.
    pub pc_dir: Option<PathBuf>,
    pub dry_run: bool,
}

/// Run a sync on its own thread and runtime, reporting into `status`.
pub fn start(job: Job, status: Shared) -> bool {
    {
        let mut s = status.lock().unwrap();
        if s.running {
            return false;
        }
        *s = Status { running: true, phase: Phase::Connecting, t0: Some(Instant::now()), dry_run: job.dry_run, ..Default::default() };
    }
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
        let result = rt.block_on(run(&job, &status));
        with(&status, |s| {
            if result.is_err() && s.cancel.load(Ordering::Relaxed) {
                *s = stopped(std::mem::take(&mut *s));
            } else if let Err(e) = result {
                s.phase = Phase::Error;
                s.message = e.clone();
                s.log(format!("error: {e}"));
            }
            s.running = false;
            s.current.clear();
        });
    });
    true
}

/// Connect, trying again when the phone does not answer: on Linux it sometimes drops off USB for a few seconds just as a connection opens. Not while another program holds the phone, since waiting does not change that.
async fn connect_patiently<T>(status: &Shared, tries: u32, wait: Duration, mut connect: impl AsyncFnMut() -> std::result::Result<T, ConnectError>) -> Result<T> {
    let mut attempt = 1;
    loop {
        let e = match connect().await {
            Ok(conn) => return Ok(conn),
            Err(e) => e,
        };
        if attempt == tries || matches!(e, ConnectError::InUse) {
            return Err(e.into());
        }
        with(status, |s| {
            s.message = "The phone did not answer, trying again…".into();
            s.log(format!("attempt {attempt}/{tries} failed: {e}"));
        });
        // Short naps, so Stop works at once.
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if stopping(status) {
                return Err(e.into());
            }
            tokio::time::sleep(wait.min(Duration::from_millis(100))).await;
        }
        attempt += 1;
    }
}

async fn run(job: &Job, status: &Shared) -> Result<()> {
    let pc_dir = match &job.pc_dir {
        Some(p) => p.as_path(),
        None if job.dry_run => Path::new(""),
        None => return Err("Choose a PC folder first.".into()),
    };
    with(status, |s| s.log(format!("Connecting to {}", job.serial)));
    let mut conn = connect_patiently(status, CONNECT_TRIES, CONNECT_WAIT, async || adb::connect(&job.serial).await).await?;
    let n = job.dirs.len();
    let folders = format!("{n} folder{}", if n == 1 { "" } else { "s" });
    with(status, |s| {
        s.phase = Phase::Scanning;
        s.message = if job.dry_run { format!("Checking {folders}…") } else { format!("Scanning {folders} ...") };
        s.log(format!("Scanning {}", job.dirs.iter().map(|d| format!("{ROOT}/{d}")).collect::<Vec<_>>().join(", ")));
    });
    let files = scan(&mut conn, &job.dirs, &load_excludes(), status).await?;
    let todo: Vec<(&String, &(u64, i64))> = files.iter().filter(|(rel, (size, mtime))| job.pc_dir.is_none() || needs_pull(&local_path(pc_dir, rel), *size, *mtime)).collect();
    let total: u64 = todo.iter().map(|(_, (size, _))| size).sum();
    with(status, |s| {
        s.log(format!("{} files on phone, {} new/changed ({:.1} MB)", files.len(), todo.len(), total as f64 / 1e6));
        s.total_files = todo.len() as u64;
        s.total_bytes = total;
        s.message.clear();
    });
    if job.dry_run {
        with(status, |s| s.phase = Phase::Estimated);
        return Ok(());
    }
    with(status, |s| {
        s.phase = Phase::Copying;
        s.started = Some(Instant::now());
    });

    let mut conn = Some(conn);
    let mut done = 0u64;
    for (rel, &(size, mtime)) in todo {
        if stopping(status) {
            return Err("stopped".into());
        }
        let remote = format!("{ROOT}/{rel}");
        let local = local_path(pc_dir, rel);
        with(status, |s| s.current = remote.clone());
        for attempt in 1..=RETRIES {
            let result = match conn.as_mut() {
                Some(c) => pull_file(c, &remote, &local, mtime, status, done).await,
                None => Err("phone not connected".into()),
            };
            let Err(e) = result else { break };
            if stopping(status) {
                return Err(e);
            }
            with(status, |s| s.log(format!("attempt {attempt}/{RETRIES} failed: {rel}: {e}")));
            if attempt == RETRIES {
                with(status, |s| s.failed.push(rel.clone()));
                break;
            }
            // The connection may be dead after a transfer error (cable, screen lock, adbd restart): start a fresh one.
            conn = None;
            tokio::time::sleep(Duration::from_secs(2 * attempt as u64)).await;
            match adb::connect(&job.serial).await {
                Ok(c) => conn = Some(c),
                Err(e) => with(status, |s| s.log(format!("reconnect failed: {e}"))),
            }
        }
        if conn.is_none() {
            return Err("Lost the phone. Reconnect it and press Retry: files already copied are skipped.".into());
        }
        done += size;
        with(status, |s| {
            s.done_bytes = done;
            s.done_files += 1;
        });
    }
    with(status, |s| {
        let secs = s.started.map_or(0.0, |t| t.elapsed().as_secs_f64());
        s.rate = (secs >= 5.0).then(|| (s.done_bytes + s.done_files * FILE_COST) as f64 / secs);
        s.phase = Phase::Done;
        s.message = format!("Done. {} copied, {} failed.", s.total_files - s.failed.len() as u64, s.failed.len());
        let m = s.message.clone();
        s.log(m);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_excludes_match_like_android_backup() {
        let ex = excludes_from(DEFAULT_EXCLUDES);
        assert!(ex.matched(".thumbnails", true).is_ignore());
        assert!(ex.matched("Camera/.hidden.jpg", false).is_ignore());
        assert!(ex.matched("a/.trashed-123-x.jpg", false).is_ignore());
        assert!(ex.matched("x.tmp", false).is_ignore());
        assert!(!ex.matched("Camera/IMG_1.jpg", false).is_ignore());
        assert!(!ex.matched("città è/照片.jpg", false).is_ignore());
    }

    #[test]
    fn needs_pull_compares_size_and_mtime() {
        let dir = std::env::temp_dir().join(format!("rdp-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.txt");
        assert!(needs_pull(&f, 3, 1_700_000_000), "missing file");
        let file = fs::File::create(&f).unwrap();
        file.set_len(3).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000)).unwrap();
        drop(file);
        assert!(!needs_pull(&f, 3, 1_700_000_000));
        assert!(!needs_pull(&f, 3, 1_700_000_002), "2 s tolerance");
        assert!(needs_pull(&f, 3, 1_700_000_010), "mtime changed");
        assert!(needs_pull(&f, 4, 1_700_000_000), "size changed");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn estimate_weights_files() {
        assert_eq!(estimate(40_000_000, 0, DEFAULT_RATE), Duration::from_secs(1));
        assert_eq!(estimate(0, 625, DEFAULT_RATE).as_secs(), 1, "625 files x 64 KiB ≈ 40 MB");
    }

    #[test]
    fn dry_run_stop_is_silent() {
        let s = Status { dry_run: true, ..Default::default() };
        assert_eq!(stopped(s).message, "");
        let s = Status { total_files: 4, done_files: 1, ..Default::default() };
        assert_eq!(stopped(s).message, "Stopped. 1 of 4 files copied; Retry carries on.");
    }

    #[test]
    fn drop_estimate_clears_or_stops_only_estimates() {
        let shared: Shared = Arc::new(Mutex::new(Status { dry_run: true, phase: Phase::Estimated, total_files: 5, total_bytes: 9, ..Default::default() }));
        drop_estimate(&shared);
        let s = shared.lock().unwrap().clone();
        assert_eq!((s.phase, s.total_files), (Phase::Idle, 0), "old numbers go away");
        *shared.lock().unwrap() = Status { dry_run: true, running: true, phase: Phase::Scanning, ..Default::default() };
        drop_estimate(&shared);
        let running = shared.lock().unwrap().running;
        assert!(running && stopping(&shared), "a running estimate is stopped, its thread ends it");
        *shared.lock().unwrap() = Status { phase: Phase::Done, total_files: 3, ..Default::default() };
        drop_estimate(&shared);
        assert_eq!(shared.lock().unwrap().total_files, 3, "a real sync's result stays");
    }

    #[test]
    fn progress_counts_files_and_bytes() {
        let mut s = Status { phase: Phase::Copying, total_files: 2, total_bytes: 0, ..Default::default() };
        assert_eq!(s.progress(), 0.0);
        s.done_files = 1;
        assert_eq!(s.progress(), 0.5, "tiny files still move the bar");
        assert_eq!(local_path(Path::new("D:/x"), "a/b c.jpg"), Path::new("D:/x").join("a").join("b c.jpg"));
    }

    /// Runs `connect_patiently` on scripted attempts: what it returned and how many attempts it made.
    fn attempts(status: &Shared, mut outcomes: Vec<std::result::Result<u8, ConnectError>>) -> (Result<u8>, usize) {
        let total = outcomes.len();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let result = rt.block_on(connect_patiently(status, 3, Duration::from_millis(1), async || outcomes.remove(0)));
        (result, total - outcomes.len())
    }

    #[test]
    fn connecting_waits_for_a_phone_that_dropped_off() {
        let lost = || Err(ConnectError::Failed("device not found".into()));
        let status = Shared::default();
        assert_eq!(attempts(&status, vec![lost(), Err(ConnectError::NoPermission), Ok(7)]), (Ok(7), 3), "udev may set the permission a moment after the phone is back");
        assert_eq!(attempts(&status, vec![Ok(7), lost()]), (Ok(7), 1));
        assert_eq!(attempts(&status, vec![lost(), lost(), lost(), Ok(7)]), (Err("device not found".into()), 3), "gives up with the real error");
        let (result, tries) = attempts(&status, vec![Err(ConnectError::InUse), Ok(7)]);
        assert!(result.is_err() && tries == 1, "waiting does not help while another program holds the phone");
    }

    #[test]
    fn stop_ends_the_wait_for_the_phone() {
        let status = Shared::default();
        status.lock().unwrap().cancel.store(true, Ordering::Relaxed);
        let (result, tries) = attempts(&status, vec![Err(ConnectError::Failed("device not found".into())), Ok(7)]);
        assert!(result.is_err() && tries == 1);
    }
}
