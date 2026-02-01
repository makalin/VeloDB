//! Simple wire protocol: length-prefixed JSON messages.

use crate::engine::{Engine, QueryResult};
use crate::error::Result;
use bytes::{BufMut, BytesMut};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub fn dialect() -> sqlparser::dialect::GenericDialect {
    sqlparser::dialect::GenericDialect {}
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum Request {
    Query { sql: String },
    /// Direct key read — bypass SQL parsing. Returns one row as JSON bytes or null.
    FastRead { table: String, column: String, key: String },
    /// List table names (for CLI \dt).
    ListTables,
    /// Describe table columns (for CLI \d name).
    DescribeTable { name: String },
    Ping,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum Response {
    Result(QueryResult),
    /// For FastRead: optional base64-encoded row value, or null.
    FastReadRow(Option<String>),
    TableList(Vec<String>),
    /// (column_name, data_type) for DescribeTable.
    TableColumns(Vec<(String, String)>),
    Pong,
    Error { message: String },
}

const MAX_MESSAGE_LEN: usize = 16 * 1024 * 1024; // 16 MiB

pub struct Handler {
    engine: Arc<Engine>,
}

impl Handler {
    pub fn new(engine: Arc<Engine>) -> Self {
        Self { engine }
    }

    pub async fn handle(&self, mut stream: TcpStream) -> Result<()> {
        loop {
            let len = match stream.read_u32().await {
                Ok(n) => n as usize,
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(e.into()),
            };
            if len > MAX_MESSAGE_LEN {
                let _ = send_response(&mut stream, &Response::Error { message: "Message too long".into() }).await;
                continue;
            }
            let mut buf = vec![0u8; len];
            stream.read_exact(&mut buf).await?;
            let req: Request = serde_json::from_slice(&buf).map_err(|e| crate::error::Error::Protocol(e.to_string()))?;
            let resp = self.dispatch(req).await;
            send_response(&mut stream, &resp).await?;
        }
        Ok(())
    }

    async fn dispatch(&self, req: Request) -> Response {
        match req {
            Request::Query { sql } => match self.engine.execute(&sql).await {
                Ok(r) => Response::Result(r),
                Err(e) => Response::Error { message: e.to_string() },
            },
            Request::FastRead { table, key, .. } => match self.engine.fast_read(&table, key.as_bytes()).await {
                Ok(Some(v)) => Response::FastReadRow(Some(base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &v))),
                Ok(None) => Response::FastReadRow(None),
                Err(e) => Response::Error { message: e.to_string() },
            },
            Request::ListTables => Response::TableList(self.engine.catalog.list_tables().await),
            Request::DescribeTable { name } => match self.engine.catalog.get_table(&name).await {
                Ok(t) => Response::TableColumns(t.columns.iter().map(|c| (c.name.clone(), c.data_type.clone())).collect()),
                Err(e) => Response::Error { message: e.to_string() },
            },
            Request::Ping => Response::Pong,
        }
    }
}

async fn send_response(stream: &mut TcpStream, resp: &Response) -> Result<()> {
    let body = serde_json::to_vec(resp).map_err(|e| crate::error::Error::Protocol(e.to_string()))?;
    let mut buf = BytesMut::new();
    buf.put_u32(body.len() as u32);
    buf.extend_from_slice(&body);
    stream.write_all(&buf).await?;
    stream.flush().await?;
    Ok(())
}

/// Client-side: send request and read response.
pub async fn send_request(stream: &mut TcpStream, req: &Request) -> Result<Response> {
    let body = serde_json::to_vec(req).map_err(|e| crate::error::Error::Protocol(e.to_string()))?;
    let mut buf = BytesMut::new();
    buf.put_u32(body.len() as u32);
    buf.extend_from_slice(&body);
    stream.write_all(&buf).await?;
    stream.flush().await?;
    let len = stream.read_u32().await? as usize;
    if len > MAX_MESSAGE_LEN {
        return Err(crate::error::Error::Protocol("Response too long".into()));
    }
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).await?;
    let resp: Response = serde_json::from_slice(&buf).map_err(|e| crate::error::Error::Protocol(e.to_string()))?;
    Ok(resp)
}
