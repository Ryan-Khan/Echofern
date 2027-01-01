#!/usr/bin/env bash
# Run after cargo build --locked --release -p mystify --bin echofern.
set -euo pipefail
cd "$(dirname "$0")/../.."
out="${1:-$PWD/dist}"
target="${CARGO_TARGET_DIR:-$PWD/target}"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
arch="$(dpkg --print-architecture)"
stage="$(mktemp -d)"
trap 'rm -rf -- "$stage"' EXIT
mkdir -p "$out" "$stage/DEBIAN"
install -Dm755 "$target/release/echofern" "$stage/usr/bin/echofern"
install -Dm644 packaging/linux/echofern.desktop "$stage/usr/share/applications/echofern.desktop"
install -Dm644 assets/echofern.svg "$stage/usr/share/icons/hicolor/scalable/apps/echofern.svg"
install -Dm644 assets/logo-256.png "$stage/usr/share/icons/hicolor/256x256/apps/echofern.png"
docs="$stage/usr/share/doc/echofern"
install -Dm644 LICENSE "$docs/copyright"
install -m644 README.md THIRD_PARTY_LICENSES.md "$docs/"
cp -r licenses "$docs/"
deps="$(objdump -T "$target/release/echofern" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1)"
cat > "$stage/DEBIAN/control" <<CONTROL
Package: echofern
Version: $version
Section: sound
Priority: optional
Architecture: $arch
Maintainer: Echofern local build <echofern@localhost>
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Depends: libc6 (>= ${deps#GLIBC_}), libgcc-s1, libasound2t64 | libasound2, libvulkan1, libxkbcommon0, libwayland-client0, libx11-6, libxcursor1, libxi6, libxrandr2, xdg-utils, ca-certificates
Recommends: zenity | kdialog, mesa-vulkan-drivers, libpulse0
Description: Echofern independent Linux music player
 Native Rust interface for Spotify with local YouTube playlist matching.
CONTROL
dpkg-deb --root-owner-group -Zxz -z5 --build "$stage" "$out/echofern_${version}_${arch}.deb"
tar -czf "$out/echofern-linux-$(uname -m).tar.gz" -C "$stage/usr/bin" echofern -C "$docs" README.md copyright THIRD_PARTY_LICENSES.md licenses -C "$stage/usr/share/applications" echofern.desktop -C "$stage/usr/share/icons/hicolor/scalable/apps" echofern.svg
