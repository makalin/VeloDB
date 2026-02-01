//! Catalog: table schemas and metadata.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use tokio::sync::RwLock;
use uuid::Uuid;

pub type TableId = Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ColumnDef {
    pub name: String,
    pub data_type: String, // "INT", "TEXT", "UUID", "VECTOR(n)", etc.
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TableSchema {
    pub id: TableId,
    pub name: String,
    pub columns: Vec<ColumnDef>,
    pub primary_key: Option<String>,
}

impl TableSchema {
    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.name.eq_ignore_ascii_case(name))
    }
}

pub struct Catalog {
    tables: RwLock<HashMap<String, TableSchema>>,
    name_to_id: RwLock<HashMap<String, TableId>>,
}

impl Catalog {
    pub fn new() -> Self {
        Self {
            tables: RwLock::new(HashMap::new()),
            name_to_id: RwLock::new(HashMap::new()),
        }
    }

    pub async fn create_table(&self, name: String, columns: Vec<ColumnDef>, primary_key: Option<String>) -> Result<TableSchema> {
        let name_lower = name.to_lowercase();
        if self.tables.read().await.contains_key(&name_lower) {
            return Err(Error::TableExists(name));
        }
        let id = Uuid::new_v4();
        let schema = TableSchema {
            id,
            name: name.clone(),
            columns,
            primary_key,
        };
        self.tables.write().await.insert(name_lower.clone(), schema.clone());
        self.name_to_id.write().await.insert(name_lower, id);
        Ok(schema)
    }

    pub async fn get_table(&self, name: &str) -> Result<TableSchema> {
        let name_lower = name.to_lowercase();
        self.tables
            .read()
            .await
            .get(&name_lower)
            .cloned()
            .ok_or_else(|| Error::TableNotFound(name.to_string()))
    }

    pub async fn table_exists(&self, name: &str) -> bool {
        self.tables.read().await.contains_key(&name.to_lowercase())
    }

    pub async fn list_tables(&self) -> Vec<String> {
        self.tables.read().await.keys().cloned().collect()
    }

    /// Persist catalog to JSON file (call after create_table).
    pub async fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let tables: HashMap<String, TableSchema> = self.tables.read().await.clone();
        let json = serde_json::to_string_pretty(&tables).map_err(|e| Error::Catalog(e.to_string()))?;
        tokio::fs::write(path.as_ref(), json).await?;
        Ok(())
    }

    /// Load catalog from JSON file (creates empty catalog if file missing).
    pub async fn load(path: impl AsRef<Path>) -> Result<Self> {
        let cat = Self::new();
        let path = path.as_ref();
        if !path.exists() {
            return Ok(cat);
        }
        let data = tokio::fs::read_to_string(path).await?;
        let tables: HashMap<String, TableSchema> = serde_json::from_str(&data).map_err(|e| Error::Catalog(e.to_string()))?;
        let name_to_id: HashMap<String, TableId> = tables.iter().map(|(k, v)| (k.clone(), v.id)).collect();
        *cat.tables.write().await = tables;
        *cat.name_to_id.write().await = name_to_id;
        Ok(cat)
    }
}

impl Default for Catalog {
    fn default() -> Self {
        Self::new()
    }
}
