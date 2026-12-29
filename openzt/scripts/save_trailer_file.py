"""Reads the trailer OpenZT appends to a saved zoo (`openzt/src/save_trailer.rs`)."""
import struct


def trailer(path):
    """({id: key}, {type key: source}) of the trailer at the end of a save, or `None` if it has none."""
    data = path.read_bytes()
    if data[-8:] != b"OZTTRAIL":
        return None
    length = struct.unpack("<I", data[-12:-8])[0]
    payload, at = data[-12 - length:-12], 0

    def number(size=4):
        nonlocal at
        at += size
        return int.from_bytes(payload[at - size:at], "little")

    def string():
        nonlocal at
        size = number()
        at += size
        return payload[at - size:at].decode("latin-1")

    # Format 2 goes on with mods' saved state, which nothing here reads.
    if number() not in (1, 2):
        raise ValueError(f"{path.name}: unknown trailer format")
    ids, content = {}, {}
    for _ in range(number()):
        key = number()
        number(1)
        ids[key] = string()
    for _ in range(number()):
        type_key = string()
        content[type_key] = f"{string()} {string()}" if number(1) == 0 else string()
    return ids, content
