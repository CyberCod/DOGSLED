import struct
import zlib
from pathlib import Path

w, h = 128, 128
raw = b"".join([b"\x00\x56\x9c\xd6" * w for _ in range(h)])


def chunk(tag: bytes, data: bytes) -> bytes:
    return (
        struct.pack(">I", len(data))
        + tag
        + data
        + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    )


ihdr = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
png = (
    b"\x89PNG\r\n\x1a\n"
    + chunk(b"IHDR", ihdr)
    + chunk(b"IDAT", zlib.compress(raw))
    + chunk(b"IEND", b"")
)
out = Path(__file__).resolve().parent.parent / "src-tauri" / "icons" / "icon.png"
out.parent.mkdir(parents=True, exist_ok=True)
out.write_bytes(png)
