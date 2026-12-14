// Embeds assets/icon.ico as icon resource ID 1: Explorer shows it on the .exe and GPUI loads ID 1 for the window and taskbar icon.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new().set_icon("assets/icon.ico").compile().expect("embed icon");
    }
}
