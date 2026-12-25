//! Capture/diff fixture for the entity types vanilla loads at boot, shared by every stage of `type-config-loaders-plan.md`.
//!
//! [`capture`] walks `BFWorldMgr`'s type array and renders every type of every class as text: its raw words, with each
//! string, vector and tree the type owns expanded to its contents and every heap address masked. The text is the same for
//! two vanilla boots of the same install, so [`diff`] of a baseline against a later capture shows only what a loader
//! changed. Take the baseline from a build with the ports switched off (`OPENZT_DETOURS_OFF=*,!resource_manager`, see
//! `detour_toggles.rs`), then re-run with the port installed and `OPENZT_TYPE_SNAPSHOT_BASELINE` naming the baseline file.
//! Set `OPENZT_TYPE_SNAPSHOT_POISON=1` for both runs: it fills every boot-time allocation with `0xA5`, so the bytes no
//! constructor or loader writes (padding, unused fields) are identical in both and a diff shows only what a loader wrote
//! differently. Poison makes the rest of the battery unreliable (vanilla reads fields it never initialised, and
//! `ZTANIMAL_CHECK_REPRODUCTION_SPAWN_LIVE` dies), so run snapshots with `OPENZT_TEST_ONLY=TYPE_SNAPSHOT_CAPTURE`.
//!
//! To attribute a diff to one port, switch off only that port's module (`OPENZT_DETOURS_OFF=ztscenerytype`) for the baseline
//! run, so every earlier stage's port stays in both and the diff is that stage's effect. With every port off against every
//! port on, the diff is the ports' deliberate zeroing of fields vanilla leaves unwritten (`BFEntityType`'s `+0x34`,
//! `ZTSceneryType`'s unwritten building and scenery bytes), which `bfentitytype/lifecycle.rs` and `ztscenerytype.rs` document.
//! Two baseline runs of the same install must agree before a diff means anything; they do with the tables below.
//!
//! The decoder recognises members by shape, not by a per-class table:
//! - a `{begin, end, capacity}` triple of ascending addresses over readable memory is a string or vector. Its contents
//!   are expanded, and nested triples inside it (a vector of strings, a vector of vectors) recursively;
//! - a `{head, size, comparator}` triple whose head heads a red-black tree that holds exactly `size` nodes is a map or
//!   set. Each node's first two payload words are rendered (the key and, for a map, the value). The comparator word is
//!   not rendered: its upper bytes are uninitialised;
//! - a pointer to a NUL-terminated printable string renders as that string, so interned names compare by content;
//! - any other heap address renders as `heap`, so a member this decoder cannot see is counted in
//!   [`ClassCoverage::unmapped_heap_words`] rather than silently ignored.
//!
//! Shape detection can misread a run of unrelated ascending pointers as a vector. [`FORCE_POINTERS`] lists ranges that
//! hold plain pointers, and [`FORCE_INTS`] ranges that hold integers which can look like addresses; add one when two vanilla
//! boots of the same install disagree.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use windows::Win32::System::Memory::{VirtualQuery, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS};

use crate::globals::{get_module_base, globals};
use crate::util::get_from_memory;

/// `(label, vtable rva, instance size)` for every type class the plan covers.
pub(crate) const CLASSES: &[(&str, u32, u32)] = &[
    ("BFEntityType", 0x0022_e28c, 0x100),
    ("BFOverlayType", 0x0022_e58c, 0x100),
    ("BFUnitType", 0x0022_e4d8, 0x144),
    ("ZTUnitType", 0x0022_e404, 0x1b4),
    ("ZTAnimalType", 0x0023_0268, 0x49c),
    ("ZTSceneryType", 0x0023_03f4, 0x168),
    ("ZTBuildingType", 0x0023_07e4, 0x254),
    ("ZTAmbientType", 0x0022_e1e8, 0x120),
    ("ZTFenceType", 0x0023_034c, 0x1a4),
    ("ZTFoodType", 0x0023_0544, 0x16c),
    ("ZTPathType", 0x0023_049c, 0x178),
    ("ZTRubbleType", 0x0023_073c, 0x170),
    ("ZTTankFilterType", 0x0023_0694, 0x1a4),
    ("ZTTankWallType", 0x0023_05ec, 0x1c4),
    ("ZTGuestType", 0x0022_e330, 0x2e8),
    ("ZTGuideType", 0x0022_e8ac, 0x20c),
    ("ZTKeeperType", 0x0022_e7d8, 0x218),
    ("ZTMaintType", 0x0022_e704, 0x214),
    ("ZTHelicopterType", 0x0022_e980, 0x1fc),
    ("ZTStaffType", 0x0022_e630, 0x1f4),
];

