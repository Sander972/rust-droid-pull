RustDroidPull for Linux (64-bit Intel/AMD, glibc 2.35 or newer: Ubuntu 22.04, Debian 12, Fedora 36)

Start it: ./RustDroidPull

If the app says Linux is blocking access to your phone, it shows the command that fixes it. You can also install the rule file from this folder yourself:

  sudo cp 70-rustdroidpull.rules /etc/udev/rules.d/ && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=usb

Settings: ~/.config/RustDroidPull/settings.txt
Your own exclude list: exclude.txt next to the program or in ~/.config/RustDroidPull (gitignore syntax)

The app needs a Vulkan graphics driver (usually already there). The Choose button needs a desktop portal (xdg-desktop-portal), which GNOME and KDE include.

https://github.com/Sander972/rust-droid-pull
