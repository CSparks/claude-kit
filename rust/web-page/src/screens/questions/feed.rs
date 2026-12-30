//! The questions a filter finds, page after page. One that is asked while the reader is here never moves the page: it is
//! counted, and shown when the reader says so. An answer that stood on the screen for a while counts as seen, on disk.

use std::time::Duration;

use leptos::prelude::*;
use leptos::task::spawn_local;
use web_sys::VisibilityState;

use crate::live::counts::LiveCounts;
use crate::live::loaded::Loaded;
use crate::live::{after, set_if_new};
use crate::server::types::{Counts, Question, Questions};
use crate::server::{self, QuestionFilter};

const PAGE_SIZE: usize = 25;
const SEEN_AFTER: Duration = Duration::from_secs(8);

#[derive(Clone, Copy)]
pub struct Feed {
    filter: Memo<QuestionFilter>,
    counts: LiveCounts,
    pub first: Loaded<Questions>,
    /// The questions of the pages after the first.
    pub later: RwSignal<Vec<Question>>,
    next: RwSignal<usize>,
    pub is_busy: RwSignal<bool>,
    /// Which first page the later ones follow.
    turn: StoredValue<u32>,
}

/// The counts that change when a question already in the list does.
fn shape(counts: &Counts) -> [usize; 4] {
    [counts.open, counts.answered, counts.unseen, counts.dismissed]
}

fn newest_unseen(found: &Questions) -> Option<String> {
    let last = |question: &Question| question.answers.last().map(|answer| answer.at.clone()).unwrap_or_default();
    found.records.iter().filter(|question| question.unseen).map(last).max().filter(|at| !at.is_empty())
}

impl Feed {
    pub fn new(filter: Memo<QuestionFilter>) -> Feed {
        let first = Loaded::new(move || {
            let filter = filter.get();
            async move { server::questions(&filter, 1, PAGE_SIZE).await }
        });
        let feed = Feed { filter, counts: expect_context(), first, later: RwSignal::new(Vec::new()), next: RwSignal::new(2), is_busy: RwSignal::new(false), turn: StoredValue::new(0) };
        Effect::new(move |_| {
            filter.track();
            first.data.track();
            feed.turn.update_value(|turn| *turn += 1);
            feed.later.set(Vec::new());
            feed.next.set(2);
            set_if_new(feed.is_busy, false);
        });
        Effect::new(move |_| {
            let is_behind = feed.counts.get().zip(first.data.with(|found| found.as_ref().map(|found| found.counts.clone())));
            if is_behind.is_some_and(|(now, then)| now.total <= then.total && shape(&now) != shape(&then)) {
                first.reload();
            }
        });
        let seen = Memo::new(move |_| first.data.with(|found| found.as_ref().and_then(newest_unseen)));
        Effect::new(move |_| {
            let Some(up_to) = seen.get() else { return };
            after(SEEN_AFTER, move || {
                if document().visibility_state() == VisibilityState::Visible {
                    // One that is not noted now is noted the next time it is on the screen.
                    spawn_local(async move { drop(server::see_questions(&up_to).await) });
                }
            });
        });
        feed
    }

    /// How many were asked since the page was loaded.
    pub fn arrived(self) -> usize {
        let known = self.first.data.with(|found| found.as_ref().map(|found| found.counts.total));
        self.counts.get().zip(known).map_or(0, |(now, known)| now.total.saturating_sub(known))
    }

    pub fn records(self) -> Vec<Question> {
        let first = self.first.data.with(|found| found.as_ref().map(|found| found.records.clone())).unwrap_or_default();
        first.into_iter().chain(self.later.get()).collect()
    }

    pub fn has_more(self) -> bool {
        self.next.get() <= self.first.data.with(|found| found.as_ref().map_or(1, |found| found.pages))
    }

    pub fn load_more(self) {
        if self.is_busy.get_untracked() || !untrack(|| self.has_more()) {
            return;
        }
        self.is_busy.set(true);
        let (turn, page, filter) = (self.turn.get_value(), self.next.get_untracked(), self.filter.get_untracked());
        spawn_local(async move {
            let found = server::questions(&filter, page, PAGE_SIZE).await;
            if self.turn.try_get_value() != Some(turn) {
                return;
            }
            self.is_busy.set(false);
            if let Ok(found) = found {
                self.next.set(page + 1);
                self.later.update(|later| later.extend(found.records));
            }
        });
    }
}
