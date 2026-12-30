//! Menu bar app: draws `menu::build` with AppKit and runs `vm` jobs on a background thread.

mod menu;
mod vm;

use dispatch2::DispatchQueue;
use menu::{Action, Entry, Host};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::ProtocolObject, sel,
};
use objc2_app_kit::*;
use objc2_foundation::*;
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use std::{
    cell::{OnceCell, RefCell},
    process::Command,
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    time::Duration,
};
use vm::{Job, State};

const AUTOSTART: &str = "StartVMOnLaunch";
const POLL: Duration = Duration::from_secs(10);

thread_local! {
    static APP: OnceCell<Retained<App>> = const { OnceCell::new() };
}

struct Ivars {
    status: Retained<NSStatusItem>,
    jobs: Sender<Job>,
    state: RefCell<State>,
    busy: RefCell<Option<&'static str>>,
    /// Actions of the current menu, indexed by each item's tag.
    actions: RefCell<Vec<Action>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct App;

    unsafe impl NSObjectProtocol for App {}

    unsafe impl NSMenuDelegate for App {
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, _menu: &NSMenu) {
            self.submit(Job::Refresh);
        }
    }

    impl App {
        #[unsafe(method(act:))]
        fn act(&self, item: &NSMenuItem) {
            let action = self.ivars().actions.borrow().get(item.tag() as usize).cloned();
            if let Some(action) = action {
                self.perform(action);
            }
        }
    }
);

