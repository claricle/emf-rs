#!/usr/bin/env python3
"""Generates the synthetic WMF/EMF/EMF+ fixtures used by the emf test-suite.

Every file is written deterministically (no clock, no randomness), so
re-running this script never produces a diff. The corrupt variants are
derived from `minimal.emf` by a single deliberate defect each, which gives
the error-taxonomy tests a one-defect-per-file corpus.

Run from anywhere:  python3 crates/eikogram-emf-core/tests/fixtures/gen/synthesize.py
"""

import os
import struct

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.abspath(os.path.join(HERE, "..", "synth"))

EMR_HEADER = 1
EMR_POLYGON16 = 86
EMR_SETPIXELV = 15
EMR_RECTANGLE = 43
EMR_MOVETOEX = 27
EMR_LINETO = 54
EMR_CREATEPEN = 38
EMR_SELECTOBJECT = 37
EMR_DELETEOBJECT = 40
EMR_COMMENT = 70
EMR_EOF = 14
EMF_SIGNATURE = 0x464D4520  # " EMF" read as a little-endian uint32

EMFPLUS_HEADER = 0x4001
EMFPLUS_END_OF_FILE = 0x4002
EMFPLUS_GET_DC = 0x4004
EMFPLUS_DRAW_LINES = 0x400D
EMFPLUS_COMMENT_ID = 0x2B464D45  # "EMF+" read as a little-endian uint32


def u16(value):
    return struct.pack("<H", value & 0xFFFF)


def i16(value):
    return struct.pack("<h", value)


def u32(value):
    return struct.pack("<I", value & 0xFFFFFFFF)


def i32(value):
    return struct.pack("<i", value)


def f32(value):
    return struct.pack("<f", value)


def rect(left, top, right, bottom):
    return i32(left) + i32(top) + i32(right) + i32(bottom)


def point_l(x, y):
    return i32(x) + i32(y)


def point_s(x, y):
    return i16(x) + i16(y)


def emf_record(record_type, body):
    size = 8 + len(body)
    assert size % 4 == 0, "EMF records must be 4-byte aligned"
    return u32(record_type) + u32(size) + body


def emf_header(bounds, frame, total_bytes, record_count, handles, body=b""):
    """EmfMetafileHeader (88-byte fixed part) plus an optional variable part."""
    body = (rect(*bounds) + rect(*frame) + u32(EMF_SIGNATURE) + u32(0x00010000) +
            u32(total_bytes) + u32(record_count) + u16(handles) + u16(0) +
            u32(0) + u32(0) + u32(0) +            # nDescription/offDescription/nPalEntries
            i32(1920) + i32(1080) + i32(508) + i32(286)) + body
    return u32(EMR_HEADER) + u32(8 + len(body)) + body


def emf_eof(palette_entries=()):
    body = u32(len(palette_entries)) + u32(16 if palette_entries else 0)
    for red, green, blue in palette_entries:
        body += bytes((0, blue, green, red))
    body += u32(8 + len(body) + 4)  # SizeLast
    return emf_record(EMR_EOF, body)


def emf_comment(payload):
    body = u32(4 + len(payload)) + u32(EMFPLUS_COMMENT_ID) + payload
    padding = (-len(body)) % 4
    return emf_record(EMR_COMMENT, body + b"\x00" * padding)


def emfplus_record(record_type, flags, data):
    size = 12 + len(data)
    assert size % 4 == 0, "EMF+ records must be 4-byte aligned"
    return u16(record_type) + u16(flags) + u32(size) + u32(len(data)) + data


def minimal_emf_records():
    """Header plus a spread of the record types the model decodes."""
    points = point_s(10, 10) + point_s(40, 10) + point_s(40, 40)
    return [
        emf_record(EMR_MOVETOEX, point_l(10, 10)),
        emf_record(EMR_LINETO, point_l(40, 40)),
        emf_record(EMR_POLYGON16, rect(10, 10, 40, 40) + u32(3) + points),
        emf_record(EMR_RECTANGLE, rect(5, 5, 45, 45)),
        emf_record(EMR_SETPIXELV, point_l(7, 9) + bytes((0x11, 0x22, 0x33, 0x00))),
        emf_record(EMR_CREATEPEN, u32(1) + u32(0) + point_l(2, 0) + bytes((0xFF, 0x00, 0x00, 0x00))),
        emf_record(EMR_SELECTOBJECT, u32(1)),
        emf_record(EMR_DELETEOBJECT, u32(1)),
    ]


