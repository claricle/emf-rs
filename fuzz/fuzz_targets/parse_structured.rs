#![no_main]

//! Structure-aware fuzzing of the EMF record walk.
//!
//! The byte-level targets spend most of their runs failing the framing check:
//! a random flip in a size field ends the walk at the first record. This target
//! keeps the framing and mutates what lies inside it. A custom mutator splits
//! every input into the header, the records that frame, and whatever bytes
//! follow, then changes the input record by record: payloads mutated in place,
//! records duplicated, dropped, reordered and retyped, size fields that
//! disagree with their payload and cross into the next record, header fields
//! set to boundary values, and EMF+ comments, including EMF+ records split
//! across two comments. A crossover splices the records of two inputs.
//!
//! Inputs stay plain metafiles, so the shared testsuite seeds the corpus as it
//! is, and a crash artifact is replayed by the `saved_fuzz_regressions_never_panic`
//! test once it is copied into `fuzz/regressions`.

use eikogram_emf_core::emf::{
    EMF_PLUS_IDENTIFIER, EMF_SIGNATURE, EMR_COMMENT, EMR_EOF, EMR_HEADER, HEADER_FIXED_SIZE,
    RECORD_HEADER_SIZE,
};
use libfuzzer_sys::{fuzz_crossover, fuzz_mutator, fuzz_target, fuzzer_mutate};

/// Offset of the `" EMF"` signature inside the header record.
const SIGNATURE_OFFSET: usize = 40;
/// Length of the type, flags, size and data-size fields of an EMF+ record.
const EMF_PLUS_RECORD_HEADER: usize = 12;
/// Highest record type MS-EMF defines.
const LAST_RECORD_TYPE: u32 = 122;

fuzz_target!(|data: &[u8]| {
    // ParseError is a normal outcome. A panic must still fail the run and leave
    // a replayable artifact, even with unwinding enabled.
    let result = std::panic::catch_unwind(|| {
        if let Ok(metafile) = eikogram_emf_core::parse(data) {
            let _ = metafile.to_bytes();
        }
        let _ = eikogram_emf_core::parse_exact(data);
    });
    assert!(result.is_ok(), "structured metafile parsing panicked");
});

fuzz_mutator!(|data: &mut [u8], size: usize, max_size: usize, seed: u32| {
    let mut rng = Rng::new(seed);
    // Keep some plain byte mutation, so layouts no record mutation reaches
    // (a header the split does not recognise, the tail) still change.
    if rng.chance(10) {
        return fuzzer_mutate(data, size, max_size);
    }
    let mut layout = Layout::split(&data[..size]);
    for _ in 0..1 + rng.below(4) {
        layout.mutate(&mut rng);
    }
    match layout.into_bytes_within(max_size) {
        Some(bytes) => {
            data[..bytes.len()].copy_from_slice(&bytes);
            bytes.len()
        }
        None => fuzzer_mutate(data, size, max_size),
    }
});

fuzz_crossover!(|data1: &[u8], data2: &[u8], out: &mut [u8], seed: u32| {
    let mut rng = Rng::new(seed);
    let first = Layout::split(data1);
    let second = Layout::split(data2);
    let keep = rng.below(first.records.len() + 1);
    let from = rng.below(second.records.len() + 1);
    let mut child = Layout {
        header: first.header,
        records: first.records,
        tail: second.tail,
    };
    child.records.truncate(keep);
    child.records.extend(second.records.into_iter().skip(from));
    match child.into_bytes_within(out.len()) {
        Some(bytes) => {
            out[..bytes.len()].copy_from_slice(&bytes);
            bytes.len()
        }
        None => {
            let len = data1.len().min(out.len());
            out[..len].copy_from_slice(&data1[..len]);
            len
        }
    }
});

/// A metafile as the record walk frames it.
struct Layout {
    /// The `EMR_HEADER` record, type and size fields included.
    header: Vec<u8>,
    /// Every record that frames after the header, each with its own type and
    /// size fields. A mutated size field may disagree with the record's length.
    records: Vec<Vec<u8>>,
    /// Bytes the walk could not frame, kept verbatim after the records.
    tail: Vec<u8>,
}