/// `(class, start offset, end offset)` ranges of plain pointers that must not be read as a string or vector.
/// `ZTAnimalType`'s four `*_names` words point into the type's own config tree and are not a triple, whatever their order.
const FORCE_POINTERS: &[(&str, u32, u32)] = &[
    ("ZTAnimalType", 0x48c, 0x49c),
    ("ZTSceneryType", 0x13c, 0x148),
    ("ZTBuildingType", 0x13c, 0x148),
    ("ZTBuildingType", 0x14c, 0x154),
    ("ZTBuildingType", 0x168, 0x16c),
    ("ZTBuildingType", 0x234, 0x23c),
    // `ZTUnitType`'s trick list: a pointer to a list's dummy head.
    ("ZTUnitType", 0x1ac, 0x1b0),
    ("ZTAnimalType", 0x1ac, 0x1b0),
    ("ZTGuestType", 0x1ac, 0x1b0),
    ("ZTStaffType", 0x1ac, 0x1b0),
    ("ZTGuideType", 0x1ac, 0x1b0),
    ("ZTKeeperType", 0x1ac, 0x1b0),
    ("ZTMaintType", 0x1ac, 0x1b0),
    ("ZTHelicopterType", 0x1ac, 0x1b0),
    // `ZTStaffType`'s `training_icon_list`, borrowed from the config file, directly ahead of the tooltip id vector.
    ("ZTStaffType", 0x1d8, 0x1dc),
    ("ZTGuideType", 0x1d8, 0x1dc),
    ("ZTKeeperType", 0x1d8, 0x1dc),
    ("ZTMaintType", 0x1d8, 0x1dc),
    ("ZTHelicopterType", 0x1d8, 0x1dc),
    // `ZTMaintType`'s `task_availability` `vector<bool>`: begin word, end word and end of storage. The word buffers they
    // point at hold bits, which read as text whenever the heap content happens to be printable.
    ("ZTMaintType", 0x200, 0x204),
    ("ZTMaintType", 0x208, 0x20c),
    ("ZTMaintType", 0x210, 0x214),
];

/// `(class, start offset, end offset)` ranges of integers (packed shorts, flags) that must print as hex: a value like
/// `0x850064` reads as a heap address whenever that address happens to be mapped, which differs between boots.
const FORCE_INTS: &[(&str, u32, u32)] = &[
    ("*", 0x5c, 0x64),
    ("ZTAnimalType", 0x10c, 0x110),
    ("ZTAnimalType", 0x154, 0x158),
    ("ZTSceneryType", 0x12c, 0x138),
    ("ZTBuildingType", 0x12c, 0x138),
    ("ZTFoodType", 0x12c, 0x138),
    ("ZTPathType", 0x12c, 0x138),
    ("ZTRubbleType", 0x12c, 0x138),
    ("ZTTankFilterType", 0x12c, 0x138),
    ("ZTTankWallType", 0x12c, 0x138),
    ("ZTFenceType", 0x12c, 0x138),
    ("ZTFenceType", 0x190, 0x19c),
];

/// Largest `end - begin` and `capacity - begin` a string or vector may span. A run of unrelated ascending pointers
/// reads as a vector spanning kilobytes of someone else's heap, so the limit is what keeps those out; no member of a
/// loaded type is near it.
const MAX_TRIPLE_BYTES: u32 = 0x800;
const MAX_TREE_NODES: u32 = 200_000;
const MAX_STRING: usize = 512;
const MAX_NESTED_WORDS: u32 = 256;
const MAX_NESTED_ELEMENT_WORDS: u32 = 8;
const MAX_DEPTH: u32 = 4;
const PAGE: u32 = 0x1000;

