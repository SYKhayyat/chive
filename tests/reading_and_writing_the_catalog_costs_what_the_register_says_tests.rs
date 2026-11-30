//! Every command reads the whole catalog and every command that changes
//! anything writes it whole (D9). What that holds in memory is stated in
//! `docs/spec/decisions.md`; this is where the statement is held to the code.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::Path;

use chive::catalog::toml;

use crate::harness::real_home;

/// Counts what each thread holds, apart from every other thread: the rest of
/// the suite runs beside the test that asks, and must not be in its answer.
struct CountedPerThread;

#[global_allocator]
static ALLOCATOR: CountedPerThread = CountedPerThread;

// No destructors and no lazy initialisation: the allocator must be able to
// reach these while a thread is being set up and while it is torn down.
thread_local! {
    static HELD: Cell<usize> = const { Cell::new(0) };
    static MOST_HELD: Cell<usize> = const { Cell::new(0) };
}

fn took(bytes: usize) {
    let _ = HELD.try_with(|held| {
        held.set(held.get() + bytes);
        let _ = MOST_HELD.try_with(|most| most.set(most.get().max(held.get())));
    });
}

fn gave_back(bytes: usize) {
    // Saturating: a thread may free what another thread allocated.
    let _ = HELD.try_with(|held| held.set(held.get().saturating_sub(bytes)));
}

unsafe impl GlobalAlloc for CountedPerThread {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            took(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            took(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        gave_back(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            gave_back(layout.size());
            took(new_size);
        }
        new
    }
}

/// The most this thread held during `work`, over what it held going in.
fn most_held_while<T>(work: impl FnOnce() -> T) -> (T, usize) {
    let before = HELD.get();
    MOST_HELD.set(before);
    let out = work();
    (out, MOST_HELD.get() - before)
}

/// The number that follows `phrase` in the register's D9 entry.
fn the_register_says(phrase: &str) -> f64 {
    let register = include_str!("../docs/spec/decisions.md");
    register
        .lines()
        .find_map(|l| l.split_once(phrase))
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .and_then(|word| word.parse().ok())
        .unwrap_or_else(|| panic!("decisions.md (D9) gives no number after {phrase:?}"))
}

#[test]
fn reading_and_writing_the_whole_catalog_holds_the_memory_the_register_says() {
    // The figures are multiples of the file's size, so they hold at any size
    // large enough to lose what does not grow with the catalog.
    const FILES: usize = 5_000;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("catalog.toml");
    let catalog = real_home::catalog(Path::new("/home/u"), FILES);
    toml::write(&catalog, &file).unwrap();
    let on_disk = std::fs::metadata(&file).unwrap().len() as f64;

    let (read, reading) = most_held_while(|| toml::read(&file).unwrap());
    let ((), writing) = most_held_while(|| toml::write(&read, &file).unwrap());

    for (what, held, phrase) in [
        ("reading", reading, "reading it holds "),
        ("writing", writing, "writing it holds "),
    ] {
        let times = held as f64 / on_disk;
        let said = the_register_says(phrase);
        assert!(
            (times - said).abs() <= said / 10.0,
            "{what} the catalog held {times:.1} times its size in memory; decisions.md (D9) \
             says {said}. More is the cost of D9 going up. Less means the figures there, and \
             the measurement beside them, are out of date: measure again with \
             `cargo run --release --example a_catalog_the_size_of_a_real_home`"
        );
    }
}