impl Layout {
    fn split(data: &[u8]) -> Self {
        let header_len = read_u32(data, 4).map(|size| size as usize).filter(|&size| {
            read_u32(data, 0) == Some(EMR_HEADER)
                && size >= HEADER_FIXED_SIZE
                && size.is_multiple_of(4)
                && size <= data.len()
        });
        let Some(header_len) = header_len else {
            // Nothing to keep the framing of: wrap the input in a minimal
            // metafile, so its bytes still reach a record payload.
            let mut records = Vec::new();
            if let Some((&kind, payload)) = data.split_first() {
                records.push(record(1 + u32::from(kind) % LAST_RECORD_TYPE, payload));
            }
            records.push(eof_record());
            return Self {
                header: minimal_header(),
                records,
                tail: Vec::new(),
            };
        };

        let mut records = Vec::new();
        let mut offset = header_len;
        while let Some(size) = read_u32(data, offset + 4) {
            let size = size as usize;
            if size < RECORD_HEADER_SIZE || !size.is_multiple_of(4) || size > data.len() - offset {
                break;
            }
            records.push(data[offset..offset + size].to_vec());
            offset += size;
        }
        Self {
            header: data[..header_len].to_vec(),
            records,
            tail: data[offset..].to_vec(),
        }
    }

    fn mutate(&mut self, rng: &mut Rng) {
        if self.records.is_empty() {
            self.records.push(eof_record());
        }
        let count = self.records.len();
        let index = rng.below(count);
        match rng.below(11) {
            // The payload, mutated by libFuzzer, with the size field kept true.
            0 => {
                let current = &self.records[index];
                let kind = read_u32(current, 0).unwrap_or(0);
                let mut body = current[RECORD_HEADER_SIZE..].to_vec();
                let len = body.len();
                // Room to grow; the serialized input is trimmed to max_size.
                let capacity = len + len.clamp(64, 4096);
                body.resize(capacity, 0);
                let new_len = fuzzer_mutate(&mut body, len, capacity);
                body.truncate(new_len);
                self.records[index] = record(kind, &body);
            }
            // A record repeated somewhere else.
            1 => {
                let copy = self.records[index].clone();
                self.records.insert(rng.below(count + 1), copy);
            }
            // A record dropped, the closing EOF included.
            2 => {
                self.records.remove(index);
            }
            // A record moved, so it arrives out of order.
            3 => {
                let moved = self.records.remove(index);
                let to = rng.below(self.records.len() + 1);
                self.records.insert(to, moved);
            }
            // A record retyped, keeping its payload.
            4 => {
                let kind = match rng.below(5) {
                    0 => EMR_HEADER,
                    1 => EMR_EOF,
                    2 => EMR_COMMENT,
                    3 => rng.next() as u32,
                    _ => 1 + rng.below(LAST_RECORD_TYPE as usize) as u32,
                };
                write_u32(&mut self.records[index], 0, kind);
            }
            // A size field that disagrees with the payload. The record keeps
            // its length, so the walk crosses into the next record or stops
            // short inside this one.
            5 => {
                let actual = self.records[index].len() as u32;
                let next = self.records.get(index + 1).map_or(0, |r| r.len() as u32);
                let rest: usize = self.records[index..].iter().map(Vec::len).sum();
                let lie = match rng.below(9) {
                    0 => actual.wrapping_add(4 * (1 + rng.below(4) as u32)),
                    1 => actual.saturating_sub(4 * (1 + rng.below(4) as u32)),
                    2 => actual.wrapping_add(1 + rng.below(3) as u32),
                    3 => rng.below(3) as u32 * 4,
                    4 => u32::MAX,
                    5 => u32::MAX - 3,
                    6 => actual.wrapping_add(next),
                    7 => (rest + self.tail.len() + 4) as u32,
                    _ => rng.next() as u32,
                };
                write_u32(&mut self.records[index], 4, lie);
            }
            // A new EMF+ comment, most often where real files put them.
            6 => {
                let comment = self.emf_plus_comment(rng);
                let at = if rng.chance(2) {
                    rng.below(2).min(count)
                } else {
                    rng.below(count + 1)
                };
                self.records.insert(at, comment);
            }
            // An EMF+ comment split in two, so its records span both comments.
            7 => self.split_emf_plus_comment(rng),
            // Bytes spliced from one record's payload into another's.
            8 => {
                let source = &self.records[rng.below(count)];
                if source.len() > RECORD_HEADER_SIZE {
                    let start = RECORD_HEADER_SIZE + rng.below(source.len() - RECORD_HEADER_SIZE);
                    let end = start + 1 + rng.below(source.len() - start);
                    let piece = source[start..end].to_vec();
                    let target = &self.records[index];
                    let kind = read_u32(target, 0).unwrap_or(0);
                    let mut body = target[RECORD_HEADER_SIZE..].to_vec();
                    let at = rng.below(body.len() + 1);
                    if rng.chance(2) {
                        body.splice(at..at, piece);
                    } else {
                        let stop = (at + piece.len()).min(body.len());
                        body.splice(at..stop, piece);
                    }
                    self.records[index] = record(kind, &body);
                }
            }
            // A header field set to a boundary value; rarely its size or
            // signature, which ends the walk before the first record.
            9 => {
                let first = if rng.chance(8) { 1 } else { 2 };
                let field = first + rng.below(self.header.len() / 4 - first);
                if field * 4 != SIGNATURE_OFFSET || rng.chance(8) {
                    let header_len = self.header.len() as u32;
                    let value = match rng.below(7) {
                        0 => 0,
                        1 => 1,
                        2 => u32::MAX,
                        3 => 0x7FFF_FFFF,
                        4 => header_len.wrapping_add(4 * rng.below(8) as u32),
                        5 => header_len.wrapping_sub(4 * rng.below(8) as u32),
                        _ => rng.next() as u32,
                    };
                    write_u32(&mut self.header, field * 4, value);
                }
            }
            // The sequence cut after some record and closed with an EOF, so
            // the walk reaches its end instead of stopping on missing bytes.
            _ => {
                self.records.truncate(index + 1);
                if read_u32(&self.records[index], 0) != Some(EMR_EOF) {
                    self.records.push(eof_record());
                }
                self.tail.clear();
            }
        }
    }

