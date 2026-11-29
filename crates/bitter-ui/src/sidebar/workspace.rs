use bitter_core::session::WorkspaceId;
use gtk4::prelude::*;
use std::rc::Rc;

pub struct Workspace {
    container: gtk4::Box,
    buttons: [gtk4::ToggleButton; 2],
}

impl Workspace {
    pub fn new() -> Self {
        let container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .margin_start(12)
            .margin_end(12)
            .margin_top(10)
            .margin_bottom(8)
            .css_classes(["linked", "workspace-switcher"])
            .build();
        let buttons = ["Main", "Second"].map(|label| {
            let button = gtk4::ToggleButton::builder()
                .label(label)
                .hexpand(true)
                .build();
            button.set_tooltip_text(Some(match label {
                "Main" => "Main workspace (Alt+1)",
                _ => "Second workspace (Alt+2)",
            }));
            container.append(&button);
            button
        });
        buttons[1].set_group(Some(&buttons[0]));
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
        assert!(workspace.buttons[0].is_active());

        workspace.show(WorkspaceId::Second);
        assert!(workspace.buttons[1].is_active());
        assert!(!workspace.buttons[0].is_active());
        workspace.show(WorkspaceId::Second);
        workspace.buttons[0].set_active(true);
        assert_eq!(*chosen.borrow(), [WorkspaceId::Second, WorkspaceId::Main]);
        assert_eq!(
            workspace.buttons[1].tooltip_text().as_deref(),
            Some("Second workspace (Alt+2)")
        );
        assert_eq!(workspace.widget().observe_children().n_items(), 2);
    }
}
