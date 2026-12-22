//! Run with `cargo bench -p eikogram-emf-core --bench alloc`. Stdout is one JSON document.
//! Counts successful allocation requests (including reallocations), requested
//! bytes, and peak live requested bytes, not RSS or allocator bookkeeping.
//! This binary is deliberately single-threaded: only allocations created and
//! freed inside each measurement may be counted. Fixtures and the pre-parsed
//! serialization input are outside the window, as is JSON formatting.
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

struct CountingAllocator;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static COUNT: AtomicUsize = AtomicUsize::new(0);

fn allocated(size: usize) {
    COUNT.fetch_add(1, Relaxed);
    BYTES.fetch_add(size, Relaxed);
    let live = LIVE.fetch_add(size, Relaxed) + size;
    PEAK.fetch_max(live, Relaxed);
}

// SAFETY: every request is forwarded unchanged to System; counters never
// allocate or dereference the allocation. Failed requests do not affect counts.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() && ACTIVE.load(Relaxed) {
            allocated(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() && ACTIVE.load(Relaxed) {
            allocated(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if ACTIVE.load(Relaxed) {
            LIVE.fetch_sub(layout.size(), Relaxed);
        }
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let new_ptr = unsafe { System.realloc(ptr, layout, size) };
        if !new_ptr.is_null() && ACTIVE.load(Relaxed) {
            LIVE.fetch_sub(layout.size(), Relaxed);
            allocated(size);
        }
        new_ptr
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[derive(Debug, PartialEq)]
struct Measurement {
    peak_bytes: usize,
    allocated_bytes: usize,
    allocations: usize,
}

fn measure(operation: impl FnOnce()) -> Measurement {
    LIVE.store(0, Relaxed);
    PEAK.store(0, Relaxed);
    BYTES.store(0, Relaxed);
    COUNT.store(0, Relaxed);
    ACTIVE.store(true, Relaxed);
    operation();
    ACTIVE.store(false, Relaxed);
    assert_eq!(
        LIVE.load(Relaxed),
        0,
        "measurement must free its allocations"
    );
    Measurement {
        peak_bytes: PEAK.load(Relaxed),
        allocated_bytes: BYTES.load(Relaxed),
        allocations: COUNT.load(Relaxed),
    }
}

// Runs even with the bench harness disabled. Exercise overlapping allocations,
// zeroed allocation, growing/shrinking reallocations, deallocation, and reset.
fn check_counter() {
    let measured = measure(|| unsafe {
        let small = Layout::from_size_align(16, 8).unwrap();
        let large = Layout::from_size_align(64, 8).unwrap();
        let ptr = ALLOCATOR.alloc(small);
        assert!(!ptr.is_null());
        let zeroed = ALLOCATOR.alloc_zeroed(small);
        assert!(!zeroed.is_null());
        let ptr = ALLOCATOR.realloc(ptr, small, 64);
        assert!(!ptr.is_null());
        let ptr = ALLOCATOR.realloc(ptr, large, 16);
        assert!(!ptr.is_null());
        ALLOCATOR.dealloc(ptr, small);
        ALLOCATOR.dealloc(zeroed, small);
    });
    assert_eq!(
        measured,
        Measurement {
            peak_bytes: 80,
            allocated_bytes: 112,
            allocations: 4
        }
    );
    assert_eq!(
        measure(|| ()),
        Measurement {
            peak_bytes: 0,
            allocated_bytes: 0,
            allocations: 0
        }
    );
}

fn main() {
    check_counter();
    let fixtures: &[(&str, &[u8])] = &[
        (
            "test-182.emf",
            include_bytes!("../tests/fixtures/emf/valid/test-182.emf"),
        ),
        (
            "EA-test-file-014.emf",
            include_bytes!("../tests/fixtures/emf/valid/EA-test-file-014.emf"),
        ),
        (
            "placeable-line.wmf",
            include_bytes!("../tests/fixtures/wmf/valid/placeable-line.wmf"),
        ),
    ];
    let mut rows = Vec::new();
    for &(name, bytes) in fixtures {
        let document = eikogram_emf_core::parse(bytes).expect("valid benchmark fixture");
        assert_eq!(
            document.to_bytes(),
            bytes,
            "fixture must round-trip: {name}"
        );
        let parse = measure(|| {
            drop(black_box(
                eikogram_emf_core::parse(black_box(bytes)).unwrap(),
            ))
        });
        let serialize = measure(|| drop(black_box(black_box(&document).to_bytes())));
        for (operation, result) in [("parse", parse), ("to_bytes", serialize)] {
            assert!(result.allocations > 0 && result.peak_bytes > 0);
            assert!(result.allocated_bytes >= result.peak_bytes);
            rows.push(serde_json::json!({
                "fixture": name,
                "input_bytes": bytes.len(),
                "operation": operation,
                "peak_bytes": result.peak_bytes,
                "allocated_bytes": result.allocated_bytes,
                "allocations": result.allocations,
            }));
        }
    }
    println!("{}", serde_json::to_string_pretty(&rows).unwrap());
}
