//! What was learned for one hook event, kept for its other checks. It travels in the event's [`Env`], so a helper that
//! takes the environment shares its answer without knowing of the event.

use std::any::Any;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Instant;

use crate::env::Env;

type Slot = Arc<dyn Any + Send + Sync>;

#[derive(Debug)]
pub(crate) struct EventFacts {
    /// What the event is about had happened by then.
    pub(crate) began: Instant,
    kept: Mutex<HashMap<(&'static str, String), Slot>>,
    /// The programs started for facts, which are no single check's cost.
    pub(crate) starts: Arc<AtomicU32>,
    /// Every program the event's checks started, with what it took.
    programs: Mutex<Vec<String>>,
    /// Milliseconds spent in each named part of a check, summed over the event.
    parts: Mutex<BTreeMap<&'static str, f64>>,
}

/// Words of a program's command line that tell which question it was asked.
const WORDS_KEPT: usize = 6;
const WORD_CHARS: usize = 48;

impl EventFacts {
    pub(crate) fn new() -> EventFacts {
        EventFacts { began: Instant::now(), kept: Mutex::default(), starts: Arc::default(), programs: Mutex::default(), parts: Mutex::default() }
    }

    fn slot<T: Send + Sync + 'static>(&self, kind: &'static str, key: &str) -> Option<Arc<OnceLock<T>>> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let slot = kept.entry((kind, key.to_string())).or_insert_with(|| Arc::new(OnceLock::<T>::new()));
        Arc::clone(slot).downcast().ok()
    }
}

impl Env {
    /// Notes a program that ended, for [`Env::programs`]. Outside an event nothing is kept.
    pub(crate) fn note_program(&self, program: &str, args: &[&str], ms: u128) {
        let Some(facts) = self.facts() else { return };
        let words = std::iter::once(&program).chain(args).take(WORDS_KEPT).map(|word| word.chars().take(WORD_CHARS).collect::<String>());
        let line = format!("{ms} ms: {}", words.collect::<Vec<_>>().join(" "));
        facts.programs.lock().unwrap_or_else(PoisonError::into_inner).push(line);
    }

    /// The programs the event's checks started so far, each as `<took> ms: <first words of its command line>`.
    pub fn programs(&self) -> Vec<String> {
        self.facts().map_or_else(Vec::new, |facts| facts.programs.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }

    /// Does `work` and adds the time it took to the event's part `name`. A part named `whole.inner` lies inside `whole`,
    /// and `any.inner` inside whichever part asked, so neither is added to the others.
    pub fn timed<T>(&self, name: &'static str, work: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let answer = work();
        if let Some(facts) = self.facts() {
            *facts.parts.lock().unwrap_or_else(PoisonError::into_inner).entry(name).or_default() += started.elapsed().as_secs_f64() * 1000.0;
        }
        answer
    }

    /// The parts the event's checks timed, by name.
    pub fn parts(&self) -> Vec<(&'static str, f64)> {
        self.facts().map_or_else(Vec::new, |facts| facts.parts.lock().unwrap_or_else(PoisonError::into_inner).iter().map(|(name, ms)| (*name, *ms)).collect())
    }

    /// `make`'s answer, worked out once per event for each `kind` and `key`; a check that asks meanwhile waits for it.
    /// Outside an event nothing is kept. `make` gets the environment that charges its program starts to the event.
    pub fn once<T: Clone + Send + Sync + 'static>(&self, kind: &'static str, key: &str, make: impl FnOnce(&Env) -> T) -> T {
        let Some(facts) = self.facts() else { return make(self) };
        let shared = self.charged_to(&facts.starts);
        match facts.slot::<T>(kind, key) {
            Some(slot) => slot.get_or_init(|| make(&shared)).clone(),
            None => make(&shared),
        }
    }
}
