//! Write-Ahead Log — Direct I/O style append-only log.

use crate::error::{Error, Result};
use bytes::{Buf, BufMut, Bytes, BytesMut};
use std::path::Path;
use tokio::fs::OpenOptions;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

const WAL_HEADER: u32 = 0x56454C4F; // "VELO"

/// A single WAL record: 4-byte length (u32 LE) + payload.
#[derive(Clone, Debug)]
pub struct WalRecord {
    pub op: u8,
    pub key: Bytes,
    pub value: Bytes,
}

impl WalRecord {
    pub fn put(key: impl Into<Bytes>, value: impl Into<Bytes>) -> Self {
        Self {
            op: 1,
            key: key.into(),
            value: value.into(),
        }
    }

    pub fn delete(key: impl Into<Bytes>) -> Self {
        Self {
            op: 2,
            key: key.into(),
            value: Bytes::new(),
        }
    }

    pub fn encode(&self) -> Bytes {
        let mut buf = BytesMut::new();
        buf.put_u8(self.op);
        buf.put_u32(self.key.len() as u32);
        buf.put(self.key.as_ref());
        buf.put_u32(self.value.len() as u32);
        buf.put(self.value.as_ref());
        buf.freeze()
    }

    pub fn decode(mut data: &[u8]) -> Result<Self> {
        if data.len() < 9 {
            return Err(Error::Storage("WAL record too short".into()));
        }
        let op = data.get_u8();
        let klen = data.get_u32() as usize;
        if data.len() < klen {
            return Err(Error::Storage("WAL key length overflow".into()));
        }
        let key = data.copy_to_bytes(klen);
        if data.len() < 4 {
            return Err(Error::Storage("WAL value length missing".into()));
        }
        let vlen = data.get_u32() as usize;
        let value = if data.len() >= vlen {
            data.copy_to_bytes(vlen)
        } else {
            Bytes::new()
        };
        Ok(Self { op, key, value })
    }
}

/// WAL file handle: append-only, sequential read for recovery.
pub struct Wal {
    #[allow(dead_code)]
    path: std::path::PathBuf,
    file: tokio::fs::File,
    written: u64,
}

impl Wal {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(&path)
            .await?;
        let mut written = 0u64;
        let meta = file.metadata().await?;
        if meta.len() >= 4 {
            let mut header = [0u8; 4];
            file.seek(std::io::SeekFrom::Start(0)).await?;
            file.read_exact(&mut header).await?;
            if u32::from_le_bytes(header) == WAL_HEADER {
                written = 4;
                let mut buf = vec![0u8; (meta.len() - 4) as usize];
                file.read_exact(&mut buf).await?;
                written = meta.len();
                file.seek(std::io::SeekFrom::End(0)).await?;
            }
        } else if meta.len() == 0 {
            file.write_all(&WAL_HEADER.to_le_bytes()).await?;
            written = 4;
        }
        Ok(Self { path, file, written })
    }

    /// Append a record: 4-byte length (LE) + payload.
    pub async fn append(&mut self, record: &WalRecord) -> Result<()> {
        let payload = record.encode();
        let len = payload.len() as u32;
        self.file.write_all(&len.to_le_bytes()).await?;
        self.file.write_all(&payload).await?;
        self.file.flush().await?;
        self.written += 4 + len as u64;
        Ok(())
    }

    /// Replay all records and collect into a Vec.
    pub async fn replay_collect(path: impl AsRef<Path>) -> Result<Vec<WalRecord>> {
        let path = path.as_ref();
        if !path.exists() {
            return Ok(vec![]);
        }
        let mut file = tokio::fs::File::open(path).await?;
        let mut header = [0u8; 4];
        file.read_exact(&mut header).await?;
        if u32::from_le_bytes(header) != WAL_HEADER {
            return Err(Error::Storage("Invalid WAL header".into()));
        }
        let mut out = Vec::new();
        loop {
            let mut len_buf = [0u8; 4];
            if file.read_exact(&mut len_buf).await.is_err() {
                break;
            }
            let len = u32::from_le_bytes(len_buf) as usize;
            let mut buf = vec![0u8; len];
            file.read_exact(&mut buf).await?;
            let record = WalRecord::decode(&buf)?;
            out.push(record);
        }
        Ok(out)
    }
}
