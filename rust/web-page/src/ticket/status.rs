//! The status of a ticket and the moves it can make. A move on is confirmed in a dialog; a move back asks why, since the
//! server takes none without a reason. What the server refuses is told in its own words.

use leptos::either::Either;
use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use super::Target;
use crate::live::viewer::Viewer;
use crate::live::write::Write;
use crate::parts::focused;
use crate::parts::modal::{modal_header, Modal};
use crate::rules::lanes::{is_back, label};
use crate::rules::status::{steps, Step};
use crate::server;

const ROWS: &str = "3";

#[derive(Clone, Copy)]
struct Moves {
    target: Target,
    viewer: Viewer,
    write: Write,
    /// The move on that waits to be confirmed.
    onward: RwSignal<Option<Step>>,
    /// The move back that waits for its reason.
    back: RwSignal<Option<Step>>,
}

impl Moves {
    fn choose(self, from: &str, step: Step) {
        self.write.refusal.set(None);
        let goes_back = is_back(from, step.to);
        self.back.set(goes_back.then_some(step));
        self.onward.set((!goes_back).then_some(step));
    }

    fn close(self) {
        if !self.write.is_running.get_untracked() {
            self.onward.set(None);
        }
    }

    fn go(self, step: Step, reason: Option<String>) {
        let (target, agent) = (self.target, untrack(|| self.viewer.name()));
        let ask = async move { server::move_ticket(&target.key(), &target.id(), step.to, &agent, reason.as_deref()).await };
        self.write.run(ask, move |answer| {
            if answer.is_ok() {
                self.onward.set(None);
                self.back.set(None);
                target.reload();
            }
        });
    }
}

fn reason_form(moves: Moves, step: Step) -> impl IntoView {
    let (reason, is_running) = (RwSignal::new(String::new()), moves.write.is_running);
    let is_empty = move || reason.with(|reason| reason.trim().is_empty());
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        let reason = reason.get_untracked().trim().to_string();
        if !reason.is_empty() {
            moves.go(step, Some(reason));
        }
    };
    let cancel = move |_| {
        moves.back.set(None);
        moves.write.refusal.set(None);
    };
    view! {
        <form class="send-back-form" on:submit=submit>
            <label class="send-back-label" for="send-back-reason">{format!("Reason for “{}” → {}", step.label, label(step.to))}</label>
            <textarea
                id="send-back-reason"
                class="input send-back-textarea"
                rows=ROWS
                node_ref=focused()
                placeholder="What needs to change? The agent who submitted this gets @mentioned."
                prop:value=reason
                on:input=move |event| reason.set(event_target_value(&event))
            ></textarea>
            <div class="send-back-actions">
                <button type="button" class="btn btn-secondary" on:click=cancel disabled=is_running>"Cancel"</button>
                <button type="submit" class="btn btn-primary" disabled=move || is_running.get() || is_empty()>{move || if is_running.get() { "Sending…" } else { step.label }}</button>
            </div>
        </form>
    }
}

fn confirm(moves: Moves, step: Step) -> impl IntoView {
    let is_running = moves.write.is_running;
    let close = Callback::new(move |()| moves.close());
    view! {
        <Modal size="small" on_close=close>
            {modal_header("Confirm status change".to_string(), close)}
            <div class="modal-content">"Move "<strong>{moves.target.id()}</strong>" to "<strong>{label(step.to)}</strong>"?"</div>
            <div class="modal-footer">
                <button class="btn btn-secondary" on:click=move |_| moves.close() disabled=is_running>"Cancel"</button>
                <button class="btn btn-primary" on:click=move |_| moves.go(step, None) disabled=is_running>{move || if is_running.get() { "Working…" } else { "Confirm" }}</button>
            </div>
        </Modal>
    }
}

pub fn status_controls(target: Target, status: String) -> impl IntoView {
    let moves = Moves { target, viewer: expect_context(), write: Write::new("status change failed"), onward: RwSignal::new(None), back: RwSignal::new(None) };
    let (name, from) = (label(&status), StoredValue::new(status.clone()));
    let button = move |step: &'static Step| {
        let is_open = move || moves.back.get().is_some_and(|back| back.to == step.to).then_some("true");
        view! { <button class=if step.is_primary { "btn btn-primary" } else { "btn btn-secondary" } aria-expanded=is_open on:click=move |_| moves.choose(&from.get_value(), *step)>{step.label}</button> }
    };
    let steps = steps(&status);
    let buttons = if steps.is_empty() {
        Either::Left(view! { <p class="muted">"No transitions from this status."</p> })
    } else {
        Either::Right(view! { <div class="status-buttons">{steps.iter().map(button).collect_view()}</div> })
    };
    let guard = move || {
        moves.write.refusal.get().map(|refusal| {
            let code = refusal.code.unwrap_or_default();
            view! { <div class=format!("inline-guard guard-{code}")><strong>{code.clone()}</strong>": "{refusal.message}</div> }
        })
    };
    view! {
        <div class="status-controls">
            <div class="status-current">"Status: "<strong>{name}</strong></div>
            {buttons}
            {move || moves.back.get().map(|step| reason_form(moves, step))}
            {guard}
            {move || moves.onward.get().map(|step| confirm(moves, step))}
        </div>
    }
}
