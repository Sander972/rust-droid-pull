//! Headless sync for testing on a device: `cargo run --example pull -- <phone folder> <pc folder>`. Stop the adb server first (adb kill-server).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rust_droid_pull::{adb, sync, tree};

fn main() {
    let mut args = std::env::args().skip(1);
    let (phone_dir, pc_dir) = (args.next().expect("phone folder"), args.next().expect("pc folder"));
    let pc_dir = std::path::PathBuf::from(pc_dir);
    let routes = tree::parse_selection(&phone_dir).into_iter().map(|rel| tree::Route { dest: tree::join(&pc_dir, &rel), rel }).collect();
    let serial = adb::list_phones().expect("usb").first().expect("no phone").serial.clone();
    let status: sync::Shared = Arc::new(Mutex::new(sync::Status::default()));
    assert!(sync::start(sync::Job { serial, routes, dry_run: false }, status.clone()));
    let mut printed = 0;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let s = status.lock().unwrap().clone();
        for line in &s.log[printed.min(s.log.len())..] {
            println!("  {line}");
        }
        printed = s.log.len();
        println!("{:?} {}/{} files {:.1}/{:.1} MB {:.0}% speed {:?} MB/s eta {:?} {}", s.phase, s.done_files, s.total_files, s.done_bytes as f64 / 1e6, s.total_bytes as f64 / 1e6, s.progress() * 100.0, s.speed().map(|v| (v / 1e5).round() / 10.0), s.eta().map(|d| d.as_secs()), s.current);
        if !s.running {
            println!("failed: {:?}", s.failed);
            break;
        }
    }
}
