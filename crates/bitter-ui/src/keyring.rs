//! The system keyring, through the Secret Service D-Bus API that GNOME
//! Keyring, KWallet and KeePassXC provide.
//!
//! A profile protected by the keyring has a random key stored there as one
//! item, found by its attributes. The key crosses the session bus in a
//! "plain" session: the bus is private to the user, like the keyring
//! itself.
//!
//! One keyring serves every copy of the browser a user runs: the system
//! package, the Flatpak (which has its own configuration directory) and a
//! second configuration directory chosen with `XDG_CONFIG_HOME`. Each of
//! them has a profile called `default`. The `store` attribute, a random
//! identifier kept next to the list of profiles, tells their keys apart, so
//! one copy never replaces or reads the key of another.

use bitter_core::vault::Key;
use gtk4::gio;
use gtk4::glib::{self, prelude::*, variant::ObjectPath};
use std::collections::HashMap;
use std::time::Duration;

const SERVICE: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE_INTERFACE: &str = "org.freedesktop.Secret.Service";
const COLLECTION_INTERFACE: &str = "org.freedesktop.Secret.Collection";
const ITEM_INTERFACE: &str = "org.freedesktop.Secret.Item";
const PROMPT_INTERFACE: &str = "org.freedesktop.Secret.Prompt";
const APPLICATION: &str = "br.com.bebitterbebetter.browser.Bitter";
const CALL_TIMEOUT_MS: i32 = 10_000;
/// How long the user has to answer the keyring's own unlock dialog.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug)]
pub enum KeyringError {
    /// No Secret Service answers on the session bus.
    Unavailable(String),
    /// The keyring stayed locked, or the user dismissed its dialog.
    Locked,
    /// The service answered with something unexpected.
    Protocol(String),
}

impl std::fmt::Display for KeyringError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(detail) => formatter.write_str(
                &crate::i18n::tr("the system keyring is not available ({detail})")
                    .replace("{detail}", detail),
            ),
            Self::Locked => formatter.write_str(crate::i18n::tr("the system keyring is locked")),
            Self::Protocol(detail) => formatter.write_str(
                &crate::i18n::tr("the system keyring gave an unexpected answer ({detail})")
                    .replace("{detail}", detail),
            ),
        }
    }
}

fn unavailable(error: glib::Error) -> KeyringError {
    KeyringError::Unavailable(error.message().to_owned())
}

fn protocol(detail: &str) -> KeyringError {
    KeyringError::Protocol(detail.to_owned())
}

/// A connection to the Secret Service.
pub struct Keyring {
    connection: gio::DBusConnection,
    service: String,
    /// The identifier of the configuration directory the keys belong to.
    store: String,
}

impl Keyring {
    /// Connects to the user's keyring on the session bus, for the keys of
    /// the configuration directory identified by `store`.
    pub fn session(store: &str) -> Result<Self, KeyringError> {
        let connection = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
            .map_err(unavailable)?;
        Ok(Self::on(connection, SERVICE, store))
    }

    /// Uses the Secret Service that owns `service` on `connection`.
    pub fn on(connection: gio::DBusConnection, service: &str, store: &str) -> Self {
        Self {
            connection,
            service: service.to_owned(),
            store: store.to_owned(),
        }
    }

