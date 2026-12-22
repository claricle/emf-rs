//! Small inputs must not turn declared sizes into large allocations.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use eikogram_emf_core::ParseError;

const MINIMAL: &[u8] = include_bytes!("fixtures/synth/minimal.emf");
// Generous for a sub-KiB fixture, but small enough to fail safely before an
// accidental allocation based on a 32-bit size or count reaches the system.
const ALLOCATION_BUDGET: usize = 1024 * 1024;

thread_local! {
    // Thread-local accounting excludes the test harness and parallel tests.
    static ALLOCATED: Cell<Option<usize>> = const { Cell::new(None) };
}

fn account(size: usize) {
    let _ = ALLOCATED.try_with(|allocated| {
        if let Some(total) = allocated.get() {
            if size > ALLOCATION_BUDGET - total {
                // Allocator callbacks cannot safely panic or format a message.
                // Aborting fails the test before requesting oversized memory.
                std::process::abort();
            }
            allocated.set(Some(total + size));
        }
    });
}

struct BoundedAllocator;

// SAFETY: requests and pointers are forwarded unchanged to System. Accounting
// uses only a const-initialized Cell and never allocates or unwinds.
unsafe impl GlobalAlloc for BoundedAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        account(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        account(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        account(size);
        unsafe { System.realloc(ptr, layout, size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
    }
}

#[global_allocator]
static ALLOCATOR: BoundedAllocator = BoundedAllocator;

fn measured<T>(operation: impl FnOnce() -> T) -> (T, usize) {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            ALLOCATED.with(|allocated| allocated.set(None));
        }
    }

    ALLOCATED.with(|allocated| assert_eq!(allocated.replace(Some(0)), None));
    let reset = Reset;
    let result = operation();
    let bytes = ALLOCATED.with(|allocated| allocated.get().unwrap());
    drop(reset);
    (result, bytes)
}

fn assert_rejected(bytes: &[u8], expected: ParseError) {
    for parse in [eikogram_emf_core::parse, eikogram_emf_core::parse_exact] {
        let (result, allocated) = measured(|| std::panic::catch_unwind(|| parse(bytes)));
        assert!(allocated <= ALLOCATION_BUDGET);
        assert_eq!(
            result.expect("hostile input must not panic"),
            Err(expected.clone())
        );
    }
}

#[test]
fn enormous_record_sizes_are_typed_errors_without_large_allocations() {
    let first_record = u32::from_le_bytes(MINIMAL[4..8].try_into().unwrap()) as usize;
    for offset in [0, first_record] {
        let record_type = u32::from_le_bytes(MINIMAL[offset..offset + 4].try_into().unwrap());
        for size in [u32::MAX, u32::MAX - 3] {
            let mut bytes = MINIMAL.to_vec();
            bytes[offset + 4..offset + 8].copy_from_slice(&size.to_le_bytes());
            let expected = if size % 4 != 0 {
                ParseError::MisalignedSize {
                    offset,
                    record_type,
                    size,
                }
            } else {
                ParseError::UnexpectedEof {
                    offset,
                    needed: size as usize,
                    remaining: bytes.len() - offset,
                }
            };
            assert_rejected(&bytes, expected);
        }
    }
}

#[test]
fn mismatched_record_counts_round_trip_with_bounded_allocations() {
    for declared in [u32::MAX, 0] {
        let mut bytes = MINIMAL.to_vec();
        // EMR_HEADER.nRecords is metadata, even when it disagrees with the file.
        bytes[52..56].copy_from_slice(&declared.to_le_bytes());

        for parse in [eikogram_emf_core::parse, eikogram_emf_core::parse_exact] {
            let (result, allocated) = measured(|| std::panic::catch_unwind(|| parse(&bytes)));
            assert!(allocated <= ALLOCATION_BUDGET);
            let document = result
                .expect("a mismatched record count must not panic")
                .expect("a mismatched record count is accepted");
            let emf = document.as_emf().expect("minimal.emf is an EMF");
            assert_eq!(emf.header().records(), declared);
            assert_eq!(document.to_bytes(), bytes);
        }
    }
}

#[test]
fn allocation_accounting_covers_zeroed_and_reallocated_memory_and_resets() {
    let (_, allocated) = measured(|| unsafe {
        let layout = Layout::from_size_align(16, 8).unwrap();
        let first = ALLOCATOR.alloc(layout);
        assert!(!first.is_null());
        let second = ALLOCATOR.alloc_zeroed(layout);
        assert!(!second.is_null());
        let grown = ALLOCATOR.realloc(first, layout, 64);
        assert!(!grown.is_null());
        ALLOCATOR.dealloc(grown, Layout::from_size_align(64, 8).unwrap());
        ALLOCATOR.dealloc(second, layout);
    });
    assert_eq!(allocated, 16 + 16 + 64);
    assert_eq!(measured(|| ()).1, 0);
}
