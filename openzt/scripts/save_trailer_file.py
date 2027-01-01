"""Reads the trailer OpenZT appends to a saved zoo (`openzt/src/save_trailer.rs`)."""
import struct


def _reader(buf):
    at = 0

    def number(size=4):
        nonlocal at
        at += size
        return int.from_bytes(buf[at - size:at], "little")

    def string():
        nonlocal at
        size = number()
        at += size
        return buf[at - size:at].decode("latin-1")

    def take(size):
        nonlocal at
        at += size
        return buf[at - size:at]

    return number, string, take


def _read_ids(buf):
    number, string, _ = _reader(buf)
    ids = {}
    for _ in range(number()):
        key = number()
        number(1)
        ids[key] = string()
    return ids


def _read_content(buf):
    number, string, _ = _reader(buf)
    content = {}
    for _ in range(number()):
        type_key = string()
        content[type_key] = f"{string()} {string()}" if number(1) == 0 else string()
    return content


def trailer(path):
    """({id: key}, {type key: source}) of the trailer at the end of a save, or `None` if it has none."""
    data = path.read_bytes()
    if data[-8:] != b"OZTTRAIL":
        return None
    length = struct.unpack("<I", data[-12:-8])[0]
    payload = data[-12 - length:-12]
    number, string, take = _reader(payload)
    fmt = number()
    ids, content = {}, {}
    if fmt == 1:
        for _ in range(number()):
            key = number()
            number(1)
            ids[key] = string()
        for _ in range(number()):
            type_key = string()
            content[type_key] = f"{string()} {string()}" if number(1) == 0 else string()
        return ids, content
    if fmt == 3:
        for _ in range(number()):
            tag = take(4)
            version = number(2)
            _flags = number(2)
            sec_len = number(4)
            _crc = number(4)
            body = take(sec_len)
            if tag == b"SIDS" and version == 1:
                ids.update(_read_ids(body))
            elif tag == b"CONT" and version == 1:
                content.update(_read_content(body))
        return ids, content
    raise ValueError(f"{path.name}: unknown trailer format {fmt}")