impl App {
    fn new(mtm: MainThreadMarker, jobs: Sender<Job>) -> Retained<Self> {
        let status =
            NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let this = Self::alloc(mtm).set_ivars(Ivars {
            status,
            jobs,
            state: RefCell::new(State::Loading),
            busy: RefCell::new(None),
            actions: RefCell::default(),
        });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*this)));
        this.ivars().status.setMenu(Some(&menu));
        if let Some(button) = this.ivars().status.button(mtm) {
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                ns_string!("server.rack"),
                Some(ns_string!("Linux VM")),
            );
            button.setImage(image.as_deref());
        }
        this.render();
        this
    }

    fn submit(&self, job: Job) {
        let busy = match job {
            Job::Start => Some("Starting…"),
            Job::Stop => Some("Stopping…"),
            Job::Restart => Some("Restarting…"),
            Job::Refresh | Job::Set(_) => None,
        };
        if busy.is_some() {
            self.ivars().busy.replace(busy);
            self.render();
        }
        let _ = self.ivars().jobs.send(job);
    }

    /// Called on the main thread after each job.
    fn finished(&self, job: Job, state: State, error: Option<String>) {
        let was_busy = matches!(job, Job::Start | Job::Stop | Job::Restart)
            && self.ivars().busy.take().is_some();
        let changed = self.ivars().state.replace(state.clone()) != state;
        if was_busy || changed {
            self.render();
        }
        if let Some(error) = error {
            self.alert("The VM command failed", &error, None);
        }
    }

    fn render(&self) {
        let iv = self.ivars();
        let state = iv.state.borrow();
        let entries = menu::build(&state, *iv.busy.borrow(), host());
        let mut actions = Vec::new();
        if let Some(menu) = iv.status.menu(self.mtm()) {
            menu.removeAllItems();
            self.fill(&menu, entries, &mut actions);
        }
        iv.actions.replace(actions);
        if let Some(button) = iv.status.button(self.mtm()) {
            button.setAppearsDisabled(!matches!(&*state, State::Ready(m) if m.running));
        }
    }

    fn fill(&self, menu: &NSMenu, entries: Vec<Entry>, actions: &mut Vec<Action>) {
        for entry in entries {
            let item = NSMenuItem::new(self.mtm());
            match entry {
                Entry::Separator => {
                    menu.addItem(&NSMenuItem::separatorItem(self.mtm()));
                    continue;
                }
                Entry::Label(title) => {
                    item.setTitle(&NSString::from_str(&title));
                    item.setEnabled(false);
                }
                Entry::Sub { title, items } => {
                    item.setTitle(&NSString::from_str(&title));
                    let sub = NSMenu::new(self.mtm());
                    sub.setAutoenablesItems(false);
                    self.fill(&sub, items, actions);
                    item.setSubmenu(Some(&sub));
                }
                Entry::Item {
                    title,
                    action,
                    checked,
                } => {
                    item.setTitle(&NSString::from_str(&title));
                    item.setTag(actions.len() as isize);
                    item.setState(if checked {
                        NSControlStateValueOn
                    } else {
                        NSControlStateValueOff
                    });
                    unsafe {
                        item.setTarget(Some(self));
                        item.setAction(Some(sel!(act:)));
                    }
                    actions.push(action);
                }
            }
            menu.addItem(&item);
        }
    }

    fn perform(&self, action: Action) {
        match action {
            Action::Job(job) => {
                let verb = match job {
                    Job::Stop => Some("Stop"),
                    Job::Restart => Some("Restart"),
                    _ => None,
                };
                let warning = "Everything running in the VM will end, including tmux sessions. Files are kept.";
                if verb.is_none_or(|v| self.alert(&format!("{v} the VM?"), warning, Some(v))) {
                    self.submit(job);
                }
            }
            Action::Script(name) => self.open_script(name),
            Action::Copy(text) => {
                let board = NSPasteboard::generalPasteboard();
                board.clearContents();
                board.setString_forType(&NSString::from_str(&text), unsafe {
                    NSPasteboardTypeString
                });
            }
            Action::ToggleAutostart => {
                let on = host().autostart;
                NSUserDefaults::standardUserDefaults()
                    .setBool_forKey(!on, &NSString::from_str(AUTOSTART));
                self.render();
            }
            Action::ToggleLoginItem => {
                let service = unsafe { SMAppService::mainAppService() };
                let result = unsafe {
                    if host().login_item {
                        service.unregisterAndReturnError()
                    } else {
                        service.registerAndReturnError()
                    }
                };
                if let Err(e) = result {
                    self.alert(
                        "Couldn’t change the login item",
                        &e.localizedDescription().to_string(),
                        None,
                    );
                }
                self.render();
            }
            Action::Quit => NSApplication::sharedApplication(self.mtm()).terminate(None),
        }
    }

    fn open_script(&self, name: &str) {
        let Some(resources) = NSBundle::mainBundle().resourcePath() else {
            return;
        };
        let script = format!("{resources}/scripts/{name}.command");
        let opened = Command::new("/usr/bin/open").arg(&script).status();
        if !opened.is_ok_and(|s| s.success()) {
            self.alert("Couldn’t open the terminal", &script, None);
        }
    }

    /// Shows an alert. With `confirm`, adds Cancel and returns whether the user confirmed.
    fn alert(&self, title: &str, text: &str, confirm: Option<&str>) -> bool {
        #[allow(deprecated)]
        NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(text));
        alert.addButtonWithTitle(&NSString::from_str(confirm.unwrap_or("OK")));
        if confirm.is_some() {
            alert.addButtonWithTitle(ns_string!("Cancel"));
        }
        alert.runModal() == NSAlertFirstButtonReturn
    }
}

fn host() -> Host {
    let info = NSProcessInfo::processInfo();
    Host {
        cpus: info.processorCount() as u64,
        memory: info.physicalMemory(),
        autostart: NSUserDefaults::standardUserDefaults()
            .boolForKey(&NSString::from_str(AUTOSTART)),
        login_item: unsafe { SMAppService::mainAppService().status() }
            == SMAppServiceStatus::Enabled,
    }
}

fn main() {
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    let ns_app = NSApplication::sharedApplication(mtm);
    ns_app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let (jobs, inbox) = channel();
    let app = App::new(mtm, jobs);
    app.submit(if host().autostart {
        Job::Start
    } else {
        Job::Refresh
    });
    APP.with(|cell| cell.set(app).ok());

    std::thread::spawn(move || {
        loop {
            let job = match inbox.recv_timeout(POLL) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => Job::Refresh,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let error = vm::run(&job).err();
            let state = vm::state();
            DispatchQueue::main().exec_async(move || {
                APP.with(|cell| {
                    if let Some(app) = cell.get() {
                        app.finished(job, state, error);
                    }
                });
            });
        }
    });
    ns_app.run();
}
