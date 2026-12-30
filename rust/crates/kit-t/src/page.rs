//! What the web page changes in a store, by the code of the `t` verbs: the same refusals and the same lines, with the
//! outcome as values instead of printed text. Each call is one turn of the store's writer. The board and the database are
//! the caller's to bring level.

use std::sync::PoisonError;

use kit_store::command::Call;
use kit_store::registry::Registry;

use crate::args::Flags;
use crate::config::{self, Config};
use crate::item_file::{find, find_with_front};
use crate::new::{write_ticket, Wish};
use crate::{comments, criteria, status, turn, Task};

pub use crate::comments::Added;

/// A ticket as it stands before a move, for the caller's own conditions.
pub struct Standing {
    /// The whole file.
    pub text: String,
    pub status: String,
    /// `required` or `none`: the ticket's own setting, else the project's.
    pub uat: String,
    /// The project's states in their order.
    pub flow: Vec<String>,
}

pub struct Moved {
    pub from: String,
    pub is_archived: bool,
    pub warnings: Vec<String>,
}

/// A comment and who makes it.
pub struct Said {
    pub author: String,
    pub text: String,
}

pub struct Criterion {
    pub text: String,
    pub is_checked: bool,
}

/// The words a project has for its tickets.
pub struct Words {
    pub types: Vec<String>,
    pub priorities: Vec<String>,
}

pub fn words(ai: &str) -> Words {
    let Config { ticket_types, priorities, .. } = config::read(ai);
    Words { types: ticket_types, priorities }
}

/// The acceptance criteria of an item's body, in the order [`set_criterion`] counts them.
pub fn criteria_of(body: &str) -> Vec<Criterion> {
    criteria::listed(body).into_iter().map(|(text, is_checked)| Criterion { text, is_checked }).collect()
}

fn in_turn<T>(root: &str, act: impl FnOnce() -> T) -> T {
    let turn = turn(root);
    let _held = turn.lock().unwrap_or_else(PoisonError::into_inner);
    act()
}

pub fn comment(call: &Call, root: &str, id: &str, said: &Said) -> Result<Added, String> {
    in_turn(root, || comments::post(call, root, id, &said.author, &said.text))
}

/// Moves a ticket. `judge` sees it first and gives the comment that goes before the move; its refusal, like every refusal
/// of `t status`, leaves the ticket as it was.
pub fn move_ticket<E: From<String>>(
    call: &Call,
    registry: Registry,
    root: &str,
    (id, state, note): (&str, &str, &str),
    judge: impl FnOnce(&Standing) -> Result<Option<Said>, E>,
) -> Result<Moved, E> {
    in_turn(root, || {
        let task = Task::inner(call, registry, root, Flags::of("note", note));
        let config = config::read(&task.ai());
        let item = find(root, id)?;
        let own = Some(item.field("uat")).filter(|uat| !uat.is_empty());
        let uat = own.unwrap_or_else(|| config.uat.clone());
        let said = judge(&Standing { text: item.text(), status: item.field("status"), uat, flow: config.flow })?;
        status::check(&task, id, state)?;
        if let Some(Said { author, text }) = said {
            comments::post(call, root, id, &author, &text)?;
        }
        let done = status::set(&task, id, state)?;
        let warnings = done.fix_warning(id).into_iter().collect();
        Ok(Moved { is_archived: done.is_archived(), from: done.from().to_string(), warnings })
    })
}

/// Checks or unchecks the criterion at `at`, from 0; its text.
pub fn set_criterion(call: &Call, root: &str, id: &str, at: usize, checked: bool, note: Option<&str>) -> Result<String, String> {
    changed(call, root, id, |body| criteria::set(body, &at.saturating_add(1).to_string(), checked, note, id, call.now_ms))
}

/// Adds a criterion; its text as it stands in the ticket.
pub fn add_criterion(call: &Call, root: &str, id: &str, text: &str) -> Result<String, String> {
    changed(call, root, id, |body| criteria::add(body, text, id, call.now_ms))
}

fn changed(call: &Call, root: &str, id: &str, change: impl FnOnce(&str) -> Result<criteria::Changed, String>) -> Result<String, String> {
    in_turn(root, || {
        let mut item = find_with_front(root, id)?;
        let done = change(&item.rest)?;
        item.rest = done.body;
        item.save(call).map(|()| done.criterion)
    })
}

/// Writes a new ticket: its id and its file. No open ticket of the same work stops it: a person asked for this one.
pub fn new_ticket(call: &Call, root: &str, kind: &str, title: &str, priority: Option<&str>, description: &str) -> Result<(String, String), String> {
    in_turn(root, || write_ticket(call, root, &Wish { kind, title, description, priority, ..Wish::default() }))
}

/// Notes that `agent` read a comment, `<id>#<number>`: the reference, and whether that was noted before.
pub fn acknowledge(call: &Call, root: &str, reference: &str, agent: &str) -> Result<(String, bool), String> {
    in_turn(root, || comments::read_by(call, root, reference, agent))
}
