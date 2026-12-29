use crate::profile_gate::{self, Choice};
use crate::profile_session::{
    self, KeyPlan, KeySources, OpenError, ProfileHost, SystemKeys, unlock, write_key_file,
};
use crate::{preferences, window::BitterWindow};
use bitter_agent::protocol::Grant;
use bitter_core::paths::{DEFAULT_PROFILE, Profile};
use bitter_core::profiles::{ProfileEntry, Protection, Registry};
use bitter_core::vault::Key;
use gtk4::{gio, glib, prelude::*};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

pub struct BitterApp {
    app: adw::Application,
    startup_failed: Rc<Cell<bool>>,
}

/// The directories profiles live in: the XDG ones, or a test's.
#[derive(Clone)]
pub struct Roots {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
    /// The filter lists and their compiled form: public data that every
    /// profile shares, automation ones too, so none downloads and
    /// compiles them again.
    pub filters: SharedFilters,
}

/// Where the filter lists every profile shares are kept.
#[derive(Clone)]
pub struct SharedFilters {
    /// The downloaded lists: `<data>/bitter-browser/filter-lists`.
    pub lists: PathBuf,
    /// The engine's compiled form of them:
    /// `<cache>/bitter-browser/content-filters`.
    pub compiled: PathBuf,
}

impl SharedFilters {
    pub fn below(data: &Path, cache: &Path) -> Self {
        Self {
            lists: data.join("bitter-browser").join("filter-lists"),
            compiled: cache.join("bitter-browser").join("content-filters"),
        }
    }
}

impl Roots {
    /// The user's XDG directories.
    pub fn system() -> Result<Self, String> {
        let directory = |path: Option<PathBuf>, label: &str| {
            path.filter(|path| path.is_absolute()).ok_or_else(|| {
                crate::i18n::tr("Could not find an absolute {label} directory. Check HOME and your XDG settings.").replace("{label}", crate::i18n::tr(label))
            })
        };
        Ok(Self::at(
            directory(dirs_config(), "configuration")?,
            directory(dirs_data(), "data")?,
            directory(dirs_cache(), "cache")?,
        ))
    }

    /// Profiles below these three directories, sharing their filters.
    pub fn at(config: PathBuf, data: PathBuf, cache: PathBuf) -> Self {
        let filters = SharedFilters::below(&data, &cache);
        Self {
            config,
            data,
            cache,
            filters,
        }
    }

    fn open(&self, id: &str) -> Result<Profile, bitter_core::paths::ProfileError> {
        Profile::open_named_at(&self.config, &self.data, &self.cache, id)
    }

    fn config_root(&self) -> PathBuf {
        self.config.join("bitter-browser")
    }

    /// The same three places, moved below `part` of the browser's own
    /// directory in each. The filters stay shared.
    fn below(&self, part: &Path) -> Self {
        let below = |base: &Path| base.join("bitter-browser").join(part);
        Self {
            config: below(&self.config),
            data: below(&self.data),
            cache: below(&self.cache),
            filters: self.filters.clone(),
        }
    }

    /// Where an automation session keeps its profile: apart from the
    /// person's profiles, so both browsers can run at the same time and
    /// the person's list of profiles never names it.
    fn for_automation(&self, automation: &Automation) -> Self {
        let part = Path::new(AUTOMATION_DIR);
        self.below(&if automation.temporary {
            part.join(TEMPORARY_DIR)
                .join(std::process::id().to_string())
        } else if let Some(session) = &automation.session {
            part.join("sessions").join(session)
        } else {
            part.join("default")
        })
    }

    /// Removes the three places with everything in them.
    fn remove(&self) {
        for place in [&self.config, &self.data, &self.cache] {
            match std::fs::remove_dir_all(place) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_error) => tracing::warn!("Could not remove the temporary profile"),
            }
        }
    }

    /// Removes the temporary profiles of browsers that are gone: one that
    /// was killed could not remove its own.
    fn remove_left_temporary(&self) {
        let temporary = Path::new(AUTOMATION_DIR).join(TEMPORARY_DIR);
        let listed = self.below(&temporary);
        let mut left = std::collections::BTreeSet::new();
        for place in [&listed.config, &listed.data, &listed.cache] {
            for entry in std::fs::read_dir(place).into_iter().flatten().flatten() {
                if let Some(pid) = entry
                    .file_name()
                    .to_str()
                    .and_then(|name| name.parse::<u32>().ok())
                    .filter(|pid| *pid != std::process::id() && process_start(*pid).is_none())
                {
                    left.insert(pid);
                }
            }
        }
        for pid in left {
            self.below(&temporary.join(pid.to_string())).remove();
        }
    }
}

/// The directory, in the browser's own, of the profiles of automation.
const AUTOMATION_DIR: &str = "automation";
/// The directory in it of the profiles that last for one session, each
/// named by the id of its browser's process.
const TEMPORARY_DIR: &str = "temporary";

fn xdg(variable: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(glib::home_dir().join(fallback)))
}

fn dirs_config() -> Option<PathBuf> {
    xdg("XDG_CONFIG_HOME", ".config")
}

fn dirs_data() -> Option<PathBuf> {
    xdg("XDG_DATA_HOME", ".local/share")
}

fn dirs_cache() -> Option<PathBuf> {
    xdg("XDG_CACHE_HOME", ".cache")
}

/// The profile an automation client drives. It is made at the first use
/// and is separate from the person's own profiles.
pub const AGENT_PROFILE: &str = "Agent";

/// The name of a profile that lasts for one automation session.
const TEMPORARY_PROFILE: &str = "Agent temporary";

/// The time a process started, in the kernel's clock ticks since boot:
/// with the id, it names one process even after the id is used again.
fn process_start(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name, in brackets, may hold spaces and brackets itself.
    let after_name = &stat[stat.rfind(')')? + 1..];
    after_name.split_whitespace().nth(19)?.parse().ok()
}

/// How this browser was asked to accept automation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Automation {
    /// Where the control socket and the session token go.
    pub directory: PathBuf,
    /// Whether the browser runs on a display of its own.
    pub headless: bool,
    /// The hosts pages may load from, when the session is limited.
    pub hosts: Option<Vec<String>>,
    /// The hosts pages may not load from.
    pub blocked_hosts: Vec<String>,
    /// The folder whose files a client may give to pages.
    pub uploads: Option<PathBuf>,
    /// What the person lets the client do beyond the defaults.
    pub grants: Vec<Grant>,
    /// The person's profile to drive, when they granted that.
    pub profile: Option<String>,
    /// The named session: it has a profile of its own.
    pub session: Option<String>,
    /// Use a profile that is removed when the browser ends.
    pub temporary: bool,
    /// The process this browser ends with.
    pub owner: Option<u32>,
}

/// What the command line said about automation.
#[derive(Clone, Debug, Default)]
struct AutomationOptions {
    automation: bool,
    headless: bool,
    hosts: Option<String>,
    block_hosts: Option<String>,
    uploads: Option<PathBuf>,
    allow: Option<String>,
    profile: Option<String>,
    directory: Option<PathBuf>,
    session: Option<String>,
    temporary: bool,
    owner: Option<String>,
}

/// The profile whose window is open.
struct Current {
    entry: ProfileEntry,
    key: Key,
    window: BitterWindow,
    /// Holds the profile's locks until the window is gone.
    paths: Profile,
}

/// The running browser: the list of profiles and the open one.
pub struct Session {
    app: adw::Application,
    roots: Roots,
    keys: Box<dyn KeySources>,
    /// Where the keys of new profiles go.
    storage: profile_session::KeyStorage,
    registry: RefCell<Option<Registry>>,
    current: RefCell<Option<Current>>,
    /// The profile asked for with `--profile`, for the first window.
    requested: RefCell<Option<String>>,
    /// Set when the browser was started with `--automation`.
    automation: RefCell<Option<Automation>>,
    /// The control socket, while a window accepts automation.
    control: RefCell<Option<crate::automation::Server>>,
    /// Whether the person let a program control their own window.
    attached: Cell<bool>,
    /// The question about that, while it is open.
    attach_question: RefCell<Option<adw::AlertDialog>>,
    /// The open question about sharing sign-ins with the Agent profile.
    sign_ins_question: RefCell<Option<adw::AlertDialog>>,
    /// The addresses other programs handed over while no profile was
    /// open, for the window that opens next.
    waiting: RefCell<Vec<String>>,
    failed: Rc<Cell<bool>>,
    /// The window that asks for a password or a protection, for tests.
    #[cfg(test)]
    gate: RefCell<Option<profile_gate::Gate>>,
    /// What a start-up failure said, for tests.
    #[cfg(test)]
    failures: RefCell<Vec<(String, String)>>,
}

/// Asks whether a program may control the open window.
pub(crate) fn attach_question() -> adw::AlertDialog {
    let question = adw::AlertDialog::builder()
        .heading(crate::i18n::tr("Let a program control this window?"))
        .body(crate::i18n::tr(
            "A program on this computer asks to control this window. It could see and use \
             every tab, with your profile: your sign-ins, your history and the sites you \
             have open.\n\nAllow this only if you started that program yourself. It lasts \
             until you close the window or the program ends it.",
        ))
        .build();
    question.add_response("refuse", crate::i18n::tr("Refuse"));
    question.add_response("allow", crate::i18n::tr("Allow"));
    question.set_response_appearance("allow", adw::ResponseAppearance::Destructive);
    question.set_close_response("refuse");
    question.set_default_response(Some("refuse"));
    question
}

/// Asks whether the sign-ins of `hosts` go to the `Agent` profile.
pub(crate) fn sign_ins_question(hosts: &[String], profile: &str) -> adw::AlertDialog {
    let question = adw::AlertDialog::builder()
        .heading(crate::i18n::tr(
            "Share your sign-ins with the Agent profile?",
        ))
        .body(
            crate::i18n::tr(
                "A program on this computer asks for your sign-ins of {hosts} from the profile \
             “{profile}”. They are copied into the Agent profile, which scripts and AI \
             agents use: anything that drives the Agent profile can then act as you on \
             these sites, until you sign out there.\n\nAllow this only if you started that \
             program yourself.",
            )
            .replace("{hosts}", &hosts.join(", "))
            .replace("{profile}", profile),
        )
        .build();
    question.add_response("refuse", crate::i18n::tr("Refuse"));
    question.add_response("allow", crate::i18n::tr("Share"));
    question.set_response_appearance("allow", adw::ResponseAppearance::Destructive);
    question.set_close_response("refuse");
    question.set_default_response(Some("refuse"));
    question
}

impl Session {
    pub fn new(
        app: &adw::Application,
        roots: Roots,
        keys: Box<dyn KeySources>,
        storage: profile_session::KeyStorage,
        failed: Rc<Cell<bool>>,
    ) -> Rc<Self> {
        Rc::new(Self {
            app: app.clone(),
            roots,
            keys,
            storage,
            registry: RefCell::new(None),
            current: RefCell::new(None),
            requested: RefCell::new(None),
            automation: RefCell::new(None),
            control: RefCell::new(None),
            attached: Cell::new(false),
            attach_question: RefCell::new(None),
            sign_ins_question: RefCell::new(None),
            waiting: RefCell::default(),
            failed,
            #[cfg(test)]
            gate: RefCell::new(None),
            #[cfg(test)]
            failures: RefCell::default(),
        })
    }

    fn fail(&self, heading: &str, detail: &str) {
        self.failed.set(true);
        tracing::error!("Browser startup failed");
        #[cfg(test)]
        self.failures
            .borrow_mut()
            .push((heading.to_owned(), detail.to_owned()));
        if self.automation.borrow().is_some() {
            // Nobody watches this session: say why and end, instead of
            // showing a window that waits for a person.
            eprintln!("bitter-ui: {heading}");
            return;
        }
        startup_error(&self.app, heading, detail);
    }

