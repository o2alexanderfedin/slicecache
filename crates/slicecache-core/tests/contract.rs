use slicecache_core::{FixedChunker, MemIndex, MemStore, contract};
use std::sync::Arc;

#[test]
fn the_in_memory_store_follows_the_contract() {
    contract::check_chunk_store(&MemStore::default(), Arc::new(FixedChunker(8192)));
}

#[test]
fn the_in_memory_store_takes_chunks_of_another_store() {
    let (from, to) = (MemStore::default(), MemStore::default());
    contract::check_exchange(&from, &to, Arc::new(FixedChunker(8192)));
}

#[test]
fn the_in_memory_index_follows_the_contract() {
    contract::check_action_cache(&MemIndex::default());
}
