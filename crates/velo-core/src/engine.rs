//! Query engine: parse SQL and execute against Magma + catalog.

use crate::catalog::{Catalog, TableSchema};
use crate::error::{Error, Result};
use crate::magma::Magma;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use sqlparser::ast::{BinaryOperator, Expr, OrderByExpr, Statement, Value};
use sqlparser::parser::Parser;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

fn table_key(table_id: uuid::Uuid, row_key: &[u8]) -> Vec<u8> {
    let mut k = table_id.as_bytes().to_vec();
    k.extend_from_slice(row_key);
    k
}

fn table_prefix(table_id: uuid::Uuid) -> Vec<u8> {
    table_id.as_bytes().to_vec()
}

pub struct Engine {
    pub catalog: Arc<Catalog>,
    pub magma: Arc<Magma>,
    /// If set, catalog is persisted here after CREATE TABLE.
    pub catalog_path: Option<PathBuf>,
}

impl Engine {
    pub fn new(catalog: Arc<Catalog>, magma: Arc<Magma>) -> Self {
        Self { catalog, magma, catalog_path: None }
    }

    pub fn with_catalog_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.catalog_path = Some(path.into());
        self
    }

    /// Scan all rows for a table (key prefix = table id).
    pub async fn scan_table_rows(&self, table: &TableSchema) -> Result<Vec<Vec<String>>> {
        let prefix = table_prefix(table.id);
        let entries = self.magma.scan_prefix(prefix).await?;
        let mut rows = Vec::new();
        for (_k, v) in entries {
            let values: Vec<String> = serde_json::from_str(std::str::from_utf8(&v).unwrap_or("[]")).unwrap_or_default();
            rows.push(values);
        }
        Ok(rows)
    }

    /// Direct key read: get one row by primary key (or first column). Bypasses SQL parsing.
    pub async fn fast_read(&self, table_name: &str, key: &[u8]) -> Result<Option<Bytes>> {
        let table = self.catalog.get_table(table_name).await?;
        let k = table_key(table.id, key);
        self.magma.get(k).await
    }

    pub async fn execute(&self, sql: &str) -> Result<QueryResult> {
        let stmts = Parser::parse_sql(&crate::protocol::dialect(), sql).map_err(|e| Error::Parse(e.to_string()))?;
        if stmts.is_empty() {
            return Ok(QueryResult {
                columns: vec![],
                rows: vec![],
            });
        }
        let stmt = stmts.into_iter().next().unwrap();
        match stmt {
            Statement::CreateTable { name, columns, .. } => {
                let table_name = name.to_string();
                let cols: Vec<_> = columns
                    .iter()
                    .map(|c| crate::catalog::ColumnDef {
                        name: c.name.to_string(),
                        data_type: format!("{:?}", c.data_type),
                    })
                    .collect();
                let pk = columns.iter().find(|c| c.options.iter().any(|o| matches!(o.option, sqlparser::ast::ColumnOption::Unique { is_primary: true, .. }))).map(|c| c.name.to_string());
                self.catalog.create_table(table_name, cols, pk).await?;
                if let Some(ref p) = self.catalog_path {
                    let _ = self.catalog.save(p).await;
                }
                Ok(QueryResult {
                    columns: vec!["CREATE TABLE".into()],
                    rows: vec![vec!["OK".into()]],
                })
            }
            Statement::Insert { table_name, source, .. } => {
                let table = self.catalog.get_table(&table_name.to_string()).await?;
                let source_query = source.as_ref().ok_or_else(|| Error::Execution("INSERT must have VALUES".into()))?;
                let rows = match source_query.body.as_ref() {
                    sqlparser::ast::SetExpr::Values(v) => &v.rows,
                    _ => return Err(Error::Execution("INSERT must use VALUES".into())),
                };
                for row in rows.iter() {
                    let values: Vec<String> = row.iter().map(|e| expr_to_string(e)).collect();
                    let row_key = values.get(0).cloned().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                    let key = table_key(table.id, row_key.as_bytes());
                    let val = serde_json::to_string(&values).map_err(|e| Error::Execution(e.to_string()))?;
                    self.magma.put(key, val).await?;
                }
                Ok(QueryResult {
                    columns: vec!["INSERT".into()],
                    rows: vec![vec!["OK".into()]],
                })
            }
            Statement::Query(q) => {
                let (table_name, _columns, selection, limit, order_by) = match &*q.body {
                    sqlparser::ast::SetExpr::Select(s) => {
                        let from = s.from.first().ok_or_else(|| Error::Execution("SELECT must have FROM".into()))?;
                        let table_name = match &from.relation {
                            sqlparser::ast::TableFactor::Table { name, .. } => name.to_string(),
                            _ => return Err(Error::Execution("FROM must be a table".into())),
                        };
                        let cols: Vec<String> = s.projection.iter().map(|e| e.to_string()).collect();
                        (table_name, cols, s.selection.clone(), q.limit.clone(), q.order_by.clone())
                    }
                    _ => return Err(Error::Execution("Expected SELECT".into())),
                };
                let table = self.catalog.get_table(&table_name).await?;
                let mut rows = self.scan_table_rows(&table).await?;
                if let Some(ref pred) = selection {
                    rows = filter_rows(&table, &rows, pred);
                }
                if !order_by.is_empty() {
                    rows = sort_rows(&table, rows, &order_by);
                }
                if let Some(ref limit_expr) = limit {
                    if let Some(n) = parse_limit_usize(limit_expr) {
                        rows.truncate(n);
                    }
                }
                let columns = if table.columns.is_empty() { (0..rows.first().map(|r| r.len()).unwrap_or(0)).map(|i| format!("col_{}", i)).collect() } else { table.columns.iter().map(|c| c.name.clone()).collect() };
                Ok(QueryResult { columns, rows })
            }
            Statement::Delete { from, selection, .. } => {
                let table_name = match from {
                    sqlparser::ast::FromTable::WithFromKeyword(ref t) | sqlparser::ast::FromTable::WithoutKeyword(ref t) => {
                        let first = t.first().ok_or_else(|| Error::Execution("DELETE FROM table required".into()))?;
                        match &first.relation {
                            sqlparser::ast::TableFactor::Table { name, .. } => name.to_string(),
                            _ => return Err(Error::Execution("DELETE FROM must be a table".into())),
                        }
                    }
                };
                let table = self.catalog.get_table(&table_name).await?;
                let mut rows = self.scan_table_rows(&table).await?;
                let to_delete = if let Some(ref pred) = selection {
                    filter_rows(&table, &rows, pred)
                } else {
                    rows.clone()
                };
                let pk_idx = table.primary_key.as_ref().and_then(|pk| table.column_index(pk)).unwrap_or(0);
                for row in &to_delete {
                    if let Some(k) = row.get(pk_idx) {
                        let key = table_key(table.id, k.as_bytes());
                        self.magma.delete(key).await?;
                    }
                }
                Ok(QueryResult {
                    columns: vec!["DELETE".into()],
                    rows: vec![vec![format!("{}", to_delete.len())]],
                })
            }
            Statement::Update { table, assignments, selection, .. } => {
                let table_name = match &table.relation {
                    sqlparser::ast::TableFactor::Table { name, .. } => name.to_string(),
                    _ => return Err(Error::Execution("UPDATE must target a table".into())),
                };
                let schema = self.catalog.get_table(&table_name).await?;
                let rows = self.scan_table_rows(&schema).await?;
                let to_update = if let Some(ref pred) = selection {
                    filter_rows(&schema, &rows, pred)
                } else {
                    rows.clone()
                };
                let pk_idx = schema.primary_key.as_ref().and_then(|pk| schema.column_index(pk)).unwrap_or(0);
                let col_names: Vec<String> = assignments.iter().map(|a| a.id.last().map(|i| i.value.clone()).unwrap_or_default()).collect();
                let col_idxs: Vec<usize> = col_names.iter().filter_map(|n| schema.column_index(n)).collect();
                if col_idxs.len() != assignments.len() {
                    return Err(Error::Execution("UPDATE: unknown column".into()));
                }
                for row in &to_update {
                    if let Some(pk_val) = row.get(pk_idx) {
                        let mut new_row = row.clone();
                        for (i, idx) in col_idxs.iter().enumerate() {
                            let val = expr_to_string(&assignments[i].value);
                            if *idx < new_row.len() {
                                new_row[*idx] = val;
                            }
                        }
                        let key = table_key(schema.id, pk_val.as_bytes());
                        let val = serde_json::to_string(&new_row).map_err(|e| Error::Execution(e.to_string()))?;
                        self.magma.put(key, val).await?;
                    }
                }
                Ok(QueryResult {
                    columns: vec!["UPDATE".into()],
                    rows: vec![vec![format!("{}", to_update.len())]],
                })
            }
            _ => Err(Error::Execution(format!("Unsupported statement: {:?}", stmt))),
        }
    }
}