/// A word read that tolerates any alignment: a byte buffer's contents are not word-aligned, and debug builds abort on a
/// misaligned `read_volatile`.
fn read_u32(address: u32) -> u32 {
    unsafe { (address as *const u32).read_unaligned() }
}

struct Mem {
    image: (u32, u32),
    vtables: HashMap<u32, &'static str>,
    pages: HashMap<u32, bool>,
}

impl Mem {
    fn new() -> Self {
        let base = get_module_base("zoo.exe") as u32;
        let size_of_image = {
            let pe_offset: u32 = get_from_memory(base + 0x3c);
            get_from_memory::<u32>(base + pe_offset + 0x50)
        };
        Mem {
            image: (base, base + size_of_image),
            vtables: CLASSES.iter().map(|&(label, rva, _)| (base + rva, label)).collect(),
            pages: HashMap::new(),
        }
    }

    fn page_readable(&mut self, page: u32) -> bool {
        *self.pages.entry(page).or_insert_with(|| {
            let mut info = MEMORY_BASIC_INFORMATION::default();
            let got = unsafe { VirtualQuery(Some((page * PAGE) as *const _), &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
            got != 0 && info.State.0 == 0x1000 && (info.Protect & (PAGE_NOACCESS | PAGE_GUARD)).0 == 0
        })
    }

    fn readable(&mut self, address: u32, len: u32) -> bool {
        if address < 0x1_0000 {
            return false;
        }
        let Some(last) = address.checked_add(len.max(1) - 1) else {
            return false;
        };
        (address / PAGE..=last / PAGE).all(|page| self.page_readable(page))
    }

    fn word(&mut self, address: u32) -> Option<u32> {
        self.readable(address, 4).then(|| read_u32(address))
    }

    fn bytes(&mut self, address: u32, len: u32) -> Option<Vec<u8>> {
        self.readable(address, len).then(|| (0..len).map(|i| get_from_memory::<u8>(address + i)).collect())
    }

    fn in_image(&self, address: u32) -> bool {
        address >= self.image.0 && address < self.image.1
    }

    /// The NUL-terminated printable string at `address`, if there is one.
    fn c_string(&mut self, address: u32) -> Option<String> {
        if !self.readable(address, 1) {
            return None;
        }
        let mut out = String::new();
        for i in 0..MAX_STRING as u32 {
            if !self.readable(address + i, 1) {
                return None;
            }
            match get_from_memory::<u8>(address + i) {
                0 => return (!out.is_empty()).then_some(out),
                byte @ 0x20..=0x7e => out.push(byte as char),
                _ => return None,
            }
        }
        None
    }

    fn rva(&self, address: u32) -> u32 {
        address - self.image.0
    }
}

fn printable(bytes: &[u8]) -> bool {
    bytes.iter().all(|&byte| (0x20..=0x7e).contains(&byte))
}

fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join("")
}

fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Renders one word that is not part of a recognised member.
fn render_word(mem: &mut Mem, value: u32, unmapped_heap: &mut u32) -> String {
    if value == 0 {
        return "0".to_string();
    }
    if let Some(label) = mem.vtables.get(&value) {
        return format!("vtbl:{label}");
    }
    if value.to_le_bytes().iter().all(|&byte| byte <= 1) {
        return format!("{value:#x}");
    }
    if mem.readable(value, 1) {
        // A single character is more likely whatever a heap pointer happens to land on than a name.
        if let Some(text) = mem.c_string(value).filter(|text| text.len() >= 2) {
            return format!("s\"{text}\"");
        }
        if mem.in_image(value) {
            return format!("img+{:#x}", mem.rva(value));
        }
        if value % 4 == 0 {
            *unmapped_heap += 1;
            return "heap".to_string();
        }
    }
    format!("{value:#x}")
}

/// A `{begin, end, capacity}` triple at `address` over readable memory, as `(begin, end, capacity)`.
fn buffer_at(mem: &mut Mem, address: u32) -> Option<(u32, u32, u32)> {
    let (begin, end, cap) = (mem.word(address)?, mem.word(address + 4)?, mem.word(address + 8)?);
    if begin == 0 || begin > end || end > cap || cap - begin > MAX_TRIPLE_BYTES || mem.in_image(begin) {
        return None;
    }
    if !mem.readable(begin, (end - begin).max(1)) {
        return None;
    }
    // Four `char*` that happen to ascend look like a vector spanning the heap between them. A real string or vector whose
    // first byte starts a C string ends where that string does; a pointer to a name that ends elsewhere is a pointer.
    if end != begin {
        if let Some(text) = mem.c_string(begin).filter(|text| text.len() >= 2) {
            // A run of small ints (`0x2521` reads as `"!%"`) or heap pointers whose low bytes happen to be two
            // printable ASCII bytes followed by NUL (`0x0b003120` reads as `" 1"`) is a vector, not a C string.
            let small_ints = (end - begin) % 4 == 0
                && end - begin <= 0x100
                && mem.bytes(begin, end - begin).is_some_and(|content| content.chunks(4).all(|word| word[2] == 0 && word[3] == 0));
            let ptr_elements = (end - begin) % 4 == 0
                && end - begin <= 0x100
                && mem.bytes(begin, end - begin).is_some_and(|content| {
                    content.chunks(4).all(|word| {
                        let ptr = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
                        ptr >= 0x10000 && !mem.in_image(ptr) && mem.readable(ptr, 1)
                    })
                });
            if begin + text.len() as u32 != end && !small_ints && !ptr_elements {
                return None;
            }
        }
    }
    let content = mem.bytes(begin, end - begin)?;
    let string_like = printable(&content) && (end == cap || mem.bytes(end, 1)? == [0]);
    let word_like = (end - begin) % 4 == 0;
    (string_like || word_like).then_some((begin, end, cap))
}

/// The node addresses of a tree headed at `head` if it holds exactly `size` nodes, in key order.
fn tree_nodes(mem: &mut Mem, head: u32, size: u32) -> Option<Vec<u32>> {
    if size > MAX_TREE_NODES || !mem.readable(head, 0x10) || mem.in_image(head) {
        return None;
    }
    let (root, left, right) = (mem.word(head + 4)?, mem.word(head + 8)?, mem.word(head + 0xc)?);
    if size == 0 {
        return (root == 0 && left == head && right == head).then(Vec::new);
    }
    if root == 0 || left == head || right == head {
        return None;
    }
    let mut nodes = Vec::new();
    let mut stack = Vec::new();
    let mut current = root;
    loop {
        while current != 0 {
            if nodes.len() as u32 + stack.len() as u32 > size || !mem.readable(current, 0x18) {
                return None;
            }
            stack.push(current);
            current = read_u32(current + 8);
        }
        let Some(node) = stack.pop() else { break };
        nodes.push(node);
        current = read_u32(node + 0xc);
    }
    (nodes.len() as u32 == size).then_some(nodes)
}

fn tree_at(mem: &mut Mem, address: u32) -> Option<(u32, Vec<u32>)> {
    let (head, size) = (mem.word(address)?, mem.word(address + 4)?);
    if head == 0 {
        return None;
    }
    tree_nodes(mem, head, size).map(|nodes| (size, nodes))
}

struct Decoder<'a> {
    mem: &'a mut Mem,
    unmapped_heap: u32,
    /// Offsets (within the struct) that hold plain pointers.
    plain: Vec<(u32, u32)>,
    /// Offsets that hold integers.
    ints: Vec<(u32, u32)>,
    is_building_type: bool,
}

