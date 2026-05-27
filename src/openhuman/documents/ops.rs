//! Document operations — async wrapper around [`DocumentStore`] for use by
//! the RPC handler layer.
//!
//! Each public method delegates to the underlying `DocumentStore`, wrapping
//! synchronous DuckDB calls in `spawn_blocking` where appropriate.

use parking_lot::Mutex as SyncMutex;
use serde_json::Value;
use std::sync::Arc;
use std::sync::OnceLock;

use super::store::DocumentStore;

/// Process-global document store, initialised on first access.
static OPS: OnceLock<Arc<SyncMutex<DocumentStore>>> = OnceLock::new();

fn ensure_store() -> Result<Arc<SyncMutex<DocumentStore>>, String> {
    if let Some(store) = OPS.get() {
        return Ok(store.clone());
    }
    let store = Arc::new(SyncMutex::new(DocumentStore::new()?));
    let _ = OPS.set(store.clone());
    Ok(store)
}

/// Import a CSV or Excel file, returning (table_name, row_count).
pub async fn import_file(
    file_path: String,
    table_name: String,
    sheet_name: Option<String>,
) -> Result<(String, usize), String> {
    let store = ensure_store()?;
    let fp = file_path.clone();
    let tn = table_name.clone();
    let sn = sheet_name.clone();
    tokio::task::spawn_blocking(move || {
        let guard = store.lock();
        guard.import_file(&fp, &tn, sn.as_deref())
    })
    .await
    .map_err(|e| format!("blocking task failed: {e}"))?
}

/// Run arbitrary SQL against the document store.
pub async fn query(sql: String) -> Result<Vec<Value>, String> {
    let store = ensure_store()?;
    tokio::task::spawn_blocking(move || {
        let guard = store.lock();
        guard.query(&sql)
    })
    .await
    .map_err(|e| format!("blocking task failed: {e}"))?
}

/// Return column names and types for a table.
pub async fn describe(table_name: String) -> Result<Vec<(String, String)>, String> {
    let store = ensure_store()?;
    tokio::task::spawn_blocking(move || {
        let guard = store.lock();
        guard.describe(&table_name)
    })
    .await
    .map_err(|e| format!("blocking task failed: {e}"))?
}

/// List all imported tables.
pub async fn list_tables() -> Result<Vec<String>, String> {
    let store = ensure_store()?;
    tokio::task::spawn_blocking(move || {
        let guard = store.lock();
        guard.list_tables()
    })
    .await
    .map_err(|e| format!("blocking task failed: {e}"))?
}
