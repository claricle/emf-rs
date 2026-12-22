//! Run with `cargo bench -p eikogram-emf-core --bench parse`.
use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};

const FIXTURES: &[(&str, &[u8])] = &[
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

fn benchmarks(c: &mut Criterion) {
    let mut group = c.benchmark_group("metafile");
    for &(name, bytes) in FIXTURES {
        let document = eikogram_emf_core::parse(bytes).expect("valid benchmark fixture");
        assert_eq!(
            document.to_bytes(),
            bytes,
            "fixture must round-trip: {name}"
        );
        group.throughput(Throughput::Bytes(bytes.len() as u64));
        group.bench_with_input(BenchmarkId::new("parse", name), &bytes, |b, bytes| {
            b.iter(|| eikogram_emf_core::parse(black_box(bytes)).unwrap());
        });
        group.bench_function(BenchmarkId::new("to_bytes", name), |b| {
            b.iter(|| black_box(&document).to_bytes());
        });
    }
    group.finish();
}

criterion_group!(benches, benchmarks);
criterion_main!(benches);