    fn call(
        &self,
        path: &str,
        interface: &str,
        method: &str,
        parameters: Option<&glib::Variant>,
    ) -> Result<glib::Variant, KeyringError> {
        self.connection
            .call_sync(
                Some(&self.service),
                path,
                interface,
                method,
                parameters,
                None,
                gio::DBusCallFlags::NONE,
                CALL_TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .map_err(unavailable)
    }

    /// Whether a Secret Service answers at all.
    pub fn available(&self) -> bool {
        self.open_session().is_ok()
    }

    fn open_session(&self) -> Result<String, KeyringError> {
        let reply = self.call(
            SERVICE_PATH,
            SERVICE_INTERFACE,
            "OpenSession",
            Some(&("plain", "".to_variant()).to_variant()),
        )?;
        path_at(&reply, 1)
    }

    fn attributes(&self, profile: &str) -> HashMap<String, String> {
        HashMap::from([
            ("application".to_owned(), APPLICATION.to_owned()),
            ("store".to_owned(), self.store.clone()),
            ("profile".to_owned(), profile.to_owned()),
        ])
    }

    /// The items that hold the key of `profile`, unlocked first.
    fn items(&self, profile: &str) -> Result<(Vec<String>, Vec<String>), KeyringError> {
        let reply = self.call(
            SERVICE_PATH,
            SERVICE_INTERFACE,
            "SearchItems",
            Some(&(self.attributes(profile),).to_variant()),
        )?;
        Ok((paths_at(&reply, 0)?, paths_at(&reply, 1)?))
    }

    /// Unlocks objects, showing the keyring's own dialog when it has one.
    fn unlock(&self, objects: &[String]) -> Result<(), KeyringError> {
        let paths: Vec<ObjectPath> = objects
            .iter()
            .filter_map(|path| ObjectPath::try_from(path.clone()).ok())
            .collect();
        let reply = self.call(
            SERVICE_PATH,
            SERVICE_INTERFACE,
            "Unlock",
            Some(&(paths,).to_variant()),
        )?;
        let prompt = path_at(&reply, 1)?;
        if prompt == "/" {
            return Ok(());
        }
        if self.prompt(&prompt)? {
            Ok(())
        } else {
            Err(KeyringError::Locked)
        }
    }

    /// Runs a keyring prompt and waits for the user. Returns false when it
    /// was dismissed or timed out.
    #[allow(deprecated)] // `subscribe_to_signal` needs a newer GLib than the oldest supported one.
    fn prompt(&self, prompt: &str) -> Result<bool, KeyringError> {
        let main_loop = glib::MainLoop::new(None, false);
        let dismissed = std::rc::Rc::new(std::cell::Cell::new(true));
        let subscription = self.connection.signal_subscribe(
            Some(&self.service),
            Some(PROMPT_INTERFACE),
            Some("Completed"),
            Some(prompt),
            None,
            gio::DBusSignalFlags::NONE,
            {
                let (main_loop, dismissed) = (main_loop.clone(), dismissed.clone());
                move |_, _, _, _, _, parameters| {
                    dismissed.set(parameters.child_value(0).get::<bool>().unwrap_or(true));
                    main_loop.quit();
                }
            },
        );
        let started = self.call(
            prompt,
            PROMPT_INTERFACE,
            "Prompt",
            Some(&("",).to_variant()),
        );
        if started.is_ok() {
            let timeout = glib::timeout_add_local_once(PROMPT_TIMEOUT, {
                let main_loop = main_loop.clone();
                move || main_loop.quit()
            });
            main_loop.run();
            // The source is gone when the timeout itself ended the wait.
            if glib::MainContext::default()
                .find_source_by_id(&timeout)
                .is_some()
            {
                timeout.remove();
            }
        }
        self.connection.signal_unsubscribe(subscription);
        started.map(|_| !dismissed.get())
    }

    /// The key stored for `profile`, or `None` when there is none.
    pub fn lookup(&self, profile: &str) -> Result<Option<Key>, KeyringError> {
        let (mut unlocked, locked) = self.items(profile)?;
        if unlocked.is_empty() && !locked.is_empty() {
            self.unlock(&locked)?;
            unlocked = self.items(profile)?.0;
            if unlocked.is_empty() {
                return Err(KeyringError::Locked);
            }
        }
        let Some(item) = unlocked.first() else {
            return Ok(None);
        };
        let session = self.open_session()?;
        let session = ObjectPath::try_from(session).map_err(|_| protocol("session path"))?;
        let reply = self.call(
            item,
            ITEM_INTERFACE,
            "GetSecret",
            Some(&(session,).to_variant()),
        )?;
        // The secret is (session, parameters, value, content type).
        let secret = reply.child_value(0);
        if secret.n_children() < 3 {
            return Err(protocol("secret"));
        }
        let value = secret
            .child_value(2)
            .get::<Vec<u8>>()
            .ok_or_else(|| protocol("secret value"))?;
        let text = String::from_utf8(value).map_err(|_| protocol("secret text"))?;
        Key::from_hex(&text)
            .map(Some)
            .ok_or_else(|| protocol("stored key"))
    }

    /// Stores `key` for `profile`, replacing an earlier one.
    pub fn store(&self, profile: &str, name: &str, key: &Key) -> Result<(), KeyringError> {
        let hex = key.to_hex().ok_or_else(|| protocol("not a random key"))?;
        let collection = self.default_collection()?;
        // A locked collection cannot take a new item.
        self.unlock(std::slice::from_ref(&collection))?;
        let session = self.open_session()?;
        let session = ObjectPath::try_from(session).map_err(|_| protocol("session path"))?;
        let properties: HashMap<String, glib::Variant> = HashMap::from([
            (
                format!("{ITEM_INTERFACE}.Label"),
                format!("Bitter Browser profile “{name}”").to_variant(),
            ),
            (
                format!("{ITEM_INTERFACE}.Attributes"),
                self.attributes(profile).to_variant(),
            ),
        ]);
        let secret = (
            session,
            Vec::<u8>::new(),
            hex.into_bytes(),
            "text/plain".to_owned(),
        );
        let reply = self.call(
            &collection,
            COLLECTION_INTERFACE,
            "CreateItem",
            Some(&(properties, secret, true).to_variant()),
        )?;
        let prompt = path_at(&reply, 1)?;
        if prompt != "/" && !self.prompt(&prompt)? {
            return Err(KeyringError::Locked);
        }
        // Read it back: a key that was not stored would lose the profile.
        match self.lookup(profile)? {
            Some(stored) if stored == *key => Ok(()),
            _ => Err(protocol("the key was not stored")),
        }
    }

    /// Removes the key of `profile`. A missing key is not an error.
    pub fn delete(&self, profile: &str) -> Result<(), KeyringError> {
        let (unlocked, locked) = self.items(profile)?;
        if !locked.is_empty() {
            self.unlock(&locked)?;
        }
        for item in unlocked.iter().chain(&locked) {
            let reply = self.call(item, ITEM_INTERFACE, "Delete", None)?;
            let prompt = path_at(&reply, 0)?;
            if prompt != "/" && !self.prompt(&prompt)? {
                return Err(KeyringError::Locked);
            }
        }
        Ok(())
    }

    fn default_collection(&self) -> Result<String, KeyringError> {
        let reply = self.call(
            SERVICE_PATH,
            SERVICE_INTERFACE,
            "ReadAlias",
            Some(&("default",).to_variant()),
        )?;
        let collection = path_at(&reply, 0)?;
        Ok(if collection == "/" {
            // No default collection: the login keyring is the usual one.
            format!("{SERVICE_PATH}/collection/login")
        } else {
            collection
        })
    }
}

fn path_at(reply: &glib::Variant, index: usize) -> Result<String, KeyringError> {
    if reply.n_children() <= index {
        return Err(protocol("missing value"));
    }
    reply
        .child_value(index)
        .str()
        .map(str::to_owned)
        .ok_or_else(|| protocol("not a path"))
}

fn paths_at(reply: &glib::Variant, index: usize) -> Result<Vec<String>, KeyringError> {
    if reply.n_children() <= index {
        return Err(protocol("missing list"));
    }
    let list = reply.child_value(index);
    (0..list.n_children())
        .map(|child| {
            list.child_value(child)
                .str()
                .map(str::to_owned)
                .ok_or_else(|| protocol("not a path"))
        })
        .collect()
}

#[cfg(test)]
pub mod fake {
    //! An in-memory Secret Service on the test bus, on its own thread.