fn ranges_for(table: &[(&str, u32, u32)], class: &str) -> Vec<(u32, u32)> {
    table.iter().filter(|&&(label, _, _)| label == "*" || label == class).map(|&(_, start, end)| (start, end)).collect()
}

impl<'a> Decoder<'a> {
    fn for_class(mem: &'a mut Mem, class: &str) -> Self {
        Decoder {
            mem,
            unmapped_heap: 0,
            plain: ranges_for(FORCE_POINTERS, class),
            ints: ranges_for(FORCE_INTS, class),
            is_building_type: class == "ZTBuildingType",
        }
    }

    /// Renders a buffer's contents on one line, without its capacity.
    fn buffer_contents(&mut self, begin: u32, end: u32, depth: u32) -> String {
        let len = end - begin;
        let Some(bytes) = self.mem.bytes(begin, len) else { return "<unreadable>".to_string() };
        // A vector of strings or vectors whose heap addresses happen to be all printable bytes is not text: rendering it
        // as text puts addresses, which differ between loads, into the snapshot.
        let holds_buffers = len > 0 && len % 12 == 0 && (0..len / 12).all(|index| buffer_at(self.mem, begin + index * 12).is_some());
        if !holds_buffers && printable(&bytes) && len as usize <= MAX_STRING {
            return format!("s\"{}\"", String::from_utf8_lossy(&bytes));
        }
        // A long run of words inside a vector's element is nearly always a false triple over someone else's heap, whose
        // contents (stale pointers, partly written flags) differ between boots; only its length is stable.
        let nested_limit = if depth == 0 { MAX_NESTED_WORDS } else { MAX_NESTED_ELEMENT_WORDS };
        if len % 4 == 0 && depth < MAX_DEPTH && len / 4 <= nested_limit {
            return format!("[{}]", self.inline_words(begin, len / 4, depth + 1, false));
        }
        if len <= 64 {
            return format!("bytes {}", hex_bytes(&bytes));
        }
        if depth > 0 {
            return format!("words[{}]", len / 4);
        }
        format!("bytes[{len}] fnv={:016x}", fnv(&hex_bytes(&bytes)))
    }

