use bitter_core::session::WorkspaceId;
use gtk4::prelude::*;
use std::rc::Rc;

pub struct Workspace {
    container: gtk4::Box,
    buttons: [gtk4::ToggleButton; 5],
}

impl Workspace {
    pub fn new() -> Self {
        let container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .css_classes(["workspace-switcher"])
            .build();
        let buttons = ["1", "2", "3", "4", "5"].map(|label| {
            let button = gtk4::ToggleButton::builder()
                .label(label)
                .hexpand(true)
                .build();
            button.set_tooltip_text(Some(crate::i18n::tr(match label {
                "1" => "Workspace 1 (Alt+1)",
                "2" => "Workspace 2 (Alt+2)",
                "3" => "Workspace 3 (Alt+3)",
                "4" => "Workspace 4 (Alt+4)",
                _ => "Workspace 5 (Alt+5)",
            })));
            button.update_property(&[gtk4::accessible::Property::Label(
                &button.tooltip_text().unwrap(),
            )]);
            container.append(&button);
            button
        });
        for button in &buttons[1..] {
            button.set_group(Some(&buttons[0]));
        }
        buttons[0].set_active(true);
        Self { container, buttons }
    }

    pub fn widget(&self) -> &gtk4::Widget {
        self.container.upcast_ref()
    }

    pub fn show(&self, id: WorkspaceId) {
        self.buttons[id.index()].set_active(true);
    }

    pub fn connect_selected(&self, callback: impl Fn(WorkspaceId) + 'static) {
        let callback = Rc::new(callback);
        for workspace in WorkspaceId::ALL {
            let callback = callback.clone();
            self.buttons[workspace.index()].connect_toggled(move |button| {
                if button.is_active() {
                    callback(workspace);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[gtk4::test]
    fn switcher_reports_the_chosen_workspace_once() {
        let _guard = crate::test_support::gtk_lock();
        let workspace = Workspace::new();
        let chosen = Rc::new(RefCell::new(Vec::new()));
        let seen = chosen.clone();
        workspace.connect_selected(move |id| seen.borrow_mut().push(id));
        assert_eq!(workspace.buttons[0].label().as_deref(), Some("1"));
        assert!(workspace.buttons[0].is_active());

        workspace.show(WorkspaceId::Second);
        assert!(workspace.buttons[1].is_active());
        assert!(!workspace.buttons[0].is_active());
        workspace.show(WorkspaceId::Second);
        workspace.buttons[0].set_active(true);
        assert_eq!(*chosen.borrow(), [WorkspaceId::Second, WorkspaceId::Main]);
        assert_eq!(
            workspace.buttons[1].tooltip_text().as_deref(),
            Some("Workspace 2 (Alt+2)")
        );
        assert_eq!(workspace.widget().observe_children().n_items(), 5);
    }
}
