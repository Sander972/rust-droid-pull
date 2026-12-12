//! Device smoke test without the UI: `cargo run --example probe -- [phone folder]`. Stop the adb server first (adb kill-server).

use rust_droid_pull::adb;

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| "/sdcard".into());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let phones = adb::list_phones().expect("usb");
        println!("phones: {phones:?}");
        let phone = phones.first().expect("no phone with USB debugging found");
        let mut conn = adb::connect(&phone.serial).await.expect("connect");
        println!("name: {}", adb::device_name(&mut conn).await);
        for e in adb::list_dir(&mut conn, &path).await.expect("list") {
            println!("{} {:>12} {} {}", if e.is_dir { 'd' } else { '-' }, e.size, e.mtime, e.name);
        }
    });
}
