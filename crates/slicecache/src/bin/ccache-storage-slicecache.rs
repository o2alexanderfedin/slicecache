//! The storage helper that ccache (4.13 or later) starts for a `slicecache://` URL. It forwards
//! each request to the process that owns the store.

fn main() -> std::process::ExitCode {
    slicecache::ccache_helper::main()
}
