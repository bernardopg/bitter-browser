//! What the lists of Bitter DevTools share: a virtualized list of rows
//! (`GtkListView`) with a filter, a selection and a row menu, and copying
//! and saving their text. The Console uses it (DEV-04); the Network panel
//! can (DEV-05).
use super::*;
use std::path::{Path, PathBuf};

/// A virtualized list of a panel. Its rows are values of type `T` in
/// `store`; `filter` decides which are shown, and only the rows on screen
/// have widgets.
pub(super) struct RowList<T> {
    /// Every row, oldest first.
    pub store: gio::ListStore,
    /// The rows the filter leaves.
    pub filtered: gtk4::FilterListModel,
    filter: gtk4::CustomFilter,
    pub selection: gtk4::SingleSelection,
    pub view: gtk4::ListView,
    /// The list in its scrolled window, with the class the brand book's
    /// row heights apply to (`.devtools-list`).
    pub scroll: gtk4::ScrolledWindow,
    rows: std::marker::PhantomData<T>,
}

/// The value of a row of the list.
pub(super) fn row<T: Clone + 'static>(item: &glib::Object) -> T {
    item.downcast_ref::<glib::BoxedAnyObject>()
        .expect("a row of a panel list")
        .borrow::<T>()
        .clone()
}

impl<T: Clone + 'static> RowList<T> {
    /// A list that draws a row with `setup` (once per widget) and `bind`
    /// (each time a widget shows a row), shows the rows `matches` accepts,
    /// and copies a row as `copied` writes it: on Ctrl+C on the selected
    /// row and from the row's menu, which offers `copy_label`.
    pub fn new(
        name: &str,
        setup: impl Fn(&gtk4::ListItem) + 'static,
        bind: impl Fn(&gtk4::ListItem, &T) + 'static,
        matches: impl Fn(&T) -> bool + 'static,
        copied: impl Fn(&T) -> String + 'static,
        copy_label: &'static str,
    ) -> Self {
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let filter = gtk4::CustomFilter::new(move |item| matches(&row::<T>(item)));
        let filtered = gtk4::FilterListModel::new(Some(store.clone()), Some(filter.clone()));
        let selection = gtk4::SingleSelection::builder()
            .model(&filtered)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let copied = Rc::new(copied);
        let factory = gtk4::SignalListItemFactory::new();
        let copy_row = copied.clone();
        factory.connect_setup(move |_, item| {
            let item = item.downcast_ref::<gtk4::ListItem>().unwrap();
            setup(item);
            if let Some(widget) = item.child() {
                row_menu(&widget, item, copy_row.clone(), copy_label);
            }
        });
        factory.connect_bind(move |_, item| {
            let item = item.downcast_ref::<gtk4::ListItem>().unwrap();
            if let Some(object) = item.item() {
                bind(item, &row::<T>(&object));
            }
        });
        let view = gtk4::ListView::builder()
            .model(&selection)
            .factory(&factory)
            .single_click_activate(false)
            .build();
        view.update_property(&[gtk4::accessible::Property::Label(name)]);
        let keys = gtk4::EventControllerKey::new();
        let chosen = selection.downgrade();
        keys.connect_key_pressed(move |controller, key, _, state| {
            if !(state.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
                && matches!(
                    key,
                    gtk4::gdk::Key::c | gtk4::gdk::Key::C | gtk4::gdk::Key::Insert
                ))
            {
                return glib::Propagation::Proceed;
            }
            let Some(item) = chosen.upgrade().and_then(|s| s.selected_item()) else {
                return glib::Propagation::Proceed;
            };
            if let Some(widget) = controller.widget() {
                copy_text(&widget, &copied(&row::<T>(&item)));
            }
            glib::Propagation::Stop
        });
        view.add_controller(keys);
        let scroll = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .child(&view)
            .build();
        scroll.add_css_class("devtools-list");
        Self {
            store,
            filtered,
            filter,
            selection,
            view,
            scroll,
            rows: std::marker::PhantomData,
        }
    }

    /// Adds rows at the end.
    pub fn append(&self, rows: Vec<T>) {
        let objects: Vec<glib::BoxedAnyObject> =
            rows.into_iter().map(glib::BoxedAnyObject::new).collect();
        self.store
            .splice(self.store.n_items(), 0, objects.as_slice());
    }

    /// Adds rows before the row at `position` of `store`.
    pub fn insert(&self, position: u32, rows: Vec<T>) {
        let objects: Vec<glib::BoxedAnyObject> =
            rows.into_iter().map(glib::BoxedAnyObject::new).collect();
        self.store.splice(position, 0, objects.as_slice());
    }

    /// Puts `value` in place of the row at `position` of `store`.
    pub fn replace(&self, position: u32, value: T) {
        self.store
            .splice(position, 1, &[glib::BoxedAnyObject::new(value)]);
    }

    /// The row at `position` of `store`.
    pub fn get(&self, position: u32) -> Option<T> {
        self.store.item(position).map(|item| row(&item))
    }

    /// The row at `position` of the filtered list, and where it is in
    /// `store`.
    pub fn shown(&self, position: u32) -> Option<(u32, T)> {
        let item = self.filtered.item(position)?;
        let found = self.store.find(&item)?;
        Some((found, row(&item)))
    }

    /// The rows the filter leaves, in order.
    pub fn visible(&self) -> Vec<T> {
        (0..self.filtered.n_items())
            .filter_map(|position| self.filtered.item(position))
            .map(|item| row(&item))
            .collect()
    }

    /// Applies the filter again after what it compares with changed.
    pub fn refilter(&self) {
        self.filter.changed(gtk4::FilterChange::Different);
    }

    /// Whether the list shows its last row, or would if it had one: new
    /// rows then keep it at the end.
    pub fn at_end(&self) -> bool {
        let adjustment = self.scroll.vadjustment();
        adjustment.value() + adjustment.page_size() >= adjustment.upper() - 4.0
    }

    /// Scrolls to the last row.
    pub fn scroll_to_end(&self) {
        let count = self.filtered.n_items();
        if count > 0 {
            self.view
                .scroll_to(count - 1, gtk4::ListScrollFlags::NONE, None);
        }
    }
}

