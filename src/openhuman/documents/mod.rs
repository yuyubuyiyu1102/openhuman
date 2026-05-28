//! Documents domain — SQLite-backed CSV and Excel import, ad-hoc SQL querying,
//! and table introspection. Provides an in-memory analytical store for data
//! files dropped in by the user.
//!
//! ## Controllers
//!
//! | RPC method | Description |
//! |---|---|
//! | `openhuman.documents_import_file` | Import a CSV or Excel (.xlsx) file into a named table |
//! | `openhuman.documents_query_table` | Run arbitrary SQL against an imported table |
//! | `openhuman.documents_describe_table` | Return column names and types for a table |
//! | `openhuman.documents_list_tables` | List all currently imported table names |

pub mod ops;
pub mod schemas;
pub mod store;

pub use schemas::{
    all_controller_schemas as all_documents_controller_schemas,
    all_registered_controllers as all_documents_registered_controllers,
};