    /// Opens the first window: the profile asked for, or the last one used.
    pub fn start(self: &Rc<Self>) {
        // Without a sandbox the engine would end the browser at its first
        // page: say why instead, before any profile is opened.
        if let Err(reason) = crate::sandbox::preflight() {
            let (heading, text) = crate::sandbox::explanation(&reason);
            if self.automation.borrow().is_some() {
                // This is the pre-profile sandbox diagnostic, not a
                // profile error (which can contain private file names).
                eprintln!("bitter-ui: {heading}: {text}");
                self.failed.set(true);
                return;
            }
            return self.fail(heading, &text);
        }
        if self.registry.borrow().is_none() {
            match Registry::open(&self.roots.config_root()) {
                Ok(registry) => {
                    self.registry.replace(Some(registry));
                }
                Err(error) => {
                    return self.fail(
                        crate::i18n::tr("The list of profiles could not be read"),
                        &crate::i18n::tr(
                            "{error}\n\nCorrect or move {path}, then start Bitter Browser again.",
                        )
                        .replace("{error}", &error.to_string())
                        .replace(
                            "{path}",
                            &self
                                .roots
                                .config_root()
                                .join("profiles.json")
                                .to_string_lossy(),
                        ),
                    );
                }
            }
        }
        // The caches of profiles that an earlier browser removed.
        for _error in
            Profile::remove_set_aside_at(&self.roots.config, &self.roots.data, &self.roots.cache)
        {
            tracing::warn!("Could not finish removing a profile");
        }
        let mut requested = self.requested.borrow_mut().take();
        let granted_profile = self
            .automation
            .borrow()
            .as_ref()
            .and_then(|automation| automation.profile.clone());
        if let Some(profile) = granted_profile {
            // The person chose to let the client drive this profile.
            requested = Some(profile);
        } else if self.automation.borrow().is_some() {
            // Without that choice, automation never touches the person's
            // profiles.
            let (session, temporary) = self
                .automation
                .borrow()
                .as_ref()
                .map(|automation| (automation.session.clone(), automation.temporary))
                .unwrap_or_default();
            let name = if temporary {
                TEMPORARY_PROFILE.to_owned()
            } else if let Some(session) = session {
                format!("{AGENT_PROFILE} {session}")
            } else {
                AGENT_PROFILE.to_owned()
            };
            let problem = {
                // A first start: the list of profiles has no directory yet.
                let _ = std::os::unix::fs::DirBuilderExt::mode(
                    std::fs::DirBuilder::new().recursive(true),
                    0o700,
                )
                .create(self.roots.config_root());
                let mut registry = self.registry.borrow_mut();
                let registry = registry.as_mut().expect("the list was read");
                match registry.find_by_name(&name) {
                    Some(_) => None,
                    None => registry.create(&name).err(),
                }
            };
            if let Some(error) = problem {
                return self.fail(
                    crate::i18n::tr("The profile for automation could not be made"),
                    &error.to_string(),
                );
            }
            requested = Some(name);
        }
        let id = {
            let registry = self.registry.borrow();
            let registry = registry.as_ref().expect("the list was read");
            match requested {
                Some(name) => match registry.find_by_name(&name).or_else(|| registry.get(&name)) {
                    Some(entry) => entry.id.clone(),
                    None => {
                        let known: Vec<&str> = registry
                            .profiles()
                            .iter()
                            .map(|entry| entry.name.as_str())
                            .collect();
                        return self.fail(
                            crate::i18n::tr("No such profile"),
                            &crate::i18n::tr(
                                "There is no profile named “{name}”. The profiles are: {profiles}.",
                            )
                            .replace("{name}", &name)
                            .replace("{profiles}", &known.join(", ")),
                        );
                    }
                },
                None => registry.last_used().id.clone(),
            }
        };
        self.open(&id, None);
    }

    fn entry(&self, id: &str) -> Option<ProfileEntry> {
        self.registry
            .borrow()
            .as_ref()
            .and_then(|registry| registry.get(id).cloned())
    }

    /// Where the control socket of an attached window goes.
    fn attached_dir() -> Option<PathBuf> {
        bitter_agent::paths::control_dir_from_environment()
            .map(|base| base.join(bitter_agent::paths::ATTACHED_DIR))
    }

    /// A program asks to control the window that is open. The person is
    /// asked in that window; nothing is granted without their answer.
    pub fn request_automation(self: &Rc<Self>) {
        // A browser started for automation is controlled already, and a
        // question that is open is not asked twice.
        if self.automation.borrow().is_some()
            || self.attached.get()
            || self.attach_question.borrow().is_some()
        {
            return;
        }
        if self.current.borrow().is_none() {
            return;
        }
        if let Some(directory) = Self::attached_dir() {
            let _ = std::fs::remove_file(directory.join(bitter_agent::paths::REFUSED_NAME));
        }
        let question = attach_question();
        let session = Rc::downgrade(self);
        question.connect_response(None, move |_, response| {
            if let Some(session) = session.upgrade() {
                session.answer_attach(response == "allow");
            }
        });
        self.attach_question.replace(Some(question.clone()));
        if let Some(current) = self.current.borrow().as_ref() {
            current.window.present();
            current.window.ask(&question);
        }
    }

    /// A program asks for the person's sign-ins of some sites, for the
    /// `Agent` profile. The person is asked in the window that is open;
    /// on their answer, the cookies those sites get go to a file for this
    /// user only, which the program loads into the `Agent` profile.
    pub fn share_sign_ins(self: &Rc<Self>, hosts: &str) {
        let Ok(hosts) = bitter_agent::protocol::parse_sign_in_hosts(hosts) else {
            return;
        };
        // A browser of the automation has no sign-ins of the person, and
        // one question at a time.
        if self.automation.borrow().is_some() || self.sign_ins_question.borrow().is_some() {
            return;
        }
        let Some(directory) = bitter_agent::paths::control_dir_from_environment() else {
            return self.notify(crate::i18n::tr(
                "Sharing sign-ins needs a place for the control directory.",
            ));
        };
        if bitter_agent::paths::prepare_dir(&directory).is_err() {
            return self.notify(crate::i18n::tr("The control directory cannot be used."));
        }
        for name in [
            bitter_agent::paths::SIGN_INS_NAME,
            bitter_agent::paths::SIGN_INS_REFUSED_NAME,
        ] {
            let _ = std::fs::remove_file(directory.join(name));
        }
        let profile = match self.current.borrow().as_ref() {
            Some(current) => current.entry.name.clone(),
            None => return,
        };
        let question = sign_ins_question(&hosts, &profile);
        let session = Rc::downgrade(self);
        question.connect_response(None, move |_, response| {
            if let Some(session) = session.upgrade() {
                session.answer_sign_ins(&directory, hosts.clone(), response == "allow");
            }
        });
        self.sign_ins_question.replace(Some(question.clone()));
        if let Some(current) = self.current.borrow().as_ref() {
            current.window.present();
            current.window.ask(&question);
        }
    }

    /// Carries out the person's answer to the question of
    /// `share_sign_ins`.
    fn answer_sign_ins(self: &Rc<Self>, directory: &Path, hosts: Vec<String>, allow: bool) {
        if self.sign_ins_question.borrow_mut().take().is_none() {
            return;
        }
        let refused = directory.join(bitter_agent::paths::SIGN_INS_REFUSED_NAME);
        if !allow {
            let _ = std::fs::write(&refused, "");
            return;
        }
        let Some(reading) = self
            .current
            .borrow()
            .as_ref()
            .map(|current| current.window.sign_ins(hosts))
        else {
            let _ = std::fs::write(&refused, "");
            return;
        };
        let (session, file) = (
            Rc::downgrade(self),
            directory.join(bitter_agent::paths::SIGN_INS_NAME),
        );
        glib::spawn_future_local(async move {
            let written = match reading.await {
                Ok(state) => write_private(&file, &format!("{state:#}\n")),
                Err(error) => Err(error.message),
            };
            if let Err(_reason) = written {
                tracing::warn!("The sign-ins could not be shared");
                let _ = std::fs::write(&refused, "");
                if let Some(session) = session.upgrade() {
                    session.notify(crate::i18n::tr("Your sign-ins could not be shared."));
                }
            }
        });
    }

