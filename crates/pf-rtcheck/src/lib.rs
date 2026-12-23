//! Counts heap activity inside real-time sections. Installing the allocator
//! costs one thread-local read per allocation; it never blocks or panics.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

thread_local! {
    static IN_SECTION: Cell<bool> = const { Cell::new(false) };
}
static VIOLATIONS: AtomicU64 = AtomicU64::new(0);

/// Wraps the system allocator. Use with `#[global_allocator]`.
pub struct CheckedAlloc;

fn note() {
    // `try_with` because the allocator also runs during thread teardown.
    if IN_SECTION.try_with(Cell::get).unwrap_or(false) {
        VIOLATIONS.fetch_add(1, Ordering::Relaxed);
    }
}

// SAFETY: every call is forwarded unchanged to `System`, which upholds the
// `GlobalAlloc` contract. The bookkeeping only touches a const-initialised
// thread-local `Cell` and an atomic, neither of which can allocate.
unsafe impl GlobalAlloc for CheckedAlloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        note();
        // SAFETY: the caller's guarantees about `l` are passed straight on.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        note();
        // SAFETY: `p` came from `System` through this wrapper with layout `l`.
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        note();
        // SAFETY: as for `alloc`.
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        note();
        // SAFETY: as for `dealloc`; `n` is passed on unchanged.
        unsafe { System.realloc(p, l, n) }
    }
}

/// Run `f` as a real-time section on this thread.
pub fn section<T>(f: impl FnOnce() -> T) -> T {
    let was = IN_SECTION.replace(true);
    let r = f();
    IN_SECTION.set(was);
    r
}

/// Heap operations seen inside real-time sections since start-up.
pub fn violations() -> u64 {
    VIOLATIONS.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[global_allocator]
    static A: CheckedAlloc = CheckedAlloc;

    #[test]
    fn counts_only_inside_sections() {
        let before = violations();
        drop(std::hint::black_box(vec![1u8; 100]));
        assert_eq!(violations(), before);
        section(|| drop(std::hint::black_box(vec![1u8; 100])));
        assert_eq!(violations(), before + 2);
    }
}
