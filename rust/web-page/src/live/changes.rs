//! What makes a list on the page ask again: a write of this page, or the reader coming back to the window. A request that
//! follows one of them (`Loaded`) runs again each time.

use leptos::ev;
use leptos::prelude::*;

use crate::server;

#[derive(Clone, Copy)]
pub struct Changes {
    projects: RwSignal<()>,
    mentions: RwSignal<()>,
    focus: RwSignal<()>,
}

impl Changes {
    pub fn start() -> Changes {
        let changes = Changes { projects: RwSignal::new(()), mentions: RwSignal::new(()), focus: RwSignal::new(()) };
        // The listener lives as long as the page.
        let _ = window_event_listener(ev::focus, move |_| changes.focus.notify());
        changes
    }

    pub fn follow_projects(self) {
        self.projects.track();
    }

    pub fn follow_mentions(self) {
        self.mentions.track();
    }

    pub fn follow_focus(self) {
        self.focus.track();
    }

    /// A ticket moved or was made, or a project got a new name.
    pub fn tell_projects(self) {
        server::forget_projects();
        self.projects.notify();
    }

    /// A mention was marked read.
    pub fn tell_mentions(self) {
        self.mentions.notify();
    }
}