    /// Carries out the person's answer to the question of
    /// `request_automation`.
    fn answer_attach(self: &Rc<Self>, allow: bool) {
        if self.attach_question.borrow_mut().take().is_none() {
            return;
        }
        let Some(directory) = Self::attached_dir() else {
            return self.notify(crate::i18n::tr(
                "Automation needs a place for its control socket.",
            ));
        };
        if !allow {
            // The program that asked learns it without waiting.
            if bitter_agent::paths::prepare_dir(&directory).is_ok() {
                let _ = std::fs::write(directory.join(bitter_agent::paths::REFUSED_NAME), "");
            }
            return;
        }
        let current = self.current.borrow();
        let Some(current) = current.as_ref() else {
            return;
        };
        let window = &current.window;
        let details = crate::automation::Details {
            profile: current.entry.name.clone(),
            headless: false,
        };
        // A client that says quit ends its control, not the person's
        // browser.
        let inner = window.automation_handler();
        let session = Rc::downgrade(self);
        let handler: crate::automation::Handler = Rc::new(move |call| {
            if !matches!(call, bitter_agent::protocol::Call::Quit) {
                return inner(call);
            }
            let session = session.clone();
            Box::pin(async move {
                // After the answer is on its way.
                glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || {
                    if let Some(session) = session.upgrade() {
                        session.detach();
                    }
                });
                Ok(serde_json::json!({
                    "message": "Automation of this window ended. The window stays open."
                }))
            })
        });
        match crate::automation::Server::start(&directory, details, handler) {
            Ok(server) => {
                self.control.replace(Some(server));
                self.attached.set(true);
                window.mark_attached();
            }
            Err(reason) => self.notify(
                &crate::i18n::tr("Automation could not be turned on: {reason}")
                    .replace("{reason}", &reason.to_string()),
            ),
        }
    }

    /// Ends the control a program has of the person's window.
    pub fn detach(&self) {
        if !self.attached.replace(false) {
            return;
        }
        self.control.take();
        if let Some(current) = self.current.borrow().as_ref() {
            current.window.unmark_automated();
        }
    }

    /// Ends an automation session: closes the control socket and, when
    /// the profile was temporary, the window, and removes that profile.
    pub fn end_automation(&self) {
        self.control.take();
        crate::automation::webext::forget_rules();
        let temporary = self
            .automation
            .borrow()
            .as_ref()
            .is_some_and(|automation| automation.temporary);
        // Only what `Roots::for_automation` made for this process.
        let own = Path::new(TEMPORARY_DIR).join(std::process::id().to_string());
        if temporary && self.roots.data.ends_with(&own) {
            self.close_current();
            self.roots.remove();
        }
    }

    /// Ends the browser when the process that owns the session is gone,
    /// so a client that crashed leaves nothing running. Clients that are
    /// still connected then, such as a second MCP server that found this
    /// browser running, keep it until the last of them leaves: they would
    /// otherwise lose it in the middle of their work.
    fn end_with_owner(self: &Rc<Self>, owner: u32) {
        let started = process_start(owner);
        let session = Rc::downgrade(self);
        let waiting = Cell::new(false);
        glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
            let Some(session) = session.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if started.is_some() && process_start(owner) == started {
                return glib::ControlFlow::Continue;
            }
            let clients = session
                .control
                .borrow()
                .as_ref()
                .map_or(0, crate::automation::Server::clients);
            if clients > 0 {
                if !waiting.replace(true) {
                    tracing::info!(
                        "The process that owns this automation session ended; the browser \
                         stays until its {clients} client(s) leave."
                    );
                }
                return glib::ControlFlow::Continue;
            }
            tracing::info!("The process that owns this automation session ended.");
            session.end_automation();
            session.close_current();
            gio::prelude::ActionGroupExt::activate_action(&session.app, "quit", None);
            glib::ControlFlow::Break
        });
    }

    /// Closes the open window and releases its profile.
    fn close_current(&self) -> Option<(ProfileEntry, Key)> {
        // The socket goes first: its calls work on the window.
        self.control.take();
        self.attached.set(false);
        self.attach_question.take();
        let current = self.current.borrow_mut().take()?;
        current.window.close();
        drop(current.paths);
        Some((current.entry, current.key))
    }

    /// Opens the profile `id` in a new window, asking for what its key
    /// needs. `fallback` is the profile to return to when that is
    /// cancelled or fails; without one the browser has no window left.
    pub fn open(self: &Rc<Self>, id: &str, fallback: Option<String>) {
        self.close_current();
        let Some(entry) = self.entry(id) else {
            return self.fail(
                crate::i18n::tr("No such profile"),
                crate::i18n::tr("This profile does not exist."),
            );
        };
        let paths = match self.roots.open(id) {
            Ok(paths) => paths,
            Err(error) => {
                // The launcher retries only this failure while the previous
                // session is closing. The localized detail includes the path.
                if self.automation.borrow().is_some()
                    && matches!(error, bitter_core::paths::ProfileError::InUse(_))
                {
                    eprintln!("bitter-ui: {}", bitter_agent::launch::PROFILE_IN_USE);
                }
                return self.fail(
                    crate::i18n::tr("Browser profile unavailable"),
                    &error.to_string(),
                );
            }
        };
        crate::startup_step("profile directories open");
        match profile_session::plan_key_with(&entry, &paths, self.keys.as_ref(), self.storage) {
            KeyPlan::Ready(key, protection) => {
                crate::startup_step("profile key read");
                if let Err(error) = self.show(paths, &entry, key, protection) {
                    self.fail(
                        crate::i18n::tr("This profile could not be opened"),
                        &error.to_string(),
                    );
                }
            }
            KeyPlan::Failed(reason) => {
                drop(paths);
                self.fail(
                    &crate::i18n::tr("“{name}” cannot be opened").replace("{name}", &entry.name),
                    &reason,
                );
                // The profile before stays usable from the error window's
                // close: reopen it so the user is not left without one.
                if let Some(fallback) = fallback.filter(|fallback| fallback != id) {
                    self.open(&fallback, None);
                }
            }
            KeyPlan::AskPassword => {
                let paths = Rc::new(RefCell::new(Some(paths)));
                let (session, pending, asked) = (Rc::downgrade(self), paths.clone(), entry.clone());
                let cancel = self.cancel_with(paths, fallback);
                let _gate = profile_gate::ask_password(
                    &self.app,
                    &entry.name,
                    move |text| {
                        let session = session
                            .upgrade()
                            .ok_or_else(|| crate::i18n::tr("The browser is closing."))?;
                        session.show_pending(
                            &pending,
                            &asked,
                            Key::typed_password(text),
                            Protection::Password,
                        )
                    },
                    cancel,
                );
                #[cfg(test)]
                self.gate.replace(Some(_gate));
            }
            KeyPlan::ChooseProtection => {
                let paths = Rc::new(RefCell::new(Some(paths)));
                let (session, pending, asked) = (Rc::downgrade(self), paths.clone(), entry.clone());
                let cancel = self.cancel_with(paths, fallback);
                let _gate = profile_gate::choose_protection(
                    &self.app,
                    &entry.name,
                    move |choice| {
                        let session = session
                            .upgrade()
                            .ok_or_else(|| crate::i18n::tr("The browser is closing."))?;
                        let (key, protection) = match choice {
                            Choice::Password(text) => (
                                Key::password(&text).map_err(str::to_owned)?,
                                Protection::Password,
                            ),
                            Choice::KeyFile => {
                                let key = Key::generate().map_err(|error| error.to_string())?;
                                let file = pending
                                    .borrow()
                                    .as_ref()
                                    .map(Profile::key_file)
                                    .ok_or_else(|| {
                                        crate::i18n::tr("The profile is no longer open.")
                                    })?;
                                write_key_file(&file, &key).map_err(|error| {
                                    crate::i18n::tr("The key file could not be written: {error}")
                                        .replace("{error}", &error.to_string())
                                })?;
                                (key, Protection::KeyFile)
                            }
                        };
                        session.show_pending(&pending, &asked, key, protection)
                    },
                    cancel,
                );
                #[cfg(test)]
                self.gate.replace(Some(_gate));
            }
        }
    }

    /// What a gate window does when it is closed without an answer:
    /// release the profile and go back to the one before.
    fn cancel_with(
        self: &Rc<Self>,
        paths: Rc<RefCell<Option<Profile>>>,
        fallback: Option<String>,
    ) -> impl Fn() + 'static {
        let session = Rc::downgrade(self);
        move || {
            paths.borrow_mut().take();
            if let (Some(session), Some(fallback)) = (session.upgrade(), fallback.clone()) {
                // The gate window is still closing.
                glib::idle_add_local_once(move || session.open(&fallback, None));
            }
        }
    }

    /// Opens a profile held by a gate window. On failure the profile stays
    /// with the gate, for another try.
    fn show_pending(
        self: &Rc<Self>,
        pending: &Rc<RefCell<Option<Profile>>>,
        entry: &ProfileEntry,
        key: Key,
        protection: Protection,
    ) -> Result<(), String> {
        let paths = pending
            .borrow_mut()
            .take()
            .ok_or_else(|| crate::i18n::tr("The profile is no longer open."))?;
        // Check the key before the paths move into the window.
        if let Err(error) = unlock(&paths, entry, key.clone()) {
            pending.replace(Some(paths));
            return Err(error.to_string());
        }
        self.show(paths, entry, key, protection)
            .map_err(|error| error.to_string())
    }

    /// Unlocks the profile and presents its window.
    fn show(
        self: &Rc<Self>,
        paths: Profile,
        entry: &ProfileEntry,
        key: Key,
        protection: Protection,
    ) -> Result<(), OpenError> {
        let mut unlocked = unlock(&paths, entry, key.clone())?;
        // The filters of every profile, the person's and automation's.
        unlocked.data.filter_lists = self.roots.filters.lists.clone();
        unlocked.data.compiled_filters = self.roots.filters.compiled.clone();
        // A temporary profile is removed when its session ends. The
        // engine's network process writes the sites' data on its own
        // schedule, also after that removal, and made the directories
        // again: the sites' data of a temporary profile stays in memory.
        unlocked.data.web_data_in_memory = self
            .automation
            .borrow()
            .as_ref()
            .is_some_and(|automation| automation.temporary);
        crate::startup_step("profile unlocked");
        if let Some(registry) = self.registry.borrow_mut().as_mut() {
            for result in [
                registry.set_protection(&entry.id, protection),
                registry.set_last_used(&entry.id),
            ] {
                if let Err(_error) = result {
                    tracing::warn!("Could not update the list of profiles");
                }
            }
        }
        preferences::apply_theme(preferences::current(&unlocked.config).theme);
        // Before the first page: the engine loads the extension into the
        // web processes it starts from here on.
        let extension = self.automation.borrow().as_ref().and_then(|automation| {
            let flatpak_cache = Path::new("/.flatpak-info")
                .exists()
                .then(glib::user_cache_dir);
            crate::automation::webext::WebExtension::install(
                &crate::automation::webext::directory_for(
                    &automation.directory,
                    flatpak_cache.as_deref(),
                ),
            )
            .map_err(|_reason| {
                tracing::warn!("Network rules will reach page scripts only");
            })
            .ok()
        });
        // A profile of the automation starts without the tabs of its last
        // run: their pages would load before the first call, and no
        // client opened them. A person's own profile (`--profile`) keeps
        // its tabs.
        if self
            .automation
            .borrow()
            .as_ref()
            .is_some_and(|automation| automation.profile.is_none())
            && let Err(_error) = bitter_core::session::save_to(
                &unlocked.data.store("session.json"),
                bitter_core::session::Session::default(),
            )
        {
            tracing::warn!("The tabs of the last automated run could not be dropped");
        }
        let host: Rc<dyn ProfileHost> = Rc::new(Host(Rc::downgrade(self)));
        let window = BitterWindow::new(
            &self.app,
            &unlocked.data,
            unlocked.history,
            unlocked.bookmarks,
            unlocked.config,
            Some(host),
        );
        crate::startup_step("window built");
        window.present();
        crate::startup_step("window presented");
        if self.automation.borrow().is_none() && crate::legacy_cpu::take_notice() {
            window.notify(crate::i18n::tr(
                "WebAssembly is off because this processor lacks SSE4.1. Some sites may not work.",
            ));
        }
        let report = &unlocked.migration;
        if report.moved_anything() {
            window.notify(crate::i18n::tr(
                "Your data from the earlier version is now encrypted in this profile.",
            ));
        }
        if !report.problems.is_empty() {
            window.notify(crate::i18n::tr(
                "Some files of the earlier version could not be moved. They were left in place.",
            ));
        }
        let entry = self.entry(&entry.id).unwrap_or_else(|| entry.clone());
        let automation = self.automation.borrow().clone();
        if let Some(automation) = automation {
            window.mark_automated(&automation.grants);
            if automation.profile.is_none() {
                // Nobody uses the start tab of a profile of automation:
                // the first tab a program opens takes it over.
                window.offer_start_tab();
            }
            if let Some(extension) = extension {
                window.use_web_extension(extension);
            }
            if let Some(hosts) = automation.hosts.clone() {
                window.limit_automation_to(hosts);
            }
            window.block_automation_hosts(automation.blocked_hosts.clone());
            window.configure_automation_input(automation.headless, automation.uploads.clone());
            let details = crate::automation::Details {
                profile: entry.name.clone(),
                headless: automation.headless,
            };
            match crate::automation::Server::start(
                &automation.directory,
                details,
                window.automation_handler(),
            ) {
                Ok(server) => {
                    crate::startup_step("automation socket listening");
                    self.control.replace(Some(server));
                    if let Some(owner) = automation.owner {
                        self.end_with_owner(owner);
                    }
                }
                Err(reason) => {
                    self.current.replace(Some(Current {
                        entry,
                        key,
                        window,
                        paths,
                    }));
                    self.close_current();
                    self.fail(
                        crate::i18n::tr("Automation could not be turned on"),
                        &reason,
                    );
                    return Ok(());
                }
            }
        }
        self.current.replace(Some(Current {
            entry,
            key,
            window,
            paths,
        }));
        for address in self.waiting.take() {
            self.open_address(&address);
        }
        Ok(())
    }

    /// Opens an address from another program in the window of the profile.
    /// While the browser asks for a password, or shows why a profile does
    /// not open, the address waits for the window that comes after it.
    fn open_address(&self, uri: &str) {
        match self.current.borrow().as_ref() {
            Some(current) => open_external(current.window.widget(), uri),
            None => self.waiting.borrow_mut().push(uri.to_owned()),
        }
    }

    /// Whether a control socket is open, for tests.
    #[cfg(test)]
    fn accepts_automation(&self) -> bool {
        self.control.borrow().is_some()
    }

    fn notify(&self, message: &str) {
        if let Some(current) = self.current.borrow().as_ref() {
            current.window.notify(message);
        }
    }

    /// Re-encrypts the open profile with `new` and reopens it. The window
    /// is closed first: its connections hold the old key.
    fn change_key(self: &Rc<Self>, new: Key, protection: Protection) {
        let Some((entry, old)) = self.close_current() else {
            return;
        };
        let paths = match self.roots.open(&entry.id) {
            Ok(paths) => paths,
            Err(error) => {
                return self.fail(
                    crate::i18n::tr("Browser profile unavailable"),
                    &error.to_string(),
                );
            }
        };
        let was = entry.protection;
        let (key, protection, message) = match profile_session::rekey_profile(&paths, &old, &new) {
            Ok(()) => {
                // The old key must not open anything any more.
                if was == Some(Protection::Keyring)
                    && protection != Protection::Keyring
                    && let Err(_error) = self.keys.keyring_delete(&entry.id)
                {
                    tracing::warn!("Could not remove the old key from the keyring");
                }
                if was == Some(Protection::KeyFile) && protection != Protection::KeyFile {
                    let _ = std::fs::remove_file(paths.key_file());
                }
                let message = match protection {
                    Protection::Password => {
                        crate::i18n::tr("The profile is now protected by the password.")
                    }
                    _ => crate::i18n::tr(
                        "The password was removed. The key is in the system keyring.",
                    ),
                };
                (new, protection, message.to_owned())
            }
            Err(_error) => {
                tracing::error!("Could not change the profile key");
                if protection == Protection::Keyring {
                    // The new key was stored for nothing.
                    let _ = self.keys.keyring_delete(&entry.id);
                }
                (
                    old,
                    was.unwrap_or(protection),
                    crate::i18n::tr(
                        "The profile's protection could not be changed. Nothing was changed.",
                    )
                    .to_owned(),
                )
            }
        };
        match self.show(paths, &entry, key, protection) {
            Ok(()) => self.notify(&message),
            Err(error) => self.fail(
                crate::i18n::tr("This profile could not be opened"),
                &error.to_string(),
            ),
        }
    }
}

/// What the profiles dialog of a window may do.
struct Host(Weak<Session>);

const CLOSING: &str = "The browser is closing.";
/// When to look for data the engine wrote after its profile was removed, in
/// seconds after the removal.
const WRITTEN_AGAIN: [u32; 3] = [1, 5, 30];

impl ProfileHost for Host {
    fn profiles(&self) -> Vec<ProfileEntry> {
        self.0
            .upgrade()
            .and_then(|session| {
                session
                    .registry
                    .borrow()
                    .as_ref()
                    .map(|registry| registry.profiles().to_vec())
            })
            .unwrap_or_default()
    }

    fn current(&self) -> String {
        self.0
            .upgrade()
            .and_then(|session| {
                session
                    .current
                    .borrow()
                    .as_ref()
                    .map(|current| current.entry.id.clone())
            })
            .unwrap_or_default()
    }

    fn keyring_available(&self) -> bool {
        self.0
            .upgrade()
            .is_some_and(|session| session.keys.keyring_available())
    }