    /// An `EMR_COMMENT` carrying one to four EMF+ records. Their sizes are
    /// usually consistent and sometimes lie, about the record or the comment.
    fn emf_plus_comment(&self, rng: &mut Rng) -> Vec<u8> {
        let mut stream = Vec::new();
        for _ in 0..1 + rng.below(4) {
            let data_len = 4 * rng.below(16);
            let mut data: Vec<u8> = (0..data_len).map(|_| rng.next() as u8).collect();
            // Borrow real bytes when there are some: geometry and object ids
            // from the input reach the EMF+ decoders more often than noise.
            if let Some(donor) = self.records.get(rng.below(self.records.len().max(1))) {
                for (slot, byte) in data.iter_mut().zip(donor.iter().skip(RECORD_HEADER_SIZE)) {
                    *slot = *byte;
                }
            }
            let mut size = (EMF_PLUS_RECORD_HEADER + data_len) as u32;
            let mut data_size = data_len as u32;
            match rng.below(6) {
                0 => data_size = data_size.wrapping_add(4 * (1 + rng.below(4) as u32)),
                1 => size = size.wrapping_add(4 * (1 + rng.below(4) as u32)),
                2 => size = rng.below(4) as u32 * 4,
                _ => {}
            }
            put_u16(&mut stream, 0x4001 + rng.below(0x3A) as u16);
            put_u16(&mut stream, rng.next() as u16);
            put_u32(&mut stream, size);
            put_u32(&mut stream, data_size);
            stream.extend_from_slice(&data);
        }
        emf_plus_comment_record(&stream, rng)
    }

    fn split_emf_plus_comment(&mut self, rng: &mut Rng) {
        let comments: Vec<usize> = (0..self.records.len())
            .filter(|&i| emf_plus_stream(&self.records[i]).is_some_and(|s| s.len() >= 8))
            .collect();
        if comments.is_empty() {
            return;
        }
        let index = comments[rng.below(comments.len())];
        let stream = emf_plus_stream(&self.records[index]).unwrap().to_vec();
        let cut = 4 * (1 + rng.below(stream.len() / 4 - 1));
        let first = emf_plus_comment_record(&stream[..cut], rng);
        let second = emf_plus_comment_record(&stream[cut..], rng);
        self.records.splice(index..=index, [first, second]);
    }

