//! MemTable — in-memory mutable table (BTreeMap for ordered iteration).

use bytes::Bytes;
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::RwLock;

/// In-memory key-value store with ordered iteration.
/// Keys are compared lexicographically; supports range scans.
#[derive(Default)]
pub struct MemTable {
    map: BTreeMap<Bytes, Option<Bytes>>, // None = tombstone (delete)
}

impl MemTable {
    pub fn new() -> Self {
        Self {
            map: BTreeMap::new(),
        }
    }

    pub fn put(&mut self, key: Bytes, value: Bytes) {
        self.map.insert(key, Some(value));
    }

    pub fn delete(&mut self, key: Bytes) {
        self.map.insert(key, None);
    }

    pub fn get(&self, key: &[u8]) -> Option<Option<Bytes>> {
        self.map.get(key).cloned()
    }

    pub fn iter(&self) -> impl Iterator<Item = (Bytes, Option<Bytes>)> + '_ {
        self.map.iter().map(|(k, v)| (k.clone(), v.clone()))
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn clear(&mut self) {
        self.map.clear();
    }
}

/// Thread-safe wrapper around MemTable.
pub type SharedMemTable = Arc<RwLock<MemTable>>;

pub fn new_shared_memtable() -> SharedMemTable {
    Arc::new(RwLock::new(MemTable::new()))
}