    fn switch_to(&self, id: &str) {
        let (Some(session), id) = (self.0.upgrade(), id.to_owned()) else {
            return;
        };
        let previous = self.current();
        if previous == id {
            return;
        }
        // The dialog that asked is inside the window about to close.
        glib::idle_add_local_once(move || session.open(&id, Some(previous)));
    }

    fn create(&self, name: &str) -> Result<ProfileEntry, String> {
        let session = self.0.upgrade().ok_or_else(|| crate::i18n::tr(CLOSING))?;
        let mut registry = session.registry.borrow_mut();
        registry
            .as_mut()
            .ok_or_else(|| crate::i18n::tr(CLOSING))?
            .create(name)
            .map_err(|error| error.to_string())
    }

    fn rename(&self, id: &str, name: &str) -> Result<(), String> {
        let session = self.0.upgrade().ok_or_else(|| crate::i18n::tr(CLOSING))?;
        session
            .registry
            .borrow_mut()
            .as_mut()
            .ok_or_else(|| crate::i18n::tr(CLOSING))?
            .rename(id, name)
            .map_err(|error| error.to_string())?;
        let renamed = session.entry(id);
        if let (Some(current), Some(renamed)) = (session.current.borrow_mut().as_mut(), renamed)
            && current.entry.id == id
        {
            current.window.set_profile(&renamed.name, renamed.color);
            current.entry = renamed;
        }
        Ok(())
    }

    fn remove(&self, id: &str) -> Result<(), String> {
        let session = self.0.upgrade().ok_or_else(|| crate::i18n::tr(CLOSING))?;
        if self.current() == id {
            return Err(
                crate::i18n::tr("Switch to another profile before removing this one.").to_owned(),
            );
        }
        if id == DEFAULT_PROFILE {
            return Err(crate::i18n::tr("The default profile cannot be removed.").to_owned());
        }
        // The data goes first: a listed profile without data is harmless,
        // data without a list entry would stay on disk unseen.
        Profile::remove_named_at(
            &session.roots.config,
            &session.roots.data,
            &session.roots.cache,
            id,
        )
        .map_err(|error| error.to_string())?;
        if let Err(_error) = session.keys.keyring_delete(id) {
            tracing::warn!("Could not remove the profile's key from the keyring");
        }
        session
            .registry
            .borrow_mut()
            .as_mut()
            .ok_or_else(|| crate::i18n::tr(CLOSING))?
            .remove(id)
            .map_err(|error| error.to_string())?;
        // The engine can write to the directory of a closed window for a
        // while. The next start of the browser looks once more.
        for seconds in WRITTEN_AGAIN {
            let (session, id) = (self.0.clone(), id.to_owned());
            glib::timeout_add_seconds_local_once(seconds, move || {
                let Some(session) = session.upgrade() else {
                    return;
                };
                if session.entry(&id).is_some() {
                    return;
                }
                match Profile::remove_data_written_again_at(&session.roots.data, &id) {
                    Ok(true) => tracing::info!("Removed data written after a profile was removed"),
                    Ok(false) => {}
                    Err(_error) => tracing::warn!("Could not remove a profile's data"),
                }
            });
        }
        Ok(())
    }

    fn set_password(&self, password: Option<&str>) -> Result<(), String> {
        let session = self.0.upgrade().ok_or_else(|| crate::i18n::tr(CLOSING))?;
        let (id, name) = {
            let current = session.current.borrow();
            let current = current.as_ref().ok_or_else(|| crate::i18n::tr(CLOSING))?;
            (current.entry.id.clone(), current.entry.name.clone())
        };
        let (key, protection) = match password {
            Some(text) => (
                Key::password(text).map_err(str::to_owned)?,
                Protection::Password,
            ),
            None => {
                let key = Key::generate().map_err(|error| error.to_string())?;
                // Store the key before anything is re-encrypted with it.
                session
                    .keys
                    .keyring_store(&id, &name, &key)
                    .map_err(|error| {
                        crate::i18n::tr("The password was kept: {error}.")
                            .replace("{error}", &error.to_string())
                    })?;
                (key, Protection::Keyring)
            }
        };
        glib::idle_add_local_once(move || session.change_key(key, protection));
        Ok(())
    }
}

impl BitterApp {
    pub fn new() -> Self {
        let app = adw::Application::builder()
            .application_id("br.com.bebitterbebetter.browser.Bitter")
            .flags(if std::env::var_os("BITTER_DEBUG_PROJECT").is_some() {
                gio::ApplicationFlags::HANDLES_OPEN | gio::ApplicationFlags::NON_UNIQUE
            } else {
                gio::ApplicationFlags::HANDLES_OPEN
            })
            .build();
        let startup_failed = Rc::new(Cell::new(false));
        app.add_main_option(
            "version",
            glib::Char::from(b'v'),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            crate::i18n::tr("Show the version and exit"),
            None,
        );
        app.add_main_option(
            "debug-info",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            crate::i18n::tr(
                "Show the versions of the browser, WebKitGTK, GTK and libadwaita and exit",
            ),
            None,
        );
        app.add_main_option(
            "profile",
            glib::Char::from(b'p'),
            glib::OptionFlags::NONE,
            glib::OptionArg::String,
            crate::i18n::tr("Start with this profile instead of the last one used"),
            Some("NAME"),
        );
        app.add_main_option(
            "inspect-profile",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::String,
            crate::i18n::tr("Print part of a profile as JSON and exit (session, history, bookmarks, zoom, downloads, site-settings, config, profiles)"),
            Some("WHAT"),
        );
        app.add_main_option(
            "automation",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            crate::i18n::tr(
                "Accept commands from bitter-cli agent and its MCP server, in the profile Agent",
            ),
            None,
        );
        app.add_main_option(
            "headless",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            crate::i18n::tr("With --automation: run without a window on this screen (needs Xvfb)"),
            None,
        );
        app.add_main_option(
            "automation-hosts",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::String,
            crate::i18n::tr(
                "With --automation: load pages from these hosts and their subdomains only",
            ),
            Some("HOST,HOST"),
        );
        app.add_main_option(
            "automation-block-hosts",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::String,
            crate::i18n::tr(
                "With --automation: never load pages from these hosts and their subdomains",
            ),
            Some("HOST,HOST"),
        );
        app.add_main_option(
            "automation-allow",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::String,
            crate::i18n::tr("With --automation: grant the client more (permissions, files, browser-pages, uploads, profile, or all)"),
            Some("GRANT,GRANT"),
        );
        app.add_main_option(
            "automation-scale",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::Int,
            crate::i18n::tr("With --headless: device pixels for each CSS pixel, from 1 to 3"),
            Some("N"),
        );
        app.add_main_option(
            "automation-timezone",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::String,
            crate::i18n::tr(
                "With --automation: the time zone pages are told, such as America/Sao_Paulo",
            ),
            Some("ZONE"),
        );
        app.add_main_option(
            "request-automation",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            crate::i18n::tr("Ask the person, in the open window, to let a program control it"),
            None,
        );
        app.add_main_option(
            "share-sign-ins",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::String,
            crate::i18n::tr("Ask the person, in the open window, to share their sign-ins of these sites with the Agent profile"),
            Some("HOSTS"),
        );
        app.add_main_option(
            "automation-session",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::String,
            crate::i18n::tr("With --automation: use the profile of this named session"),
            Some("NAME"),
        );
        app.add_main_option(
            "automation-temporary",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            crate::i18n::tr(
                "With --automation: use a profile that is removed when the browser ends",
            ),
            None,
        );
        app.add_main_option(
            "automation-owner",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::String,
            crate::i18n::tr("With --automation: end the browser when this process ends"),
            Some("PID"),
        );
        app.add_main_option(
            "automation-uploads",
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::Filename,
            crate::i18n::tr("With --automation: let the client give files of this folder to pages"),
            Some("DIR"),
        );
        app.set_option_context_parameter_string(Some("[URL…]"));
        app.set_option_context_summary(Some(crate::i18n::tr(
            "Open web addresses in Bitter Browser. Addresses go to the running window when there is one.",
        )));
        let requested = Rc::new(RefCell::new(None::<String>));
        let wanted = requested.clone();
        let automation = Rc::new(RefCell::new(None::<Automation>));
        let automated = automation.clone();
        app.connect_handle_local_options(move |app, options| {
            if options.contains("version") {
                println!("Bitter Browser {}", env!("CARGO_PKG_VERSION"));
                return std::ops::ControlFlow::Break(glib::ExitCode::SUCCESS);
            }
            if options.contains("debug-info") {
                print!("{}", crate::dialogs::debug_info());
                return std::ops::ControlFlow::Break(glib::ExitCode::SUCCESS);
            }
            if let Ok(Some(hosts)) = options.lookup::<String>("share-sign-ins") {
                if let Err(reason) = bitter_agent::protocol::parse_sign_in_hosts(&hosts) {
                    eprintln!("bitter-ui: {reason}");
                    return std::ops::ControlFlow::Break(glib::ExitCode::from(2));
                }
                // Like the request for control: the open browser asks.
                return std::ops::ControlFlow::Break(match app.register(gio::Cancellable::NONE) {
                    Ok(()) if app.is_remote() => {
                        app.activate_action("share-sign-ins", Some(&hosts.to_variant()));
                        glib::ExitCode::SUCCESS
                    }
                    Ok(()) => {
                        eprintln!(
                            "bitter-ui: No Bitter Browser window is open. Open the browser with \
                             the profile you are signed in with first."
                        );
                        glib::ExitCode::from(3)
                    }
                    Err(_error) => {
                        eprintln!("bitter-ui: The browser could not be reached");
                        glib::ExitCode::from(3)
                    }
                });
            }
            if options.contains("request-automation") {
                // Only a browser that is open can be asked: this process
                // hands the question to it and ends.
                return std::ops::ControlFlow::Break(match app.register(gio::Cancellable::NONE) {
                    Ok(()) if app.is_remote() => {
                        app.activate_action("request-automation", None);
                        glib::ExitCode::SUCCESS
                    }
                    Ok(()) => {
                        eprintln!(
                            "bitter-ui: No Bitter Browser window is open. Open the browser \
                                 first, or start one for automation with `bitter-cli agent start`."
                        );
                        glib::ExitCode::from(3)
                    }
                    Err(_error) => {
                        eprintln!("bitter-ui: The browser could not be reached");
                        glib::ExitCode::from(3)
                    }
                });
            }
            let profile = options.lookup::<String>("profile").ok().flatten();
            if let Ok(Some(what)) = options.lookup::<String>("inspect-profile") {
                let printed = Roots::system().and_then(|roots| {
                    crate::inspect::inspect(
                        &roots.config_root(),
                        profile.as_deref(),
                        &what,
                        &SystemKeys::new(&roots.config_root()),
                    )
                });
                return std::ops::ControlFlow::Break(match printed {
                    Ok(text) => {
                        println!("{text}");
                        glib::ExitCode::SUCCESS
                    }
                    Err(reason) => {
                        eprintln!("bitter-ui: {reason}");
                        glib::ExitCode::from(2)
                    }
                });
            }
            let text = |name: &str| options.lookup::<String>(name).ok().flatten();
            match automation_request(AutomationOptions {
                automation: options.contains("automation"),
                headless: options.contains("headless"),
                hosts: text("automation-hosts"),
                block_hosts: text("automation-block-hosts"),
                uploads: options
                    .lookup::<PathBuf>("automation-uploads")
                    .ok()
                    .flatten(),
                allow: text("automation-allow"),
                profile: profile.clone(),
                directory: bitter_agent::paths::control_dir_from_environment(),
                session: text("automation-session"),
                temporary: options.contains("automation-temporary"),
                owner: text("automation-owner"),
            }) {
                Ok(Some(request)) => {
                    // Its own instance: addresses of the person's browser
                    // never arrive here, and its commands never there.
                    app.set_flags(app.flags() | gio::ApplicationFlags::NON_UNIQUE);
                    automated.replace(Some(request));
                }
                Ok(None) => {}
                Err(reason) => {
                    eprintln!("bitter-ui: {reason}");
                    return std::ops::ControlFlow::Break(glib::ExitCode::from(2));
                }
            }
            if let Some(profile) = profile {
                wanted.replace(Some(profile));
            }
            std::ops::ControlFlow::Continue(())
        });

        app.connect_startup(|_| {
            crate::startup_step("toolkit started");
            crate::style::load();
            crate::startup_step("style loaded");
        });
        app.set_accels_for_action("win.preferences", &["<Control>comma"]);
        app.set_accels_for_action("app.quit", &["<Control>q"]);
        let quit = gio::SimpleAction::new("quit", None);
        let app_ref = app.downgrade();
        quit.connect_activate(move |_, _| {
            if let Some(app) = app_ref.upgrade() {
                for window in app.windows() {
                    window.close();
                }
                app.quit();
            }
        });
        app.add_action(&quit);

        let failure = startup_failed.clone();
        let session: Rc<RefCell<Option<Rc<Session>>>> = Rc::default();
        let asked = session.clone();
        let request = gio::SimpleAction::new("request-automation", None);
        request.connect_activate(move |_, _| {
            let running = asked.borrow().clone();
            if let Some(running) = running {
                running.request_automation();
            }
        });
        app.add_action(&request);
        let sharing = session.clone();
        let share = gio::SimpleAction::new("share-sign-ins", Some(glib::VariantTy::STRING));
        share.connect_activate(move |_, hosts| {
            let running = sharing.borrow().clone();
            if let (Some(running), Some(hosts)) =
                (running, hosts.and_then(|hosts| hosts.get::<String>()))
            {
                running.share_sign_ins(&hosts);
            }
        });
        app.add_action(&share);
        let ending = session.clone();
        app.connect_shutdown(move |_| {
            // Removes the control socket and the session token, and a
            // temporary profile.
            if let Some(session) = ending.borrow().as_ref() {
                session.end_automation();
            }
        });
        let opening = session.clone();
        app.connect_activate(move |app| {
            if let Some(window) = app.active_window() {
                window.present();
                return;
            }
            crate::startup_step("application registered");
            let existing = session.borrow().clone();
            let running = match existing {
                Some(running) => running,
                None => {
                    let roots = match Roots::system() {
                        Ok(roots) => roots,
                        Err(detail) => {
                            failure.set(true);
                            tracing::error!("Browser profile unavailable");
                            return startup_error(
                                app,
                                crate::i18n::tr("Browser profile unavailable"),
                                &detail,
                            );
                        }
                    };
                    let automation = automation.borrow_mut().take();
                    // A session in a profile of its own keeps it apart
                    // from the person's profiles.
                    let roots = match &automation {
                        Some(automation) if automation.profile.is_none() => {
                            roots.remove_left_temporary();
                            roots.for_automation(automation)
                        }
                        _ => roots,
                    };
                    let keys = Box::new(SystemKeys::new(&roots.config_root()));
                    let storage = match &automation {
                        // No keyring question in a session nobody watches:
                        // the key of the automation profile is a file. A
                        // profile of the person keeps its own key.
                        Some(automation) if automation.profile.is_none() => {
                            profile_session::KeyStorage::File
                        }
                        _ => profile_session::KeyStorage::from_environment(),
                    };
                    let running = Session::new(app, roots, keys, storage, failure.clone());
                    running.automation.replace(automation);
                    running.requested.replace(requested.borrow_mut().take());
                    session.replace(Some(running.clone()));
                    running
                }
            };
            running.start();
        });

        app.connect_open(move |app, files, _| {
            app.activate();
            // Without a session the profiles could not be read at all.
            let Some(session) = opening.borrow().clone() else {
                return;
            };
            for file in files {
                session.open_address(&file.uri());
            }
        });

        Self {
            app,
            startup_failed,
        }
    }

