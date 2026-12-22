#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // ParseError is a normal outcome. A panic must still fail the fuzz run
    // and produce a replayable artifact, even with unwinding enabled.
    let result = std::panic::catch_unwind(|| eikogram_emf_core::parse(data));
    assert!(result.is_ok(), "metafile parsing panicked");
});
