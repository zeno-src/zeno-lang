#!/usr/bin/env python3
"""Write examples/image/image.bin.

image.bin stands for a firmware image that came over a wire, with what
its sender says about it at its own end, as a real image carries it:

- the body, 4,096 bytes that look like code, made the same way every
  time (a xorshift of 32 bits from a fixed seed), so the example needs
  nothing from outside;
- the tail, 40 bytes: the body's length (4 bytes) and CRC-32 (4 bytes),
  both low byte first as a Cortex-M keeps them, and its SHA-256 (32
  bytes).

    python3 tools/image.py          write the file
    python3 tools/image.py --check  say whether it is as written
"""
import hashlib
import struct
import sys
import zlib
from pathlib import Path

FOLDER = Path(__file__).resolve().parent.parent / "examples" / "image"
LENGTH = 4096


def image():
    state, out = 0x2545F491, bytearray()
    while len(out) < LENGTH:
        state ^= (state << 13) & 0xFFFFFFFF
        state ^= state >> 17
        state ^= (state << 5) & 0xFFFFFFFF
        out += struct.pack("<I", state)
    return bytes(out[:LENGTH])


def sums(data):
    return struct.pack("<II", len(data), zlib.crc32(data)) + hashlib.sha256(data).digest()


def main():
    data = image()
    wanted = {"image.bin": data + sums(data)}
    if "--check" in sys.argv:
        wrong = [name for name, content in wanted.items() if not (FOLDER / name).exists() or (FOLDER / name).read_bytes() != content]
        print("as written" if not wrong else "not as written: " + ", ".join(wrong))
        return 1 if wrong else 0
    for name, content in wanted.items():
        (FOLDER / name).write_bytes(content)
    print(f"image.bin: a body of {len(data)} bytes, crc32 {zlib.crc32(data):08x}, sha256 {hashlib.sha256(data).hexdigest()}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
