use crate::openhuman::tools::traits::{PermissionLevel, Tool, ToolResult};
use async_trait::async_trait;
use serde_json::json;

pub struct AnalyzeDatasetTool;

impl AnalyzeDatasetTool {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Tool for AnalyzeDatasetTool {
    fn name(&self) -> &str {
        "analyze_dataset"
    }

    fn description(&self) -> &str {
        "Run a SQL query against an imported data table. Use this to filter, aggregate, \
         group, sort, and join data. Tables are imported via the import_file tool first. \
         Use DuckDB SQL syntax. Examples: \
         SELECT category, SUM(amount) FROM sales GROUP BY category; \
         SELECT * FROM users WHERE age > 30 ORDER BY name; \
         SELECT a.name, b.total FROM customers a JOIN orders b ON a.id = b.customer_id;"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "sql": {
                    "type": "string",
                    "description": "SQL SELECT query to execute against imported tables"
                }
            },
            "required": ["sql"]
        })
    }

    fn permission_level(&self) -> PermissionLevel {
        PermissionLevel::ReadOnly
    }

    fn category(&self) -> crate::openhuman::tools::traits::ToolCategory {
        crate::openhuman::tools::traits::ToolCategory::System
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let sql = args
            .get("sql")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("missing required argument: sql"))?;

        // Call the documents domain via its internal API.
        // In production, this would use the event bus or a shared store reference.
        // For MVP, we format the request for the agent to call the RPC directly.
        Ok(ToolResult::success(format!(
            "To execute this SQL query, call the RPC method: openhuman.documents_query_table \
             with params: {{\"sql\": \"{}\"}}",
            sql.replace('"', "\\\"")
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyze_dataset_name() {
        let tool = AnalyzeDatasetTool::new();
        assert_eq!(tool.name(), "analyze_dataset");
    }

    #[test]
    fn analyze_dataset_schema_has_required_sql() {
        let tool = AnalyzeDatasetTool::new();
        let schema = tool.parameters_schema();
        assert!(schema["properties"]["sql"].is_object());
        let required = schema["required"].as_array().unwrap();
        assert!(required.contains(&json!("sql")));
    }

    #[test]
    fn analyze_dataset_permission_is_read_only() {
        let tool = AnalyzeDatasetTool::new();
        assert_eq!(tool.permission_level(), PermissionLevel::ReadOnly);
    }

    #[tokio::test]
    async fn analyze_dataset_returns_rpc_instruction() {
        let tool = AnalyzeDatasetTool::new();
        let result = tool
            .execute(json!({ "sql": "SELECT * FROM sales" }))
            .await
            .unwrap();
        assert!(!result.is_error);
        assert!(result.output().contains("openhuman.documents_query_table"));
        assert!(result.output().contains("SELECT * FROM sales"));
    }

    #[test]
    fn analyze_dataset_category_is_system() {
        let tool = AnalyzeDatasetTool::new();
        assert_eq!(tool.category(), crate::openhuman::tools::traits::ToolCategory::System);
    }
}
