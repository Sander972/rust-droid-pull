//! Talking to the phone: USB discovery with nusb, then libadb's wire protocol directly (no adb.exe). The phone's USB interface can only be claimed by one program, so the adb server must not be running.

use std::path::PathBuf;

use libadb::keys::rsa::rand_core::OsRng;
use libadb::keys::{AdbKey, KeyName, store};
use libadb::sync::{self, DirEntryV2};
use libadb::transport::nusb::{UsbTransport, connect_by_selector};
use libadb::uri::UsbSelector;
use libadb::{Connection, ConnectionConfig, Feature, HostBanner};

pub type Result<T> = std::result::Result<T, String>;
pub type Conn = Connection<UsbTransport>;

/// A phone seen on USB, identified without claiming it (so listing never disturbs a running transfer).
#[derive(Clone, Debug, PartialEq)]
pub struct Phone {
    pub serial: String,
    pub label: String,
}

/// One directory entry on the phone.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: i64,
}

/// USB devices exposing an ADB interface (class 0xff, subclass 0x42, protocol 0x01).
pub fn list_phones() -> Result<Vec<Phone>> {
    let devices = nusb::list_devices().map_err(|e| format!("USB enumeration failed: {e}"))?;
    Ok(devices
        .filter(|d| d.interfaces().any(|i| (i.class(), i.subclass(), i.protocol()) == (0xff, 0x42, 0x01)))
        .filter_map(|d| {
            let serial = d.serial_number()?.to_string();
            let name = [d.manufacturer_string(), d.product_string()].into_iter().flatten().collect::<Vec<_>>().join(" ");
            Some(Phone { label: if name.is_empty() { serial.clone() } else { format!("{name} ({serial})") }, serial })
        })
        .collect())
}

/// The key adb itself uses (`~/.android/adbkey`), so a phone that already trusts this PC does not ask again.
fn host_key() -> Result<AdbKey> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).ok_or("cannot find the home folder")?;
    let dir = PathBuf::from(home).join(".android");
    let name = format!("{}@RustDroidPull", std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "user".into()));
    store::load_or_generate(&dir, &mut OsRng, KeyName::new(&name).map_err(|e| e.to_string())?).map_err(|e| format!("adb key in {}: {e}", dir.display()))
}

pub async fn connect(serial: &str) -> Result<Conn> {
    let auth = host_key()?;
    let selector = UsbSelector::Serial(serial);
    let transport = connect_by_selector(selector).map_err(|e| {
        let msg = e.to_string();
        if msg.contains("claim") || msg.to_lowercase().contains("access") {
            format!("{msg}. The phone is in use by another program: stop the adb server (adb kill-server) and close Android Studio/scrcpy.")
        } else {
            msg
        }
    })?;
    Connection::connect(transport, auth, HostBanner::Features(&[Feature::ShellV2, Feature::StatV2, Feature::LsV2, Feature::SendrecvV2]), ConnectionConfig::new())
        .await
        .map_err(|e| format!("connect: {e} (unlock the phone and accept the USB debugging prompt)"))
}

/// Run a shell command and return its stdout.
pub async fn shell(conn: &mut Conn, command: &str) -> Result<String> {
    let mut rx = vec![0u8; 64 * 1024];
    let out = libadb::shell::v2::exec(conn, command, &mut rx).await.map_err(|e| format!("shell: {e}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The name shown in the phone's settings, falling back to the model.
pub async fn device_name(conn: &mut Conn) -> String {
    for cmd in ["settings get global device_name", "getprop ro.product.model"] {
        if let Ok(name) = shell(conn, cmd).await
            && !name.is_empty()
            && name != "null"
        {
            return name;
        }
    }
    "Android phone".into()
}

pub fn to_entry(e: &DirEntryV2) -> Option<Entry> {
    const S_IFMT: u32 = 0o170000;
    let kind = e.stat.mode.0 & S_IFMT;
    let name = String::from_utf8_lossy(&e.name).into_owned();
    // ponytail: symlinks and special files are skipped, like `find -type f/d`; follow them if a phone stores media behind links.
    if e.stat.error != 0 || name == "." || name == ".." || (kind != 0o040000 && kind != 0o100000) {
        return None;
    }
    Some(Entry { name, is_dir: kind == 0o040000, size: e.stat.size, mtime: e.stat.mtime })
}

/// List one directory (a trailing slash makes the phone follow a symlinked folder such as /sdcard).
pub async fn list_dir(conn: &mut Conn, path: &str) -> Result<Vec<Entry>> {
    let mut buf = vec![0u8; 64 * 1024];
    let mut session = sync::open(conn, &mut buf).await.map_err(|e| format!("sync: {e}"))?;
    let entries = session.list_v2(&format!("{}/", path.trim_end_matches('/'))).await.map_err(|e| format!("list {path}: {e}"))?;
    session.quit().await.map_err(|e| format!("sync quit: {e}"))?;
    let mut out: Vec<Entry> = entries.iter().filter_map(to_entry).collect();
    out.sort_by_key(|e| e.name.to_lowercase());
    Ok(out)
}
