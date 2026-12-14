# Test fixtures

Binary fixtures for the `emf` crate's test-suite, in three groups.

## `emf/valid/`, `wmf/valid/` — real files

Copied verbatim from the `emf` Ruby gem, which keeps the corpus in
`spec/fixtures/`. They are a representative subset chosen for size and record
coverage, not the whole corpus.

| File | Origin | Why it is here |
| --- | --- | --- |
| `emf/valid/test-023.emf` | `spec/fixtures/emf/test-023.emf` | Plain `EmfMetafileHeader`, no description. |
| `emf/valid/test-027.emf` … `test-029.emf` | `spec/fixtures/emf/` | 88-byte header plus a description string. |
| `emf/valid/test-030.emf` | `spec/fixtures/emf/` | `EmfMetafileHeaderExtension2` plus a description. |
| `emf/valid/test-065.emf` | `spec/fixtures/emf/` | 108-byte header, palette records, clipping. |
| `emf/valid/test-092.emf`, `test-124.emf` | `spec/fixtures/emf/` | Path bracket and transform records. |
| `emf/valid/test-152.emf` … `test-154.emf` | `spec/fixtures/emf/` | `EMR_EXTCREATEPEN`, `EMR_POLYPOLYGON16`. |
| `emf/valid/test-182.emf` | `spec/fixtures/emf/` | 11 240 bytes of padding after `EMR_EOF`. |
| `emf/valid/test-184.emf` | `spec/fixtures/emf/` | Small EMF+ Dual metafile. |
| `emf/valid/EA-test-file-014.emf` | `spec/fixtures/emf-ea/` | East-Asian text records, 687 records. |
| `wmf/valid/placeable-line.wmf` | `spec/fixtures/wmf/` | Placeable header plus three records. |
| `wmf/valid/standard-line.wmf` | `spec/fixtures/wmf/` | The same records without the placeable header. |

Both WMF fixtures hold one record whose function code, `0x7FFE`, no WMF record
type defines. They are the corpus's evidence that an unknown record is preserved
verbatim rather than dropped.

## `emf/corrupt/` — real files with a known defect

Copied from `spec/fixtures/emf-corrupted/`. That directory's `README.md` names
the defect in each file; the ones here are the five that are small enough to
commit comfortably.

| File | Defect | Reported as |
| --- | --- | --- |
| `bad_corrupted_2014-12-02-215338.emf` | `EMR_HEADER` claims 59 296 bytes | `UnexpectedEof` |
| `bad_corrupted_2014-12-02-215400.emf` | Bad `offDescription` | `InvalidHeader` |
| `bad_corrupted_2014-12-02-215425.emf` | `EMR_POLYLINE16` with a bad point count | Parses; the record stays generic |
| `bad_corrupted_2014-12-02-215428.emf` | `EMR_HEADER` type overwritten | `BadSignature` |
| `bad_corrupted_2014-12-14-080539.emf` | Bad `nDescription` | `InvalidHeader` |

## `synth/` — generated files

Written by [`gen/synthesize.py`](gen/synthesize.py), which uses only the Python
standard library and no clock or randomness, so re-running it never produces a
diff:

```sh
python3 crates/emf/tests/fixtures/gen/synthesize.py
```

`minimal.emf`, `emfplus-dual.emf`, `placeable-polygon.wmf`,
`standard-polygon.wmf` and `placeable-bad-checksum.wmf` are valid input. Every
other file is `minimal.emf` or `placeable-polygon.wmf` with exactly one
deliberate defect, which gives the error-taxonomy tests a one-defect-per-file
corpus:

| File | Defect |
| --- | --- |
| `bad-signature.emf` | The `" EMF"` signature at 0x28 is wrong. |
| `header-size-too-large.emf` | `EMR_HEADER` claims 59 296 bytes. |
| `description-out-of-range.emf` | The description starts outside the header. |
| `record-size-too-small.emf` | A record declares 4 bytes. |
| `record-size-unaligned.emf` | A record declares 9 bytes. |
| `record-size-past-eof.emf` | A record declares 1 MiB. |
| `truncated-record.emf` | The file ends inside `EMR_EOF`. |
| `truncated-record-header.emf` | The file ends inside a record header. |
| `trailing-bytes.emf` | Four bytes after `EMR_EOF`; `parse` keeps them, `parse_exact` rejects them. |
| `missing-eof.emf` | `EMR_EOF` removed. |
| `wmf-placeable-truncated-header.wmf` | The placeable header stops at 18 bytes. |
| `wmf-record-size-too-small.wmf` | A record declares two words. |
| `wmf-record-size-understates-params.wmf` | A size that is legal framing but too small for the record's own parameters. |
| `wmf-record-size-past-eof.wmf` | A record declares 0x1FFFE words. |
| `wmf-truncated-record.wmf` | The file ends inside `META_EOF`. |
| `wmf-missing-eof.wmf` | `META_EOF` removed. |
| `wmf-trailing-bytes.wmf` | Six bytes after `META_EOF`. |
| `wmf-bad-header-size.wmf` | `HeaderSize` is 8 instead of 9. |
| `wmf-bad-version.wmf` | Version is 0x0500. |
| `wmf-bad-metafile-type.wmf` | Type is 3. |
| `wmf-standard-bad-header-size.wmf` | The same broken header without a placeable key, so nothing identifies the format. |

## `golden/` — Ruby serializer output

[`gen/ruby_golden.rb`](gen/ruby_golden.rb) parses each file in `emf/valid/`
and `wmf/valid/` and the five valid synthetic files listed above with
`Emf::Backend.parse`, then writes `Emf::Backend.serialize` output. It forces
`EMF_BACKEND=ruby` and checks the resolved backend, so a native extension cannot
accidentally provide the oracle. The generator pins the `emf` gem to **0.2.1**;
the reference generation used Ruby **3.4.8**.

```sh
gem install emf -v 0.2.1
EMF_BACKEND=ruby ruby crates/emf/tests/fixtures/gen/ruby_golden.rb
cargo test -p emf --test serialize_parity
```

Goldens mirror the input paths inside `golden/`, appending `.ruby.bin` (for
example, `golden/emf/valid/test-023.emf.ruby.bin`). They are generated files:
commit the generator's output, never hand-edit them. Regeneration is
deterministic. The generator reports every Ruby parse/serialize failure and
exits unsuccessfully if any fixture fails; it never substitutes the input
bytes for serializer output. Cargo reads the committed goldens and does not
require Ruby or the gem. Adding a real valid fixture automatically requires
its golden; adding a valid synthetic fixture also requires adding its name to
the generator and `serialize_parity.rs`.

Known deviation, pending a maintainer's decision: for
`synth/placeable-bad-checksum.wmf`, Ruby's `Wmf::Serializer.serialize_placeable`
recomputes the placeable checksum (`0x1234` becomes `0x52a9` at bytes 20–21).
Rust deliberately preserves the input checksum. The parity test checks that
these are the **only** differing bytes; it does not skip this fixture or ignore
other differences. No Rust writer behavior is changed to normalize input.

Current generation blocker: the three valid synthetic WMFs declare one object
slot but create both a pen and a brush. Ruby 0.2.1 rejects them with
`WMF object table capacity exceeded` (offset 56 for placeable files, 34 for the
standard file). Their goldens cannot be generated until `gen/synthesize.py`
and its generated fixtures declare the correct capacity. The parity tests
require those goldens and fail while they are missing.
