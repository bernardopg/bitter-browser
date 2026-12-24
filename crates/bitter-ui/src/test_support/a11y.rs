//! Reads this process's accessibility tree over AT-SPI, as a screen reader
//! does. GTK works out a widget's name from its label, its children and its
//! relations, and has no public call that returns the result; the bus does.

use gtk4::{gio, glib};
use std::collections::BTreeMap;
use std::sync::mpsc;
use std::time::Duration;

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";

// Values of AtspiRole and AtspiStateType.
const ROLE_INVALID: u32 = 0;
const ROLE_UNKNOWN: u32 = 67;
const FOCUSABLE: u32 = 11;
const SHOWING: u32 = 25;
/// Roles that a person operates: check box, check menu item, combo box,
/// list item, menu item, page tab, password, button, radio button, radio
/// menu item, slider, spin button, text, toggle button, entry, link, table
/// row, tree item, menu button and switch.
const CONTROLS: [u32; 20] = [
    7, 8, 11, 32, 35, 37, 40, 43, 44, 45, 51, 52, 61, 62, 79, 88, 90, 91, 129, 130,
];

/// Lists, tables and trees: a screen reader says their name when the focus
/// goes in. List, table, tree, tree table, list box.
const LISTS: [u32; 5] = [31, 55, 65, 66, 98];
/// A combo box, whose inside only shows its value again.
const ROLE_COMBO_BOX: u32 = 11;
/// A group of settings names the list in it.
const ROLE_GROUP: u32 = 99;

/// One object of the tree.
#[derive(Clone, Debug)]
pub struct Node {
    /// The role and name of the object and of what it is in, outermost first.
    pub path: String,
    pub role: u32,
    pub name: String,
    pub focusable: bool,
    /// Something in it is a control. A scrolled window or the handle of a
    /// split takes the focus only to move what it holds.
    pub holds_controls: bool,
    /// It is a list in a group or a table that has a name.
    pub named_group: bool,
}

impl Node {
    /// Why a person who cannot see the screen could not use this object.
    pub fn problem(&self) -> Option<&'static str> {
        let named = !self.name.trim().is_empty();
        if matches!(self.role, ROLE_INVALID | ROLE_UNKNOWN) {
            Some("has no role")
        } else if CONTROLS.contains(&self.role) || LISTS.contains(&self.role) {
            (!named && !self.named_group).then_some("has no name")
        } else if self.focusable && !self.holds_controls {
            (!named).then_some("takes the focus and has no name")
        } else {
            None
        }
    }
}

/// The accessibility bus of a headless session, with its registry.
pub struct Tree {
    registry: std::process::Child,
}

impl Tree {
    /// Starts the registry: the bus of a headless session has no user
    /// systemd instance that would. Call it before GTK opens its display.
    pub fn start() -> Self {
        let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).unwrap();
        bus.call_sync(
            Some("org.a11y.Bus"),
            "/org/a11y/bus",
            "org.a11y.Bus",
            "GetAddress",
            None,
            None,
            gio::DBusCallFlags::NONE,
            -1,
            gio::Cancellable::NONE,
        )
        .expect("the accessibility bus (at-spi2-core)");
        let program = [
            "/usr/libexec/at-spi2-registryd",
            "/usr/lib/at-spi2-registryd",
        ]
        .into_iter()
        .find(|path| std::path::Path::new(path).exists())
        .expect("the accessibility registry (at-spi2-core)");
        Self {
            registry: std::process::Command::new(program).spawn().unwrap(),
        }
    }

    /// The objects on the screen, without the insides of web pages: those
    /// belong to other processes. GTK answers from its main loop, so the
    /// questions are asked from another thread.
    pub fn read(&self) -> Vec<Node> {
        let context = glib::MainContext::default();
        let (send, receive) = mpsc::channel();
        let waiting = context.clone();
        std::thread::spawn(move || {
            let _ = send.send(Reader::connect().and_then(|reader| reader.read()));
            waiting.wakeup();
        });
        // Sleeps until a question arrives: there are thousands of them, and
        // `wait_until` would add its pause to each.
        let overdue = std::rc::Rc::new(std::cell::Cell::new(false));
        let late = overdue.clone();
        let alarm = glib::timeout_add_local_once(Duration::from_secs(30), move || late.set(true));
        let mut answer = receive.try_recv().ok();
        while answer.is_none() && !overdue.get() {
            context.iteration(true);
            answer = receive.try_recv().ok();
        }
        if !overdue.get() {
            alarm.remove();
        }
        answer
            .expect("the accessibility tree did not answer")
            .unwrap_or_else(|error| panic!("the accessibility tree could not be read: {error}"))
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = self.registry.kill();
        let _ = self.registry.wait();
    }
}