    /// The serialized metafile, trimmed to `max_size` by dropping the tail and
    /// then the last records before the EOF; `None` when even that is too big.
    fn into_bytes_within(mut self, max_size: usize) -> Option<Vec<u8>> {
        let len = |layout: &Self| {
            layout.header.len()
                + layout.records.iter().map(Vec::len).sum::<usize>()
                + layout.tail.len()
        };
        if len(&self) > max_size {
            self.tail.clear();
        }
        while len(&self) > max_size && self.records.len() > 1 {
            let last_but_one = self.records.len() - 2;
            self.records.remove(last_but_one);
        }
        if len(&self) > max_size {
            return None;
        }
        let mut bytes = self.header;
        for record in &self.records {
            bytes.extend_from_slice(record);
        }
        bytes.extend_from_slice(&self.tail);
        Some(bytes)
    }
}

/// The EMF+ bytes of an `EMR_COMMENT_EMFPLUS` record, after the identifier.
fn emf_plus_stream(record: &[u8]) -> Option<&[u8]> {
    if read_u32(record, 0)? != EMR_COMMENT || read_u32(record, 12)? != EMF_PLUS_IDENTIFIER {
        return None;
    }
    record.get(16..)
}

/// An `EMR_COMMENT` holding `stream` behind the EMF+ identifier. The comment's
/// data size is usually true and sometimes lies.
fn emf_plus_comment_record(stream: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut data_size = (4 + stream.len()) as u32;
    if rng.chance(8) {
        data_size = match rng.below(3) {
            0 => data_size.wrapping_add(4),
            1 => data_size.saturating_sub(4),
            _ => u32::MAX,
        };
    }
    let mut payload = Vec::with_capacity(8 + stream.len());
    put_u32(&mut payload, data_size);
    put_u32(&mut payload, EMF_PLUS_IDENTIFIER);
    payload.extend_from_slice(stream);
    record(EMR_COMMENT, &payload)
}

/// A record of `kind` with a true size field, its payload padded to 4 bytes.
fn record(kind: u32, payload: &[u8]) -> Vec<u8> {
    let padded = payload.len().div_ceil(4) * 4;
    let mut bytes = Vec::with_capacity(RECORD_HEADER_SIZE + padded);
    put_u32(&mut bytes, kind);
    put_u32(&mut bytes, (RECORD_HEADER_SIZE + padded) as u32);
    bytes.extend_from_slice(payload);
    bytes.resize(RECORD_HEADER_SIZE + padded, 0);
    bytes
}

/// `EMR_EOF` with no palette: nPalEntries, offPalEntries and nSizeLast.
fn eof_record() -> Vec<u8> {
    let mut payload = Vec::with_capacity(12);
    put_u32(&mut payload, 0);
    put_u32(&mut payload, 16);
    put_u32(&mut payload, 20);
    record(EMR_EOF, &payload)
}

/// An 88-byte `EMR_HEADER` with no description and no extensions.
fn minimal_header() -> Vec<u8> {
    let mut header = vec![0; HEADER_FIXED_SIZE];
    write_u32(&mut header, 0, EMR_HEADER);
    write_u32(&mut header, 4, HEADER_FIXED_SIZE as u32);
    write_u32(&mut header, SIGNATURE_OFFSET, EMF_SIGNATURE);
    write_u32(&mut header, 44, 0x0001_0000);
    write_u32(&mut header, 72, 1024);
    write_u32(&mut header, 76, 768);
    write_u32(&mut header, 80, 320);
    write_u32(&mut header, 84, 240);
    header
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let field = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes(field.try_into().ok()?))
}

fn write_u32(bytes: &mut [u8], offset: usize, value: u32) {
    if let Some(field) = bytes.get_mut(offset..offset + 4) {
        field.copy_from_slice(&value.to_le_bytes());
    }
}

fn put_u16(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn put_u32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

/// xorshift64, seeded by libFuzzer so every mutation can be reproduced.
struct Rng(u64);

impl Rng {
    fn new(seed: u32) -> Self {
        // The high bits of the constant keep the state nonzero for any seed.
        Self(u64::from(seed) ^ 0x9E37_79B9_7F4A_7C15)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A value in `0..n`, or 0 when `n` is 0.
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }

    /// True once in `n` calls on average.
    fn chance(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}
