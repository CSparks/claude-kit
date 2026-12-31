//! What git told one check of a push: each question is put to it once, and several can be put at the same time.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use kit_base::Env;

use crate::target::read_git;

type Told = Result<String, String>;

pub struct Asked<'a> {
    env: &'a Env,
    told: Mutex<HashMap<(String, Vec<String>), Told>>,
    /// The first read that failed: its empty answer would otherwise read as nothing to judge.
    failed: Mutex<Option<String>>,
}

fn open<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<'a> Asked<'a> {
    pub fn new(env: &'a Env) -> Asked<'a> {
        Asked { env, told: Mutex::default(), failed: Mutex::default() }
    }

    fn told(&self, dir: &str, args: &[&str]) -> Told {
        let question = (dir.to_string(), args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>());
        let known = open(&self.told).get(&question).cloned();
        known.unwrap_or_else(|| {
            let told = read_git(args, dir, self.env);
            open(&self.told).insert(question, told.clone());
            told
        })
    }

    /// Git's answer in `dir`, empty when it gave none, which [`Asked::failure`] then says.
    pub fn ask(&self, dir: &str, args: &[&str]) -> String {
        self.told(dir, args).unwrap_or_else(|why| {
            open(&self.failed).get_or_insert(why);
            String::new()
        })
    }

    /// Puts these questions at the same time, so that a later [`Asked::ask`] has the answers. One that fails counts only
    /// once it is asked for.
    pub fn ask_ahead(&self, questions: &[(&str, &[&str])]) {
        std::thread::scope(|scope| {
            for (dir, args) in questions {
                scope.spawn(|| self.told(dir, args));
            }
        });
    }

    pub fn failure(&self) -> Option<String> {
        open(&self.failed).clone()
    }
}