    use super::*;
    use std::sync::{Arc, Mutex, mpsc};

    const INTROSPECTION: &str = r#"<node>
      <interface name="org.freedesktop.Secret.Service">
        <method name="OpenSession"><arg type="s" direction="in"/><arg type="v" direction="in"/>
          <arg type="v" direction="out"/><arg type="o" direction="out"/></method>
        <method name="SearchItems"><arg type="a{ss}" direction="in"/>
          <arg type="ao" direction="out"/><arg type="ao" direction="out"/></method>
        <method name="Unlock"><arg type="ao" direction="in"/>
          <arg type="ao" direction="out"/><arg type="o" direction="out"/></method>
        <method name="ReadAlias"><arg type="s" direction="in"/><arg type="o" direction="out"/></method>
      </interface>
      <interface name="org.freedesktop.Secret.Collection">
        <method name="CreateItem"><arg type="a{sv}" direction="in"/><arg type="(oayays)" direction="in"/>
          <arg type="b" direction="in"/><arg type="o" direction="out"/><arg type="o" direction="out"/></method>
      </interface>
      <interface name="org.freedesktop.Secret.Item">
        <method name="GetSecret"><arg type="o" direction="in"/><arg type="(oayays)" direction="out"/></method>
        <method name="Delete"><arg type="o" direction="out"/></method>
      </interface>
    </node>"#;

