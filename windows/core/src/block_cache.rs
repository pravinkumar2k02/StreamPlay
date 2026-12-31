//! Disk cache of fixed-size blocks for servers that honour HTTP Range.
//!
//! Disk use is bounded: middle blocks are evicted least-recently-used, while the first and last
//! megabyte (container header, MP4 `moov`, MKV `Cues`) stay.

use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const DEFAULT_BLOCK_SIZE: usize = 256 * 1024;
pub const DEFAULT_MAX_CACHE_BYTES: u64 = 128 * 1024 * 1024;
const PINNED_HEAD_BLOCKS: u64 = 4;
const PINNED_TAIL_BLOCKS: u64 = 4;

#[derive(Clone, Copy)]
struct Slot {
    index: u64,
    valid: usize,
}

struct Inner {
    file: Option<File>,
    slots: HashMap<u64, Slot>,
    /// Unpinned blocks, least recently used first.
    lru: VecDeque<u64>,
    next_free: u64,
}

pub struct BlockCache {
    path: PathBuf,
    block_size: usize,
    max_slots: u64,
    total_blocks: Option<u64>,
    inner: Mutex<Inner>,
}

impl BlockCache {
    pub fn create(path: &Path, total_length: Option<u64>, block_size: usize, max_cache_bytes: u64) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(path)?;
        Ok(Self {
            path: path.to_owned(),
            block_size,
            max_slots: (max_cache_bytes / block_size as u64).max(16),
            total_blocks: total_length.map(|t| t.div_ceil(block_size as u64)),
            inner: Mutex::new(Inner { file: Some(file), slots: HashMap::new(), lru: VecDeque::new(), next_free: 0 }),
        })
    }

    pub fn block_size(&self) -> usize {
        self.block_size
    }

    fn is_pinned(&self, block: u64) -> bool {
        block < PINNED_HEAD_BLOCKS || self.total_blocks.is_some_and(|total| block + PINNED_TAIL_BLOCKS >= total)
    }

    fn touch(&self, inner: &mut Inner, block: u64) {
        if !self.is_pinned(block) {
            inner.lru.retain(|&b| b != block);
            inner.lru.push_back(block);
        }
    }

    /// Copies what the block holding `offset` has; 0 when it is not cached.
    pub fn read(&self, offset: u64, dest: &mut [u8]) -> usize {
        let block = offset / self.block_size as u64;
        let within = (offset % self.block_size as u64) as usize;
        let mut inner = self.inner.lock().unwrap();
        let Some(&slot) = inner.slots.get(&block) else { return 0 };
        if within >= slot.valid {
            return 0;
        }
        let want = dest.len().min(slot.valid - within);
        let position = slot.index * self.block_size as u64 + within as u64;
        let Some(file) = inner.file.as_mut() else { return 0 };
        if file.seek(SeekFrom::Start(position)).is_err() || file.read_exact(&mut dest[..want]).is_err() {
            return 0;
        }
        self.touch(&mut inner, block);
        want
    }

    pub fn write_block(&self, block: u64, data: &[u8]) {
        if data.is_empty() || data.len() > self.block_size {
            return;
        }
        let mut inner = self.inner.lock().unwrap();
        if inner.file.is_none() {
            return;
        }
        let index = match inner.slots.get(&block) {
            Some(slot) if slot.valid >= data.len() => {
                self.touch(&mut inner, block);
                return;
            }
            Some(slot) => slot.index,
            None => self.allocate_slot(&mut inner, block),
        };
        let position = index * self.block_size as u64;
        let Some(file) = inner.file.as_mut() else { return };
        if file.seek(SeekFrom::Start(position)).is_err() || file.write_all(data).is_err() {
            // A full disk must not leave a half-written block behind.
            inner.slots.remove(&block);
            return;
        }
        inner.slots.insert(block, Slot { index, valid: data.len() });
        self.touch(&mut inner, block);
    }

    pub fn cached_bytes(&self) -> u64 {
        self.inner.lock().unwrap().slots.values().map(|s| s.valid as u64).sum()
    }

    fn allocate_slot(&self, inner: &mut Inner, for_block: u64) -> u64 {
        if inner.next_free < self.max_slots {
            inner.next_free += 1;
            return inner.next_free - 1;
        }
        if let Some(victim) = inner.lru.pop_front()
            && let Some(slot) = inner.slots.remove(&victim)
        {
            return slot.index;
        }
        // Every slot pinned, which only a tiny cache can reach.
        let victim = inner.slots.keys().copied().find(|&b| b != for_block);
        victim.and_then(|b| inner.slots.remove(&b)).map_or(0, |s| s.index)
    }

    pub fn close(&self) {
        let mut inner = self.inner.lock().unwrap();
        if inner.file.take().is_some() {
            inner.slots.clear();
            inner.lru.clear();
            let _ = fs::remove_file(&self.path);
        }
    }
}

impl Drop for BlockCache {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_head_and_tail_and_deletes_the_file_on_close() {
        let path = std::env::temp_dir().join(format!("sp_block_test_{}.tmp", std::process::id()));
        const BLOCK: usize = 1024;
        // 20 blocks with 16 slots: 4 head and 4 tail pinned, 8 slots left for 12 middle blocks.
        let cache = BlockCache::create(&path, Some(20 * BLOCK as u64), BLOCK, 16 * BLOCK as u64).unwrap();
        let bytes = |id: u64| vec![id as u8 + 1; BLOCK];

        cache.write_block(0, &bytes(0));
        cache.write_block(19, &bytes(19));
        for block in 4..16 {
            cache.write_block(block, &bytes(block));
        }
        cache.write_block(1, &bytes(1));
        cache.write_block(2, &bytes(2));
        cache.write_block(3, &bytes(3));

        let mut out = vec![0; BLOCK];
        for pinned in [0, 1, 2, 3, 19] {
            assert_eq!(cache.read(pinned * BLOCK as u64, &mut out), BLOCK, "block {pinned}");
            assert_eq!(out, bytes(pinned));
        }
        // The oldest middle blocks made room.
        assert_eq!(cache.read(4 * BLOCK as u64, &mut out), 0);
        assert_eq!(cache.read(15 * BLOCK as u64, &mut out), BLOCK);
        assert_eq!(out, bytes(15));
        assert!(cache.cached_bytes() <= 16 * BLOCK as u64);

        assert!(path.exists());
        cache.close();
        assert!(!path.exists());
    }
}
