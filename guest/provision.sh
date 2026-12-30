#!/bin/bash
# Runs inside the VM as your user. Safe to run again: it only adds what is missing.
set -euo pipefail
cd ~

# A new machine accepts commands while systemd is still booting and mounting /tmp.
for _ in {1..60}; do
  case "$(systemctl is-system-running 2>/dev/null)" in running | degraded) break ;; esac
  sleep 1
done

if [ ! -x ~/.cargo/bin/rustup ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
    sh -s -- -y --profile minimal -c rustfmt -c clippy
fi
if [ ! -x ~/.local/bin/claude ]; then
  curl -fsSL https://claude.ai/install.sh | bash
fi

# Lets `container machine run cargo …` work, since that uses no shell startup files.
for tool in ~/.local/bin/claude ~/.cargo/bin/*; do
  [ -e "/usr/local/bin/${tool##*/}" ] || sudo ln -sfn "$tool" /usr/local/bin/
done
