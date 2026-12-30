//! Everything the app knows about the VM, read from and changed through Apple's `container` CLI.

use serde_json::Value;
use std::{path::Path, process::Command, sync::LazyLock};

pub const GIB: u64 = 1 << 30;

/// The machine this app controls. `LINUX_VIRT_MACHINE` overrides it for testing.
pub static MACHINE: LazyLock<String> =
    LazyLock::new(|| std::env::var("LINUX_VIRT_MACHINE").unwrap_or_else(|_| "ubuntu".into()));

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub cpus: u64,
    pub memory: u64,
    /// `rw`, `ro` or `none`, as the CLI spells them.
    pub home: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub running: bool,
    pub saved: Config,
    /// What the running VM booted with. Differs from `saved` until a restart.
    pub active: Option<Config>,
    pub ip: Option<String>,
    pub disk: u64,
}

impl Machine {
    pub fn needs_restart(&self) -> bool {
        self.active.as_ref().is_some_and(|a| *a != self.saved)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Loading,
    NoCli,
    ServiceDown,
    Missing,
    Ready(Machine),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Refresh,
    Start,
    Stop,
    Restart,
    /// A `key=value` for `container machine set`.
    Set(String),
}

/// Apps opened from Finder don't get the shell's PATH, so look where the installers put it.
fn cli() -> Option<&'static str> {
    ["/opt/homebrew/bin/container", "/usr/local/bin/container"]
        .into_iter()
        .find(|p| Path::new(p).exists())
}