    pub fn run(&self) -> glib::ExitCode {
        let code = self.app.run();
        if self.startup_failed.get() {
            glib::ExitCode::FAILURE
        } else {
            code
        }
    }
}

/// What the automation options ask for, or why they cannot be honored.
fn automation_request(options: AutomationOptions) -> Result<Option<Automation>, String> {
    let AutomationOptions {
        automation,
        headless,
        hosts,
        block_hosts,
        uploads,
        allow,
        profile,
        directory,
        session,
        temporary,
        owner,
    } = options;
    if !automation {
        return if headless
            || hosts.is_some()
            || block_hosts.is_some()
            || uploads.is_some()
            || allow.is_some()
            || session.is_some()
            || temporary
            || owner.is_some()
        {
            Err(
                "--headless and the options that start with --automation- work with \
                 --automation only."
                    .to_owned(),
            )
        } else {
            Ok(None)
        };
    }
    let grants = allow
        .as_deref()
        .map(Grant::parse_list)
        .transpose()
        .map_err(|reason| format!("--automation-allow: {reason}"))?
        .unwrap_or_default();
    if profile.is_some() && !grants.contains(&Grant::Profile) {
        return Err(format!(
            "--automation uses the separate profile “{AGENT_PROFILE}”. To let a program drive \
             one of your own profiles, add --automation-allow profile."
        ));
    }
    if session
        .as_deref()
        .is_some_and(|name| !bitter_agent::paths::valid_session_name(name))
    {
        return Err(
            "--automation-session takes a name of 1 to 32 letters, digits, - and _.".to_owned(),
        );
    }
    if profile.is_some() && (temporary || session.is_some()) {
        return Err(
            "--automation-temporary and --automation-session use a profile of their own: they \
             do not go with --profile."
                .to_owned(),
        );
    }
    let owner = owner
        .map(|pid| {
            pid.parse::<u32>()
                .ok()
                .filter(|pid| process_start(*pid).is_some())
                .ok_or_else(|| format!("--automation-owner: no process has the id {pid}."))
        })
        .transpose()?;
    let directory = directory.ok_or(
        "--automation needs a place for its control socket: set XDG_RUNTIME_DIR, HOME or \
         BITTER_AGENT_DIR.",
    )?;
    let hosts = hosts
        .as_deref()
        .map(bitter_agent::protocol::parse_hosts)
        .transpose()
        .map_err(|reason| format!("--automation-hosts: {reason}"))?;
    let blocked_hosts = block_hosts
        .as_deref()
        .map(bitter_agent::protocol::parse_hosts)
        .transpose()
        .map_err(|reason| format!("--automation-block-hosts: {reason}"))?
        .unwrap_or_default();
    let uploads = uploads
        .map(|folder| {
            folder
                .canonicalize()
                .ok()
                .filter(|folder| folder.is_dir())
                .ok_or_else(|| {
                    format!(
                        "--automation-uploads: {} is not a folder.",
                        folder.display()
                    )
                })
        })
        .transpose()?;
    Ok(Some(Automation {
        directory,
        headless,
        hosts,
        blocked_hosts,
        uploads,
        grants,
        profile,
        session,
        temporary,
        owner,
    }))
}

/// Writes a file only this user can read, in place of one that was there.
/// It is written beside and then renamed, so a reader never sees half of
/// it.
fn write_private(path: &Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let partial = path.with_extension("partial");
    let _ = std::fs::remove_file(&partial);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&partial)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| std::fs::rename(&partial, path))
        .map_err(|error| format!("{} could not be written: {error}", path.display()))
}

fn startup_error(app: &adw::Application, heading: &str, detail: &str) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Bitter Browser")
        .default_width(560)
        .default_height(420)
        .build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    let page = adw::StatusPage::builder()
        .icon_name("dialog-warning-symbolic")
        .css_classes(["compact"])
        .title(glib::markup_escape_text(heading))
        .description(glib::markup_escape_text(detail))
        .build();
    let close = gtk4::Button::builder()
        .label(crate::i18n::tr("Close Bitter Browser"))
        .halign(gtk4::Align::Center)
        .css_classes(["pill"])
        .build();
    let weak_window = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(window) = weak_window.upgrade() {
            window.close();
        }
    });
    page.set_child(Some(&close));
    let scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&page)
        .build();
    toolbar.set_content(Some(&scroll));
    window.set_content(Some(&toolbar));
    window.present();
}

