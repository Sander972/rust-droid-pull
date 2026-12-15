//! Where the app keeps its files, and how paths are shown, on each system.

use std::ffi::OsString;
use std::path::{MAIN_SEPARATOR_STR, PathBuf};

/// The folder for per-user settings on Linux: `$XDG_CONFIG_HOME`, else `~/.config`. The XDG spec says to ignore a value that is empty or not absolute.
pub fn xdg_config(xdg: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    xdg.map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| Some(PathBuf::from(home?).join(".config")))
}

/// The app's own settings folder.
pub fn config_dir() -> Option<PathBuf> {
    let var = std::env::var_os;
    let root = if cfg!(target_os = "linux") { xdg_config(var("XDG_CONFIG_HOME"), var("HOME")) } else { var("APPDATA").or_else(|| var("HOME")).map(PathBuf::from) };
    Some(root?.join("RustDroidPull"))
}

/// A path relative to /sdcard as it looks on this system.
pub fn show(rel: &str) -> String {
    rel.replace('/', MAIN_SEPARATOR_STR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xdg_config_falls_back_to_home() {
        let home = || Some("/home/a".into());
        assert_eq!(xdg_config(None, home()), Some("/home/a/.config".into()));
        assert_eq!(xdg_config(Some("".into()), home()), Some("/home/a/.config".into()));
        assert_eq!(xdg_config(Some("rel/dir".into()), home()), Some("/home/a/.config".into()));
        assert_eq!(xdg_config(None, None), None);
        #[cfg(unix)]
        assert_eq!(xdg_config(Some("/cfg".into()), home()), Some("/cfg".into()));
    }

    #[test]
    fn show_uses_the_system_separator() {
        assert_eq!(show("DCIM/Camera"), if cfg!(windows) { "DCIM\\Camera" } else { "DCIM/Camera" });
    }
}
