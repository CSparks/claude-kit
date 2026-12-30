//! What a query may do on a reading connection. SQLite asks this for each statement before it acts on any part of it, so no
//! spelling of a statement gets around it. A setting such as `temp_store_directory` or an attached file would make the
//! database open a path the statement names.

use rusqlite::hooks::{AuthAction, AuthContext, Authorization};

/// Settings a query may ask for, never set.
const TOLD: [&str; 14] = [
    "collation_list",
    "compile_options",
    "data_version",
    "database_list",
    "encoding",
    "freelist_count",
    "function_list",
    "journal_mode",
    "module_list",
    "page_count",
    "page_size",
    "pragma_list",
    "schema_version",
    "user_version",
];
/// Questions about the table or index their value names.
const ABOUT: [&str; 9] =
    ["foreign_key_list", "index_info", "index_list", "index_xinfo", "integrity_check", "quick_check", "table_info", "table_list", "table_xinfo"];
const LOADS_CODE: &str = "load_extension";

pub(super) fn judge(asked: AuthContext<'_>) -> Authorization {
    let is_among = |names: &[&str], name: &str| names.iter().any(|known| known.eq_ignore_ascii_case(name));
    let is_allowed = match asked.action {
        AuthAction::Select | AuthAction::Read { .. } | AuthAction::Recursive => true,
        AuthAction::Function { function_name } => !function_name.eq_ignore_ascii_case(LOADS_CODE),
        AuthAction::Pragma { pragma_name, pragma_value: None } => is_among(&TOLD, pragma_name) || is_among(&ABOUT, pragma_name),
        AuthAction::Pragma { pragma_name, .. } => is_among(&ABOUT, pragma_name),
        _ => false,
    };
    if is_allowed { Authorization::Allow } else { Authorization::Deny }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    /// The rows of a statement on a connection that is held to [`judge`].
    fn run(db: &Connection, sql: &str) -> Result<usize, String> {
        let mut statement = db.prepare(sql).map_err(|why| why.to_string())?;
        let mut rows = statement.query([]).map_err(|why| why.to_string())?;
        let mut count = 0;
        while rows.next().map_err(|why| why.to_string())?.is_some() {
            count += 1;
        }
        Ok(count)
    }

    fn database() -> Connection {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE a (b TEXT); CREATE VIRTUAL TABLE f USING fts5(b); INSERT INTO f VALUES ('x y'); INSERT INTO a VALUES ('c');").unwrap();
        db.authorizer(Some(judge)).unwrap();
        db
    }

    #[test]
    fn a_query_reads() {
        let db = database();
        for sql in [
            "SELECT count(*), upper(b) FROM a",
            "/* x */ SELECT b FROM a",
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 3) SELECT i FROM n",
            "SELECT b, rank FROM f WHERE f MATCH 'x' ORDER BY rank",
            "PRAGMA table_info(a)",
            "SELECT name FROM pragma_table_info('a')",
            "PRAGMA user_version",
            "EXPLAIN QUERY PLAN SELECT b FROM a",
        ] {
            let told = run(&db, sql);
            assert!(matches!(told, Ok(1..)), "{sql}: {told:?}");
        }
    }

    #[test]
    fn a_query_does_nothing_else_however_it_is_written() {
        let db = database();
        let far = r"'\\host\share\a'";
        let named = [
            "PRAGMA temp_store_directory = FAR",
            "PRAGMA \"temp_store_directory\"(FAR)",
            "/* x */ PRAGMA data_store_directory = FAR",
            "-- x\nPRAGMA temp_store_directory = FAR",
            "EXPLAIN PRAGMA temp_store_directory = FAR",
            "EXPLAIN QUERY PLAN PRAGMA temp_store_directory = FAR",
            "ATTACH FAR AS far",
            "ATTACH '//host/' || 'share' AS far",
            "/* x */ ATTACH DATABASE FAR AS far",
            "EXPLAIN ATTACH FAR AS far",
            "VACUUM INTO FAR",
            "PRAGMA user_version = 3",
            "PRAGMA journal_mode = DELETE",
            "PRAGMA temp_store_directory",
            "INSERT INTO a VALUES ('d')",
            "CREATE TEMP TABLE t (u)",
        ];
        for sql in named.map(|sql| sql.replace("FAR", far)) {
            let told = run(&db, &sql).unwrap_err();
            assert!(told.contains("not authorized") || told.contains("authorization denied"), "{sql}: {told}");
        }
        // Where SQLite is built without the function, it says that there is none.
        assert!(run(&db, &format!("SELECT load_extension({far})")).is_err());
        // The text behind a first statement is refused unread.
        for sql in [format!("SELECT 1; PRAGMA temp_store_directory = {far}"), format!("SELECT 1; ATTACH {far} AS far")] {
            assert!(run(&db, &sql).is_err(), "{sql}");
        }
        assert_eq!(run(&db, "PRAGMA database_list"), Ok(1), "nothing was attached");
    }
}
