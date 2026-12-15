#!/bin/sh
# Pack the release build: packaging/linux/tarball.sh <version>  ->  target/linux/RustDroidPull-<version>-linux-x86_64.tar.gz
set -eu
cd "$(dirname "$0")/../.."
name="RustDroidPull-$1-linux-x86_64"
out=target/linux
rm -rf "$out/$name"
mkdir -p "$out/$name"
install -s -m 755 target/release/RustDroidPull "$out/$name/"
install -m 644 assets/icon.png LICENSE packaging/linux/README.txt packaging/linux/70-rustdroidpull.rules "$out/$name/"
tar -C "$out" --owner=0 --group=0 -czf "$out/$name.tar.gz" "$name"
rm -rf "$out/$name"
echo "$out/$name.tar.gz"
