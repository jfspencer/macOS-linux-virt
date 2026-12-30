//! The menu as plain data, so it can be tested without AppKit.

use crate::vm::{GIB, Job, MACHINE, State};

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Job(Job),
    /// Opens a bundled `.command` script in the user's terminal.
    Script(&'static str),
    Copy(String),
    ToggleAutostart,
    ToggleLoginItem,
    Quit,
}

#[derive(Debug, PartialEq)]
pub enum Entry {
    Label(String),
    Item {
        title: String,
        action: Action,
        checked: bool,
    },
    Sub {
        title: String,
        items: Vec<Entry>,
    },
    Separator,
}
use Entry::{Label, Separator, Sub};

/// Facts about the Mac and the app's own preferences.
#[derive(Clone, Copy)]
pub struct Host {
    pub cpus: u64,
    pub memory: u64,
    pub autostart: bool,
    pub login_item: bool,
}

fn item(title: impl Into<String>, action: Action) -> Entry {
    Entry::Item {
        title: title.into(),
        action,
        checked: false,
    }
}

fn check(title: impl Into<String>, action: Action, checked: bool) -> Entry {
    Entry::Item {
        title: title.into(),
        action,
        checked,
    }
}

fn set(key: &str, value: impl std::fmt::Display) -> Action {
    Action::Job(Job::Set(format!("{key}={value}")))
}

fn memory_label(bytes: u64) -> String {
    if bytes.is_multiple_of(GIB) {
        format!("{} GB", bytes / GIB)
    } else {
        format!("{:.1} GB", bytes as f64 / GIB as f64)
    }
}

/// `busy` names the operation in progress; while set, nothing that changes the VM is offered.
pub fn build(state: &State, busy: Option<&str>, host: Host) -> Vec<Entry> {
    let mut menu = Vec::new();
    if let Some(busy) = busy {
        menu.push(Label(format!("{}: {busy}", *MACHINE)));
    } else {
        match state {
            State::Loading => menu.push(Label("Checking…".into())),
            State::NoCli => {
                menu.push(Label("Apple's container tool is not installed".into()));
                menu.push(item("Set Up Ubuntu…", Action::Script("setup")));
            }
            State::Missing => {
                menu.push(Label(format!("No machine named “{}”", *MACHINE)));
                menu.push(item("Set Up Ubuntu…", Action::Script("setup")));
            }
            State::ServiceDown => {
                menu.push(Label("Container service is not running".into()));
                menu.push(item("Start", Action::Job(Job::Start)));
                menu.push(item("Set Up Ubuntu…", Action::Script("setup")));
            }
            State::Ready(m) => ready(&mut menu, m, host),
        }
    }
    menu.extend([
        Separator,
        check(
            "Start VM When App Opens",
            Action::ToggleAutostart,
            host.autostart,
        ),
        check(
            "Open App at Login",
            Action::ToggleLoginItem,
            host.login_item,
        ),
        Separator,
        item("Quit (VM Keeps Running)", Action::Quit),
    ]);
    menu
}

