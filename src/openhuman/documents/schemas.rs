//! JSON-RPC surface for the documents domain. Exposes four methods:
//!
//! | Method | Description |
//! |---|---|
//! | `documents.import_file` | Import CSV / Excel into a SQLite table |
//! | `documents.query_table` | Run arbitrary SQL |
//! | `documents.describe_table` | Introspect table columns |
//! | `documents.list_tables` | List all imported tables |

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::core::all::{ControllerFuture, RegisteredController};
use crate::core::{ControllerSchema, FieldSchema, TypeSchema};

use super::ops;

pub fn all_controller_schemas() -> Vec<ControllerSchema> {
    vec![
        schemas("import_file"),
        schemas("query_table"),
        schemas("describe_table"),
        schemas("list_tables"),
    ]
}

pub fn all_registered_controllers() -> Vec<RegisteredController> {
    vec![
        RegisteredController {
            schema: schemas("import_file"),
            handler: handle_import_file,
        },
        RegisteredController {
            schema: schemas("query_table"),
            handler: handle_query_table,
        },
        RegisteredController {
            schema: schemas("describe_table"),
            handler: handle_describe_table,
        },
        RegisteredController {
            schema: schemas("list_tables"),
            handler: handle_list_tables,
        },
    ]
}

pub fn schemas(function: &str) -> ControllerSchema {
    match function {
        "import_file" => ControllerSchema {
            namespace: "documents",
            function: "import_file",
            description: "Import a CSV or Excel (.xlsx) file into the in-memory document store as a named table.",
            inputs: vec![
                required_string("file_path", "Absolute path to the CSV or .xlsx file."),
                required_string("table_name", "Name for the imported table."),
                FieldSchema {
                    name: "sheet_name",
                    ty: TypeSchema::Option(Box::new(TypeSchema::String)),
                    comment: "For .xlsx files: import only this sheet (default: all sheets).",
                    required: false,
                },
            ],
            outputs: vec![
                FieldSchema {
                    name: "table_name",
                    ty: TypeSchema::String,
                    comment: "The actual table name (may differ if sheet_name was used).",
                    required: true,
                },
                FieldSchema {
                    name: "row_count",
                    ty: TypeSchema::I64,
                    comment: "Number of rows imported.",
                    required: true,
                },
            ],
        },
        "query_table" => ControllerSchema {
            namespace: "documents",
            function: "query_table",
            description: "Run an arbitrary SQL SELECT query against the imported tables.",
            inputs: vec![required_string("sql", "SQL SELECT statement.")],
            outputs: vec![FieldSchema {
                name: "rows",
                ty: TypeSchema::Json,
                comment: "Array of row objects, each keyed by column name.",
                required: true,
            }],
        },
        "describe_table" => ControllerSchema {
            namespace: "documents",
            function: "describe_table",
            description: "Return column names and types for an imported table.",
            inputs: vec![required_string("table_name", "Name of the table to describe.")],
            outputs: vec![FieldSchema {
                name: "columns",
                ty: TypeSchema::Json,
                comment: "Array of {name, type} objects.",
                required: true,
            }],
        },
        "list_tables" => ControllerSchema {
            namespace: "documents",
            function: "list_tables",
            description: "List all tables currently in the document store.",
            inputs: vec![],
            outputs: vec![FieldSchema {
                name: "tables",
                ty: TypeSchema::Json,
                comment: "Array of table name strings.",
                required: true,
            }],
        },
        _ => ControllerSchema {
            namespace: "documents",
            function: "unknown",
            description: "Unknown documents controller function.",
            inputs: vec![],
            outputs: vec![FieldSchema {
                name: "error",
                ty: TypeSchema::String,
                comment: "Lookup error details.",
                required: true,
            }],
        },
    }
}

// ── Param structs ───────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct ImportFileParams {
    file_path: String,
    table_name: String,
    #[serde(default)]
    sheet_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct QueryTableParams {
    sql: String,
}

#[derive(Debug, Deserialize)]
struct DescribeTableParams {
    table_name: String,
}

// ── Handlers ────────────────────────────────────────────────────────────

fn handle_import_file(params: Map<String, Value>) -> ControllerFuture {
    Box::pin(async move {
        let p = parse::<ImportFileParams>(params)?;
        tracing::info!(
            file = %p.file_path,
            table = %p.table_name,
            sheet = ?p.sheet_name,
            "[rpc][documents] import_file"
        );
        let (table_name, row_count) = ops::import_file(p.file_path, p.table_name, p.sheet_name).await?;
        Ok(serde_json::json!({
            "table_name": table_name,
            "row_count": row_count,
        }))
    })
}

fn handle_query_table(params: Map<String, Value>) -> ControllerFuture {
    Box::pin(async move {
        let p = parse::<QueryTableParams>(params)?;
        tracing::debug!(sql = %p.sql, "[rpc][documents] query_table");
        let rows = ops::query(p.sql).await?;
        Ok(serde_json::json!({ "rows": rows }))
    })
}

fn handle_describe_table(params: Map<String, Value>) -> ControllerFuture {
    Box::pin(async move {
        let p = parse::<DescribeTableParams>(params)?;
        tracing::debug!(table = %p.table_name, "[rpc][documents] describe_table");
        let columns = ops::describe(p.table_name).await?;
        let json_cols: Vec<Value> = columns
            .into_iter()
            .map(|(name, col_type)| {
                serde_json::json!({ "name": name, "type": col_type })
            })
            .collect();
        Ok(serde_json::json!({ "columns": json_cols }))
    })
}

fn handle_list_tables(_params: Map<String, Value>) -> ControllerFuture {
    Box::pin(async move {
        tracing::debug!("[rpc][documents] list_tables");
        let tables = ops::list_tables().await?;
        Ok(serde_json::json!({ "tables": tables }))
    })
}

// ── Helpers ─────────────────────────────────────────────────────────────

fn parse<T: DeserializeOwned>(params: Map<String, Value>) -> Result<T, String> {
    serde_json::from_value(Value::Object(params)).map_err(|e| format!("invalid params: {e}"))
}

fn required_string(name: &'static str, comment: &'static str) -> FieldSchema {
    FieldSchema {
        name,
        ty: TypeSchema::String,
        comment,
        required: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_lists_match_lengths() {
        assert_eq!(
            all_controller_schemas().len(),
            all_registered_controllers().len()
        );
    }

    #[test]
    fn schemas_have_documents_namespace() {
        for schema in all_controller_schemas() {
            assert_eq!(schema.namespace, "documents", "function={}", schema.function);
        }
    }
}
