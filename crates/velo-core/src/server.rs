//! Velo server: accept TCP connections and run protocol handler.

use crate::engine::Engine;
use crate::error::Result;
use crate::magma::{Magma, MagmaConfig};
use crate::protocol::Handler;
use crate::catalog::Catalog;
use std::path::Path;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::info;

pub struct VeloServer {
    listener: TcpListener,
    handler: Handler,
}

impl VeloServer {
    pub async fn bind(addr: &str, data_dir: impl AsRef<Path>) -> Result<Self> {
        let data_dir = data_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&data_dir).map_err(crate::error::Error::Io)?;
        let wal_path = data_dir.join("wal");
        let config = MagmaConfig {
            data_dir: data_dir.clone(),
            wal_path: wal_path.clone(),
            memtable_flush_threshold: 10_000,
        };
        let magma = Arc::new(Magma::open(config).await?);
        let catalog_path = data_dir.join("catalog.json");
        let catalog = Arc::new(Catalog::load(&catalog_path).await?);
        let engine = Arc::new(Engine::new(catalog, magma).with_catalog_path(&catalog_path));
        let handler = Handler::new(engine);
        let listener = TcpListener::bind(addr).await?;
        info!("Velo server listening on {}", addr);
        Ok(Self { listener, handler })
    }

    pub async fn run(self) -> Result<()> {
        let handler = Arc::new(self.handler);
        loop {
            let (stream, addr) = self.listener.accept().await?;
            let h = handler.clone();
            tokio::spawn(async move {
                if let Err(e) = h.handle(stream).await {
                    tracing::warn!("client {} error: {}", addr, e);
                }
            });
        }
    }
}