/// A menu on a row's secondary click, with one item that copies the row.
/// The click also selects the row, as in other lists of the desktop.
fn row_menu<T: Clone + 'static>(
    widget: &gtk4::Widget,
    item: &gtk4::ListItem,
    copied: Rc<impl Fn(&T) -> String + 'static>,
    label: &'static str,
) {
    let click = gtk4::GestureClick::builder()
        .button(gtk4::gdk::BUTTON_SECONDARY)
        .build();
    let item = item.downgrade();
    click.connect_pressed(move |gesture, _, x, y| {
        let (Some(item), Some(widget)) = (item.upgrade(), gesture.widget()) else {
            return;
        };
        let Some(value) = item.item().map(|object| row::<T>(&object)) else {
            return;
        };
        if let Some(view) = widget.ancestor(gtk4::ListView::static_type())
            && let Some(selection) = view
                .downcast_ref::<gtk4::ListView>()
                .and_then(|view| view.model())
                .and_downcast::<gtk4::SingleSelection>()
        {
            selection.set_selected(item.position());
        }
        let button = gtk4::Button::builder().label(label).build();
        button.add_css_class("flat");
        let popover = gtk4::Popover::builder()
            .child(&button)
            .has_arrow(false)
            .pointing_to(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1))
            .build();
        popover.set_parent(&widget);
        let text = copied(&value);
        let closing = popover.downgrade();
        button.connect_clicked(move |button| {
            copy_text(button, &text);
            if let Some(popover) = closing.upgrade() {
                popover.popdown();
            }
        });
        popover.connect_closed(|popover| {
            let popover = popover.clone();
            // Not while GTK still delivers the closing event to it.
            glib::idle_add_local_once(move || popover.unparent());
        });
        popover.popup();
        gesture.set_state(gtk4::EventSequenceState::Claimed);
    });
    widget.add_controller(click);
}

/// Puts `text` on the clipboard of `widget`'s display.
pub(super) fn copy_text(widget: &impl IsA<gtk4::Widget>, text: &str) {
    widget.as_ref().clipboard().set_text(text);
}

#[cfg(test)]
thread_local! {
    /// Where tests save, in place of the file chooser.
    pub(super) static SAVE_TO: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Asks where to save `text`, offering `name`, and writes it there.
/// `done` gets the file, or the error. Nothing is written when the person
/// cancels.
pub(super) fn save_text(
    widget: &impl IsA<gtk4::Widget>,
    name: &str,
    text: String,
    done: impl FnOnce(Result<PathBuf, String>) + 'static,
) {
    #[cfg(test)]
    if let Some(path) = SAVE_TO.with(|chosen| chosen.borrow().clone()) {
        done(write_text(&path, &text).map(|()| path));
        return;
    }
    let dialog = gtk4::FileDialog::builder()
        .title(crate::i18n::tr("Save as Text"))
        .accept_label(crate::i18n::tr("Save"))
        .modal(true)
        .initial_name(name)
        .build();
    let window = widget.as_ref().root().and_downcast::<gtk4::Window>();
    dialog.save(window.as_ref(), gio::Cancellable::NONE, move |result| {
        // The dialog already asked before replacing a file.
        if let Some(path) = result.ok().and_then(|file| file.path()) {
            done(write_text(&path, &text).map(|()| path));
        }
    });
}

fn write_text(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|error| error.to_string())
}

/// `count` with a comma between thousands, as the brand book writes
/// numbers in sentences: 4,500.
pub(super) fn thousands(count: u64) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The time of day of `micros` (microseconds since 1970, UTC) in the
/// local time zone, to the millisecond: 14:03:07.512.
pub(super) fn time_of_day(micros: i64) -> String {
    let seconds = micros.div_euclid(1_000_000);
    let millis = micros.rem_euclid(1_000_000) / 1000;
    glib::DateTime::from_unix_local(seconds)
        .and_then(|time| time.format("%H:%M:%S"))
        .map_or_else(|_| String::new(), |time| format!("{time}.{millis:03}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_sentences_have_commas_between_thousands() {
        let written: Vec<_> = [0, 7, 500, 4500, 10_000, 1_234_567]
            .into_iter()
            .map(thousands)
            .collect();
        assert_eq!(written, ["0", "7", "500", "4,500", "10,000", "1,234,567"]);
    }

    #[test]
    fn times_of_day_have_milliseconds() {
        let shown = time_of_day(1_700_000_000_123_456);
        assert_eq!(shown.len(), "00:00:00.123".len(), "{shown}");
        assert!(shown.ends_with(".123"), "{shown}");
    }
}
