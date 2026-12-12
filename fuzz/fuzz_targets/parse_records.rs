#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // The parser must never panic on arbitrary input; malformed records
    // surface as ParseError values, which this target deliberately ignores.
    let _ = emf::record::parse_records(data);
});
