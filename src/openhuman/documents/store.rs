//! In-memory DuckDB store for CSV and Excel data. Provides import, SQL
//! querying, and table introspection. Designed for ad-hoc analytical queries
//! over user-dropped data files.
//!
//! CSV import delegates to DuckDB's built-in `read_csv_auto` function.
//! Excel (.xlsx) import uses the `calamine` crate to read cells, then
//! inserts rows into DuckDB via prepared statement.

use duckdb::Connection;
use parking_lot::Mutex;
use serde_json::{Map, Value};
use std::path::Path;

/// In-memory DuckDB store wrapping a single connection behind a mutex.
///
/// All operations are serialised through the mutex. This is acceptable for
/// the expected workload (ad-hoc user queries on imported document tables).
pub struct DocumentStore {
    conn: Mutex<Connection>,
}

impl DocumentStore {
    /// Open a new in-memory DuckDB database.
    pub fn new() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("open duckdb: {e}"))?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Import a CSV file into a named table using DuckDB's `read_csv_auto`.
    ///
    /// Returns the table name and the number of rows imported.
    pub fn import_csv(&self, file_path: &str, table_name: &str) -> Result<(String, usize), String> {
        let conn = self.conn.lock();
        let safe_table = sanitise_table_name(table_name);
        let sql = format!(
            r#"CREATE TABLE "{}" AS SELECT * FROM read_csv_auto('{}')"#,
            safe_table, file_path
        );
        conn.execute_batch(&sql)
            .map_err(|e| format!("import csv: {e}"))?;

        let count = row_count(&conn, &safe_table)?;
        tracing::info!(
            table = %safe_table,
            rows = count,
            file = %file_path,
            "[documents][store] csv import complete"
        );
        Ok((safe_table, count))
    }

    /// Import an Excel (.xlsx) file into a named table using `calamine`.
    ///
    /// Each worksheet becomes a separate DuckDB table named
    /// `<table_name>_<normalised_sheet_name>`. If `sheet_name` is specified
    /// only that sheet is imported. Returns the primary table name and total
    /// rows imported across all sheets.
    pub fn import_excel(
        &self,
        file_path: &str,
        table_name: &str,
        sheet_name: Option<&str>,
    ) -> Result<(String, usize), String> {
        use calamine::{open_workbook, Reader, Xlsx};

        let path = Path::new(file_path);
        let mut workbook: Xlsx<_> =
            open_workbook(path).map_err(|e| format!("open excel: {e}"))?;

        let sheet_names: Vec<String> = workbook
            .sheet_names()
            .iter()
            .filter(|name| {
                sheet_name
                    .map(|sn| name.eq_ignore_ascii_case(sn))
                    .unwrap_or(true)
            })
            .cloned()
            .collect();

        if sheet_names.is_empty() {
            return Err(format!(
                "no matching sheet in '{file_path}' (available: {:?})",
                workbook.sheet_names(),
            ));
        }

        let conn = self.conn.lock();
        let mut total_rows = 0usize;

        for name in &sheet_names {
            let range = workbook
                .worksheet_range(name)
                .map_err(|e| format!("read sheet '{name}': {e}"))?;

            let mut rows = range.rows();
            let header_row = rows.next().ok_or_else(|| {
                format!("sheet '{name}' is empty")
            })?;

            let safe_suffix = sanitise_table_name(name);
            let safe_table = format!("{table_name}_{safe_suffix}");

            // Build column names — fall back to col_N for empty headers.
            let col_names: Vec<String> = header_row
                .iter()
                .enumerate()
                .map(|(i, cell)| {
                    let raw = cell_to_string(cell);
                    if raw.trim().is_empty() {
                        format!("col_{i}")
                    } else {
                        sanitise_column_name(&raw)
                    }
                })
                .collect();

            if col_names.is_empty() {
                return Err(format!("sheet '{name}' has no columns"));
            }

            // Create table with TEXT columns (DuckDB coerces on query).
            let col_defs: Vec<String> = col_names
                .iter()
                .map(|c| format!("\"{c}\" TEXT"))
                .collect();
            let ddl = format!(
                r#"CREATE TABLE "{}" ({})"#,
                safe_table,
                col_defs.join(", ")
            );
            conn.execute_batch(&ddl)
                .map_err(|e| format!("create table '{safe_table}': {e}"))?;

            // Insert rows.
            let placeholders: Vec<String> = (0..col_names.len()).map(|_| "?".to_string()).collect();
            let insert_sql = format!(
                r#"INSERT INTO "{}" VALUES ({})"#,
                safe_table,
                placeholders.join(", ")
            );

            let mut stmt = conn
                .prepare(&insert_sql)
                .map_err(|e| format!("prepare insert: {e}"))?;

            for row in rows {
                let values: Vec<String> = row.iter().map(cell_to_string).collect();
                let params: Vec<&dyn duckdb::types::ToSql> =
                    values.iter().map(|v| v as &dyn duckdb::types::ToSql).collect();
                stmt.execute(params.as_slice())
                    .map_err(|e| format!("insert row: {e}"))?;
                total_rows += 1;
            }

            tracing::debug!(
                table = %safe_table,
                rows = total_rows,
                sheet = %name,
                "[documents][store] excel sheet imported"
            );
        }

        let primary_table = if sheet_names.len() == 1 {
            format!("{table_name}_{}", sanitise_table_name(&sheet_names[0]))
        } else {
            table_name.to_string()
        };

        tracing::info!(
            table = %primary_table,
            rows = total_rows,
            sheets = sheet_names.len(),
            file = %file_path,
            "[documents][store] excel import complete"
        );

        Ok((primary_table, total_rows))
    }

    /// Import a file (CSV or .xlsx) by detecting the extension.
    ///
    /// Convenience wrapper around [`import_csv`] and [`import_excel`].
    pub fn import_file(
        &self,
        file_path: &str,
        table_name: &str,
        sheet_name: Option<&str>,
    ) -> Result<(String, usize), String> {
        let lower = file_path.to_lowercase();
        if lower.ends_with(".xlsx") || lower.ends_with(".xls") {
            self.import_excel(file_path, table_name, sheet_name)
        } else if lower.ends_with(".csv") {
            if sheet_name.is_some() {
                tracing::warn!(
                    "[documents][store] sheet_name ignored for CSV import"
                );
            }
            self.import_csv(file_path, table_name)
        } else {
            Err(format!(
                "unsupported file extension. Supported: .csv, .xlsx (got: {})",
                Path::new(file_path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("unknown")
            ))
        }
    }

    /// Run arbitrary SQL and return the result set as an array of row objects.
    pub fn query(&self, sql: &str) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare(sql)
            .map_err(|e| format!("prepare query: {e}"))?;

        let col_count = stmt.column_count();
        let col_names: Vec<String> = (0..col_count)
            .map(|i| stmt.column_name(i).map_or("?", |v| v).to_string())
            .collect();

        let rows = stmt
            .query_map([], |row| {
                let mut map = Map::new();
                for i in 0..col_count {
                    let name = &col_names[i];
                    let val: String = row
                        .get::<_, duckdb::types::Value>(i)
                        .map(|v| format_duckdb_value(v))
                        .unwrap_or_else(|_| "NULL".to_string());
                    map.insert(name.clone(), Value::String(val));
                }
                Ok(Value::Object(map))
            })
            .map_err(|e| format!("execute query: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("collect rows: {e}"))?;

        Ok(rows)
    }

    /// Return column names and types for a table.
    pub fn describe(&self, table_name: &str) -> Result<Vec<(String, String)>, String> {
        let conn = self.conn.lock();
        let safe = sanitise_table_name(table_name);
        let sql = format!(r#"DESCRIBE "{}""#, safe);
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("prepare describe: {e}"))?;

        let rows = stmt
            .query_map([], |row| {
                let name: String = row.get(0)?;
                let col_type: String = row.get(1)?;
                Ok((name, col_type))
            })
            .map_err(|e| format!("execute describe: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("collect describe: {e}"))?;

        Ok(rows)
    }

    /// List all tables currently in the in-memory database.
    pub fn list_tables(&self) -> Result<Vec<String>, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare(
                "SELECT table_name FROM information_schema.tables \
                 WHERE table_schema = 'main' AND table_type = 'BASE TABLE' \
                 ORDER BY table_name",
            )
            .map_err(|e| format!("prepare list_tables: {e}"))?;

        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| format!("execute list_tables: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("collect list_tables: {e}"))?;

        Ok(rows)
    }
}

// ── helpers ─────────────────────────────────────────────────────────────

fn row_count(conn: &Connection, table: &str) -> Result<usize, String> {
    let sql = format!(r#"SELECT COUNT(*) FROM "{}""#, table);
    let count: usize = conn
        .query_row(&sql, [], |row| row.get(0))
        .map_err(|e| format!("count rows: {e}"))?;
    Ok(count)
}

/// Sanitise a user-provided string for use as a DuckDB identifier.
/// Replaces non-alphanumeric characters with underscores.
fn sanitise_table_name(name: &str) -> String {
    let sanitised: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if sanitised.is_empty() || sanitised.starts_with(|c: char| c.is_ascii_digit()) {
        format!("t_{sanitised}")
    } else {
        sanitised
    }
}

fn sanitise_column_name(name: &str) -> String {
    sanitise_table_name(name)
}

/// Convert a calamine Data cell to a string representation.
fn cell_to_string(cell: &calamine::Data) -> String {
    use calamine::Data;
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Float(f) => f.to_string(),
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        Data::DateTimeIso(dt) => dt.to_string(),
        Data::DurationIso(d) => d.to_string(),
        Data::Error(e) => format!("ERR:{e}"),
    }
}

/// Format a DuckDB value for JSON output.
fn format_duckdb_value(val: duckdb::types::Value) -> String {
    match val {
        duckdb::types::Value::Null => "NULL".to_string(),
        duckdb::types::Value::Boolean(b) => b.to_string(),
        duckdb::types::Value::TinyInt(i) => i.to_string(),
        duckdb::types::Value::SmallInt(i) => i.to_string(),
        duckdb::types::Value::Int(i) => i.to_string(),
        duckdb::types::Value::BigInt(i) => i.to_string(),
        duckdb::types::Value::Float(f) => f.to_string(),
        duckdb::types::Value::Double(f) => f.to_string(),
        duckdb::types::Value::Text(s) => s,
        // Fallback: use Debug
        other => format!("{other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;
    use std::io::Write;

    #[test]
    fn test_sanitise_table_name() {
        assert_eq!(sanitise_table_name("hello"), "hello");
        assert_eq!(sanitise_table_name("my table"), "my_table");
        assert_eq!(sanitise_table_name("123abc"), "t_123abc");
        assert_eq!(sanitise_table_name(""), "t_");
    }

    #[test]
    fn test_csv_import_and_query() {
        let store = DocumentStore::new().unwrap();

        // Write a temp CSV.
        let mut tmp = NamedTempFile::new().unwrap();
        writeln!(tmp, "name,age,city").unwrap();
        writeln!(tmp, "Alice,30,New York").unwrap();
        writeln!(tmp, "Bob,25,Los Angeles").unwrap();
        writeln!(tmp, "Charlie,35,Chicago").unwrap();

        let (table, count) = store
            .import_csv(tmp.path().to_str().unwrap(), "people")
            .unwrap();
        assert_eq!(table, "people");
        assert_eq!(count, 3);

        let rows = store.query("SELECT name, age FROM people ORDER BY age").unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["name"], "Bob");

        let cols = store.describe("people").unwrap();
        assert!(cols.iter().any(|(n, _)| n == "name"));
    }

    #[test]
    fn test_list_tables() {
        let store = DocumentStore::new().unwrap();
        assert!(store.list_tables().unwrap().is_empty());

        let mut tmp = NamedTempFile::new().unwrap();
        writeln!(tmp, "x").unwrap();
        writeln!(tmp, "1").unwrap();
        store.import_csv(tmp.path().to_str().unwrap(), "t1").unwrap();

        let tables = store.list_tables().unwrap();
        assert!(tables.contains(&"t1".to_string()));
    }

    #[test]
    fn test_unsupported_extension() {
        let store = DocumentStore::new().unwrap();
        let err = store
            .import_file("data.parquet", "t", None)
            .unwrap_err();
        assert!(err.contains("unsupported"));
    }
}
