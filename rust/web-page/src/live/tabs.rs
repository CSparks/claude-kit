//! The projects open as tabs, the pinned ones, which one the reader is in, and the list of all of them.

use leptos::prelude::*;
use serde_json::Value;

use super::changes::Changes;
use super::loaded::Loaded;
use super::place::Place;
use super::storage;
use crate::rules::tabs::Tabs;
use crate::server;
use crate::server::types::Project;

const PINNED: &str = "kit:pinned-project-tabs";
const LOADING: &str = "…";
const MISSING: &str = "Project not found";

#[derive(Clone, PartialEq, Default)]
pub struct Tab {
    pub key: String,
    pub label: String,
    pub review_count: usize,
    pub is_pinned: bool,
    pub is_active: bool,
}

#[derive(Clone, Copy)]
pub struct ProjectTabs {
    state: RwSignal<Tabs>,
    place: Place,
    pub list: RwSignal<Option<Vec<Project>>>,
    pub active: Memo<Option<String>>,
    /// In the order they are shown.
    pub tabs: Memo<Vec<Tab>>,
}

fn kept() -> Vec<String> {
    let kept = storage::read(PINNED).and_then(|text| serde_json::from_str::<Vec<Value>>(&text).ok()).unwrap_or_default();
    kept.into_iter().filter_map(|key| key.as_str().map(str::to_string)).collect()
}

impl ProjectTabs {
    pub fn start(place: Place, changes: Changes) -> ProjectTabs {
        let projects = Loaded::new(move || {
            changes.follow_projects();
            server::projects()
        });
        let (state, list) = (RwSignal::new(Tabs::of_pinned(kept())), projects.data);
        let active = Memo::new(move |_| place.project());
        Effect::new(move |_| {
            let key = active.get();
            state.update(|tabs| *tabs = std::mem::take(tabs).with(key.as_deref()));
        });
        let pinned = Memo::new(move |_| state.with(|tabs| tabs.pinned.clone()));
        Effect::new(move |_| storage::keep(PINNED, &pinned.with(|keys| Value::from(keys.clone()).to_string())));
        let tabs = Memo::new(move |_| {
            let active = active.get();
            let shown = state.get().with(active.as_deref());
            let tab = |key: String| {
                let project = list.with(|list| list.as_ref().map(|projects| projects.iter().find(|project| project.key == key).cloned()));
                let (label, review_count) = match project {
                    Some(Some(project)) => (project.display_name, project.review_count),
                    Some(None) => (MISSING.to_string(), 0),
                    None => (LOADING.to_string(), 0),
                };
                Tab { is_pinned: shown.is_pinned(&key), is_active: active.as_ref() == Some(&key), key, label, review_count }
            };
            shown.ordered().into_iter().map(tab).collect()
        });
        ProjectTabs { state, place, list, active, tabs }
    }

    /// The tab of `key` as it is now.
    pub fn tab(self, key: String) -> Memo<Tab> {
        Memo::new(move |_| self.tabs.with(|tabs| tabs.iter().find(|tab| tab.key == key).cloned()).unwrap_or_default())
    }

    pub fn projects(self) -> Vec<Project> {
        self.list.get().unwrap_or_default()
    }

    pub fn is_pinned(self, key: &str) -> bool {
        self.state.with(|tabs| tabs.is_pinned(key))
    }

    pub fn open(self, key: &str) {
        self.place.go(&format!("/p/{key}"));
    }

    pub fn close(self, key: &str) {
        let active = self.active.get_untracked();
        let (left, goes) = self.state.get_untracked().with(active.as_deref()).without(key, active.as_deref());
        self.state.set(left);
        match goes {
            Some(Some(beside)) => self.open(&beside),
            Some(None) => self.place.go("/"),
            None => {}
        }
    }

    pub fn toggle_pin(self, key: &str) {
        self.state.update(|tabs| *tabs = std::mem::take(tabs).toggle_pin(key));
    }
}
