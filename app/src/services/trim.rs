//! Memory a big parse leaves behind. glibc keeps what a thread freed in that
//! thread's arena for reuse; the AM catalog's read (10 700 entries: the feed's
//! text, its parse, the core's list, then the app's `Item`s) frees tens of
//! megabytes on a worker at once and the process would hold them for good.
//! `malloc_trim(0)` gives the free pages of every arena back to the system,
//! and two arenas (not glibc's eight per core) keep a worker's leftovers
//! from pinning pages of their own: measured, 65 → 58 MB PSS with the real
//! catalog, the start no slower.

unsafe extern "C" {
    /// glibc (Arch's libc): release free memory from every arena. Returns 1
    /// when some was released.
    fn malloc_trim(pad: usize) -> i32;
    /// glibc: set a malloc parameter. Returns 1 on success.
    fn mallopt(param: i32, value: i32) -> i32;
}

/// glibc's `M_ARENA_MAX`.
const M_ARENA_MAX: i32 = -8;

/// At most two malloc arenas (`MALLOC_ARENA_MAX=2`): call first thing in
/// `main`, before any thread starts.
pub fn limit_arenas() {
    // SAFETY: mallopt takes plain integers; called before other threads run.
    unsafe {
        mallopt(M_ARENA_MAX, 2);
    }
}

/// Give the free heap pages back (after a large transient allocation).
pub fn release() {
    // SAFETY: malloc_trim takes no pointers and touches only the allocator's
    // own free lists; it is thread-safe (each arena is locked while it runs).
    unsafe {
        malloc_trim(0);
    }
}
