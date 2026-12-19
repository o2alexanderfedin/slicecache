use chunk_store::ChunkProfile;
use slicecache_api::Chunker;

/// FastCDC with the cuts of SliceFS. The default is 4/8/32 KiB.
pub struct FastCdcChunker(ChunkProfile);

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