fn expr_to_string(e: &Expr) -> String {
    match e {
        Expr::Value(v) => value_to_string(v),
        _ => e.to_string(),
    }
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::Number(n, _) => n.clone(),
        Value::SingleQuotedString(s) => s.clone(),
        Value::DoubleQuotedString(s) => s.clone(),
        Value::Boolean(b) => b.to_string(),
        Value::Null => "NULL".into(),
        _ => v.to_string(),
    }
}

/// Filter rows by WHERE expression (simple col = value).
fn filter_rows(table: &TableSchema, rows: &[Vec<String>], pred: &Expr) -> Vec<Vec<String>> {
    let (col_name, want) = match pred {
        Expr::BinaryOp { left, op: BinaryOperator::Eq, right } => {
            let col = match left.as_ref() {
                Expr::Identifier(id) => id.value.clone(),
                Expr::CompoundIdentifier(ids) => ids.last().map(|i| i.value.clone()).unwrap_or_default(),
                _ => return rows.to_vec(),
            };
            let val = match right.as_ref() {
                Expr::Value(v) => value_to_string(v),
                _ => return rows.to_vec(),
            };
            (col, val)
        }
        _ => return rows.to_vec(),
    };
    let idx = table.column_index(&col_name).unwrap_or(0);
    rows.iter().filter(|r| r.get(idx).map(|s| s.as_str()) == Some(want.as_str())).cloned().collect()
}

