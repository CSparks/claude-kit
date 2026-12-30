//! Which projects are open as tabs and which are pinned. Only the pinned ones come back after a refresh.

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Tabs {
    pub open: Vec<String>,
    pub pinned: Vec<String>,
}

fn has(keys: &[String], key: &str) -> bool {
    keys.iter().any(|known| known == key)
}

impl Tabs {
    pub fn of_pinned(pinned: Vec<String>) -> Tabs {
        let mut keys: Vec<String> = Vec::new();
        for key in pinned {
            if !has(&keys, &key) {
                keys.push(key);
            }
        }
        Tabs { open: keys.clone(), pinned: keys }
    }

    /// With the project `key` open.
    pub fn with(mut self, key: Option<&str>) -> Tabs {
        if let Some(key) = key.filter(|key| !has(&self.open, key)) {
            self.open.push(key.to_string());
        }
        self
    }

    pub fn is_pinned(&self, key: &str) -> bool {
        has(&self.pinned, key)
    }

    pub fn toggle_pin(mut self, key: &str) -> Tabs {
        if self.is_pinned(key) {
            self.pinned.retain(|known| known != key);
        } else {
            self.pinned.push(key.to_string());
        }
        self.with(Some(key))
    }

    /// The pinned ones first, each part in the order it was opened.
    pub fn ordered(&self) -> Vec<String> {
        let (pinned, rest): (Vec<String>, Vec<String>) = self.open.iter().cloned().partition(|key| self.is_pinned(key));
        pinned.into_iter().chain(rest).collect()
    }

    /// Without the tab `key`, and which tab to show when it was the `active` one: `Some(None)` is no tab at all.
    pub fn without(mut self, key: &str, active: Option<&str>) -> (Tabs, Option<Option<String>>) {
        let order = self.ordered();
        let Some(at) = order.iter().position(|known| known == key) else { return (self, None) };
        self.open.retain(|known| known != key);
        let beside = order.get(at + 1).or_else(|| at.checked_sub(1).and_then(|at| order.get(at))).cloned();
        (self, (active == Some(key)).then_some(beside))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs(open: &[&str], pinned: &[&str]) -> Tabs {
        let owned = |keys: &[&str]| keys.iter().map(|key| key.to_string()).collect();
        Tabs { open: owned(open), pinned: owned(pinned) }
    }

    #[test]
    fn pinned_tabs_lead_and_come_back() {
        let start = Tabs::of_pinned(["B", "A", "B"].map(str::to_string).to_vec());
        assert_eq!(start, tabs(&["B", "A"], &["B", "A"]));
        let more = start.with(Some("C")).with(Some("C")).with(None).toggle_pin("B");
        assert_eq!((more.ordered(), &more.pinned), (vec!["A".to_string(), "B".into(), "C".into()], &vec!["A".to_string()]));
        assert_eq!(tabs(&["A"], &[]).toggle_pin("D"), tabs(&["A", "D"], &["D"]));
    }

    #[test]
    fn closing_the_active_tab_shows_its_neighbour() {
        let three = || tabs(&["A", "B", "C"], &["C"]);
        let goes = |key: &str, active: Option<&str>| three().without(key, active).1;
        assert_eq!(goes("A", Some("A")), Some(Some("B".into())));
        assert_eq!(goes("B", Some("B")), Some(Some("A".into())));
        assert_eq!((goes("A", Some("B")), goes("Z", Some("Z"))), (None, None));
        let (left, goes) = tabs(&["A"], &["A"]).without("A", Some("A"));
        assert_eq!((left, goes), (tabs(&[], &["A"]), Some(None)));
    }
}