    /// Renders `count` words at `address` on one line, recognising nested members.
    /// When `mask_slot_type_padding` is set, word 18 (`+0x48`) of each 34-word (`0x88`-byte) `ZTBuildingType::SlotType`
    /// is masked to its low 16 bits (`exit_on_water`, `exit_on_land`), dropping the two uninitialised padding bytes at
    /// `+0x4a..+0x4c` that vanilla's copy constructor (`0x0045f0b7`) never writes.
    fn inline_words(&mut self, address: u32, count: u32, depth: u32, mask_slot_type_padding: bool) -> String {
        let mut parts = Vec::new();
        let mut index = 0;
        while index < count {
            let at = address + index * 4;
            if index + 3 <= count {
                if let Some((begin, end, cap)) = buffer_at(self.mem, at) {
                    let contents = self.buffer_contents(begin, end, depth);
                    parts.push(format!("buf cap={} {contents}", cap - begin));
                    index += 3;
                    continue;
                }
            }
            let value = read_u32(at);
            if mask_slot_type_padding && index % 34 == 18 {
                parts.push(format!("{:#x}", value & 0xffff));
            } else {
                parts.push(render_word(self.mem, value, &mut self.unmapped_heap));
            }
            index += 1;
        }
        parts.join(" ")
    }

    fn render_tree(&mut self, size: u32, nodes: &[u32]) -> String {
        let mut out = format!("tree n={size}");
        let counted = self.unmapped_heap;
        for &node in nodes {
            let key = read_u32(node + 0x10);
            let value = read_u32(node + 0x14);
            let (key, value) = (render_word(self.mem, key, &mut self.unmapped_heap), render_word(self.mem, value, &mut self.unmapped_heap));
            let _ = write!(out, " {{{key} {value}}}");
        }
        self.unmapped_heap = counted;
        out
    }

    fn is_plain(&self, offset: u32) -> bool {
        self.plain.iter().any(|&(start, end)| offset >= start && offset < end)
    }

    fn is_int(&self, offset: u32) -> bool {
        self.ints.iter().any(|&(start, end)| offset >= start && offset < end)
    }