/// Hands an address another application opened to the window. The
/// address stays out of the log: it can carry what the person looked for
/// or a sign-in token.
fn open_external(window: &impl IsA<gtk4::Widget>, uri: &str) {
    if window
        .activate_action("win.open_uri", Some(&uri.to_variant()))
        .is_err()
    {
        tracing::warn!("Could not dispatch an external address");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_session::testing::{MemoryKeys, Roots as TestRoots};
    use crate::test_support::{gtk_lock, settle, wait_until};
    use bitter_agent::protocol::Call;
    use bitter_core::bookmarks::Bookmarks;
    use bitter_core::history::History;
    use std::time::Duration;

    /// What a log subscriber wrote.
    #[derive(Clone, Default)]
    struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for Captured {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
        type Writer = Self;

        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    /// An address another application opens can carry a search or a
    /// sign-in token. When the window cannot take it, such as the profile
    /// window, the log says so without the address (44d79b3).
    #[gtk4::test]
    fn an_external_address_that_cannot_be_opened_stays_out_of_the_log() {
        let _guard = gtk_lock();
        // A window without the browser's actions.
        let window = gtk4::ApplicationWindow::new(&crate::test_support::app());
        let log = Captured::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(log.clone())
            .finish();
        let address = "https://private.example.test/search?q=diagnosis&token=s3cret";
        tracing::subscriber::with_default(subscriber, || open_external(&window, address));
        window.destroy();
        let text = String::from_utf8_lossy(&log.0.lock().unwrap()).into_owned();
        assert!(
            text.contains("Could not dispatch an external address"),
            "{text}"
        );
        for part in [address, "private.example.test", "diagnosis", "s3cret"] {
            assert!(!text.contains(part), "{part} in the log: {text}");
        }
    }

    struct Setup {
        roots: TestRoots,
        keys: Rc<MemoryKeys>,
        failed: Rc<Cell<bool>>,
    }

    impl Setup {
        fn new(keys: MemoryKeys) -> Self {
            Self {
                roots: TestRoots::new(),
                keys: Rc::new(keys),
                failed: Rc::new(Cell::new(false)),
            }
        }

        /// A browser on these directories, as a new process would be.
        fn session(&self) -> Rc<Session> {
            Session::new(
                &crate::test_support::app(),
                Roots::at(self.roots.config(), self.roots.data(), self.roots.cache()),
                Box::new(self.keys.clone()),
                // Whatever the environment says, these tests use their keyring.
                profile_session::KeyStorage::Keyring,
                self.failed.clone(),
            )
        }

        fn registry(&self) -> Registry {
            Registry::open(&self.roots.config().join("bitter-browser")).unwrap()
        }
    }

    fn current_id(session: &Session) -> Option<String> {
        session
            .current
            .borrow()
            .as_ref()
            .map(|current| current.entry.id.clone())
    }

    fn host(session: &Rc<Session>) -> Host {
        Host(Rc::downgrade(session))
    }

    /// Ends a session the way quitting does, releasing the profile.
    fn quit(session: Rc<Session>) {
        session.close_current();
        if let Some(gate) = session.gate.borrow_mut().take() {
            gate.window.destroy();
        }
        settle();
    }

    #[test]
    fn automation_is_asked_for_with_its_own_options() {
        let folder = tempfile::tempdir().unwrap();
        let uploads = folder.path().canonicalize().unwrap();
        let options = |change: fn(&mut AutomationOptions)| {
            let mut options = AutomationOptions {
                automation: true,
                directory: Some(PathBuf::from("/run/user/1/bitter-browser")),
                ..Default::default()
            };
            change(&mut options);
            options
        };
        assert_eq!(
            automation_request(AutomationOptions {
                profile: Some("Work".to_owned()),
                ..Default::default()
            }),
            Ok(None)
        );
        let mut asked = options(|options| {
            options.headless = true;
            options.hosts = Some("example.org, localhost".to_owned());
            options.block_hosts = Some("ads.example.org".to_owned());
            options.allow = Some("permissions,profile".to_owned());
            options.profile = Some("Work".to_owned());
        });
        asked.uploads = Some(folder.path().to_owned());
        assert_eq!(
            automation_request(asked),
            Ok(Some(Automation {
                directory: PathBuf::from("/run/user/1/bitter-browser"),
                headless: true,
                hosts: Some(vec!["example.org".to_owned(), "localhost".to_owned()]),
                blocked_hosts: vec!["ads.example.org".to_owned()],
                uploads: Some(uploads),
                grants: vec![Grant::Permissions, Grant::Profile],
                profile: Some("Work".to_owned()),
                session: None,
                temporary: false,
                owner: None,
            }))
        );
        assert_eq!(
            automation_request(options(|options| options.allow = Some("all".to_owned())))
                .unwrap()
                .unwrap()
                .grants,
            Grant::ALL
        );
        let refused =
            |options: AutomationOptions| automation_request(options).expect_err("refused");
        for change in [
            (|options| options.headless = true) as fn(&mut AutomationOptions),
            |options| options.hosts = Some("a.example".to_owned()),
            |options| options.block_hosts = Some("a.example".to_owned()),
            |options| options.uploads = Some(PathBuf::from("/tmp")),
            |options| options.allow = Some("all".to_owned()),
            |options| options.session = Some("shop".to_owned()),
            |options| options.temporary = true,
            |options| options.owner = Some("1".to_owned()),
        ] {
            let mut without = options(change);
            without.automation = false;
            assert!(refused(without).contains("with --automation only"));
        }
        let own = std::process::id();
        let with = automation_request(options(|options| {
            options.session = Some("shop_2".to_owned());
            options.temporary = true;
            options.owner = Some(std::process::id().to_string());
        }))
        .unwrap()
        .unwrap();
        assert_eq!(
            (with.session.as_deref(), with.temporary, with.owner),
            (Some("shop_2"), true, Some(own))
        );
        assert!(
            refused(options(|options| options.session = Some("a/b".to_owned())))
                .contains("1 to 32 letters")
        );
        for owner in ["soon", "0", "4294967295"] {
            let mut asked = options(|_| {});
            asked.owner = Some(owner.to_owned());
            assert!(refused(asked).contains("no process has the id"), "{owner}");
        }
        for change in [
            (|options| options.temporary = true) as fn(&mut AutomationOptions),
            |options| options.session = Some("shop".to_owned()),
        ] {
            let mut asked = options(change);
            asked.allow = Some("profile".to_owned());
            asked.profile = Some("Work".to_owned());
            assert!(refused(asked).contains("do not go with --profile"));
        }
        // A profile of the person is driven only when they grant it.
        assert!(
            refused(options(|options| options.profile = Some("Work".to_owned())))
                .contains("--automation-allow profile")
        );
        assert!(
            refused(options(|options| {
                options.profile = Some("Work".to_owned());
                options.allow = Some("files".to_owned());
            }))
            .contains("--automation-allow profile")
        );
        assert!(refused(options(|options| options.directory = None)).contains("BITTER_AGENT_DIR"));
        assert!(
            refused(options(
                |options| options.hosts = Some("http://x/path".to_owned())
            ))
            .contains("not a host")
        );
        assert!(
            refused(options(
                |options| options.allow = Some("everything".to_owned())
            ))
            .contains("cannot be granted")
        );
        assert!(
            refused(options(|options| {
                options.uploads = Some(PathBuf::from("/nonexistent/uploads"));
            }))
            .contains("is not a folder")
        );
    }

    #[gtk4::test]
    fn automation_opens_its_own_profile_and_a_control_socket() {
        let _guard = gtk_lock();
        let setup = Setup::new(MemoryKeys::working());
        let control = setup.roots.cache().join("control");
        let automated = |setup: &Setup| {
            let session = setup.session();
            session.automation.replace(Some(Automation {
                directory: control.clone(),
                headless: false,
                hosts: None,
                blocked_hosts: Vec::new(),
                uploads: None,
                grants: Vec::new(),
                profile: None,
                session: None,
                temporary: false,
                owner: None,
            }));
            session
        };
        // A first start: there is no list of profiles yet.
        let session = automated(&setup);
        session.start();
        assert!(!setup.failed.get(), "{:?}", session.failures.borrow());
        let agent = setup
            .registry()
            .find_by_name(AGENT_PROFILE)
            .expect("made")
            .id
            .clone();
        assert_eq!(current_id(&session), Some(agent.clone()));
        assert_ne!(agent, DEFAULT_PROFILE);
        assert!(session.accepts_automation());
        assert!(control.join(bitter_agent::paths::SOCKET_NAME).exists());
        {
            let current = session.current.borrow();
            let window = &current.as_ref().unwrap().window;
            assert_eq!(
                window.shown_messages(),
                [
                    "Automation is on: a program can control this window, in a profile of its \
                     own."
                ]
            );
            assert_eq!(window.profile_label().as_deref(), Some(AGENT_PROFILE));
        }

        // A second browser in the same place is refused, without a window.
        let other = Setup::new(MemoryKeys::working());
        let second = automated(&other);
        second.start();
        assert!(other.failed.get());
        assert_eq!(
            second.failures.borrow()[0].0,
            "Automation could not be turned on"
        );
        assert_eq!(current_id(&second), None);
        assert!(!second.accepts_automation());
        quit(second);

        // Closing the window closes the socket; the profile is used again.
        quit(session);
        assert!(!control.join(bitter_agent::paths::SOCKET_NAME).exists());
        let session = automated(&setup);
        session.start();
        assert_eq!(current_id(&session), Some(agent));
        assert_eq!(setup.registry().profiles().len(), 2);
        quit(session);
    }

    #[gtk4::test]
    fn sessions_have_their_own_profiles_and_temporary_ones_are_removed() {
        let _guard = gtk_lock();
        let setup = Setup::new(MemoryKeys::working());
        let system = || {
            Roots::at(
                setup.roots.config(),
                setup.roots.data(),
                setup.roots.cache(),
            )
        };
        // A browser started with these automation options, as
        // `connect_activate` makes it.
        let automated = |change: fn(&mut Automation)| {
            let mut automation = Automation {
                directory: setup.roots.cache().join("control"),
                headless: false,
                hosts: None,
                blocked_hosts: Vec::new(),
                uploads: None,
                grants: Vec::new(),
                profile: None,
                session: None,
                temporary: false,
                owner: None,
            };
            change(&mut automation);
            system().remove_left_temporary();
            let session = Session::new(
                &crate::test_support::app(),
                system().for_automation(&automation),
                Box::new(setup.keys.clone()),
                profile_session::KeyStorage::File,
                setup.failed.clone(),
            );
            session.automation.replace(Some(automation));
            session
        };
        let name_of = |session: &Session| {
            session
                .current
                .borrow()
                .as_ref()
                .map(|current| current.entry.name.clone())
        };
        // Whether the engine keeps the sites' data of the window in memory.
        let in_memory = |session: &Session| {
            session
                .current
                .borrow()
                .as_ref()
                .map(|current| current.window.web_data_in_memory())
        };
        let places = |part: &str| {
            let roots = system().below(Path::new(part));
            [roots.config, roots.data, roots.cache]
        };
        // Profiles of automation share the person's filter lists and
        // their compiled form, so none downloads or compiles them again.
        let shared = system().below(Path::new("automation/temporary/1")).filters;
        assert_eq!(shared.lists, system().filters.lists);
        assert_eq!(shared.compiled, system().filters.compiled);
        assert!(shared.compiled.starts_with(setup.roots.cache()));

        // The person's browser is open the whole time: automation in a
        // profile of its own does not need it closed.
        let person = setup.session();
        person.start();
        assert_eq!(current_id(&person).as_deref(), Some(DEFAULT_PROFILE));

        // A named session keeps a profile of its own.
        let session = automated(|automation| automation.session = Some("shop".to_owned()));
        session.start();
        assert!(!setup.failed.get(), "{:?}", session.failures.borrow());
        assert_eq!(name_of(&session).as_deref(), Some("Agent shop"));
        // Two sessions run side by side.
        let default = automated(|automation| {
            automation.directory = automation.directory.join("other");
        });
        default.start();
        assert!(!setup.failed.get(), "{:?}", default.failures.borrow());
        assert_eq!(name_of(&default).as_deref(), Some(AGENT_PROFILE));
        // Profiles that are kept keep the sites' data on disk.
        assert_eq!(in_memory(&session), Some(false));
        assert_eq!(in_memory(&default), Some(false));
        default.end_automation();
        quit(default);
        session.end_automation();
        quit(session);
        for place in places("automation/sessions/shop")
            .iter()
            .chain(&places("automation/default"))
        {
            assert!(place.is_dir(), "{}", place.display());
        }
        // The person's list of profiles never names them.
        assert_eq!(setup.registry().profiles().len(), 1);

        // What a browser that was killed left: the temporary profile of
        // a process that is gone. One of a living process stays.
        for pid in ["4294967294", "1"] {
            for place in places(&format!("automation/temporary/{pid}")) {
                std::fs::create_dir_all(place.join("bitter-browser")).unwrap();
            }
        }
        let own = format!("automation/temporary/{}", std::process::id());
        let session = automated(|automation| automation.temporary = true);
        session.start();
        assert!(!setup.failed.get(), "{:?}", session.failures.borrow());
        assert_eq!(name_of(&session).as_deref(), Some("Agent temporary"));
        // The engine writes nothing of the sites into it: its network
        // process could do so after the removal below.
        assert_eq!(in_memory(&session), Some(true));
        for place in places(&own).iter().chain(&places("automation/temporary/1")) {
            assert!(place.is_dir(), "{}", place.display());
        }
        for place in places("automation/temporary/4294967294") {
            assert!(!place.exists(), "{}", place.display());
        }
        // The end of the session removes the profile and its data.
        session.end_automation();
        settle();
        assert_eq!(current_id(&session), None);
        for place in places(&own) {
            assert!(!place.exists(), "{}", place.display());
        }
        // Ending twice does nothing more.
        session.end_automation();
        quit(session);

        // A session ends with the process that owns it.
        let mut owner = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let session = automated(|automation| automation.temporary = true);
        session.automation.borrow_mut().as_mut().unwrap().owner = Some(owner.id());
        session.start();
        assert!(session.accepts_automation());
        assert!(!wait_until(Duration::from_millis(1200), || {
            current_id(&session).is_none()
        }));
        owner.kill().unwrap();
        owner.wait().unwrap();
        assert!(wait_until(Duration::from_secs(10), || {
            current_id(&session).is_none()
        }));
        assert!(!session.accepts_automation());
        for place in places(&own) {
            assert!(!place.exists(), "{}", place.display());
        }
        quit(session);
        // A session that is not temporary keeps its profile at its end.
        let kept = automated(|_| {});
        kept.start();
        kept.end_automation();
        assert!(current_id(&kept).is_some());
        quit(kept);
        assert_eq!(current_id(&person).as_deref(), Some(DEFAULT_PROFILE));
        quit(person);
    }

    #[gtk4::test]
    fn a_program_controls_the_open_window_only_after_the_person_allows_it() {
        let _guard = gtk_lock();
        let setup = Setup::new(MemoryKeys::working());
        let directory = Session::attached_dir().expect("the test session has a runtime directory");
        let refused = directory.join(bitter_agent::paths::REFUSED_NAME);
        let socket = directory.join(bitter_agent::paths::SOCKET_NAME);
        let session = setup.session();
        // Before a window is open there is nobody to ask.
        session.request_automation();
        assert!(session.attach_question.borrow().is_none());
        session.start();
        settle();
        let messages = |session: &Session| {
            session
                .current
                .borrow()
                .as_ref()
                .map(|current| current.window.shown_messages())
                .unwrap_or_default()
        };

        // The person is asked, once, and refuses.
        session.request_automation();
        let question = session.attach_question.borrow().clone().expect("asked");
        assert_eq!(
            question.heading().as_deref(),
            Some("Let a program control this window?")
        );
        assert_eq!(question.default_response().as_deref(), Some("refuse"));
        assert_eq!(question.close_response(), "refuse");
        session.request_automation();
        session.answer_attach(false);
        assert!(refused.exists());
        assert!(!session.accepts_automation() && !socket.exists());
        // An answer without a question does nothing.
        session.answer_attach(true);
        assert!(!session.accepts_automation());

        // Asked again, the person allows it.
        session.request_automation();
        assert!(!refused.exists());
        session.answer_attach(true);
        assert!(session.accepts_automation() && session.attached.get());
        assert!(socket.exists());
        assert!(
            messages(&session)
                .last()
                .is_some_and(|message| message.starts_with("Automation is on: a program can see"))
        );
        // It is controlled already: nothing more to ask.
        session.request_automation();
        assert!(session.attach_question.borrow().is_none());

        // The program sees the person's window, and its quit ends its
        // control, not the browser.
        let (sender, receiver) = std::sync::mpsc::channel();
        let path = directory.clone();
        std::thread::spawn(move || {
            let mut client = bitter_agent::client::Client::connect(&path, "test").unwrap();
            let profile = client.browser["profile"].clone();
            let tabs = client.call("tabs.list", serde_json::json!({}));
            let ended = client.call("browser.quit", serde_json::json!({}));
            sender.send((profile, tabs, ended))
        });
        let mut answers = None;
        assert!(wait_until(Duration::from_secs(20), || {
            answers = receiver.try_recv().ok();
            answers.is_some()
        }));
        let (profile, tabs, ended) = answers.unwrap();
        assert_eq!(profile, "Default");
        assert!(tabs.unwrap()["tabs"].is_array());
        assert_eq!(
            ended.unwrap()["message"],
            "Automation of this window ended. The window stays open."
        );
        assert!(wait_until(Duration::from_secs(10), || !session
            .attached
            .get()));
        assert!(!session.accepts_automation() && !socket.exists());
        assert_eq!(current_id(&session).as_deref(), Some(DEFAULT_PROFILE));
        assert_eq!(
            messages(&session).last().map(String::as_str),
            Some("Automation ended: no program controls this window.")
        );
        // Ending it again does nothing.
        session.detach();

        // Allowed again, and the window is closed: the socket goes with
        // it.
        session.request_automation();
        session.answer_attach(true);
        assert!(socket.exists());
        quit_session(&session);
        assert!(!socket.exists() && !session.attached.get());
        let _ = std::fs::remove_file(&refused);

        // A browser that was started for automation is not asked.
        let other = Setup::new(MemoryKeys::working());
        let automated = other.session();
        automated.automation.replace(Some(Automation {
            directory: other.roots.cache().join("control"),
            headless: false,
            hosts: None,
            blocked_hosts: Vec::new(),
            uploads: None,
            grants: Vec::new(),
            profile: None,
            session: None,
            temporary: false,
            owner: None,
        }));
        automated.start();
        automated.request_automation();
        assert!(automated.attach_question.borrow().is_none());
        quit(automated);
        quit(session);
    }

    #[gtk4::test]
    fn sign_ins_are_shared_only_after_the_person_allows_it() {
        use std::os::unix::fs::PermissionsExt;
        let _guard = gtk_lock();
        let setup = Setup::new(MemoryKeys::working());
        let directory = bitter_agent::paths::control_dir_from_environment()
            .expect("the test session has a runtime directory");
        let file = directory.join(bitter_agent::paths::SIGN_INS_NAME);
        let refused = directory.join(bitter_agent::paths::SIGN_INS_REFUSED_NAME);
        let session = setup.session();
        session.start();
        settle();
        // Cookies of the person's profile: two of the site, one of
        // another.
        let handler = session
            .current
            .borrow()
            .as_ref()
            .map(|current| current.window.automation_handler())
            .unwrap();
        for (name, url) in [
            ("sid", "https://github.com/"),
            ("api", "https://api.github.com/"),
            ("other", "https://example.org/"),
        ] {
            let call = Call::parse(
                "cookies.set",
                &serde_json::json!({ "name": name, "value": "v", "url": url, "max_age": 3600 }),
            )
            .unwrap();
            let done = Rc::new(Cell::new(false));
            let flag = done.clone();
            let answer = handler(call);
            glib::spawn_future_local(async move {
                answer.await.unwrap();
                flag.set(true);
            });
            assert!(wait_until(Duration::from_secs(10), || done.get()));
        }

        // Wrong hosts are not asked about.
        session.share_sign_ins("com");
        assert!(session.sign_ins_question.borrow().is_none());
        // The person is asked, once, and refuses.
        session.share_sign_ins("github.com");
        let question = session.sign_ins_question.borrow().clone().expect("asked");
        assert_eq!(
            question.heading().as_deref(),
            Some("Share your sign-ins with the Agent profile?")
        );
        assert!(
            question.body().contains("github.com"),
            "{}",
            question.body()
        );
        assert_eq!(question.default_response().as_deref(), Some("refuse"));
        assert_eq!(question.close_response(), "refuse");
        session.share_sign_ins("example.org");
        session.answer_sign_ins(&directory, vec!["github.com".to_owned()], false);
        assert!(refused.exists() && !file.exists());

        // Asked again, the person allows it: the cookies of the site, for
        // this user only.
        session.share_sign_ins("github.com");
        assert!(!refused.exists());
        session.answer_sign_ins(&directory, vec!["github.com".to_owned()], true);
        assert!(wait_until(Duration::from_secs(10), || file.exists()));
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let state: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let mut names: Vec<&str> = state["cookies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|cookie| cookie["name"].as_str().unwrap())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["api", "sid"]);
        assert_eq!(state["origins"], serde_json::json!([]));
        let _ = std::fs::remove_file(&file);
        quit(session);
    }

    /// Closes the window of a session that is used again afterwards.
    fn quit_session(session: &Session) {
        session.close_current();
        settle();
    }

    #[test]
    fn a_process_is_named_by_its_id_and_its_start() {
        let own = process_start(std::process::id()).expect("this process runs");
        assert_eq!(process_start(std::process::id()), Some(own));
        assert_eq!(process_start(u32::MAX - 1), None);
    }

    #[gtk4::test]
    fn the_first_start_encrypts_the_default_profile_with_a_keyring_key() {
        let _guard = gtk_lock();
        let setup = Setup::new(MemoryKeys::working());
        // Data left by a version without profiles.
        let legacy = setup.roots.data().join("bitter-browser");
        std::fs::create_dir_all(&legacy).unwrap();
        History::open(&legacy)
            .unwrap()
            .add_visit("https://old.example.test/", Some("Old"))
            .unwrap();
        Bookmarks::open(&legacy)
            .unwrap()
            .add_bookmark("https://old.example.test/", Some("Old"))
            .unwrap();

        let session = setup.session();
        session.start();
        settle();
        assert!(!setup.failed.get(), "{:?}", session.failures.borrow());
        assert_eq!(current_id(&session).as_deref(), Some(DEFAULT_PROFILE));
        {
            let current = session.current.borrow();
            let current = current.as_ref().unwrap();
            assert!(current.window.is_open());
            assert_eq!(current.window.profile_label().as_deref(), Some("Default"));
            assert_eq!(
                current.window.bookmark_count(),
                1,
                "the old bookmark moved in"
            );
            assert_eq!(
                current.window.shown_messages(),
                ["Your data from the earlier version is now encrypted in this profile."]
            );
            assert_eq!(current.entry.protection, Some(Protection::Keyring));
        }
        // The key is in the keyring and nowhere on disk.
        let key = setup
            .keys
            .keys
            .borrow()
            .get(DEFAULT_PROFILE)
            .cloned()
            .unwrap();
        let profile_dir = setup.roots.config().join("bitter-browser/profiles/default");
        assert!(!profile_dir.join("key").exists());
        let hex = key.to_hex().unwrap();
        for file in ["vault.db", "history.db", "bookmarks.db"] {
            let bytes = std::fs::read(profile_dir.join(file)).unwrap();
            assert!(!bytes.starts_with(b"SQLite format 3"), "{file}");
            assert!(
                !bytes.windows(11).any(|window| window == b"old.example"),
                "{file}"
            );
        }
        let list =
            std::fs::read_to_string(setup.roots.config().join("bitter-browser/profiles.json"))
                .unwrap();
        assert!(
            list.contains("\"keyring\"") && !list.contains(&hex),
            "{list}"
        );
        // The plain files of the earlier version are gone.
        assert!(!legacy.join("history.sqlite").exists());
        assert!(!legacy.join("bookmarks.sqlite").exists());
        quit(session);

        // The next start finds the same key and the same data.
        let session = setup.session();
        session.start();
        settle();
        assert_eq!(current_id(&session).as_deref(), Some(DEFAULT_PROFILE));
        let current = session.current.borrow();
        assert_eq!(current.as_ref().unwrap().window.bookmark_count(), 1);
        assert!(current.as_ref().unwrap().window.shown_messages().is_empty());
        drop(current);
        quit(session);
    }

    #[gtk4::test]
    fn profiles_are_separate_and_can_be_created_switched_renamed_and_removed() {
        let _guard = gtk_lock();
        let setup = Setup::new(MemoryKeys::working());
        let session = setup.session();
        session.start();
        settle();
        let host = host(&session);
        assert!(host.keyring_available());
        assert_eq!(host.current(), DEFAULT_PROFILE);
        session
            .current
            .borrow()
            .as_ref()
            .unwrap()
            .window
            .add_bookmark("https://default.example.test/");

        let work = host.create("Work").unwrap();
        assert!(
            host.create("work")
                .unwrap_err()
                .contains("already has this name")
        );
        assert_eq!(host.profiles().len(), 2);
        assert!(host.remove(DEFAULT_PROFILE).is_err());
        assert!(
            host.remove(&host.current())
                .unwrap_err()
                .contains("Switch to another profile")
        );

        host.switch_to(&work.id);
        host.switch_to(&work.id);
        settle();
        assert_eq!(current_id(&session).as_deref(), Some(work.id.as_str()));
        {
            let current = session.current.borrow();
            let window = &current.as_ref().unwrap().window;
            assert_eq!(window.profile_label().as_deref(), Some("Work"));
            assert_eq!(window.bookmark_count(), 0, "another profile's bookmarks");
            window.add_bookmark("https://work.example.test/");
        }
        // Each profile has its own key and its own directories.
        let keys = setup.keys.keys.borrow();
        assert_ne!(keys.get(DEFAULT_PROFILE), keys.get(&work.id));
        drop(keys);
        let work_dir = setup
            .roots
            .config()
            .join("bitter-browser/profiles")
            .join(&work.id);
        assert!(work_dir.join("vault.db").exists());
        assert!(
            setup
                .roots
                .data()
                .join("bitter-browser/profiles")
                .join(&work.id)
                .join("web")
                .exists()
        );
        assert_eq!(setup.registry().last_used().id, work.id);

        // Renaming the open profile shows at once.
        host.rename(&work.id, "Office").unwrap();
        assert!(host.rename(&work.id, "Default").is_err());
        assert_eq!(
            session
                .current
                .borrow()
                .as_ref()
                .unwrap()
                .window
                .profile_label()
                .as_deref(),
            Some("Office")
        );

        // Back to the default profile; its data is as it was left.
        host.switch_to(DEFAULT_PROFILE);
        settle();
        assert_eq!(current_id(&session).as_deref(), Some(DEFAULT_PROFILE));
        assert_eq!(
            session
                .current
                .borrow()
                .as_ref()
                .unwrap()
                .window
                .bookmark_count(),
            1
        );

        // Removing a profile deletes its data, its key and its entry.
        eprintln!(
            "removing at {:?}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
        );
        host.remove(&work.id).unwrap();
        assert!(!work_dir.exists());
        // SEC-08.3: the engine can write to the directory after the removal.
        // It goes again, and the data of the other profiles stays.
        let removed = setup
            .roots
            .data()
            .join("bitter-browser/profiles")
            .join(&work.id);
        let other = removed.with_file_name("p-other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::create_dir_all(removed.join("web")).unwrap();
        std::fs::write(removed.join("web/observations.db"), b"site.test").unwrap();
        assert!(wait_until(Duration::from_secs(10), || !removed.exists()));
        assert!(other.exists());
        std::fs::remove_dir(&other).unwrap();
        assert!(!setup.keys.keys.borrow().contains_key(&work.id));
        assert_eq!(host.profiles().len(), 1);
        assert!(host.remove(&work.id).is_err());
        quit(session);

        // Asking for a profile by name starts with it; an unknown name
        // names the ones that exist.
        let session = setup.session();
        host_create_for_next(&setup, "Family");
        session.requested.replace(Some("family".to_owned()));
        session.start();
        settle();
        assert_eq!(
            session.current.borrow().as_ref().unwrap().entry.name,
            "Family"
        );
        quit(session);
        let session = setup.session();
        session.requested.replace(Some("Nobody".to_owned()));
        session.start();
        assert!(setup.failed.get());
        let failures = session.failures.borrow();
        assert_eq!(failures[0].0, "No such profile");
        assert!(
            failures[0].1.contains("Default, Family"),
            "{}",
            failures[0].1
        );
        drop(failures);
        for window in crate::test_support::app().windows() {
            window.destroy();
        }
        settle();
    }

    /// The WebKit network processes that this process started and that
    /// still run.
    fn network_processes() -> Vec<u32> {
        let me = std::process::id();
        let mut found: Vec<u32> = std::fs::read_dir("/proc")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let pid = entry.file_name().to_str()?.parse::<u32>().ok()?;
                let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
                // `pid (name) state parent …`; the name can hold spaces.
                let (name, rest) = stat.split_once(" (")?.1.rsplit_once(") ")?;
                let mut fields = rest.split_whitespace();
                let state = fields.next()?;
                let parent = fields.next()?.parse::<u32>().ok()?;
                (parent == me && state != "Z" && name.starts_with("WebKitNetwork")).then_some(pid)
            })
            .collect();
        found.sort_unstable();
        found
    }

    /// The files below `directory`, all of them or those named `name`.
    fn files_below(directory: &Path, name: Option<&str>) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                found.extend(files_below(&path, name));
            } else if name.is_none_or(|name| entry.file_name() == name) {
                found.push(path);
            }
        }
        found
    }

    /// Runs one automation call on the open window of `session`.
    fn call(session: &Session, method: &str, params: serde_json::Value) -> serde_json::Value {
        let handler = session
            .current
            .borrow()
            .as_ref()
            .map(|current| current.window.automation_handler())
            .expect("an open window");
        let answer = handler(Call::parse(method, &params).unwrap());
        let result = Rc::new(RefCell::new(None));
        let slot = result.clone();
        glib::spawn_future_local(async move {
            slot.replace(Some(answer.await));
        });
        assert!(wait_until(Duration::from_secs(20), || result
            .borrow()
            .is_some()));
        let outcome = result.take().unwrap();
        outcome.unwrap_or_else(|error| panic!("{method}: {error:?}"))
    }

    /// Removing a profile while another one is open: the engine's network
    /// process, which serves both, keeps running and loading pages, and
    /// the removed profile's disk cache sends its watch no event.
    ///
    /// The network process keeps the session of a closed window as long
    /// as its web processes live, and watches a file (`dump`) of that
    /// session's disk cache (`WebKitCache`). Deleting the cache in place
    /// put the watch on GLib's list of missing files; a few seconds later
    /// the session wrote a cache entry again, which made the directory
    /// anew, and the watch called into the cache, which then wrote
    /// `Version 17/dump.json` (WebKitGTK 2.54.5, 2026-12-16). Had the
    /// session ended in between, the call would have gone to freed memory
    /// and the network process would have crashed, as it did in the test
    /// suite (`NetworkCache::dumpFileChanged`).
    #[gtk4::test]
    fn removing_a_profile_leaves_the_network_process_of_the_open_one_running() {
        let _guard = gtk_lock();
        let server = crate::test_support::Server::start(|head| {
            let target = head.split_whitespace().nth(1).unwrap_or("/");
            crate::test_support::page(
                target,
                &["Cache-Control: max-age=3600"],
                &format!("<p>{target}</p>"),
            )
        });
        let open = |session: &Session, path: &str| {
            call(
                session,
                "page.navigate",
                serde_json::json!({ "url": format!("{}{path}", server.base) }),
            );
            let text = call(
                session,
                "page.read",
                serde_json::json!({ "format": "text" }),
            );
            assert!(text.to_string().contains(path), "{path}: {text}");
        };
        let setup = Setup::new(MemoryKeys::working());
        let session = setup.session();
        session.start();
        settle();
        let host = host(&session);
        let work = host.create("Work").unwrap();
        host.switch_to(&work.id);
        settle();
        assert_eq!(current_id(&session).as_deref(), Some(work.id.as_str()));
        open(&session, "/work");
        let cache = setup.roots.cache().join("bitter-browser");
        let work_cache = cache.join("profiles").join(&work.id);
        assert!(
            wait_until(Duration::from_secs(10), || work_cache
                .join("web/WebKitCache")
                .is_dir()),
            "the profile has no disk cache"
        );

        host.switch_to(DEFAULT_PROFILE);
        settle();
        assert_eq!(current_id(&session).as_deref(), Some(DEFAULT_PROFILE));
        open(&session, "/default");
        let running = network_processes();
        assert!(!running.is_empty(), "no network process found");

        host.remove(&work.id).unwrap();
        for place in [setup.roots.config(), setup.roots.data()] {
            let place = place.join("bitter-browser/profiles").join(&work.id);
            assert!(!place.exists(), "{}", place.display());
        }
        assert!(!work_cache.exists());
        // The cache entry came back about 3 seconds after the removal,
        // and the watch saw it about 3 seconds later.
        wait_until(Duration::from_secs(10), || false);
        let dumps = files_below(&cache, Some("dump.json"));
        assert!(dumps.is_empty(), "the cache's watch was called: {dumps:?}");
        // What is left of the profile holds no file.
        let left = files_below(&cache.join("removed"), None);
        assert!(left.is_empty(), "{left:?}");

        open(&session, "/after");
        let now = network_processes();
        for pid in &running {
            assert!(
                now.contains(pid),
                "network process {pid} ended: {running:?} became {now:?}"
            );
        }
        quit(session);
    }

    /// Adds a profile to the list on disk, as an earlier session did.
    fn host_create_for_next(setup: &Setup, name: &str) {
        setup.registry().create(name).unwrap();
    }

    #[gtk4::test]
    fn a_password_replaces_the_keyring_key_and_is_asked_at_the_next_start() {
        let _guard = gtk_lock();
        let setup = Setup::new(MemoryKeys::working());
        let session = setup.session();
        session.start();
        settle();
        let host = host(&session);
        session
            .current
            .borrow()
            .as_ref()
            .unwrap()
            .window
            .add_bookmark("https://kept.example.test/");

        // A weak password is refused before anything changes.
        assert_eq!(
            host.set_password(Some("short")).unwrap_err(),
            "Use at least 8 characters."
        );
        assert!(setup.keys.keys.borrow().contains_key(DEFAULT_PROFILE));

        host.set_password(Some("correct horse battery")).unwrap();
        settle();
        {
            let current = session.current.borrow();
            let current = current.as_ref().unwrap();
            assert_eq!(current.entry.protection, Some(Protection::Password));
            assert_eq!(current.window.bookmark_count(), 1);
            assert_eq!(
                current.window.shown_messages(),
                ["The profile is now protected by the password."]
            );
        }
        // The old key left the keyring: it opens nothing now.
        assert!(setup.keys.keys.borrow().is_empty());
        assert_eq!(
            setup.registry().last_used().protection,
            Some(Protection::Password)
        );
        quit(session);

        // The next start asks for the password and takes only the right one.
        let session = setup.session();
        session.start();
        settle();
        assert!(session.current.borrow().is_none());
        {
            let gate = session.gate.borrow();
            let gate = gate.as_ref().expect("a password window");
            gate.password.set_text("wrong password");
            gate.submit.emit_clicked();
            assert_eq!(
                gate.error.label(),
                "That password does not open this profile."
            );
            assert!(gate.window.is_visible());
            gate.password.set_text("correct horse battery");
            gate.submit.emit_clicked();
        }
        settle();
        assert_eq!(current_id(&session).as_deref(), Some(DEFAULT_PROFILE));
        assert_eq!(
            session
                .current
                .borrow()
                .as_ref()
                .unwrap()
                .window
                .bookmark_count(),
            1
        );
        assert!(!session.gate.borrow().as_ref().unwrap().window.is_visible());

        // Removing the password puts a new random key in the keyring.
        let host = self::host(&session);
        host.set_password(None).unwrap();
        settle();
        assert_eq!(
            session.current.borrow().as_ref().unwrap().entry.protection,
            Some(Protection::Keyring)
        );
        assert!(setup.keys.keys.borrow().contains_key(DEFAULT_PROFILE));
        assert_eq!(
            session
                .current
                .borrow()
                .as_ref()
                .unwrap()
                .window
                .bookmark_count(),
            1
        );
        quit(session);
        let session = setup.session();
        session.start();
        settle();
        assert!(
            session.gate.borrow().is_none(),
            "no password is asked any more"
        );
        assert_eq!(current_id(&session).as_deref(), Some(DEFAULT_PROFILE));
        quit(session);
    }

    /// Until this test, a link clicked in another program while the
    /// browser asked for the password went to the password window, which
    /// cannot open it, and was lost.
    #[gtk4::test]
    fn an_address_that_arrives_before_the_password_opens_after_it() {
        let _guard = gtk_lock();
        let setup = Setup::new(MemoryKeys::working());
        let session = setup.session();
        session.start();
        settle();
        session.open_address("http://127.0.0.1:9/at-once");
        let addresses = |session: &Session| {
            session
                .current
                .borrow()
                .as_ref()
                .unwrap()
                .window
                .open_addresses()
        };
        assert_eq!(
            addresses(&session),
            ["bitter://newtab", "http://127.0.0.1:9/at-once"]
        );
        assert!(session.waiting.borrow().is_empty());
        host(&session)
            .set_password(Some("correct horse battery"))
            .unwrap();
        settle();
        quit(session);

        let session = setup.session();
        session.start();
        settle();
        assert!(session.current.borrow().is_none());
        session.open_address("http://127.0.0.1:9/first");
        session.open_address("http://127.0.0.1:9/second");
        {
            let gate = session.gate.borrow();
            let gate = gate.as_ref().expect("a password window");
            // A wrong password keeps them waiting.
            gate.password.set_text("wrong password");
            gate.submit.emit_clicked();
            assert_eq!(session.waiting.borrow().len(), 2);
            gate.password.set_text("correct horse battery");
            gate.submit.emit_clicked();
        }
        settle();
        let shown = addresses(&session);
        assert_eq!(
            shown[shown.len() - 2..],
            ["http://127.0.0.1:9/first", "http://127.0.0.1:9/second"]
        );
        assert!(session.waiting.borrow().is_empty());
        quit(session);
    }

    #[gtk4::test]
    fn without_a_keyring_a_password_or_a_key_file_is_chosen_once() {
        let _guard = gtk_lock();
        let setup = Setup::new(MemoryKeys::default());
        let session = setup.session();
        session.start();
        settle();
        assert!(session.current.borrow().is_none());
        {
            let gate = session.gate.borrow();
            let gate = gate.as_ref().expect("a protection window");
            let repeat = gate.repeat.clone().unwrap();
            gate.password.set_text("short");
            repeat.set_text("short");
            gate.submit.emit_clicked();
            assert_eq!(gate.error.label(), "Use at least 8 characters.");
            gate.password.set_text("a password for tests");
            repeat.set_text("a password for tests");
            gate.submit.emit_clicked();
        }
        settle();
        assert_eq!(
            session.current.borrow().as_ref().unwrap().entry.protection,
            Some(Protection::Password)
        );
        // Without a keyring the password cannot be removed.
        let host = host(&session);
        assert!(!host.keyring_available());
        let error = host.set_password(None).unwrap_err();
        assert!(error.starts_with("The password was kept:"), "{error}");
        settle();
        assert_eq!(
            session.current.borrow().as_ref().unwrap().entry.protection,
            Some(Protection::Password)
        );

        // A second profile takes the key file instead.
        let other = host.create("Guest").unwrap();
        host.switch_to(&other.id);
        settle();
        assert!(session.current.borrow().is_none());
        session
            .gate
            .borrow()
            .as_ref()
            .unwrap()
            .key_file
            .clone()
            .unwrap()
            .emit_clicked();
        settle();
        assert_eq!(current_id(&session).as_deref(), Some(other.id.as_str()));
        assert_eq!(
            session.current.borrow().as_ref().unwrap().entry.protection,
            Some(Protection::KeyFile)
        );
        let key_file = setup
            .roots
            .config()
            .join("bitter-browser/profiles")
            .join(&other.id)
            .join("key");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&key_file).unwrap().permissions().mode() & 0o777,
            0o600
        );

        // Closing the password window of the first profile returns here.
        host.switch_to(DEFAULT_PROFILE);
        settle();
        assert!(session.current.borrow().is_none());
        session.gate.borrow().as_ref().unwrap().window.close();
        settle();
        assert_eq!(current_id(&session).as_deref(), Some(other.id.as_str()));
        quit(session);
    }

    #[gtk4::test]
    fn a_missing_key_or_a_broken_profile_list_is_explained_not_replaced() {
        let _guard = gtk_lock();
        let setup = Setup::new(MemoryKeys::working());
        let session = setup.session();
        session.start();
        settle();
        quit(session);

        // The keyring lost the key: no new key is made over the data.
        setup.keys.keys.borrow_mut().clear();
        let session = setup.session();
        session.start();
        settle();
        assert!(setup.failed.get());
        assert!(session.current.borrow().is_none());
        {
            let failures = session.failures.borrow();
            assert_eq!(failures[0].0, "“Default” cannot be opened");
            assert!(failures[0].1.contains("no longer in the system keyring"));
        }
        assert!(setup.keys.keys.borrow().is_empty());
        quit(session);

        // A damaged list is reported with its path and left as it is.
        let list = setup.roots.config().join("bitter-browser/profiles.json");
        std::fs::write(&list, b"{ damaged").unwrap();
        let session = setup.session();
        session.start();
        {
            let failures = session.failures.borrow();
            assert_eq!(failures[0].0, "The list of profiles could not be read");
            assert!(failures[0].1.contains("profiles.json"));
        }
        assert_eq!(std::fs::read(&list).unwrap(), b"{ damaged");
        for window in crate::test_support::app().windows() {
            window.destroy();
        }
        settle();
    }

    #[gtk4::test]
    fn the_application_declares_its_identity_and_options() {
        let _guard = gtk_lock();
        let browser = BitterApp::new();
        assert_eq!(
            browser.app.application_id().as_deref(),
            Some("br.com.bebitterbebetter.browser.Bitter")
        );
        assert!(
            browser
                .app
                .flags()
                .contains(gio::ApplicationFlags::HANDLES_OPEN)
        );
        assert!(browser.app.lookup_action("quit").is_some());
        assert_eq!(browser.app.accels_for_action("app.quit"), ["<Control>q"]);
        assert!(!browser.startup_failed.get());
        assert!(Roots::system().is_ok());
    }
}
