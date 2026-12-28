//! The cores one build holds: a record in the slot folder, there from the grant until the build lets go.

use std::io;

use kit_base::jspath::{self, Style};
use kit_broker::slots::build_slot_store::SLOT_PREFIX;
use kit_broker::slots::iso_time::iso_string;
use kit_broker::slots::slot_write::{discard, rewrite_record, write_record};
use serde_json::{Map, Value};

use crate::machine::now_ms;

/// Letting go of it deletes the record.
pub struct Slot {
    dir: String,
    path: String,
    record: Map<String, Value>,
    /// The cores granted.
    pub granted: i64,
    pub taken_ms: i64,
    released: bool,
}

impl Slot {
    /// Takes `granted` cores under the name of the ticket `ticket`.
    pub fn take(dir: &str, ticket: &str, mut record: Map<String, Value>, granted: i64, by: &str) -> io::Result<Slot> {
        let path = jspath::join(Style::native(), &[dir, &format!("{SLOT_PREFIX}{ticket}")]);
        let taken_ms = now_ms();
        record.insert("jobs".into(), granted.into());
        record.insert("ts".into(), iso_string(taken_ms).into());
        record.insert("full".into(), granted.into());
        record.insert("by".into(), by.into());
        write_record(dir, &path, &Value::Object(record.clone()))?;
        Ok(Slot { dir: dir.to_string(), path, record, granted, taken_ms, released: false })
    }

    /// Changes fields of the record.
    pub fn update(&mut self, patch: Value) {
        let Value::Object(patch) = patch else { return };
        if !self.released {
            self.record.extend(patch);
            rewrite_record(&self.dir, &self.path, &Value::Object(self.record.clone()));
        }
    }

    pub fn is_released(&self) -> bool {
        self.released
    }

    pub fn release(&mut self) {
        if !self.released {
            self.released = true;
            discard(&self.path);
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.release();
    }
}
