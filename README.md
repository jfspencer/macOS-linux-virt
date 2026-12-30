# macOS-linux-virt

As thin as possible Ubuntu Server VM for macOS: Apple's [`container machine`](https://github.com/apple/container/blob/main/docs/container-machine.md) runs the VM, and a small Rust menu bar app controls it.

Needs Apple silicon, macOS 26 or later, Rust, and Homebrew or Apple's `container` installer.

## Install

```sh
scripts/setup.command        # create and provision the VM "ubuntu"; keeps an existing one
scripts/bundle.sh --install  # build the app, copy it to ~/Applications and open it
```

A new VM gets all but one CPU core and half of the Mac's memory. Set `LINUX_VIRT_CPUS` or `LINUX_VIRT_MEMORY` (for example `24G`) to choose at creation.

## Menu

- Start, stop and restart the VM
- CPUs, memory, and how the Mac home folder is shared. Changes are saved at once and apply after a restart; the menu says when one is needed.
- Open tmux or a shell in the VM, show the boot log, copy the IP address
- Start the VM when the app opens, and open the app at login

Quitting the app leaves the VM running. Stopping the VM ends everything in it, including tmux sessions.

## Good to know

- The VM is Ubuntu's userland on the kernel that `container` supplies, not Ubuntu's kernel.
- By default the VM can read and write your Mac home folder, and your ssh-agent is forwarded into it.
- Keep repositories on the VM's own disk (`~` inside the VM). The shared home folder is slower.
- `container machine rm ubuntu` deletes the VM and everything on its disk.

## Layout

| Path | Purpose |
|---|---|
| `src/vm.rs` | Reads and changes the VM through the `container` CLI |
| `src/menu.rs` | The menu as plain data |
| `src/main.rs` | Draws the menu with AppKit |
| `guest/` | Ubuntu image, tmux config, and Rust and Claude Code install |
| `scripts/` | Setup, app bundling, and the scripts the menu opens in a terminal |

## Test

```sh
cargo test
LINUX_VIRT_MACHINE=virt-test scripts/setup.command         # a disposable machine
LINUX_VIRT_MACHINE=virt-test cargo test -- --ignored       # restarts it for real
container machine stop virt-test; container machine rm virt-test
```