struct Reader {
    bus: gio::DBusConnection,
    /// What the roles seen so far are called.
    roles: std::cell::RefCell<BTreeMap<u32, String>>,
}

impl Reader {
    fn connect() -> Result<Self, glib::Error> {
        let session = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
        let address = session
            .call_sync(
                Some("org.a11y.Bus"),
                "/org/a11y/bus",
                "org.a11y.Bus",
                "GetAddress",
                None,
                None,
                gio::DBusCallFlags::NONE,
                -1,
                gio::Cancellable::NONE,
            )?
            .child_value(0);
        let bus = gio::DBusConnection::for_address_sync(
            address.str().unwrap_or_default(),
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None,
            gio::Cancellable::NONE,
        )?;
        Ok(Self {
            bus,
            roles: Default::default(),
        })
    }

    fn call(
        &self,
        owner: &str,
        path: &str,
        interface: &str,
        method: &str,
        arguments: Option<&glib::Variant>,
    ) -> Result<glib::Variant, glib::Error> {
        self.bus.call_sync(
            Some(owner),
            path,
            interface,
            method,
            arguments,
            None,
            gio::DBusCallFlags::NONE,
            10_000,
            gio::Cancellable::NONE,
        )
    }

    fn children(&self, owner: &str, path: &str) -> Result<Vec<(String, String)>, glib::Error> {
        let answer = self.call(owner, path, ACCESSIBLE, "GetChildren", None)?;
        Ok(answer
            .child_value(0)
            .iter()
            .filter_map(|child| {
                Some((
                    child.child_value(0).str()?.to_owned(),
                    child.child_value(1).str()?.to_owned(),
                ))
            })
            .collect())
    }

    /// The bus name of this process among the applications.
    fn application(&self) -> Result<Option<String>, glib::Error> {
        for (owner, _) in self.children(REGISTRY, ROOT)? {
            let process = self.call(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "GetConnectionUnixProcessID",
                Some(&(owner.as_str(),).into()),
            );
            // An application that just ended has no process any more.
            if process.is_ok_and(|id| id.child_value(0).get::<u32>() == Some(std::process::id())) {
                return Ok(Some(owner));
            }
        }
        Ok(None)
    }

