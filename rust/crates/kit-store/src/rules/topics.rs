//! The topic files of the rules, `docs/rules/topics/<topic>.md`: a `# ` title, a `before: ` line naming the work it is read
//! before, an `also: ` line with what else to read or none, then `## <rule id>` over the full text of a rule.

use kit_base::local_files;

use super::{at, Register, TOPICS};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Topic {
    pub name: String,
    pub title: String,
    pub before: String,
    /// "" for none.
    pub also: String,
    /// Rule id and full text, for the rules with more to say than their line.
    pub sections: Vec<(String, String)>,
}

impl Topic {
    pub fn parse(name: &str, text: &str) -> Result<Topic, String> {
        let text = text.replace("\r\n", "\n");
        let mut parts = format!("\n{text}").split("\n## ").map(str::to_string).collect::<Vec<_>>().into_iter();
        let head = parts.next().unwrap_or_default();
        let after = |start: &str| head.lines().find_map(|line| line.strip_prefix(start)).map(|rest| rest.trim().to_string());
        let sections = parts.map(|part| {
            let (id, body) = part.split_once('\n').unwrap_or((&part, ""));
            (id.trim().to_string(), body.trim().to_string())
        });
        Ok(Topic {
            name: name.to_string(),
            title: after("# ").ok_or("it has no title")?,
            before: after("before: ").ok_or("it has no `before: ` line")?,
            also: after("also: ").unwrap_or_default(),
            sections: sections.collect(),
        })
    }

    pub fn full(&self, id: &str) -> Option<&str> {
        self.sections.iter().find(|(known, _)| known == id).map(|(_, text)| text.as_str())
    }
}

pub(super) fn path(kit_root: &str, topic: &str) -> String {
    at(kit_root, &format!("{TOPICS}/{topic}.md"))
}

/// The topics the register names, in its order.
pub fn read_topics(kit_root: &str, register: &Register) -> Result<Vec<Topic>, String> {
    let read = |name: &&str| {
        let path = path(kit_root, name);
        let bytes = local_files::read(&path).map_err(|error| format!("{path}: {error}"))?;
        Topic::parse(name, &String::from_utf8_lossy(&bytes)).map_err(|why| format!("{path}: {why}"))
    };
    register.topics().iter().map(read).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_topic_gives_its_head_and_the_text_of_each_rule() {
        let topic = Topic::parse("git", "# Git\r\nbefore: a commit\r\n\r\n## push\r\nOne.\r\n\r\n- two\r\n\r\n## stash\nThree.\n").unwrap();
        assert_eq!((topic.title.as_str(), topic.before.as_str(), topic.also.as_str()), ("Git", "a commit", ""));
        assert_eq!((topic.full("push"), topic.full("stash"), topic.full("x")), (Some("One.\n\n- two"), Some("Three."), None));
        assert!(Topic::parse("git", "## push\nOne.").is_err());
    }
}