def build_minimal_emf():
    records = minimal_emf_records()
    eof = emf_eof()
    body = records + [eof]
    total = 88 + sum(len(record) for record in body)
    header = emf_header((5, 5, 45, 45), (0, 0, 1350, 1350), total, 1 + len(body), 1)
    return header + b"".join(body)


def build_emfplus_dual_emf():
    """EMF+ Dual: one EMR_COMMENT_EMFPLUS carrying a whole EMF+ stream."""
    header = emfplus_record(EMFPLUS_HEADER, 0x0001,  # D flag: EMF+ Dual
                            u32(0xDBC01 << 12 | 0x0001) + u32(0x00000001) + u32(96) + u32(96))
    draw_lines = emfplus_record(
        EMFPLUS_DRAW_LINES, 0x0000,
        u32(0) + u32(3) + f32(1.0) + f32(2.0) + f32(3.0) + f32(4.0) + f32(5.0) + f32(6.0))
    get_dc = emfplus_record(EMFPLUS_GET_DC, 0x0000, b"")
    eof_plus = emfplus_record(EMFPLUS_END_OF_FILE, 0x0000, b"")
    comment = emf_comment(header + draw_lines + get_dc + eof_plus)
    eof = emf_eof()
    total = 88 + len(comment) + len(eof)
    return emf_header((0, 0, 3, 6), (0, 0, 90, 180), total, 3, 0) + comment + eof


def wmf_record(function, params):
    size_words = 3 + len(params) // 2
    return u32(size_words) + u16(function) + params


def wmf_eof():
    return wmf_record(0x0000, b"")


def wmf_body():
    """Shared WMF record sequence: pen, polygon, polyline, ellipse, pixel."""
    return [
        # Pen object: PenStyle, PointS width, ColorRef.
        wmf_record(0x01FA, u16(0) + point_s(2, 0) + bytes((0xFF, 0x00, 0x00, 0x00))),
        # LogBrush object: BrushStyle, ColorRef, BrushHatch.
        wmf_record(0x02FC, u16(0) + bytes((0xFF, 0x00, 0x00, 0x00)) + u16(0)),
        wmf_record(0x012D, u16(0)),                                              # SELECTOBJECT
        wmf_record(0x0324, i16(3) + point_s(1, 2) + point_s(30, 2) + point_s(30, 20)),  # POLYGON
        wmf_record(0x0325, i16(2) + point_s(0, 0) + point_s(50, 50)),           # POLYLINE
        wmf_record(0x0418, i16(40) + i16(60) + i16(10) + i16(20)),              # ELLIPSE
        wmf_record(0x041F, bytes((0x12, 0x34, 0x56, 0x00)) + i16(9) + i16(8)),  # SETPIXEL
    ]


def wmf_header(metafile_type, total_words, objects, max_record_words):
    return (u16(metafile_type) + u16(9) + u16(0x0300) + u32(total_words) +
            u16(objects) + u32(max_record_words) + u16(0))


def wmf_placeable(checksum=None):
    """22-byte APM header. `checksum` overrides the computed XOR checksum."""
    fields = (u32(0x9AC6CDD7) + u16(0) + i16(-100) + i16(-200) + i16(300) + i16(400) +
              u16(1440) + u32(0))
    words = struct.unpack("<10H", fields)
    computed = 0
    for word in words:
        computed ^= word
    return fields + u16(computed if checksum is None else checksum)


