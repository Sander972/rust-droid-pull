//! The udev rule that lets a Linux desktop user talk to the phone, and the command that installs it. The app only shows the command and never runs it.

/// The rule file as shipped in the Linux packages. The number must stay below 73, where systemd hands out `uaccess`.
pub const RULE: &str = include_str!("../packaging/linux/70-rustdroidpull.rules");
/// Installs the rule and applies it to phones already plugged in.
pub const INSTALL: &str = r#"echo 'SUBSYSTEM=="usb", ENV{ID_USB_INTERFACES}=="*:ff4201:*", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/70-rustdroidpull.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=usb"#;
pub const UNDO: &str = "sudo rm /etc/udev/rules.d/70-rustdroidpull.rules";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_installs_the_packaged_rule() {
        let rules: Vec<_> = RULE.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).collect();
        assert_eq!(rules.len(), 1);
        assert!(INSTALL.contains(&format!("echo '{}' |", rules[0])), "the rule, quoted whole");
        assert!(!INSTALL.contains('\n'), "pastes as one command");
        for command in [INSTALL, UNDO] {
            assert!(command.contains("/etc/udev/rules.d/70-rustdroidpull.rules"));
        }
    }
}
