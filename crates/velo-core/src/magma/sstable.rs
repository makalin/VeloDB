//! SSTable — sorted, compressed on-disk table (Zstd blocks).

use crate::error::{Error, Result};
use bytes::{BufMut, Bytes, BytesMut};
use std::path::Path;
use std::sync::Arc;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

const MAGIC: u32 = 0x53535431; // "SST1"
const BLOCK_SIZE: usize = 65536;

/// Single SSTable file: magic (4) + blocks (each: 4-byte compressed len + zstd payload).
/// Each block contains many key-value pairs: 4+klen + 4+vlen + key + value, repeated.
pub struct SStable {
    #[allow(dead_code)]
    path: std::path::PathBuf,
    file: Arc<tokio::sync::RwLock<File>>,
}

impl SStable {
    pub async fn create(path: impl AsRef<Path>, mut entries: Vec<(Bytes, Option<Bytes>)>) -> Result<Self> {
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let path = path.as_ref().to_path_buf();
        let file = tokio::fs::File::create(&path).await?;
        let file = tokio::sync::RwLock::new(file);
        {
            let mut guard = file.write().await;
            guard.write_all(&MAGIC.to_le_bytes()).await?;
            let mut block = BytesMut::new();
            for (key, value) in entries {
                if value.is_none() {
                    continue;
                }
                let value = value.unwrap();
                block.put_u32(key.len() as u32);
                block.put_u32(value.len() as u32);
                block.put(key.as_ref());
                block.put(value.as_ref());
                if block.len() >= BLOCK_SIZE {
                    let compressed = zstd::encode_all(std::io::Cursor::new(block.as_ref()), 3).map_err(|e| Error::Storage(e.to_string()))?;
                    guard.write_all(&(compressed.len() as u32).to_le_bytes()).await?;
                    guard.write_all(&compressed).await?;
                    block.clear();
                }
            }
            if !block.is_empty() {
                let compressed = zstd::encode_all(std::io::Cursor::new(block.as_ref()), 3).map_err(|e| Error::Storage(e.to_string()))?;
                guard.write_all(&(compressed.len() as u32).to_le_bytes()).await?;
                guard.write_all(&compressed).await?;
            }
            guard.flush().await?;
        }
        let file = File::open(&path).await?;
        Ok(Self {
            path,
            file: Arc::new(tokio::sync::RwLock::new(file)),
        })
    }

    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path).await?;
        let mut f = file;
        let mut magic = [0u8; 4];
        f.read_exact(&mut magic).await?;
        if u32::from_le_bytes(magic) != MAGIC {
            return Err(Error::Storage("Invalid SSTable magic".into()));
        }
        Ok(Self {
            path,
            file: Arc::new(tokio::sync::RwLock::new(f)),
        })
    }
}

impl SStable {
    /// Load all entries into memory (for merging with memtable).
    pub async fn load_all(&self) -> Result<Vec<(Bytes, Bytes)>> {
        let mut file = self.file.write().await;
        file.seek(std::io::SeekFrom::Start(4)).await?;
        let mut out = Vec::new();
        loop {
            let mut len_buf = [0u8; 4];
            if file.read(&mut len_buf).await? < 4 {
                break;
            }
            let block_len = u32::from_le_bytes(len_buf) as usize;
            let mut compressed = vec![0u8; block_len];
            file.read_exact(&mut compressed).await?;
            let block = zstd::decode_all(compressed.as_slice()).map_err(|e| Error::Storage(e.to_string()))?;
            let mut offset = 0;
            while offset + 8 <= block.len() {
                let klen = u32::from_le_bytes(block[offset..offset + 4].try_into().unwrap()) as usize;
                offset += 4;
                let vlen = u32::from_le_bytes(block[offset..offset + 4].try_into().unwrap()) as usize;
                offset += 4;
                if offset + klen + vlen > block.len() {
                    break;
                }
                let key = Bytes::copy_from_slice(&block[offset..offset + klen]);
                offset += klen;
                let value = Bytes::copy_from_slice(&block[offset..offset + vlen]);
                offset += vlen;
                out.push((key, value));
            }
        }
        Ok(out)
    }
}