    /// One line per non-zero word or recognised member of the struct at `address`.
    fn struct_lines(&mut self, address: u32, size: u32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut offset = 0;
        while offset < size {
            let at = address + offset;
            let plain = self.is_plain(offset);
            let int = self.is_int(offset);
            if !plain && !int && offset + 12 <= size {
                if let Some((begin, end, cap)) = buffer_at(self.mem, at) {
                    let len = end - begin;
                    let contents = if self.is_building_type && offset == BUILDING_SLOTS && len > 0 && len % 0x88 == 0 && len / 4 <= MAX_NESTED_WORDS {
                        format!("[{}]", self.inline_words(begin, len / 4, 1, true))
                    } else {
                        self.buffer_contents(begin, end, 0)
                    };
                    lines.push(format!("+{offset:#05x} buf cap={} {contents}", cap - begin));
                    offset += 12;
                    continue;
                }
                if let Some((tree_size, nodes)) = tree_at(self.mem, at) {
                    let text = self.render_tree(tree_size, &nodes);
                    lines.push(format!("+{offset:#05x} {text}"));
                    offset += 12;
                    continue;
                }
            }
            let value = read_u32(at);
            if value != 0 {
                let text = if int {
                    format!("{value:#x}")
                } else if plain {
                    self.plain_word(value)
                } else {
                    render_word(self.mem, value, &mut self.unmapped_heap)
                };
                lines.push(format!("+{offset:#05x} {text}"));
            }
            offset += 4;
        }
        lines
    }

    fn plain_word(&mut self, value: u32) -> String {
        if self.mem.readable(value, 1) {
            "ptr".to_string()
        } else {
            format!("{value:#x}")
        }
    }
}

/// One loaded type.
pub(crate) struct TypeRecord {
    pub class: &'static str,
    pub name: String,
    pub subtype: String,
    pub address: u32,
    pub size: u32,
    pub lines: Vec<String>,
    pub unmapped_heap_words: u32,
}

impl TypeRecord {
    /// The record's identity, independent of where it sits in the array or in memory.
    pub(crate) fn key(&self) -> String {
        format!("{} {}/{}", self.class, self.name, self.subtype)
    }

    fn digest(&self) -> u64 {
        fnv(&strip_capacity(&self.lines.join("\n")))
    }
}

/// Every loaded type, in type-array order.
pub(crate) struct TypeSnapshot {
    pub types: Vec<TypeRecord>,
}

/// Per-class counts of what a capture covers.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ClassCoverage {
    pub types: usize,
    pub unmapped_heap_words: u32,
}

/// What the loaded types cover, for the loaders' stages to know what the fixture can and cannot exercise.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Coverage {
    pub classes: BTreeMap<String, ClassCoverage>,
    pub building_types_with_slots: usize,
    pub building_types_with_upgrades: usize,
    pub user_types: usize,
    pub unknown_vtable_types: usize,
}

const BUILDING_SLOTS: u32 = 0x1ac;
const BUILDING_UPGRADES: u32 = 0x168;
const USER_DATA: u32 = 0x78;

fn read_string(address: u32) -> String {
    let (begin, end): (u32, u32) = (get_from_memory(address), get_from_memory(address + 4));
    if begin == 0 || end < begin || end - begin > 256 {
        return "?".to_string();
    }
    String::from_utf8_lossy(&(begin..end).map(get_from_memory::<u8>).collect::<Vec<_>>()).into_owned()
}

/// Reads every loaded type. Only reads memory; allocates nothing in the game.
pub(crate) fn capture() -> TypeSnapshot {
    capture_world(globals().ztworldmgr_ptr() as u32)
}

/// [`capture`] over the `ZTWorldMgr` at `world_ptr`, whatever `GLOBAL_ZTWorldMgr` currently points at.
pub(crate) fn capture_world(world_ptr: u32) -> TypeSnapshot {
    let mut mem = Mem::new();
    let world = unsafe { &*(world_ptr as *const crate::ztworldmgr::ZTWorldMgr) };
    let mut types = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type == 0 {
            continue;
        }
        let vtable: u32 = get_from_memory(entity_type);
        let (class, size) = CLASSES
            .iter()
            .find(|&&(_, rva, _)| mem.image.0 + rva == vtable)
            .map(|&(label, _, size)| (label, size))
            .unwrap_or(("UnknownType", 0x100));
        let mut decoder = Decoder::for_class(&mut mem, class);
        let lines = decoder.struct_lines(entity_type, size);
        let unmapped_heap_words = decoder.unmapped_heap;
        types.push(TypeRecord {
            class,
            name: read_string(entity_type + 0x98),
            subtype: read_string(entity_type + 0xa4),
            address: entity_type,
            size,
            lines,
            unmapped_heap_words,
        });
    }
    TypeSnapshot { types }
}