    /// The store identifier of [`FakeKeyring::client`].
    pub const STORE: &str = "test-store";

    /// The name an item is kept under: its `store` and `profile` attributes.
    pub fn item_name(store: &str, profile: &str) -> String {
        format!("{store}/{profile}")
    }

    fn name_of(attributes: &HashMap<String, String>) -> String {
        let attribute = |name: &str| attributes.get(name).cloned().unwrap_or_default();
        item_name(&attribute("store"), &attribute("profile"))
    }

    /// What the fake keyring holds: `(item name, secret bytes)`.
    #[derive(Default)]
    pub struct State {
        pub items: Vec<(String, Vec<u8>)>,
        /// Refuse to unlock, as a dismissed keyring dialog does.
        pub locked: bool,
        /// Report items as locked until `Unlock` is called.
        pub starts_locked: bool,
        /// Answer `CreateItem` without storing, as a broken keyring would.
        pub drop_new_items: bool,
    }

    pub struct FakeKeyring {
        pub name: String,
        pub state: Arc<Mutex<State>>,
        main_loop: glib::MainLoop,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    fn object(path: &str) -> ObjectPath {
        ObjectPath::try_from(path.to_owned()).unwrap()
    }

    impl FakeKeyring {
        pub fn start(name: &str) -> Self {
            let state = Arc::new(Mutex::new(State::default()));
            let (ready, started) = mpsc::channel();
            let (shared, bus_name) = (state.clone(), name.to_owned());
            let thread = std::thread::spawn(move || {
                let context = glib::MainContext::new();
                context
                    .with_thread_default(|| serve(&bus_name, shared, ready))
                    .unwrap();
            });
            let main_loop = started.recv().expect("the fake keyring starts");
            Self {
                name: name.to_owned(),
                state,
                main_loop,
                thread: Some(thread),
            }
        }

        /// A client of this fake on its own connection.
        pub fn client(&self) -> Keyring {
            self.client_of(STORE)
        }

        /// A client for the keys of another configuration directory.
        pub fn client_of(&self, store: &str) -> Keyring {
            let address =
                gio::dbus_address_get_for_bus_sync(gio::BusType::Session, gio::Cancellable::NONE)
                    .unwrap();
            let connection = gio::DBusConnection::for_address_sync(
                &address,
                gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                    | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
                None::<&gio::DBusAuthObserver>,
                gio::Cancellable::NONE,
            )
            .unwrap();
            Keyring::on(connection, &self.name, store)
        }
    }