/// Sort rows by ORDER BY (column name, ASC/DESC).
fn sort_rows(table: &TableSchema, mut rows: Vec<Vec<String>>, order_by: &[OrderByExpr]) -> Vec<Vec<String>> {
    if order_by.is_empty() {
        return rows;
    }
    let mut indices: Vec<(usize, bool)> = Vec::new();
    for ob in order_by {
        let col = match &ob.expr {
            Expr::Identifier(id) => id.value.clone(),
            Expr::CompoundIdentifier(ids) => ids.last().map(|i| i.value.clone()).unwrap_or_default(),
            _ => continue,
        };
        let idx = table.column_index(&col).unwrap_or(0);
        let asc_order = ob.asc.unwrap_or(true); // true = ASC, false = DESC
        indices.push((idx, asc_order));
    }
    if indices.is_empty() {
        return rows;
    }
    rows.sort_by(|a, b| {
        for &(idx, asc_order) in &indices {
            let av = a.get(idx).map(|s| s.as_str()).unwrap_or("");
            let bv = b.get(idx).map(|s| s.as_str()).unwrap_or("");
            let cmp = av.cmp(bv);
            if cmp != std::cmp::Ordering::Equal {
                return if asc_order { cmp } else { cmp.reverse() };
            }
        }
        std::cmp::Ordering::Equal
    });
    rows
}

fn parse_limit_usize(e: &Expr) -> Option<usize> {
    match e {
        Expr::Value(Value::Number(n, _)) => n.parse().ok(),
        _ => None,
    }
}
