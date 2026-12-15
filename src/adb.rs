//! Talking to the phone: USB discovery with nusb, then libadb's wire protocol directly (no adb.exe). The phone's USB interface can only be claimed by one program, so the adb server must not be running.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use libadb::auth::Authenticator;
use libadb::keys::rsa::rand_core::OsRng;
use libadb::keys::{AdbKey, KeyName, store};
use libadb::sync::{self, DirEntryV2};
use libadb::transport::nusb::{UsbConnectError, UsbTransport, connect_by_selector};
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

/// Whether an adb server is listening on its fixed local port. A running server claims every phone it sees, so this tells the phone is taken without touching USB.
pub fn adb_server_running() -> bool {
    std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], 5037).into(), std::time::Duration::from_millis(200)).is_ok()
}

/// Write a new file that only its owner can read (Windows already keeps the home folder private). The mode is set on creation, so others can never read it, not even briefly.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(path)?, bytes)
}

/// The key adb itself uses (`$ANDROID_USER_HOME/adbkey`, else `~/.android/adbkey`), so a phone that already trusts this PC does not ask again.
fn host_key() -> Result<AdbKey> {
    let dir = match std::env::var_os("ANDROID_USER_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).ok_or("cannot find the home folder")?).join(".android"),
    };
    let name = format!("{}@RustDroidPull", std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "user".into()));
    let name = KeyName::new(&name).map_err(|e| e.to_string())?;
    let err = |e: &dyn std::fmt::Display| format!("adb key in {}: {e}", dir.display());
    if !dir.join("adbkey").exists() {
        // libadb 0.9 cannot create a key on Windows: its store walks the path and fails on mkdir of the drive prefix ("C:"). Write it here; the store only reads it.
        std::fs::create_dir_all(&dir).map_err(|e| err(&e))?;
        let key = AdbKey::generate(&mut OsRng, name).map_err(|e| err(&e))?;
        write_private(&dir.join("adbkey"), key.to_pkcs8_pem().map_err(|e| err(&e))?.as_bytes()).map_err(|e| err(&e))?;
        std::fs::write(dir.join("adbkey.pub"), key.public_key_line()).map_err(|e| err(&e))?;
    }
    store::load_or_generate(&dir, &mut OsRng, name).map_err(|e| err(&e))
}

/// Why connecting failed. `InUse`: another program, normally the adb server, holds the phone's USB interface. `NoPermission`: Linux does not let this user open the USB device ([`crate::udev`] fixes it).
#[derive(Debug)]
pub enum ConnectError {
    InUse,
    NoPermission,
    Failed(String),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InUse => f.write_str("The phone is in use by another program: stop the adb server (adb kill-server) and close Android Studio/scrcpy."),
            Self::NoPermission => f.write_str("Linux is blocking access to the phone's USB device."),
            Self::Failed(e) => f.write_str(e),
        }
    }
}

impl From<ConnectError> for String {
    fn from(e: ConnectError) -> String {
        e.to_string()
    }
}

/// The host key, recording the moment the phone rejects it: the handshake then sends the public key, which puts the "Allow USB debugging?" dialog on the phone and waits until it is accepted.
struct WatchedKey {
    key: AdbKey,
    prompted: Arc<AtomicBool>,
}

impl Authenticator for WatchedKey {
    type Error = <AdbKey as Authenticator>::Error;

    fn sign(&mut self, token: &[u8]) -> impl Future<Output = std::result::Result<Vec<u8>, Self::Error>> {
        self.key.sign(token)
    }

    fn public_key(&self) -> &[u8] {
        self.key.public_key()
    }

    fn offer_public_key(&self) -> bool {
        self.prompted.store(true, Ordering::Relaxed);
        true
    }
}

pub async fn connect(serial: &str) -> std::result::Result<Conn, ConnectError> {
    connect_watched(serial, Arc::default()).await
}

fn connect_error(e: UsbConnectError) -> ConnectError {
    match e {
        UsbConnectError::Claim(_) => ConnectError::InUse,
        UsbConnectError::Open(e) if cfg!(target_os = "linux") && e.kind() == std::io::ErrorKind::PermissionDenied => ConnectError::NoPermission,
        e => ConnectError::Failed(e.to_string()),
    }
}

/// Like `connect`, setting `prompted` while the phone shows its USB debugging dialog (the call then waits for the user).
pub async fn connect_watched(serial: &str, prompted: Arc<AtomicBool>) -> std::result::Result<Conn, ConnectError> {
    let key = host_key().map_err(ConnectError::Failed)?;
    let transport = connect_by_selector(UsbSelector::Serial(serial)).map_err(connect_error)?;
    Connection::connect(transport, WatchedKey { key, prompted }, HostBanner::Features(&[Feature::ShellV2, Feature::StatV2, Feature::LsV2, Feature::SendrecvV2]), ConnectionConfig::new())
        .await
        .map_err(|e| ConnectError::Failed(format!("connect: {e} (unlock the phone and accept the USB debugging prompt)")))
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

#[cfg(test)]
mod tests {
    use std::io::{Error, ErrorKind};

    use super::*;

    #[test]
    fn blocked_usb_is_told_apart_from_other_failures() {
        let blocked = connect_error(UsbConnectError::Open(Error::from(ErrorKind::PermissionDenied)));
        // On Windows the udev advice would be wrong.
        assert!(if cfg!(target_os = "linux") { matches!(blocked, ConnectError::NoPermission) } else { matches!(blocked, ConnectError::Failed(_)) });
        assert!(matches!(connect_error(UsbConnectError::Open(Error::from(ErrorKind::NotFound))), ConnectError::Failed(_)));
        assert!(matches!(connect_error(UsbConnectError::Claim(Error::from(ErrorKind::ResourceBusy))), ConnectError::InUse));
    }

    #[cfg(unix)]
    #[test]
    fn private_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("rdp-key-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        super::write_private(&path, b"secret").unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read(&path).unwrap(), b"secret");
        std::fs::remove_file(&path).unwrap();
    }
}
