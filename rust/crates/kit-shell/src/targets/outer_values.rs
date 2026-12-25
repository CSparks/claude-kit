//! The variables a substitution body inherits from the segment that runs it: the outer values sit beneath the body's own,
//! minus every name the body writes itself.

use crate::inert::shell_variables::{writes_to, Values};

/// `own` holds each segment of the body's own values, `outer` the enclosing segment's.
pub fn with_outer(own: Vec<Values>, outer: Option<&Values>, body: &str, shell: &str) -> Vec<Values> {
    let Some(outer) = outer.filter(|o| !o.is_empty()) else { return own };
    let inherited: Values = outer
        .iter()
        .filter(|(name, _)| writes_to(body, name, shell) == 0)
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    own.into_iter()
        .map(|values| {
            let mut seeded = inherited.clone();
            seeded.extend(values);
            seeded
        })
        .collect()
}