fn ready(menu: &mut Vec<Entry>, m: &crate::vm::Machine, host: Host) {
    let status = if m.running { "Running" } else { "Stopped" };
    menu.push(Label(format!("{}: {status}", *MACHINE)));
    let shown = m.active.as_ref().unwrap_or(&m.saved);
    menu.push(Label(format!(
        "{} CPUs · {} · {:.1} GB disk used",
        shown.cpus,
        memory_label(shown.memory),
        m.disk as f64 / 1e9
    )));
    if let (true, Some(ip)) = (m.running, &m.ip) {
        menu.push(item(
            format!("Copy IP Address ({ip})"),
            Action::Copy(ip.clone()),
        ));
    }

    menu.push(Separator);
    if m.running {
        let restart = if m.needs_restart() {
            "Restart to Apply Changes…"
        } else {
            "Restart…"
        };
        menu.push(item(restart, Action::Job(Job::Restart)));
        menu.push(item("Stop…", Action::Job(Job::Stop)));
    } else {
        menu.push(item("Start", Action::Job(Job::Start)));
    }

    menu.push(Separator);
    menu.push(item("Open tmux", Action::Script("tmux")));
    menu.push(item("Open Shell", Action::Script("shell")));
    menu.push(item("Show Boot Log", Action::Script("logs")));

    menu.push(Separator);
    let c = &m.saved;
    let cpus = (1..=host.cpus.max(c.cpus))
        .map(|n| check(n.to_string(), set("cpus", n), n == c.cpus))
        .collect();
    menu.push(Sub {
        title: format!("CPUs: {}", c.cpus),
        items: cpus,
    });

    let mut sizes: Vec<u64> = [2, 4, 8, 12, 16, 20, 24, 32, 40, 48, 64, 96, 128, 192, 256]
        .map(|g| g * GIB)
        .into_iter()
        .filter(|&b| b < host.memory)
        .chain([c.memory])
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    let sizes = sizes
        .into_iter()
        .map(|b| {
            check(
                memory_label(b),
                set("memory", format!("{}M", b >> 20)),
                b == c.memory,
            )
        })
        .collect();
    menu.push(Sub {
        title: format!("Memory: {}", memory_label(c.memory)),
        items: sizes,
    });

    let homes = [
        ("rw", "Read & Write"),
        ("ro", "Read Only"),
        ("none", "Not Shared"),
    ];
    let title = homes
        .iter()
        .find(|h| h.0 == c.home)
        .map_or(c.home.as_str(), |h| h.1);
    menu.push(Sub {
        title: format!("Mac Home Folder: {title}"),
        items: homes
            .map(|(v, t)| check(t, set("home-mount", v), v == c.home))
            .into(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm::{Config, Machine};

    const HOST: Host = Host {
        cpus: 18,
        memory: 48 * GIB,
        autostart: false,
        login_item: false,
    };

    fn machine(running: bool, active_cpus: Option<u64>) -> State {
        let saved = Config {
            cpus: 17,
            memory: 24 * GIB,
            home: "rw".into(),
        };
        let active = active_cpus.map(|cpus| Config {
            cpus,
            ..saved.clone()
        });
        State::Ready(Machine {
            running,
            saved,
            active,
            ip: Some("1.2.3.4".into()),
            disk: 0,
        })
    }

    fn titles(menu: &[Entry]) -> Vec<&str> {
        menu.iter()
            .filter_map(|e| match e {
                Entry::Item { title, .. } | Sub { title, .. } | Label(title) => {
                    Some(title.as_str())
                }
                Separator => None,
            })
            .collect()
    }

    #[test]
    fn asks_for_a_restart_only_when_settings_differ() {
        let pending = build(&machine(true, Some(8)), None, HOST);
        assert!(titles(&pending).contains(&"Restart to Apply Changes…"));
        assert!(titles(&pending).contains(&"8 CPUs · 24 GB · 0.0 GB disk used"));
        assert!(titles(&pending).contains(&"CPUs: 17"));
        let applied = build(&machine(true, Some(17)), None, HOST);
        assert!(titles(&applied).contains(&"Restart…"));
    }

    #[test]
    fn stopped_vm_offers_start_not_stop() {
        let menu = build(&machine(false, None), None, HOST);
        assert!(titles(&menu).contains(&"Start"));
        assert!(!titles(&menu).contains(&"Stop…"));
    }

    #[test]
    fn busy_hides_vm_controls() {
        let menu = build(&machine(true, Some(17)), Some("Stopping…"), HOST);
        let jobs = menu.iter().filter(|e| {
            matches!(
                e,
                Entry::Item {
                    action: Action::Job(_),
                    ..
                } | Sub { .. }
            )
        });
        assert_eq!(jobs.count(), 0);
    }

    #[test]
    fn memory_choices_stay_below_the_mac_and_check_the_current_one() {
        let menu = build(&machine(true, Some(17)), None, HOST);
        let sizes = menu
            .iter()
            .find_map(|e| match e {
                Sub { title, items } if title.starts_with("Memory") => Some(items),
                _ => None,
            })
            .unwrap();
        assert_eq!(titles(sizes).last(), Some(&"40 GB"));
        let checked: Vec<_> = sizes
            .iter()
            .filter_map(|e| match e {
                Entry::Item {
                    action,
                    checked: true,
                    ..
                } => Some(action.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(checked, [Action::Job(Job::Set("memory=24576M".into()))]);
    }
}
