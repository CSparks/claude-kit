//! Who reads the page: the name the server gives, under which every write and comment of the page is made.

use leptos::prelude::*;

use super::loaded::Loaded;
use crate::server;
use crate::server::types::Me;

/// The name the server falls back to as well.
const NO_NAME: &str = "user";

#[derive(Clone, Copy)]
pub struct Viewer(Loaded<Me>);

impl Viewer {
    pub fn start() -> Viewer {
        Viewer(Loaded::new(server::me))
    }

    pub fn name(self) -> String {
        let name = self.0.data.with(|me| me.as_ref().map(|me| me.alias.trim().to_string()));
        name.filter(|name| !name.is_empty()).unwrap_or_else(|| NO_NAME.to_string())
    }

    pub fn is_loading(self) -> bool {
        self.0.is_loading.get()
    }
}
