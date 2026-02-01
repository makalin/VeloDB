//! Magma storage engine: WAL + MemTable + SSTable.

mod memtable;
mod sstable;
mod wal;

pub use memtable::{new_shared_memtable, MemTable, SharedMemTable};
pub use sstable::SStable;
pub use wal::{Wal, WalRecord};

use crate::error::{Error, Result};
use bytes::Bytes;
use std::sync::Arc;
use tokio::sync::RwLock;

pub struct MagmaConfig {
    pub data_dir: std::path::PathBuf,
    pub wal_path: std::path::PathBuf,
    pub memtable_flush_threshold: usize,
}

impl Default for MagmaConfig {
    fn default() -> Self {
        Self {
            data_dir: std::path::PathBuf::from("/tmp/velo"),
            wal_path: std::path::PathBuf::from("/tmp/velo/wal"),
            memtable_flush_threshold: 10_000,
        }
    }
}

pub struct Magma {
    config: MagmaConfig,
    wal: RwLock<Wal>,
    memtable: SharedMemTable,
    sstables: RwLock<Vec<Arc<SStable>>>,
    next_sst_id: RwLock<u64>,
}

impl Magma {
    pub async fn open(config: MagmaConfig) -> Result<Self> {
        std::fs::create_dir_all(&config.data_dir).map_err(Error::Io)?;
        let wal_path = config.wal_path.clone();
        let wal = Wal::open(&wal_path).await?;
        let memtable = new_shared_memtable();
        // Replay WAL into memtable
        let records = Wal::replay_collect(&wal_path).await?;
        for rec in records {
            let mut mt = memtable.write().await;
            match rec.op {
                1 => mt.put(rec.key, rec.value),
                2 => mt.delete(rec.key),
                _ => {}
            }
        }
        let sstables = RwLock::new(Vec::new());
        let next_sst_id = RwLock::new(0);
        Ok(Self {
            config,
            wal: RwLock::new(wal),
            memtable,
            sstables,
            next_sst_id,
        })
    }

    pub async fn put(&self, key: impl AsRef<[u8]>, value: impl AsRef<[u8]>) -> Result<()> {
        let key = Bytes::copy_from_slice(key.as_ref());
        let value = Bytes::copy_from_slice(value.as_ref());
        let record = WalRecord::put(key.clone(), value.clone());
        self.wal.write().await.append(&record).await?;
        self.memtable.write().await.put(key, value);
        self.maybe_flush().await?;
        Ok(())
    }

    pub async fn delete(&self, key: impl AsRef<[u8]>) -> Result<()> {
        let key = Bytes::copy_from_slice(key.as_ref());
        let record = WalRecord::delete(key.clone());
        self.wal.write().await.append(&record).await?;
        self.memtable.write().await.delete(key);
        Ok(())
    }

    pub async fn get(&self, key: impl AsRef<[u8]>) -> Result<Option<Bytes>> {
        let key = key.as_ref();
        if let Some(opt) = self.memtable.read().await.get(key) {
            return Ok(opt);
        }
        let ssts = self.sstables.read().await;
        for sst in ssts.iter().rev() {
            let entries = sst.load_all().await?;
            for (k, v) in entries {
                if k.as_ref() == key {
                    return Ok(Some(v));
                }
                if k.as_ref() > key {
                    break;
                }
            }
        }
        Ok(None)
    }

    pub async fn scan_prefix(&self, prefix: impl AsRef<[u8]>) -> Result<Vec<(Bytes, Bytes)>> {
        let prefix = prefix.as_ref();
        let mut out = Vec::new();
        {
            let mt = self.memtable.read().await;
            for (k, v) in mt.iter() {
                if k.starts_with(prefix) {
                    if let Some(v) = v {
                        out.push((k, v));
                    }
                } else if k.as_ref() > prefix && !prefix.is_empty() {
                    break;
                }
            }
        }
        let ssts = self.sstables.read().await;
        for sst in ssts.iter() {
            let entries = sst.load_all().await?;
            for (k, v) in entries {
                if k.starts_with(prefix) {
                    if !out.iter().any(|(ek, _)| ek.as_ref() == k.as_ref()) {
                        out.push((k, v));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    async fn maybe_flush(&self) -> Result<()> {
        let len = self.memtable.read().await.len();
        if len < self.config.memtable_flush_threshold {
            return Ok(());
        }
        self.flush().await
    }

    pub async fn flush(&self) -> Result<()> {
        let mut mt = self.memtable.write().await;
        let entries: Vec<(Bytes, Option<Bytes>)> = mt.iter().collect();
        if entries.is_empty() {
            return Ok(());
        }
        let id = {
            let mut id = self.next_sst_id.write().await;
            *id += 1;
            *id
        };
        let path = self.config.data_dir.join(format!("{}.sst", id));
        let sst = SStable::create(&path, entries).await?;
        mt.clear();
        drop(mt);
        self.sstables.write().await.push(Arc::new(sst));
        Ok(())
    }
}