    fn read(&self) -> Result<Vec<Node>, glib::Error> {
        let began = std::time::Instant::now();
        let owner = loop {
            if let Some(owner) = self.application()? {
                break owner;
            }
            if began.elapsed() > Duration::from_secs(20) {
                return Err(glib::Error::new(
                    gio::IOErrorEnum::NotFound,
                    "this process is not in the registry (GTK_A11Y=atspi is needed)",
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let mut nodes = Vec::new();
        for (child_owner, path) in self.children(&owner, ROOT)? {
            if child_owner == owner {
                self.walk(&owner, &path, "", false, &mut nodes);
            }
        }
        Ok(nodes)
    }

    /// Adds the object and what is in it. An object that went away while the
    /// tree was read is left out, with what was in it.
    fn walk(&self, owner: &str, path: &str, parent: &str, in_group: bool, nodes: &mut Vec<Node>) {
        let Ok(states) = self.call(owner, path, ACCESSIBLE, "GetState", None) else {
            return;
        };
        let states: Vec<u32> = states.child_value(0).get().unwrap_or_default();
        let has = |state: u32| {
            states
                .get(state as usize / 32)
                .is_some_and(|word| word & (1 << (state % 32)) != 0)
        };
        if !has(SHOWING) {
            return;
        }
        let Ok(role) = self.call(owner, path, ACCESSIBLE, "GetRole", None) else {
            return;
        };
        let role = role.child_value(0).get().unwrap_or(ROLE_INVALID);
        let Ok(properties) = self.call(
            owner,
            path,
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&(ACCESSIBLE,).into()),
        ) else {
            return;
        };
        let properties = glib::VariantDict::new(Some(&properties.child_value(0)));
        let name: String = properties.lookup("Name").ok().flatten().unwrap_or_default();
        let children: i32 = properties
            .lookup("ChildCount")
            .ok()
            .flatten()
            .unwrap_or(i32::MAX);
        let role_name = self
            .roles
            .borrow_mut()
            .entry(role)
            .or_insert_with(|| {
                self.call(owner, path, ACCESSIBLE, "GetRoleName", None)
                    .ok()
                    .and_then(|name| name.child_value(0).get::<String>())
                    .unwrap_or_else(|| role.to_string())
            })
            .clone();
        let place = format!("{parent}/{role_name} {name:?}");
        let at = nodes.len();
        nodes.push(Node {
            path: place.clone(),
            role,
            named_group: in_group && LISTS.contains(&role),
            name,
            focusable: has(FOCUSABLE),
            holds_controls: false,
        });
        if children == 0 || role == ROLE_COMBO_BOX {
            return;
        }
        // GTK keeps the rows of a table in a list of its own in the table.
        let gives_name = role == ROLE_GROUP || LISTS.contains(&role);
        let in_group = in_group || (gives_name && !nodes[at].name.trim().is_empty());
        for (child_owner, child) in self.children(owner, path).unwrap_or_default() {
            if child_owner == owner {
                self.walk(owner, &child, &place, in_group, nodes);
            }
        }
        nodes[at].holds_controls = nodes[at + 1..]
            .iter()
            .any(|node| CONTROLS.contains(&node.role));
    }
}

/// The problems of `nodes`, with how often each one occurs.
pub fn problems(nodes: &[Node]) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for node in nodes {
        if let Some(problem) = node.problem() {
            *found.entry(format!("{} {problem}", node.path)).or_default() += 1;
        }
    }
    found
}

#[test]
fn a_control_needs_a_name_and_a_role() {
    const PANEL: u32 = 39;
    let node = |role, name: &str, focusable, holds_controls| Node {
        path: "/x".into(),
        role,
        name: name.into(),
        focusable,
        holds_controls,
        named_group: false,
    };
    assert_eq!(node(43, "Reload", true, false).problem(), None);
    assert_eq!(node(43, " ", true, false).problem(), Some("has no name"));
    // A button that is off cannot take the focus and still needs its name.
    assert_eq!(node(43, "", false, false).problem(), Some("has no name"));
    assert_eq!(node(31, "", false, true).problem(), Some("has no name"));
    assert_eq!(
        node(ROLE_UNKNOWN, "x", false, false).problem(),
        Some("has no role")
    );
    // What only holds or shows something needs no name.
    assert_eq!(node(PANEL, "", false, false).problem(), None);
    assert_eq!(node(PANEL, "", true, true).problem(), None);
    // A stop of the Tab key where a screen reader has nothing to say.
    assert!(node(PANEL, "", true, false).problem().is_some());
    assert_eq!(node(PANEL, "Pages", true, false).problem(), None);
    let twice = [node(43, "", true, false), node(43, "", true, false)];
    assert_eq!(
        problems(&twice),
        BTreeMap::from([("/x has no name".to_owned(), 2)])
    );
}