    impl Drop for FakeKeyring {
        fn drop(&mut self) {
            self.main_loop.quit();
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    fn serve(name: &str, state: Arc<Mutex<State>>, ready: mpsc::Sender<glib::MainLoop>) {
        let address =
            gio::dbus_address_get_for_bus_sync(gio::BusType::Session, gio::Cancellable::NONE)
                .unwrap();
        let connection = gio::DBusConnection::for_address_sync(
            &address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None::<&gio::DBusAuthObserver>,
            gio::Cancellable::NONE,
        )
        .unwrap();
        let node = gio::DBusNodeInfo::for_xml(INTROSPECTION).unwrap();
        let unlocked = Arc::new(Mutex::new(false));
        for (path, interface) in [
            (SERVICE_PATH.to_owned(), SERVICE_INTERFACE),
            (
                format!("{SERVICE_PATH}/collection/login"),
                COLLECTION_INTERFACE,
            ),
        ] {
            let info = node.lookup_interface(interface).unwrap();
            let (state, unlocked) = (state.clone(), unlocked.clone());
            connection
                .register_object(&path, &info)
                .method_call(move |_, _, _, _, method, parameters, invocation| {
                    handle(&state, &unlocked, method, &parameters, invocation);
                })
                .build()
                .unwrap();
        }
        // Items live below one subtree; register the paths that can exist.
        let item_info = node.lookup_interface(ITEM_INTERFACE).unwrap();
        for index in 0..8 {
            let state = state.clone();
            connection
                .register_object(
                    &format!("{SERVICE_PATH}/collection/login/{index}"),
                    &item_info,
                )
                .method_call(move |_, _, path, _, method, _, invocation| {
                    let index: usize = path.rsplit('/').next().unwrap().parse().unwrap();
                    let mut state = state.lock().unwrap();
                    match method {
                        "GetSecret" => match state.items.get(index) {
                            Some((_, secret)) => invocation.return_value(Some(
                                &((
                                    object("/session"),
                                    Vec::<u8>::new(),
                                    secret.clone(),
                                    "text/plain".to_owned(),
                                ),)
                                    .to_variant(),
                            )),
                            None => invocation.return_dbus_error(
                                "org.freedesktop.Secret.Error.NoSuchObject",
                                "no such item",
                            ),
                        },
                        _ => {
                            if index < state.items.len() {
                                state.items[index].1.clear();
                                state.items[index].0.clear();
                            }
                            invocation.return_value(Some(&(object("/"),).to_variant()));
                        }
                    }
                })
                .build()
                .unwrap();
        }
        connection
            .call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "RequestName",
                Some(&(name, 0u32).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                -1,
                gio::Cancellable::NONE,
            )
            .unwrap();
        let main_loop = glib::MainLoop::new(Some(&glib::MainContext::ref_thread_default()), false);
        ready.send(main_loop.clone()).unwrap();
        main_loop.run();
    }

    fn handle(
        state: &Arc<Mutex<State>>,
        unlocked: &Arc<Mutex<bool>>,
        method: &str,
        parameters: &glib::Variant,
        invocation: gio::DBusMethodInvocation,
    ) {
        let mut state = state.lock().unwrap();
        let item = |index: usize| object(&format!("{SERVICE_PATH}/collection/login/{index}"));
        match method {
            "OpenSession" => {
                invocation.return_value(Some(&("".to_variant(), object("/session")).to_variant()))
            }
            "ReadAlias" => invocation.return_value(Some(&(object("/"),).to_variant())),
            "SearchItems" => {
                let wanted: HashMap<String, String> = parameters.child_value(0).get().unwrap();
                let found: Vec<ObjectPath> = state
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, (name, _))| !name.is_empty() && *name == name_of(&wanted))
                    .map(|(index, _)| item(index))
                    .collect();
                let hidden = state.locked || (state.starts_locked && !*unlocked.lock().unwrap());
                let (open, closed) = if hidden {
                    (Vec::new(), found)
                } else {
                    (found, Vec::new())
                };
                invocation.return_value(Some(&(open, closed).to_variant()));
            }
            "Unlock" => {
                if !state.locked {
                    *unlocked.lock().unwrap() = true;
                }
                invocation
                    .return_value(Some(&(Vec::<ObjectPath>::new(), object("/")).to_variant()));
            }
            "CreateItem" => {
                let properties = parameters.child_value(0);
                let attributes: HashMap<String, String> = glib::VariantDict::new(Some(&properties))
                    .lookup_value(&format!("{ITEM_INTERFACE}.Attributes"), None)
                    .and_then(|value| value.get())
                    .unwrap_or_default();
                let profile = name_of(&attributes);
                let secret: Vec<u8> = parameters.child_value(1).child_value(2).get().unwrap();
                let index = match state.items.iter().position(|(known, _)| *known == profile) {
                    Some(index) if !state.drop_new_items => {
                        state.items[index].1 = secret;
                        index
                    }
                    Some(index) => index,
                    None if state.drop_new_items => 7,
                    None => {
                        state.items.push((profile, secret));
                        state.items.len() - 1
                    }
                };
                invocation.return_value(Some(&(item(index), object("/")).to_variant()));
            }
            other => invocation.return_dbus_error(
                "org.freedesktop.DBus.Error.UnknownMethod",
                &format!("unknown method {other}"),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeKeyring;
    use super::*;

    #[gtk4::test]
    fn keys_are_stored_found_replaced_and_deleted_per_profile() {
        let _guard = crate::test_support::gtk_lock();
        let fake = FakeKeyring::start("br.com.bebitterbebetter.TestSecrets.Basic");
        let keyring = fake.client();
        assert!(keyring.available());
        assert_eq!(keyring.lookup("default").unwrap(), None);

        let key = Key::generate().unwrap();
        keyring.store("default", "Default", &key).unwrap();
        let work = Key::generate().unwrap();
        keyring.store("p-work", "Work", &work).unwrap();
        assert_eq!(keyring.lookup("default").unwrap(), Some(key.clone()));
        assert_eq!(keyring.lookup("p-work").unwrap(), Some(work.clone()));
        // The key travels as 64 hexadecimal digits and nothing else.
        assert_eq!(
            fake.state.lock().unwrap().items[0].1,
            key.to_hex().unwrap().into_bytes()
        );

        // Storing again replaces the key instead of adding a second item.
        let renewed = Key::generate().unwrap();
        keyring.store("default", "Default", &renewed).unwrap();
        assert_eq!(keyring.lookup("default").unwrap(), Some(renewed));
        assert_eq!(fake.state.lock().unwrap().items.len(), 2);

        keyring.delete("default").unwrap();
        assert_eq!(keyring.lookup("default").unwrap(), None);
        assert_eq!(keyring.lookup("p-work").unwrap(), Some(work.clone()));
        keyring.delete("default").unwrap();

        // Another configuration directory (the Flatpak next to the system
        // package) has its own `default` profile and its own key.
        let other = fake.client_of("another-store");
        assert_eq!(other.lookup("p-work").unwrap(), None);
        let theirs = Key::generate().unwrap();
        other.store("p-work", "Work", &theirs).unwrap();
        assert_eq!(other.lookup("p-work").unwrap(), Some(theirs));
        assert_eq!(keyring.lookup("p-work").unwrap(), Some(work.clone()));
        other.delete("p-work").unwrap();
        assert_eq!(keyring.lookup("p-work").unwrap(), Some(work.clone()));
        // A password is never put in the keyring.
        let password = Key::password("a long password").unwrap();
        assert!(matches!(
            keyring.store("p-work", "Work", &password),
            Err(KeyringError::Protocol(_))
        ));
    }

    #[gtk4::test]
    fn a_locked_keyring_is_unlocked_or_reported() {
        let _guard = crate::test_support::gtk_lock();
        let fake = FakeKeyring::start("br.com.bebitterbebetter.TestSecrets.Locked");
        let keyring = fake.client();
        let key = Key::generate().unwrap();
        keyring.store("default", "Default", &key).unwrap();

        // Locked at first: the client unlocks and reads the key.
        fake.state.lock().unwrap().starts_locked = true;
        assert_eq!(fake.client().lookup("default").unwrap(), Some(key));

        // A keyring that stays locked is an error, not a missing key.
        fake.state.lock().unwrap().locked = true;
        assert!(matches!(
            keyring.lookup("default"),
            Err(KeyringError::Locked)
        ));
        assert_eq!(
            KeyringError::Locked.to_string(),
            "the system keyring is locked"
        );
    }

    #[gtk4::test]
    fn broken_and_missing_keyrings_are_errors() {
        let _guard = crate::test_support::gtk_lock();
        let fake = FakeKeyring::start("br.com.bebitterbebetter.TestSecrets.Broken");
        let keyring = fake.client();
        // A stored value that is not a key.
        fake.state.lock().unwrap().items.push((
            fake::item_name(fake::STORE, "default"),
            b"not a key".to_vec(),
        ));
        assert!(matches!(
            keyring.lookup("default"),
            Err(KeyringError::Protocol(_))
        ));
        // A keyring that accepts an item without keeping it.
        fake.state.lock().unwrap().drop_new_items = true;
        let error = keyring
            .store("p-new", "New", &Key::generate().unwrap())
            .unwrap_err();
        assert!(
            error.to_string().contains("the key was not stored"),
            "{error}"
        );

        // No service under the name at all.
        let connection = fake.client().connection;
        let missing = Keyring::on(
            connection,
            "br.com.bebitterbebetter.TestSecrets.Nobody",
            fake::STORE,
        );
        assert!(!missing.available());
        let error = missing.lookup("default").unwrap_err();
        assert!(matches!(error, KeyringError::Unavailable(_)));
        assert!(
            error
                .to_string()
                .starts_with("the system keyring is not available")
        );
        assert!(
            missing
                .store("default", "Default", &Key::generate().unwrap())
                .is_err()
        );
        assert!(missing.delete("default").is_err());
    }
}
