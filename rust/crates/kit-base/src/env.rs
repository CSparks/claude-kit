//! The environment of one hook call, read like Node's `process.env`: names ignore case on Windows. Home and temp
//! folders are derived from it the way `os.homedir()` and `os.tmpdir()` derive them.

use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Env {
    windows: bool,
    vars: BTreeMap<String, (String, String)>,
}

impl Default for Env {
    fn default() -> Self {
        Env::empty(cfg!(windows))
    }
}

impl Env {
    /// An environment with no variables; `windows` picks the name and folder rules.
    pub fn empty(windows: bool) -> Env {
        Env { windows, vars: BTreeMap::new() }
    }

    /// The environment of this process, for an entry point. Names or values that are not Unicode are read lossily.
    pub fn from_process() -> Env {
        let mut env = Env::default();
        for (name, value) in std::env::vars_os() {
            env.set(&name.to_string_lossy(), &value.to_string_lossy());
        }
        env
    }

    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Env {
        let mut env = Env::default();
        for (name, value) in pairs {
            env.set(name, value);
        }
        env
    }

    fn key(&self, name: &str) -> String {
        if self.windows { name.to_uppercase() } else { name.to_string() }
    }

    pub fn is_windows(&self) -> bool {
        self.windows
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.vars.get(&self.key(name)).map(|(_, value)| value.as_str())
    }

    /// The value when it is set and not empty, which is how JavaScript `env.X || other` reads it.
    pub fn non_empty(&self, name: &str) -> Option<&str> {
        self.get(name).filter(|value| !value.is_empty())
    }

    pub fn set(&mut self, name: &str, value: &str) {
        self.vars.insert(self.key(name), (name.to_string(), value.to_string()));
    }

    pub fn remove(&mut self, name: &str) {
        self.vars.remove(&self.key(name));
    }

    /// Every variable under its original name, for a child process.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.vars.values().map(|(name, value)| (name.as_str(), value.as_str()))
    }

    pub fn home_dir(&self) -> String {
        if !self.windows {
            return self.non_empty("HOME").unwrap_or("/").to_string();
        }
        if let Some(home) = self.non_empty("USERPROFILE") {
            return home.to_string();
        }
        format!("{}{}", self.get("HOMEDRIVE").unwrap_or(""), self.get("HOMEPATH").unwrap_or(""))
    }

    pub fn temp_dir(&self) -> String {
        if self.windows {
            let dir = self
                .non_empty("TEMP")
                .or_else(|| self.non_empty("TMP"))
                .map(str::to_string)
                .unwrap_or_else(|| format!("{}\\temp", self.non_empty("SystemRoot").or_else(|| self.get("windir")).unwrap_or("")));
            return if dir.len() > 1 && dir.ends_with('\\') && !dir.ends_with(":\\") { dir[..dir.len() - 1].to_string() } else { dir };
        }
        let dir = ["TMPDIR", "TMP", "TEMP"].iter().find_map(|name| self.non_empty(name)).unwrap_or("/tmp");
        if dir.len() > 1 && dir.ends_with('/') { dir[..dir.len() - 1].to_string() } else { dir.to_string() }
    }
}
