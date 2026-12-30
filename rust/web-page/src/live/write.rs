//! A write that a form or a button starts: whether it runs, and the words of the server when it refuses.

use std::future::Future;

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::server::request::Refusal;

#[derive(Clone, Copy)]
pub struct Write {
    pub is_running: RwSignal<bool>,
    pub refusal: RwSignal<Option<Refusal>>,
    otherwise: &'static str,
}

impl Write {
    /// `otherwise` is shown when it was not the server that refused.
    pub fn new(otherwise: &'static str) -> Write {
        Write { is_running: RwSignal::new(false), refusal: RwSignal::new(None), otherwise }
    }

    /// Runs it, unless one runs already. `then` gets the outcome while the part that asked is still on the page.
    pub fn run<T: 'static>(self, ask: impl Future<Output = Result<T, Refusal>> + 'static, then: impl FnOnce(Result<T, Refusal>) + 'static) {
        if self.is_running.get_untracked() {
            return;
        }
        self.is_running.set(true);
        self.refusal.set(None);
        spawn_local(async move {
            let answer = ask.await;
            if self.is_running.try_set(false).is_some() {
                return;
            }
            if let Err(refusal) = &answer {
                let code = refusal.code.clone().or_else(|| Some("error".to_string()));
                self.refusal.set(Some(Refusal { code, message: refusal.clone().told(self.otherwise) }));
            }
            then(answer);
        });
    }

    pub fn words(self) -> Option<String> {
        self.refusal.with(|refusal| refusal.as_ref().map(|refusal| refusal.message.clone()))
    }
}
