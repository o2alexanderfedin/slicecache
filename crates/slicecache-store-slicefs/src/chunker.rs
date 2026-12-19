use chunk_store::ChunkProfile;
use slicecache_api::{Chunker, Error, Result};

/// FastCDC with the cuts of SliceFS. The default is 4/8/32 KiB.
pub struct FastCdcChunker(ChunkProfile);

impl FastCdcChunker {
    /// The smallest, the average and the largest chunk. Each size is a power of two.
    pub fn new(min_kib: u32, avg_kib: u32, max_kib: u32) -> Result<FastCdcChunker> {
        // A size that does not fit becomes one that is no power of two.
        let [min, avg, max] = [min_kib, avg_kib, max_kib].map(|kib| kib.saturating_mul(1024));
        let profile = ChunkProfile::new(min, avg, max).map_err(|e| {
            Error::BadInput(format!(
                "the chunk sizes {min_kib}/{avg_kib}/{max_kib} KiB: {e}"
            ))
        })?;
        Ok(FastCdcChunker(profile))
    }
}

impl Default for FastCdcChunker {
    fn default() -> Self {
        FastCdcChunker(ChunkProfile::DEFAULT)
    }
}

impl Chunker for FastCdcChunker {
    fn max_len(&self) -> usize {
        self.0.max() as usize
    }

    fn first_len(&self, window: &[u8]) -> usize {
        self.0.first_len(window)
    }
}
