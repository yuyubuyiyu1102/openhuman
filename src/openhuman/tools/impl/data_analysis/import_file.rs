use crate::openhuman::tools::traits::{PermissionLevel, Tool, ToolResult};
use async_trait::async_trait;
use serde_json::json;

pub struct ImportFileTool;

impl ImportFileTool {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Tool for ImportFileTool {
    fn name(&self) -> &str {
        "import_file"
    }

    fn description(&self) -> &str {
        "Import a CSV or Excel file so it can be queried with SQL. \
         Returns the table name and row count."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "file_path": {
                    "type": "string",
                    "description": "Absolute path to the .csv or .xlsx file"
                },
                "table_name": {
                    "type": "string",
                    "description": "Name for the imported table (used in SQL queries)"
                }
            },
            "required": ["file_path", "table_name"]
        })
    }

    fn permission_level(&self) -> PermissionLevel {
        PermissionLevel::ReadOnly
    }

    fn category(&self) -> crate::openhuman::tools::traits::ToolCategory {
        crate::openhuman::tools::traits::ToolCategory::System
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let file_path = args
            .get("file_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("missing required argument: file_path"))?;
        let table_name = args
            .get("table_name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("missing required argument: table_name"))?;

        Ok(ToolResult::success(format!(
            "Import file by calling RPC: openhuman.documents_import_file with params: \
             {{\"file_path\": \"{}\", \"table_name\": \"{}\"}}",
            file_path.replace('"', "\\\""),
            table_name.replace('"', "\\\"")
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_file_name() {
        let tool = ImportFileTool::new();
        assert_eq!(tool.name(), "import_file");
    }

    #[test]
    fn import_file_schema_has_required_fields() {
        let tool = ImportFileTool::new();
        let schema = tool.parameters_schema();
        assert!(schema["properties"]["file_path"].is_object());
        assert!(schema["properties"]["table_name"].is_object());
        let required = schema["required"].as_array().unwrap();
        assert!(required.contains(&json!("file_path")));
        assert!(required.contains(&json!("table_name")));
    }

    #[test]
    fn import_file_permission_is_read_only() {
        let tool = ImportFileTool::new();
        assert_eq!(tool.permission_level(), PermissionLevel::ReadOnly);
    }

    #[tokio::test]
    async fn import_file_returns_rpc_instruction() {
        let tool = ImportFileTool::new();
        let result = tool
            .execute(json!({
                "file_path": "/path/to/data.csv",
                "table_name": "my_data"
            }))
            .await
            .unwrap();
        assert!(!result.is_error);
        assert!(result.output().contains("openhuman.documents_import_file"));
        assert!(result.output().contains("/path/to/data.csv"));
        assert!(result.output().contains("my_data"));
    }

    #[test]
    fn import_file_category_is_system() {
        let tool = ImportFileTool::new();
        assert_eq!(tool.category(), crate::openhuman::tools::traits::ToolCategory::System);
    }
}
