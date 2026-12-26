"""Reproduce the shipped binary from the pinned, numeric-only v1 export."""

import argparse
import hashlib
import struct
from io import BytesIO
from pathlib import Path

ORIGINAL = "3cdea804a07036c9cbd90a09d7c71e1019c44d02b27d7f18b8082468ea74c452"
COMPACT = "2044add190e376727d44c83bfbaabb22b9d6d356abd5f7a99289faae8030c385"


def compact(source):
    if hashlib.sha256(source).hexdigest() != ORIGINAL:
        raise ValueError("expected the pinned v1 export")
    stream = BytesIO(source[:-32])
    result = bytearray(stream.read(7) + b"\x02")
    stream.read(1)
    header = stream.read(16)
    _, groups, total, _ = struct.unpack("<4I", header)
    result.extend(header)

    def narrow(count):
        while count:
            n = min(8192, count)
            chunk = struct.unpack(f"<{n}d", stream.read(8 * n))
            result.extend(struct.pack(f"<{n}f", *chunk))
            count -= n

    narrow(241 * 3)
    for _ in range(groups):
        size = stream.read(8)
        n, m = struct.unpack("<II", size)
        result.extend(size)
        # Preserve the permutation and every binary64 chart coordinate.
        result.extend(stream.read(m * (4 + 13 * 8)))
        narrow(n * 107)
        narrow(n * m * 3)
    narrow(total * (41 + 15) * 3)
    result.extend(hashlib.sha256(result).digest())
    if stream.read(1) or hashlib.sha256(result).hexdigest() != COMPACT:
        raise ValueError("unexpected compact model")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path, help="new file only")
    args = parser.parse_args()
    data = compact(args.source.read_bytes())
    with args.output.open("xb") as writer:
        writer.write(data)