fn container(args: &[&str]) -> Result<String, String> {
    let cli = cli().ok_or("Apple's container tool is not installed.")?;
    let out = Command::new(cli)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

pub fn state() -> State {
    if cli().is_none() {
        return State::NoCli;
    }
    let Ok(list) = container(&["machine", "ls", "--format", "json"]) else {
        return State::ServiceDown;
    };
    let exists = serde_json::from_str::<Value>(&list)
        .ok()
        .and_then(|v| Some(v.as_array()?.iter().any(|m| m["id"] == **MACHINE)));
    if exists != Some(true) {
        return State::Missing;
    }
    let Some((mut machine, id)) = container(&["machine", "inspect", &MACHINE])
        .ok()
        .and_then(|j| parse_machine(&j))
    else {
        return State::Missing;
    };
    if let (true, Some(id)) = (machine.running, id) {
        let home = std::env::var("HOME").unwrap_or_default();
        machine.active = container(&["inspect", &id])
            .ok()
            .and_then(|j| parse_active(&j, &home));
    }
    State::Ready(machine)
}

pub fn run(job: &Job) -> Result<(), String> {
    match job {
        Job::Refresh => Ok(()),
        Job::Start => {
            if container(&["system", "status"]).is_err() {
                container(&["system", "start", "--disable-kernel-install"])?;
            }
            // The CLI has no `start`; running any command boots the machine.
            container(&["machine", "run", "-n", &MACHINE, "--", "true"]).map(drop)
        }
        Job::Stop => container(&["machine", "stop", &MACHINE]).map(drop),
        Job::Restart => run(&Job::Stop).and_then(|()| run(&Job::Start)),
        Job::Set(kv) => container(&["machine", "set", "-n", &MACHINE, kv]).map(drop),
    }
}

/// Parses `container machine inspect`, returning the machine and, while it runs, its container ID.
fn parse_machine(json: &str) -> Option<(Machine, Option<String>)> {
    let v: Value = serde_json::from_str(json).ok()?;
    let m = v.get(0)?;
    let machine = Machine {
        running: m["status"] == "running",
        saved: Config {
            cpus: m["cpus"].as_u64()?,
            memory: m["memory"].as_u64()?,
            home: m["homeMount"].as_str().unwrap_or("rw").to_owned(),
        },
        active: None,
        ip: m["ipAddress"].as_str().map(str::to_owned),
        disk: m["diskSize"].as_u64().unwrap_or(0),
    };
    Some((machine, m["containerId"].as_str().map(str::to_owned)))
}

/// Parses `container inspect`, which reports what the running VM booted with.
fn parse_active(json: &str, home: &str) -> Option<Config> {
    let v: Value = serde_json::from_str(json).ok()?;
    let c = &v.get(0)?["configuration"];
    let mount = c["mounts"]
        .as_array()?
        .iter()
        .find(|m| m["destination"] == home);
    let read_only = |m: &Value| {
        m["options"]
            .as_array()
            .is_some_and(|o| o.iter().any(|x| x == "ro"))
    };
    Some(Config {
        cpus: c["resources"]["cpus"].as_u64()?,
        memory: c["resources"]["memoryInBytes"].as_u64()?,
        home: match mount {
            None => "none",
            Some(m) if read_only(m) => "ro",
            Some(_) => "rw",
        }
        .into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_saved_settings() {
        let json = r#"[{"containerId":"ubuntu-1","cpus":17,"memory":25769803776,"homeMount":"ro",
            "status":"running","ipAddress":"192.168.64.5","diskSize":42}]"#;
        let (m, id) = parse_machine(json).unwrap();
        assert_eq!(id.as_deref(), Some("ubuntu-1"));
        assert!(m.running);
        assert_eq!(
            (m.saved.cpus, m.saved.memory / GIB, m.saved.home.as_str()),
            (17, 24, "ro")
        );
    }

    #[test]
    fn reads_booted_settings_and_home_mount() {
        let json = |mounts: &str| {
            format!(
                r#"[{{"configuration":{{"mounts":[{mounts}],"resources":{{"cpus":4,"memoryInBytes":1}}}}}}]"#
            )
        };
        let home = |mounts: &str| parse_active(&json(mounts), "/Users/a").unwrap().home;
        assert_eq!(home(r#"{"destination":"/Users/a","options":[]}"#), "rw");
        assert_eq!(home(r#"{"destination":"/Users/a","options":["ro"]}"#), "ro");
        assert_eq!(
            home(r#"{"destination":"/sbin.machine","options":["ro"]}"#),
            "none"
        );
    }

    #[test]
    fn stopped_machine_has_no_container_id() {
        let (m, id) =
            parse_machine(r#"[{"cpus":2,"memory":1,"homeMount":"none","status":"stopped"}]"#)
                .unwrap();
        assert!(!m.running && id.is_none());
    }

    #[test]
    fn bad_json_is_not_a_machine() {
        assert!(parse_machine("").is_none());
        assert!(parse_machine("[]").is_none());
    }

    /// Restarts a real machine, so it refuses to run without an explicit `LINUX_VIRT_MACHINE`:
    /// `LINUX_VIRT_MACHINE=virt-test cargo test -- --ignored`
    #[test]
    #[ignore = "needs a disposable machine"]
    fn live_settings_apply_after_restart() {
        std::env::var("LINUX_VIRT_MACHINE").expect("name a disposable machine");
        let get = || match state() {
            State::Ready(m) => m,
            other => panic!("{other:?}"),
        };
        run(&Job::Start).unwrap();
        let before = get();
        assert!(before.running && !before.needs_restart(), "{before:?}");

        let cpus = if before.saved.cpus == 2 { 3 } else { 2 };
        run(&Job::Set(format!("cpus={cpus}"))).unwrap();
        run(&Job::Set("memory=2048M".into())).unwrap();
        run(&Job::Set("home-mount=none".into())).unwrap();
        assert!(get().needs_restart());

        run(&Job::Restart).unwrap();
        let after = get();
        assert!(!after.needs_restart(), "{after:?}");
        let expected = Config {
            cpus,
            memory: 2 * GIB,
            home: "none".into(),
        };
        assert_eq!(after.active, Some(expected));

        run(&Job::Stop).unwrap();
        assert!(!get().running);
    }
}
