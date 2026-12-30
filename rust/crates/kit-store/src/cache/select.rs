//! The rows of any reading statement as named values, for a caller that prints what a query names.

use kit_base::Env;
use rusqlite::types::ValueRef;
use rusqlite::{params_from_iter, Connection, Error};
use serde_json::{Map, Value};

use super::pending::settle;
use super::reader::with;

/// Whole numbers below this size are written without a fraction, as JavaScript writes them.
const WHOLE_BELOW: f64 = 9_007_199_254_740_992.0;

/// One row: a value for each column, in the order the statement names them.
pub type Record = Map<String, Value>;

fn value(cell: ValueRef) -> Value {
    match cell {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(number) => Value::from(number),
        ValueRef::Real(number) if number.fract() == 0.0 && number.abs() < WHOLE_BELOW => Value::from(number as i64),
        ValueRef::Real(number) => Value::from(number),
        ValueRef::Text(text) => Value::from(String::from_utf8_lossy(text)),
        ValueRef::Blob(bytes) => Value::from(bytes.iter().map(u8::to_string).collect::<Vec<_>>().join(",")),
    }
}

fn read(db: &Connection, sql: &str, params: &[&str]) -> rusqlite::Result<Vec<Record>> {
    let mut statement = db.prepare(sql)?;
    let names: Vec<String> = statement.column_names().into_iter().map(str::to_string).collect();
    let rows = statement.query_map(params_from_iter(params), |row| {
        names.iter().enumerate().map(|(at, name)| Ok((name.clone(), value(row.get_ref(at)?)))).collect::<rusqlite::Result<Record>>()
    })?;
    rows.collect()
}

/// What the database itself said, without the statement it was given.
fn reason(why: &Error) -> String {
    match why {
        Error::SqliteFailure(_, Some(text)) => text.clone(),
        Error::SqlInputError { msg, .. } => msg.clone(),
        other => other.to_string(),
    }
}

/// The rows of one statement on a connection that cannot write. The error is the database's own text.
pub fn select(env: &Env, sql: &str, params: &[&str]) -> Result<Vec<Record>, String> {
    settle(env).map_err(|why| why.to_string())?;
    with(env, |db| Ok(read(db, sql, params).map_err(|why| reason(&why)))).map_err(|why| why.to_string())?
}
