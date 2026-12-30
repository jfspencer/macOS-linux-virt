#!/bin/bash
# Creates the Ubuntu machine from nothing. Never replaces an existing one.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
image="local/linux-virt:latest"

if ! command -v container >/dev/null; then
  if ! command -v brew >/dev/null; then
    echo "Install Apple's container tool first: https://github.com/apple/container/releases"
    exit 1
  fi
  brew install container
fi

container system status >/dev/null 2>&1 || container system start --disable-kernel-install
if [ ! -e "$HOME/Library/Application Support/com.apple.container/kernels/default.kernel-arm64" ]; then
  echo "Downloading the Linux kernel (over 600 MB; this can take several minutes)…"
  container system kernel set --recommended
fi

if container machine inspect "$MACHINE" >/dev/null 2>&1; then
  echo "Machine \"$MACHINE\" already exists; keeping it."
else
  container build -t "$image" "$here/../guest"
  # Leaves one core for macOS. Memory defaults to half of the Mac's.
  cpus=$(($(sysctl -n hw.ncpu) - 1))
  container machine create "$image" --name "$MACHINE" \
    --cpus "${LINUX_VIRT_CPUS:-$((cpus > 0 ? cpus : 1))}" ${LINUX_VIRT_MEMORY:+--memory "$LINUX_VIRT_MEMORY"}
fi

container machine run -n "$MACHINE" -i -- bash -s < "$here/../guest/provision.sh"
echo "Ready. Open it with: container machine run -n $MACHINE"
