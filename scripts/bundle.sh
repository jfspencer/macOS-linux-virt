#!/bin/bash
# Builds "target/Linux Virt.app". With --install, copies it to ~/Applications and opens it.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked
app="target/Linux Virt.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/scripts"
cp target/release/linux-virt "$app/Contents/MacOS/"
cp scripts/env.sh scripts/*.command "$app/Contents/Resources/scripts/"
cp -R guest "$app/Contents/Resources/"
cp Info.plist "$app/Contents/"
codesign --force --sign - "$app"
echo "Built $app"

if [ "${1:-}" = --install ]; then
  pkill -x linux-virt || true
  mkdir -p ~/Applications
  rm -rf ~/Applications/"Linux Virt.app"
  cp -R "$app" ~/Applications/
  open ~/Applications/"Linux Virt.app"
fi
