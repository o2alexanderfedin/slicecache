//! sccache with slicecache as its storage. The name must be `sccache`: under another name sccache
//! takes itself for a compiler.

fn main() {
    slicecache::sccache_main()
}