def build_wmf(placeable):
    body = wmf_body() + [wmf_eof()]
    records = b"".join(body)
    total_words = 9 + len(records) // 2
    max_record = max(len(record) // 2 for record in body)
    data = wmf_header(2 if placeable else 1, total_words, 2, max_record) + records
    if placeable:
        data = wmf_placeable() + data
    return data


def build_wmf_bad_checksum():
    body = wmf_body() + [wmf_eof()]
    records = b"".join(body)
    total_words = 9 + len(records) // 2
    max_record = max(len(record) // 2 for record in body)
    return (wmf_placeable(checksum=0x1234) + wmf_header(2, total_words, 2, max_record) +
            records)


def patch(data, offset, replacement):
    mutated = bytearray(data)
    mutated[offset:offset + len(replacement)] = replacement
    return bytes(mutated)


def second_record_offset(data):
    """File offset of the record that follows the EMR_HEADER record."""
    return struct.unpack_from("<I", data, 4)[0]


def build_corrupt_emf_variants(minimal):
    """One deliberate framing defect per file, all derived from `minimal.emf`."""
    at = second_record_offset(minimal)
    eof_at = len(minimal) - struct.unpack_from("<I", minimal, len(minimal) - 4)[0]
    return {
        # Signature at 0x28 is not " EMF".
        "bad-signature.emf": patch(minimal, 0x28, u32(0x464D4521)),
        # The header record claims far more bytes than the file holds.
        "header-size-too-large.emf": patch(minimal, 4, u32(59296)),
        # nDescription names a string that starts past the header record.
        "description-out-of-range.emf": patch(patch(minimal, 0x3C, u32(4)), 0x40, u32(84)),
        # A record size below the 8-byte header length.
        "record-size-too-small.emf": patch(minimal, at + 4, u32(4)),
        # A record size that is not a multiple of four.
        "record-size-unaligned.emf": patch(minimal, at + 4, u32(9)),
        # A record size that runs past the end of the input.
        "record-size-past-eof.emf": patch(minimal, at + 4, u32(0x00100000)),
        # The file ends in the middle of a record.
        "truncated-record.emf": minimal[:-4],
        # Bytes after EMR_EOF.
        "trailing-bytes.emf": minimal + b"\x00\x00\x00\x00",
        # EMR_EOF removed.
        "missing-eof.emf": minimal[:eof_at],
        # A truncated 6-byte tail where a record header belongs.
        "truncated-record-header.emf": minimal[:-2],
    }


def build_corrupt_wmf_variants(placeable, standard):
    body_offset = 22 + 18
    eof_at = len(placeable) - 6
    return {
        "wmf-placeable-truncated-header.wmf": placeable[:18],
        "wmf-record-size-too-small.wmf": patch(placeable, body_offset, u32(2)),
        # A size that is legal framing but too small for the record's own
        # parameters: the walk loses sync and reports the next record.
        "wmf-record-size-understates-params.wmf": patch(placeable, body_offset, u32(4)),
        "wmf-record-size-past-eof.wmf": patch(placeable, body_offset, u32(0x0000FFFF)),
        "wmf-truncated-record.wmf": placeable[:-3],
        "wmf-missing-eof.wmf": placeable[:eof_at],
        "wmf-trailing-bytes.wmf": placeable + b"\x00\x00\x00\x00\x00\x00",
        # Header defects on a placeable metafile: the placeable key still
        # identifies the format, so the header validation is what rejects them.
        "wmf-bad-header-size.wmf": patch(placeable, 22 + 2, u16(8)),
        "wmf-bad-version.wmf": patch(placeable, 22 + 4, u16(0x0500)),
        "wmf-bad-metafile-type.wmf": patch(placeable, 22, u16(3)),
        # Without a placeable key, a broken META_HEADER is indistinguishable
        # from input that is not a metafile at all.
        "wmf-standard-bad-header-size.wmf": patch(standard, 2, u16(8)),
    }


def main():
    os.makedirs(OUT, exist_ok=True)
    minimal = build_minimal_emf()
    files = {
        "minimal.emf": minimal,
        "emfplus-dual.emf": build_emfplus_dual_emf(),
        "placeable-polygon.wmf": build_wmf(placeable=True),
        "standard-polygon.wmf": build_wmf(placeable=False),
        "placeable-bad-checksum.wmf": build_wmf_bad_checksum(),
    }
    files.update(build_corrupt_emf_variants(minimal))
    files.update(build_corrupt_wmf_variants(build_wmf(placeable=True),
                                            build_wmf(placeable=False)))
    for name, data in sorted(files.items()):
        path = os.path.join(OUT, name)
        with open(path, "wb") as handle:
            handle.write(data)
        print("%-34s %6d bytes" % (name, len(data)))


if __name__ == "__main__":
    main()