impl TypeSnapshot {
    /// The snapshot as text: one header line per type followed by its indented lines.
    pub(crate) fn render(&self) -> String {
        let mut out = String::from("# openzt type snapshot v1\n");
        for record in &self.types {
            let _ = writeln!(out, "type {} size={:#x} digest={:016x}", record.key(), record.size, record.digest());
            for line in &record.lines {
                let _ = writeln!(out, "  {line}");
            }
        }
        out
    }

    pub(crate) fn coverage(&self) -> Coverage {
        let mut coverage = Coverage::default();
        for record in &self.types {
            let class = coverage.classes.entry(record.class.to_string()).or_default();
            class.types += 1;
            class.unmapped_heap_words += record.unmapped_heap_words;
            if record.class == "UnknownType" {
                coverage.unknown_vtable_types += 1;
            }
            let address = record.address;
            if record.class == "ZTBuildingType" {
                let (begin, end): (u32, u32) = (get_from_memory(address + BUILDING_SLOTS), get_from_memory(address + BUILDING_SLOTS + 4));
                if end > begin {
                    coverage.building_types_with_slots += 1;
                }
                let head: u32 = get_from_memory(address + BUILDING_UPGRADES);
                if head != 0 && get_from_memory::<u32>(head) != head {
                    coverage.building_types_with_upgrades += 1;
                }
            }
            if get_from_memory::<u32>(address + USER_DATA) != 0 {
                coverage.user_types += 1;
            }
        }
        coverage
    }
}

/// Removes every ` cap=N` token: a string's or vector's capacity depends on how it grew, not on what it holds.
pub(crate) fn strip_capacity(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(" cap=") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 5..];
        let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
        rest = &tail[digits..];
    }
    out.push_str(rest);
    out
}

fn parse(text: &str, ignore_capacity: bool) -> (Vec<String>, BTreeMap<String, Vec<String>>) {
    let mut order = Vec::new();
    let mut types: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if let Some(header) = line.strip_prefix("type ") {
            let key = header.split(" size=").next().unwrap_or(header).to_string();
            let key = if types.contains_key(&key) { format!("{key}#dup{}", order.len()) } else { key };
            order.push(key.clone());
            types.insert(key.clone(), Vec::new());
            current = Some(key);
        } else if let (Some(key), Some(body)) = (&current, line.strip_prefix("  ")) {
            let body = if ignore_capacity { strip_capacity(body) } else { body.to_string() };
            types.get_mut(key).unwrap().push(body);
        }
    }
    (order, types)
}

/// The differences between two renderings, matched type by type. Empty when they agree. At most `limit` messages.
pub(crate) fn diff(baseline: &str, current: &str, ignore_capacity: bool, limit: usize) -> Vec<String> {
    let (_, base) = parse(baseline, ignore_capacity);
    let (_, cur) = parse(current, ignore_capacity);
    let mut messages = Vec::new();
    let mut push = |message: String| {
        if messages.len() < limit {
            messages.push(message);
        }
    };
    for key in base.keys().filter(|key| !cur.contains_key(*key)) {
        push(format!("{key}: only in the baseline"));
    }
    for key in cur.keys().filter(|key| !base.contains_key(*key)) {
        push(format!("{key}: only in the capture"));
    }
    for (key, base_lines) in &base {
        let Some(cur_lines) = cur.get(key) else { continue };
        if base_lines == cur_lines {
            continue;
        }
        let mut shown = 0;
        for line in base_lines.iter().filter(|line| !cur_lines.contains(line)) {
            if shown < 3 {
                push(format!("{key}: baseline {line}"));
            }
            shown += 1;
        }
        for line in cur_lines.iter().filter(|line| !base_lines.contains(line)) {
            if shown < 6 {
                push(format!("{key}: capture  {line}"));
            }
            shown += 1;
        }
    }
    messages
}

/// Decodes the struct of `size` bytes at `address` the way [`capture`] decodes a type of `class` (for fixtures).
pub(crate) fn decode_struct(address: u32, size: u32, class: &str) -> Vec<String> {
    let mut mem = Mem::new();
    Decoder::for_class(&mut mem, class).struct_lines(address, size)
}
