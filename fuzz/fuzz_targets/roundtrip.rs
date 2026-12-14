#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(document) = emf::parse_exact(data) {
        assert_eq!(document.to_bytes(), data);
    }
});
