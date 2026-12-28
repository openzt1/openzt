//! Real vanilla against the ports for type and object constructors, loaders, and the guest arrival path.
//!
//! - `BFBSCALL_FIXTURE`: `BFBSCall`'s constructor, `save` and `load` over Rust-owned memory, files redirected.
//! - `ZTSHOWSCRIPTITEM_CONSTRUCTOR`: the script item constructor over filled memory.
//! - `ZTSHOWINFO_COPY_CONSTRUCTOR_LIVE`: the copy constructor over a populated show info.
//! - `ENTITY_CONSTRUCTORS_LIVE`: the animal and guest constructors over live types.
//! - `BFENTITYTYPE_CHECK_TYPE_LIVE`, `ZTFOODTYPE_CREATE_LIVE`: type lookups through the world manager.
//! - `ZTCHEAT_GUEST_ENTERS_LIVE`, `ZOOSTATUS_CREATE_GUEST_LIVE`: the guest arrival path. The world manager's vtable is
//!   replaced for the call, so entities the call would add are recorded and deleted instead.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use openzt_detour::generated::{
    bfbscall, bfentitytype::CHECK_TYPE, standalone::{FLYINGOBJECT, OPERATOR_NEW}, ztanimal, ztcheat::GUEST_ENTERS, ztfoodtype, ztguest,
    zoostatus::F_CREATE_GUEST, ztshowinfo::CONSTRUCTOR_0 as SHOW_INFO_COPY_CONSTRUCTOR, ztshowscriptitem,
};

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::string_state;
use super::load_equivalence::strict_pointer;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::reimplementation_tests::io_redirect;
use crate::sound::Sound;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{free_buffer, object_bytes, VanillaString};
use crate::{ztanimal::ANIMAL_SIZE, ztguest::GUEST_SIZE, ztshowinfo};

const MAX_FAILURES: usize = 30;
const GUARD_WORD: u32 = 0xc0de_c0de;
const GUARD_WORDS: usize = 4;

const ENTITY_ID_COUNTER_RVA: u32 = 0x0023_8738;
const RAND_SEED_RVA: u32 = 0x0023_8060;
const GAME_MGR_RVA: u32 = 0x0023_8048;
const GAME_MGR_SIZE: u32 = 0x11b0;
const ENTITY_DELETE_SLOT: u32 = 0x18;
const ENTITY_TYPE: u32 = 0x128;
const WORLD_ADD_ENTITY_SLOT: usize = 0x18 / 4;
const WORLD_VTABLE_WORDS: u32 = 0x80;
const AMBIENT_VECTOR: u32 = 0x20c;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn byte(address: u32) -> u8 {
    get_from_memory(address)
}

fn words(address: u32, bytes: u32) -> Vec<u32> {
    (0..bytes / 4).map(|index| word(address + index * 4)).collect()
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, vanilla: T, port: T) {
    if vanilla != port && failures.len() < MAX_FAILURES {
        let mut message = format!("{label}: vanilla {vanilla:x?} != port {port:x?}");
        message.truncate(600);
        failures.push(message);
    }
}

fn require(failures: &mut Vec<String>, label: &str, condition: bool) {
    if !condition && failures.len() < MAX_FAILURES {
        failures.push(label.to_string());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pole {
    Vanilla,
    Port,
}

const POLES: [Pole; 2] = [Pole::Vanilla, Pole::Port];

/// Runs `case` once per pole and compares what it observed.
fn both<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, mut case: impl FnMut(Pole) -> T) -> T {
    let [vanilla, port] = POLES.map(&mut case);
    if vanilla != port && failures.len() < MAX_FAILURES {
        let mut message = format!("{label}: port {port:x?} != vanilla {vanilla:x?}");
        message.truncate(600);
        failures.push(message);
    }
    vanilla
}

/// The change in each pool freelist's length.
fn pool_delta(before: &[u32]) -> Vec<i64> {
    pool_lengths().iter().zip(before).map(|(&after, &before)| i64::from(after) - i64::from(before)).collect()
}

/// Rust-owned memory of `size` bytes, every word `fill`, followed by guard words.
struct Block(Box<[u32]>);

impl Block {
    fn new(size: u32, fill: u32) -> Self {
        let mut memory = vec![fill; size as usize / 4 + GUARD_WORDS];
        memory[size as usize / 4..].fill(GUARD_WORD);
        Block(memory.into_boxed_slice())
    }

    fn address(&self) -> u32 {
        self.0.as_ptr() as u32
    }

    fn guard_intact(&self) -> bool {
        self.0[self.0.len() - GUARD_WORDS..].iter().all(|&word| word == GUARD_WORD)
    }
}

/// `BFBSCALL_FIXTURE`
pub(crate) fn run_bfbscall_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    warm_pool();
    let long = [b'x'; 200];
    let longest = vec![b'a'; 0xfff];
    let oversized = vec![b'b'; 0x1000];

    for name in [&b""[..], b"bWalk", &long] {
        for flag in [0u8, 1, 0x7f] {
            for fill in [0u32, 0xffff_ffff] {
                both(&mut failures, &format!("BFBSCall(len {}, flag {flag}, fill {fill:#x})", name.len()), |pole| {
                    let block = Block::new(0x10, fill);
                    let this = block.address();
                    let before = pool_lengths();
                    let [begin, end, capacity_end] = VanillaString::from_bytes(name).release();
                    let returned = unsafe {
                        let arguments = (this as *const u32, begin as *const u32, end as *const u32, capacity_end as *const u32, flag as i8);
                        let constructor = match pole {
                            Pole::Vanilla => bfbscall::CONSTRUCTOR.vanilla(),
                            Pole::Port => bfbscall::CONSTRUCTOR.hooked(),
                        };
                        constructor(arguments.0, arguments.1, arguments.2, arguments.3, arguments.4) as u32
                    };
                    let observed = (returned == this, string_state(this), byte(this + 0xc), word(this + 0xc) >> 8, block.guard_intact(), pool_delta(&before));
                    free_buffer(this);
                    observed
                });
            }
        }
    }

    let dummy = [0u32; 16];
    let file = dummy.as_ptr();
    let mut streams_written = 0;
    for name in [&b""[..], b"bWalk", &longest, &oversized] {
        for flag in [0u8, 1] {
            let (_, stream) = both(&mut failures, &format!("BFBSCall::save(len {}, flag {flag})", name.len()), |pole| {
                let string = VanillaString::from_bytes(name);
                let [begin, end, capacity_end] = string.words();
                let call = [begin, end, capacity_end, u32::from(flag)];
                io_redirect::begin_capture_for(file as usize);
                let saved = unsafe {
                    match pole {
                        Pole::Vanilla => bfbscall::SAVE.vanilla()(call.as_ptr(), file),
                        Pole::Port => bfbscall::SAVE.hooked()(call.as_ptr(), file),
                    }
                };
                (saved, io_redirect::end_capture())
            });
            streams_written += usize::from(!stream.is_empty());
        }
    }

    let stream = |length: u32, name: &[u8], flag: &[u8]| [&length.to_le_bytes()[..], name, flag].concat();
    let streams = [
        ("name", stream(5, b"bEats", &[1])),
        ("empty name", stream(0, b"", &[1])),
        ("short length", vec![5, 0]),
        ("oversized length", stream(0x1000, b"", &[1])),
        ("short name", stream(10, b"abc", &[])),
        ("no flag", stream(3, b"abc", &[])),
    ];
    for (label, bytes) in &streams {
        for version in [0x22u32, 0x23, 0x68] {
            both(&mut failures, &format!("BFBSCall::load({label}, version {version:#x})"), |pole| {
                let before = pool_lengths();
                let [begin, end, capacity_end] = VanillaString::from_bytes(b"previous name").release();
                let call = [begin, end, capacity_end, 0x5555_55ccu32];
                let this = call.as_ptr() as u32;
                io_redirect::begin_replay_for(bytes.clone(), file as usize);
                let loaded = unsafe {
                    match pole {
                        Pole::Vanilla => bfbscall::LOAD.vanilla()(this as *const u32, file as *const u8, version),
                        Pole::Port => bfbscall::LOAD.hooked()(this as *const u32, file as *const u8, version),
                    }
                };
                let consumed = io_redirect::replay_position();
                io_redirect::end_replay();
                let observed = (loaded, string_state(this), word(this + 0xc), consumed, pool_delta(&before));
                free_buffer(this);
                observed
            });
        }
    }

    require(&mut failures, "vacuous run: no saved bytes", streams_written > 0);
    finish_test("BFBSCALL_FIXTURE", failures, failure_log)
}

/// The six string slots of a script item.
const ITEM_STRINGS: [u32; 6] = [0x10, 0x1c, 0x28, 0x34, 0x64, 0x70];
const ITEM_SIZE: u32 = 0x7c;

/// `ZTSHOWSCRIPTITEM_CONSTRUCTOR`
pub(crate) fn run_ztshowscriptitem_constructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    warm_pool();
    for item_type in [0u32, 1, 7, 0xffff_ffff] {
        for fill in [0u32, 0xa5a5_a5a5] {
            both(&mut failures, &format!("ZTShowScriptItem({item_type:#x}, fill {fill:#x})"), |pole| {
                let block = Block::new(ITEM_SIZE, fill);
                let this = block.address();
                let before = pool_lengths();
                let returned = unsafe {
                    match pole {
                        Pole::Vanilla => ztshowscriptitem::CONSTRUCTOR_0.vanilla()(this as *const u32, item_type),
                        Pole::Port => ztshowscriptitem::CONSTRUCTOR_0.hooked()(this as *const u32, item_type),
                    }
                } as u32;
                let strings = ITEM_STRINGS.map(|offset| string_state(this + offset));
                let plain: Vec<u32> = (0..ITEM_SIZE)
                    .step_by(4)
                    .filter(|&offset| !ITEM_STRINGS.iter().any(|&slot| (slot..slot + 0xc).contains(&offset)))
                    .map(|offset| word(this + offset))
                    .collect();
                let observed = (returned == this, plain, strings, block.guard_intact(), pool_delta(&before));
                for offset in ITEM_STRINGS {
                    free_buffer(this + offset);
                }
                observed
            });
        }
    }
    finish_test("ZTSHOWSCRIPTITEM_CONSTRUCTOR", failures, failure_log)
}

/// `ZTSHOWSCRIPTITEM_LOAD_LIVE`: compares `ZTShowScriptItem::load` (`0x004b9690`) across `.vanilla()` (with
/// sibling detours switched off), the Rust port, and `.hooked()`, covering unloaded config, all 18 keys, and
/// overwriting an already-populated item with shorter and longer strings.
pub(crate) fn run_ztshowscriptitem_load_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::bfconfigfile;
    use crate::reimplementation_tests::harness::with_all_ports_off;
    use crate::ztshow::script::{construct_item, load_item, release_item};

    let test_name = "ZTSHOWSCRIPTITEM_LOAD_LIVE";
    let cfg_bytes = b"\
[trick_full]\n\
id = 42\n\
defaultavailable = 1\n\
visible = 0\n\
type = 7\n\
name = jump_high\n\
anim = anim_jump\n\
keeperpretrick = pre_whistle\n\
keeperposttrick = post_fish\n\
returntokeeper = 1\n\
building = 3\n\
complexity = 5\n\
satisfaction = 12\n\
satisfactiondelta = -2\n\
minimumdepth = 4\n\
normalHelpID = 1001\n\
grayedHelpID = 1002\n\
normalIcon = ico_norm\n\
grayedIcon = ico_gray\n\
\n\
[trick_overwrite]\n\
id = 9\n\
defaultavailable = 0\n\
visible = 1\n\
name = short\n\
anim = a_much_longer_animation_name_than_before\n\
keeperpretrick = \n\
keeperposttrick = ok\n\
returntokeeper = 0\n\
satisfaction = 25\n\
normalIcon = long_normal_icon_path_name\n\
grayedIcon = g\n";

    #[derive(Clone, Copy)]
    enum Pole {
        Vanilla,
        Port,
        Hooked,
    }

    #[derive(Debug, PartialEq)]
    struct ItemScalars {
        default_avail: u8,
        visible: u8,
        id: u16,
        item_type: u32,
        subtype: u32,
        building: u32,
        complexity: u32,
        return_to_keeper: u8,
        satisfaction: u32,
        satisfaction_delta: u32,
        satisfaction_dupe: u32,
        minimum_depth: u32,
        normal_help_id: u32,
        grayed_help_id: u32,
    }

    let snapshot = |this: u32| {
        let strings = ITEM_STRINGS.map(|offset| crate::vanilla_string::object_bytes(this + offset));
        let scalars = ItemScalars {
            default_avail: byte(this + 0x4),
            visible: byte(this + 0x5),
            id: crate::util::get_from_memory::<u16>(this + 0x6),
            item_type: word(this + 0x8),
            subtype: word(this + 0xc),
            building: word(this + 0x40),
            complexity: word(this + 0x44),
            return_to_keeper: byte(this + 0x48),
            satisfaction: word(this + 0x4c),
            satisfaction_delta: word(this + 0x50),
            satisfaction_dupe: word(this + 0x54),
            minimum_depth: word(this + 0x58),
            normal_help_id: word(this + 0x5c),
            grayed_help_id: word(this + 0x60),
        };
        (scalars, strings)
    };

    let invoke = |pole: Pole, item: u32, cfg: u32, section: *const i8| match pole {
        Pole::Vanilla => with_all_ports_off(&["resource_manager"], || unsafe {
            ztshowscriptitem::LOAD_1.vanilla()(item as *const u32, cfg as *const u32, section)
        }),
        Pole::Port => load_item(item, cfg, section as u32),
        Pole::Hooked => unsafe { ztshowscriptitem::LOAD_1.hooked()(item as *const u32, cfg as *const u32, section) },
    };

    let run_case = |pole: Pole, loaded: bool, sections: &[*const i8]| {
        let mut cfg_buf = [0u32; 3];
        let cfg = cfg_buf.as_mut_ptr() as u32;
        bfconfigfile::construct(cfg);
        if loaded {
            bfconfigfile::parse(cfg, cfg_bytes);
        }
        let mut item_buf = [0u32; ITEM_SIZE as usize / 4];
        let item = item_buf.as_mut_ptr() as u32;
        construct_item(item, 99);
        let mut results = Vec::new();
        for &sec in sections {
            let ok = invoke(pole, item, cfg, sec);
            results.push((ok, snapshot(item)));
        }
        release_item(item);
        bfconfigfile::destroy(cfg);
        results
    };

    let mut failures = Vec::new();
    let cases: [(&str, bool, &[*const i8]); 3] = [
        ("unloaded_config", false, &[c"trick_full".as_ptr()]),
        ("full_load", true, &[c"trick_full".as_ptr()]),
        ("overwrite_strings", true, &[c"trick_full".as_ptr(), c"trick_overwrite".as_ptr()]),
    ];
    for (label, loaded, sections) in cases {
        let van = run_case(Pole::Vanilla, loaded, sections);
        let port = run_case(Pole::Port, loaded, sections);
        let hooked = run_case(Pole::Hooked, loaded, sections);
        if port != van {
            failures.push(format!("{label}: port != vanilla: {port:?} vs {van:?}"));
        }
        if hooked != van {
            failures.push(format!("{label}: hooked != vanilla: {hooked:?} vs {van:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// The nodes of a `{header*, size, byte}` tree in preorder, a `None` for each missing child.
fn tree_preorder<T>(node: u32, value: &impl Fn(u32) -> T, out: &mut Vec<Option<(u8, T)>>) {
    if node == 0 {
        out.push(None);
        return;
    }
    out.push(Some((byte(node), value(node))));
    tree_preorder(word(node + 0x8), value, out);
    tree_preorder(word(node + 0xc), value, out);
}

/// A tree's size, flag byte, the keys of its header's leftmost and rightmost nodes and its nodes.
fn describe_tree<T>(tree: u32, value: impl Fn(u32) -> T) -> (u32, u8, Vec<Option<(u8, T)>>, [u32; 2]) {
    let header = word(tree);
    let mut nodes = Vec::new();
    tree_preorder(word(header + 4), &value, &mut nodes);
    let ends = [word(header + 8), word(header + 0xc)].map(|end| if end == header { 0 } else { word(end + 0x10) });
    (word(tree + 4), byte(tree + 8), nodes, ends)
}

#[derive(Debug, PartialEq)]
struct ShowInfoState {
    scalars: Vec<u32>,
    states: (u32, u8, Vec<Option<(u8, [u32; 2])>>, [u32; 2]),
    scripts: (u32, u8, Vec<Option<(u8, (u32, Vec<u32>, Vec<u32>, u8))>>, [u32; 2]),
    unit_types: (Vec<u32>, u32),
    events: (Vec<(Vec<u32>, [u16; 3], [u8; 2])>, u32),
}

fn describe_show_info(this: u32) -> ShowInfoState {
    let mut scalars: Vec<u32> = [0u32, 0x4, 0x8, 0xc, 0x10, 0x14, 0x18, 0x1c, 0x20, 0x28, 0x2c, 0x30, 0x34, 0x68, 0x6c].iter().map(|&offset| word(this + offset)).collect();
    scalars.extend((0x74..0xa8).step_by(4).map(|offset| word(this + offset)));
    scalars.push(u32::from(byte(this + 0x24)));
    scalars.push(u32::from(get_from_memory::<u16>(this + 0x70)));

    let states = describe_tree(this + 0x38, |node| [word(node + 0x10), word(node + 0x14)]);
    let scripts = describe_tree(this + 0x44, |node| {
        let list = word(node + 0x18);
        let entries: Vec<u32> = crate::vanilla_list::nodes(list).map(crate::vanilla_list::value).collect();
        let mut fields = vec![word(node + 0x1c)];
        fields.extend((0x24..0x48).step_by(4).map(|offset| word(node + offset)));
        (word(node + 0x10), entries, fields, byte(node + 0x20))
    });
    let (begin, end, capacity_end) = (word(this + 0x50), word(this + 0x54), word(this + 0x58));
    let unit_types = ((begin..end).step_by(4).map(word).collect(), capacity_end.wrapping_sub(begin));
    let (begin, end, capacity_end) = (word(this + 0x5c), word(this + 0x60), word(this + 0x64));
    let events = (begin..end)
        .step_by(0x1c)
        .map(|event| {
            (
                [0u32, 4, 8, 0xc, 0x10].iter().map(|&offset| word(event + offset)).collect(),
                [0x14u32, 0x16, 0x18].map(|offset| get_from_memory::<u16>(event + offset)),
                [byte(event + 0x1a), byte(event + 0x1b)],
            )
        })
        .collect();
    ShowInfoState { scalars, states, scripts, unit_types, events: (events, capacity_end.wrapping_sub(begin)) }
}

/// Fills a constructed show info with `keys` script states and pending scripts, `units` unit types and `events` events.
fn populate_show_info(info: u32, keys: &[u32], units: &[u32], events: u32) {
    for (index, &key) in keys.iter().enumerate() {
        let (node, _) = ztshowinfo::find_or_insert_pending_script_node(info, key);
        save_to_memory(node + 0x1c, [key as u16, key as u16 + 1]);
        save_to_memory(node + 0x20, index as u8);
        for (slot, offset) in (0x24..0x48).step_by(4).enumerate() {
            save_to_memory(node + offset, key * 100 + slot as u32);
        }
        for entry in 0..key % 3 + 1 {
            crate::vanilla_list::push_back(word(node + 0x18), key * 1000 + entry);
        }
        let state = crate::ztshow::state::find_or_insert_state_node(info + 0x38, key);
        save_to_memory(state + 0x14, 0x5000 + key);
    }
    if !units.is_empty() {
        crate::vanilla_vector::construct_words(info + 0x50, units);
    }
    if events != 0 {
        let source: Vec<u32> = (0..events * 7).map(|index| 0x0101_0000 + index * 3).collect();
        let first = source.as_ptr() as u32;
        let buffer = crate::std_vectors::events_allocate_and_copy(events, first, first + events * 0x1c);
        save_to_memory(info + 0x5c, [buffer, buffer + events * 0x1c, buffer + events * 0x1c]);
    }
    for offset in [0x8u32, 0xc, 0x10, 0x14, 0x18, 0x28, 0x2c, 0x30, 0x34, 0x68, 0x6c].into_iter().chain((0x74..0xa8).step_by(4)) {
        save_to_memory(info + offset, 0x0300_0000 + offset);
    }
    save_to_memory(info + 0x20, 0x0403_0201u32);
    save_to_memory(info + 0x24, 0x07u8);
    save_to_memory(info + 0x70, 0x1234u16);
}

/// `ZTSHOWINFO_COPY_CONSTRUCTOR_LIVE`
pub(crate) fn run_ztshowinfo_copy_constructor_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::ztshowinfo::live_support::{build_standalone_show_info_via_real_ctor, destroy_standalone_show_info_via_real_dtor};

    let mut failures = Vec::new();
    warm_pool();
    let cases: [(&[u32], &[u32], u32); 4] = [(&[], &[], 0), (&[7], &[9], 1), (&[30, 10, 20, 50, 40, 5, 60, 45], &[1, 2, 3], 3), (&[1, 2, 3, 4, 5], &[4; 40], 6)];
    let mut copied = 0;
    for (keys, units, events) in cases {
        let source = build_standalone_show_info_via_real_ctor();
        populate_show_info(source, keys, units, events);
        let expected = describe_show_info(source);
        let observed = both(&mut failures, &format!("ZTShowInfo copy ({} keys, {events} events)", keys.len()), |pole| {
            let block = unsafe { OPERATOR_NEW.original()(0xa8) } as u32;
            for offset in (0..0xa8).step_by(4) {
                save_to_memory(block + offset, 0xa5a5_a5a5u32);
            }
            let before = pool_lengths();
            let returned = unsafe {
                match pole {
                    Pole::Vanilla => SHOW_INFO_COPY_CONSTRUCTOR.vanilla()(block as *const u32, source as i32),
                    Pole::Port => SHOW_INFO_COPY_CONSTRUCTOR.hooked()(block as *const u32, source as i32),
                }
            } as u32;
            let observed = (returned == block, describe_show_info(block), pool_delta(&before));
            destroy_standalone_show_info_via_real_dtor(block);
            observed
        });
        let label = format!("ZTShowInfo copy against its source ({} keys)", keys.len());
        compare(&mut failures, &format!("{label}: scalars"), &expected.scalars, &observed.1.scalars);
        compare(&mut failures, &format!("{label}: states"), &expected.states, &observed.1.states);
        compare(&mut failures, &format!("{label}: scripts"), &expected.scripts, &observed.1.scripts);
        compare(&mut failures, &format!("{label}: unit types"), &expected.unit_types, &observed.1.unit_types);
        compare(&mut failures, &format!("{label}: events"), &expected.events, &observed.1.events);
        copied += expected.scripts.2.iter().flatten().count();
        destroy_standalone_show_info_via_real_dtor(source);
    }
    require(&mut failures, "vacuous run: nothing copied", copied > 0);
    finish_test("ZTSHOWINFO_COPY_CONSTRUCTOR_LIVE", failures, failure_log)
}

/// Every non-null entity type of the live world.
fn live_types() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_type_array_start..world.entity_type_array_end).step_by(4).map(word).filter(|&entity_type| entity_type != 0).collect()
}

fn delete_entity(entity: u32) {
    let delete = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, ENTITY_DELETE_SLOT) };
    unsafe { delete(entity, 1) };
}

/// `ENTITY_CONSTRUCTORS_LIVE`: a word two vanilla constructions agree on must match; one they differ on holds a pointer
/// in all three.
pub(crate) fn run_entity_constructors_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::ztunittype::live_support::UnitTypeKind;

    let mut failures = Vec::new();
    warm_pool();
    let animals: Vec<u32> = live_types().into_iter().filter(|&entity_type| word(entity_type) == UnitTypeKind::Animal.vtable()).collect();
    let guests: Vec<u32> = live_types().into_iter().filter(|&entity_type| word(entity_type) == UnitTypeKind::Guest.vtable()).collect();
    let counter = base() + ENTITY_ID_COUNTER_RVA;
    let mut runs = 0;

    let cases = animals.iter().step_by((animals.len() / 8).max(1)).map(|&ty| ("animal", ty)).chain(guests.iter().take(2).map(|&ty| ("guest", ty)));
    for (kind, entity_type) in cases {
        let (size, strings): (u32, &[u32]) = if kind == "animal" { (ANIMAL_SIZE, &[0x26c, 0x278]) } else { (GUEST_SIZE, &[0x288]) };
        let construct = |pole: Pole| {
            let saved_counter = word(counter);
            let block = unsafe { OPERATOR_NEW.original()(size) } as u32;
            for offset in (0..size).step_by(4) {
                save_to_memory(block + offset, 0xa5a5_a5a5u32);
            }
            let before = pool_lengths();
            let returned = unsafe {
                match (kind, pole) {
                    ("animal", Pole::Vanilla) => ztanimal::CONSTRUCTOR.vanilla()(block as *const u32, entity_type) as u32,
                    ("animal", Pole::Port) => ztanimal::CONSTRUCTOR.hooked()(block as *const u32, entity_type) as u32,
                    (_, Pole::Vanilla) => ztguest::CONSTRUCTOR.vanilla()(block as *const u32, entity_type) as u32,
                    (_, Pole::Port) => ztguest::CONSTRUCTOR.hooked()(block as *const u32, entity_type) as u32,
                }
            };
            save_to_memory(counter, saved_counter);
            (block, returned == block, pool_delta(&before))
        };
        let first = construct(Pole::Vanilla);
        let second = construct(Pole::Vanilla);
        let port = construct(Pole::Port);
        let label = format!("{kind} constructor over type {entity_type:#x}");
        require(&mut failures, &format!("{label}: returns this"), first.1 && port.1);
        compare(&mut failures, &format!("{label}: pool delta"), &second.2, &port.2);
        for &offset in strings {
            compare(&mut failures, &format!("{label}: string +{offset:#x}"), string_state(first.0 + offset), string_state(port.0 + offset));
        }
        for offset in (0..size).step_by(4) {
            let (a, b, c) = (word(first.0 + offset), word(second.0 + offset), word(port.0 + offset));
            if a == b {
                compare(&mut failures, &format!("{label}: +{offset:#x}"), a, c);
            } else {
                require(&mut failures, &format!("{label}: +{offset:#x} is not a pointer in all three: {a:#x} {b:#x} {c:#x}"), [a, b, c].into_iter().all(strict_pointer));
            }
        }
        for (block, ..) in [first, second, port] {
            delete_entity(block);
        }
        runs += 1;
    }
    require(&mut failures, &format!("vacuous run: {} animal types, {} guest types", animals.len(), guests.len()), !animals.is_empty() && !guests.is_empty());
    write_battery_marker(failure_log, &format!("ENTITY_CONSTRUCTORS_LIVE coverage: types={runs}"));
    finish_test("ENTITY_CONSTRUCTORS_LIVE", failures, failure_log)
}

fn c_string(bytes: &[u8]) -> Vec<u8> {
    let mut text = bytes.to_vec();
    text.push(0);
    text
}

/// `BFENTITYTYPE_CHECK_TYPE_LIVE`
pub(crate) fn run_bfentitytype_check_type_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    warm_pool();
    let types = live_types();
    let (mut found, mut missed) = (0, 0);
    for &entity_type in types.iter().step_by((types.len() / 80).max(1)) {
        let get_class = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity_type, 0x14) };
        let class = unsafe { get_class(entity_type) };
        let own_type = object_bytes(entity_type + 0x98);
        let own_subtype = object_bytes(entity_type + 0xa4);
        for (type_name, subtype) in [(&own_type[..], &own_subtype[..]), (&own_type[..], &b"zz_openzt"[..]), (&b"zz_openzt"[..], &own_subtype[..])] {
            let (type_name, subtype) = (c_string(type_name), c_string(subtype));
            let answer = both(&mut failures, &format!("checkType({entity_type:#x}, {:?}, {:?})", String::from_utf8_lossy(&type_name), String::from_utf8_lossy(&subtype)), |pole| {
                let before = pool_lengths();
                let check = unsafe {
                    match pole {
                        Pole::Vanilla => CHECK_TYPE.vanilla(),
                        Pole::Port => CHECK_TYPE.hooked(),
                    }
                };
                let answer = unsafe { check(class, type_name.as_ptr() as *const u32, subtype.as_ptr() as *const u32) };
                (answer, pool_delta(&before))
            });
            found += usize::from(answer.0 != 0);
            missed += usize::from(answer.0 == 0);
        }
    }
    require(&mut failures, &format!("vacuous run: found={found} missed={missed}"), found > 0 && missed > 0);
    write_battery_marker(failure_log, &format!("BFENTITYTYPE_CHECK_TYPE_LIVE coverage: found={found} missed={missed}"));
    finish_test("BFENTITYTYPE_CHECK_TYPE_LIVE", failures, failure_log)
}

/// The number of entries of vanilla's food category name table.
const FOOD_CATEGORIES: i32 = 14;

/// `ZTFOODTYPE_CREATE_LIVE`
pub(crate) fn run_ztfoodtype_create_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    warm_pool();
    let counter = base() + ENTITY_ID_COUNTER_RVA;
    let (mut found, mut created) = (0, 0);
    for category in 0..FOOD_CATEGORIES {
        let food_type = both(&mut failures, &format!("getFoodType({category})"), |pole| {
            let before = pool_lengths();
            let answer = unsafe {
                match pole {
                    Pole::Vanilla => ztfoodtype::GET_FOOD_TYPE.vanilla()(category) as u32,
                    Pole::Port => ztfoodtype::GET_FOOD_TYPE.hooked()(category) as u32,
                }
            };
            (answer, pool_delta(&before))
        });
        found += usize::from(food_type.0 != 0);
        let food = both(&mut failures, &format!("ZTFoodType::create({category})"), |pole| {
            let saved_counter = word(counter);
            let food = unsafe {
                match pole {
                    Pole::Vanilla => ztfoodtype::CREATE.vanilla()(category) as u32,
                    Pole::Port => ztfoodtype::CREATE.hooked()(category) as u32,
                }
            };
            let observed = (food != 0).then(|| (word(food), word(food + ENTITY_TYPE), word(counter)));
            if food != 0 {
                delete_entity(food);
            }
            save_to_memory(counter, saved_counter);
            observed
        });
        created += usize::from(food.is_some());
    }
    require(&mut failures, &format!("vacuous run: found={found} created={created}"), found > 0 && created > 0);
    write_battery_marker(failure_log, &format!("ZTFOODTYPE_CREATE_LIVE coverage: types={found} created={created}"));
    finish_test("ZTFOODTYPE_CREATE_LIVE", failures, failure_log)
}

static ADDED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static ACCEPT: AtomicBool = AtomicBool::new(true);

unsafe extern "thiscall" fn record_add_entity(_world: u32, entity: u32) -> u32 {
    ADDED.lock().unwrap().push(entity);
    u32::from(ACCEPT.load(Ordering::SeqCst))
}

/// The live world manager with its `addEntity` slot replaced by [`record_add_entity`] until dropped.
struct RecordingWorld {
    world: u32,
    original: u32,
    _vtable: Box<[u32]>,
}

impl RecordingWorld {
    fn install() -> Self {
        let world = globals().ztworldmgr_ptr() as u32;
        let original = word(world);
        let mut vtable: Box<[u32]> = words(original, WORLD_VTABLE_WORDS * 4).into_boxed_slice();
        vtable[WORLD_ADD_ENTITY_SLOT] = record_add_entity as unsafe extern "thiscall" fn(u32, u32) -> u32 as usize as u32;
        save_to_memory(world, vtable.as_ptr() as u32);
        ADDED.lock().unwrap().clear();
        ACCEPT.store(true, Ordering::SeqCst);
        RecordingWorld { world, original, _vtable: vtable }
    }

    fn take(&self) -> Vec<u32> {
        std::mem::take(&mut *ADDED.lock().unwrap())
    }
}

impl Drop for RecordingWorld {
    fn drop(&mut self) {
        save_to_memory(self.world, self.original);
    }
}

/// The bytes used by the world's ambient effect vector. Pushing may move the buffer, so only the length identifies it.
fn ambient_length() -> u32 {
    let vector = globals().ztworldmgr_ptr() as u32 + AMBIENT_VECTOR;
    word(vector + 4) - word(vector)
}

/// What the arrival path writes outside the game manager and the entities it creates, restored on drop.
struct ArrivalGlobals {
    bytes: Vec<(u32, u8)>,
    words: Vec<(u32, u32)>,
    ambient_length: u32,
}

impl ArrivalGlobals {
    fn save() -> Self {
        use crate::ztcheat::live_support as cheat;
        let flags = [cheat::BONUS_ASKED_RVA, cheat::BONUS_GIVEN_RVA, cheat::HALLOWEEN_OBJECT_RVA, cheat::HALLOWEEN_REWARD_GIVEN_RVA, cheat::START_FLAG_RVAS[0], cheat::START_FLAG_RVAS[2]];
        let flags = flags.into_iter().chain(cheat::HOLIDAY_REWARDS.map(|(_, rva)| rva));
        let sounds = cheat::CHEAT_SOUND_RVAS.into_iter().flat_map(|(owner, sound)| [owner, sound]);
        let addresses = sounds.chain([ENTITY_ID_COUNTER_RVA, RAND_SEED_RVA]).map(|rva| base() + rva);
        ArrivalGlobals {
            bytes: flags.map(|rva| (base() + rva, byte(base() + rva))).collect(),
            words: addresses.map(|address| (address, word(address))).collect(),
            ambient_length: ambient_length(),
        }
    }
}

impl Drop for ArrivalGlobals {
    fn drop(&mut self) {
        for &(address, value) in &self.bytes {
            save_to_memory(address, value);
        }
        for &(address, value) in &self.words {
            save_to_memory(address, value);
        }
        let vector = globals().ztworldmgr_ptr() as u32 + AMBIENT_VECTOR;
        save_to_memory(vector + 4, word(vector) + self.ambient_length);
    }
}

/// Deletes the sounds the arrival path created, then the entities, so no entity's destructor finds its sound.
fn delete_arrivals(entities: &[u32]) {
    for (owner, sound) in crate::ztcheat::live_support::CHEAT_SOUND_RVAS {
        let handle = word(base() + sound);
        if handle != 0 {
            Sound(handle).delete();
        }
        save_to_memory(base() + sound, 0u32);
        save_to_memory(base() + owner, 0u32);
    }
    for &entity in entities {
        delete_entity(entity);
    }
}

/// The entity's type and world position.
fn arrival(entity: u32) -> (u32, [u32; 3]) {
    (word(entity + ENTITY_TYPE), [0x114u32, 0x118, 0x11c].map(|offset| word(entity + offset)))
}

/// The game manager's `SYSTEMTIME` month and day.
const DATE_MONTH: u32 = 0x1196;
const DATE_DAY: u32 = 0x119a;

/// `ZTCHEAT_GUEST_ENTERS_LIVE`: `guestEnters` over its dates, and `flyingobject` accepted and refused by the world.
pub(crate) fn run_ztcheat_guest_enters_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::ztcheat::live_support as cheat;

    let mut failures = Vec::new();
    warm_pool();
    let game_mgr = word(base() + GAME_MGR_RVA);
    let saved_date: [u16; 2] = [get_from_memory(game_mgr + DATE_MONTH), get_from_memory(game_mgr + DATE_DAY)];
    let world = RecordingWorld::install();
    let flags: Vec<u32> = [cheat::BONUS_ASKED_RVA, cheat::BONUS_GIVEN_RVA, cheat::HALLOWEEN_OBJECT_RVA, cheat::HALLOWEEN_REWARD_GIVEN_RVA, cheat::START_FLAG_RVAS[0], cheat::START_FLAG_RVAS[2]]
        .into_iter()
        .chain(cheat::HOLIDAY_REWARDS.map(|(_, rva)| rva))
        .collect();
    let (mut arrivals, mut sounds) = (0, 0);

    for (day, month) in [(25u16, 12u16), (31, 10), (15, 9), (1, 6)] {
        for initial in [0u8, 1] {
            for halloween in [0u8, 1] {
                let observed = both(&mut failures, &format!("guestEnters on {day}/{month}, flags {initial}, halloween {halloween}"), |pole| {
                    let _globals = ArrivalGlobals::save();
                    for &rva in &flags {
                        save_to_memory(base() + rva, initial);
                    }
                    save_to_memory(base() + cheat::HALLOWEEN_OBJECT_RVA, halloween);
                    for (owner, sound) in cheat::CHEAT_SOUND_RVAS {
                        save_to_memory(base() + owner, 0u32);
                        save_to_memory(base() + sound, 0u32);
                    }
                    save_to_memory(game_mgr + DATE_MONTH, month);
                    save_to_memory(game_mgr + DATE_DAY, day);
                    let ambient_before = ambient_length();
                    unsafe {
                        match pole {
                            Pole::Vanilla => GUEST_ENTERS.vanilla()(),
                            Pole::Port => GUEST_ENTERS.hooked()(),
                        }
                    }
                    let added = world.take();
                    let owners = cheat::CHEAT_SOUND_RVAS.map(|(owner, _)| added.iter().position(|&entity| entity == word(base() + owner)));
                    let loaded = cheat::CHEAT_SOUND_RVAS.map(|(_, sound)| {
                        let handle = word(base() + sound);
                        (handle != 0, handle != 0 && Sound(handle).valid())
                    });
                    let observed = (
                        flags.iter().map(|&rva| byte(base() + rva)).collect::<Vec<_>>(),
                        added.iter().map(|&entity| arrival(entity)).collect::<Vec<_>>(),
                        owners,
                        loaded,
                        (ambient_length() - ambient_before) / 4,
                    );
                    delete_arrivals(&added);
                    observed
                });
                arrivals += observed.1.len();
                sounds += observed.3.iter().filter(|(present, _)| *present).count();
            }
        }
    }
    save_to_memory(game_mgr + DATE_MONTH, saved_date[0]);
    save_to_memory(game_mgr + DATE_DAY, saved_date[1]);
    // The rewards are locked while a zoo runs outside their days.
    for (id, _) in cheat::HOLIDAY_REWARDS.into_iter().chain([(0x1ba6, 0), (0x2397, 0)]) {
        crate::type_setters::set_available(id, 0);
    }

    for accept in [true, false] {
        for id in [0x13db, 0x13da, 0x13dc] {
            ACCEPT.store(accept, Ordering::SeqCst);
            let run = |pole: Pole| {
                let _globals = ArrivalGlobals::save();
                let returned = unsafe {
                    match pole {
                        Pole::Vanilla => FLYINGOBJECT.vanilla()(id) as u32,
                        Pole::Port => FLYINGOBJECT.hooked()(id) as u32,
                    }
                };
                let added = world.take();
                let observed = (added.len(), added.first().map(|&entity| returned == entity), returned == 0);
                if accept {
                    for &entity in &added {
                        delete_entity(entity);
                    }
                }
                observed
            };
            let (vanilla, port) = (run(Pole::Vanilla), run(Pole::Port));
            let label = format!("flyingobject({id:#x}), accept {accept}");
            compare(&mut failures, &format!("{label}: entities offered"), vanilla.0, port.0);
            require(&mut failures, &format!("{label}: one entity offered"), port.0 == 1);
            if accept {
                compare(&mut failures, &label, vanilla, port);
            } else {
                // Vanilla answers the pointer of the entity it has just deleted.
                require(&mut failures, &format!("{label}: the port answers 0"), port.2);
            }
        }
    }
    drop(world);

    require(&mut failures, &format!("vacuous run: arrivals={arrivals} sounds={sounds}"), arrivals > 0 && sounds > 0);
    write_battery_marker(failure_log, &format!("ZTCHEAT_GUEST_ENTERS_LIVE coverage: arrivals={arrivals} sounds={sounds}"));
    finish_test("ZTCHEAT_GUEST_ENTERS_LIVE", failures, failure_log)
}

/// `ZooStatus` inside the game manager, and the fields the arrival path is steered by.
const ZOO_STATUS: u32 = 0x10;
const GUEST_COUNT: u32 = ZOO_STATUS + 0x44;
const MAX_GUESTS: u32 = ZOO_STATUS + 0x68;
const ADMISSION_PRICE: u32 = ZOO_STATUS + 0x1150;
const ADMISSION_MULTIPLIER: u32 = ZOO_STATUS + 0x1170;
const HABITAT_MGR_ENTRANCE_X: u32 = 0x10;

/// `ZOOSTATUS_CREATE_GUEST_LIVE`: `fCreateGuest` with and without the entrance tile and at the guest limit, comparing
/// the whole game manager, the RNG and the guest.
pub(crate) fn run_zoostatus_create_guest_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    warm_pool();
    let game_mgr = word(base() + GAME_MGR_RVA);
    let entrance_x = globals().zthabitatmgr_ptr() as u32 + HABITAT_MGR_ENTRANCE_X;
    let seed_address = base() + RAND_SEED_RVA;
    let world = RecordingWorld::install();
    let (mut at_entrance, mut elsewhere, mut children) = (0, 0, 0);

    for (scenario, use_entrance, max_guests) in [("entrance", true, 1000u32), ("flagged tiles", false, 1000), ("zoo full", true, 0)] {
        for seed in (0u32..12).map(|index| index.wrapping_mul(0x9e37_79b9)) {
            let observed = both(&mut failures, &format!("fCreateGuest({scenario}, seed {seed:#x})"), |pole| {
                let _globals = ArrivalGlobals::save();
                let saved_game_mgr = words(game_mgr, GAME_MGR_SIZE);
                let saved_entrance = word(entrance_x);
                save_to_memory(game_mgr + GUEST_COUNT, 0u32);
                save_to_memory(game_mgr + MAX_GUESTS, max_guests);
                save_to_memory(game_mgr + ADMISSION_PRICE, 12.5f32);
                save_to_memory(game_mgr + ADMISSION_MULTIPLIER, 1.3f32);
                if !use_entrance {
                    save_to_memory(entrance_x, u32::MAX);
                }
                save_to_memory(seed_address, seed);
                unsafe {
                    match pole {
                        Pole::Vanilla => F_CREATE_GUEST.vanilla()((game_mgr + ZOO_STATUS) as *const u32),
                        Pole::Port => F_CREATE_GUEST.hooked()((game_mgr + ZOO_STATUS) as *const u32),
                    }
                }
                let added = world.take();
                let guests: Vec<_> = added
                    .iter()
                    .map(|&guest| {
                        let fields: Vec<u32> = words(guest, GUEST_SIZE).into_iter().map(|value| if strict_pointer(value) { 1 } else { value }).collect();
                        (arrival(guest), [0xb4u32, 0xb8, 0xbc].map(|offset| word(guest + offset)), word(guest + 0x324), fields)
                    })
                    .collect();
                let observed = (guests, words(game_mgr, GAME_MGR_SIZE), word(seed_address));
                delete_arrivals(&added);
                for (index, &value) in saved_game_mgr.iter().enumerate() {
                    save_to_memory(game_mgr + index as u32 * 4, value);
                }
                save_to_memory(entrance_x, saved_entrance);
                observed
            });
            let count = observed.0.len();
            match scenario {
                "entrance" => at_entrance += count,
                "flagged tiles" => elsewhere += count,
                _ => require(&mut failures, "a full zoo takes no guest", count == 0),
            }
            children += observed.0.iter().filter(|guest| guest.2 == 1).count();
        }
    }
    drop(world);

    require(&mut failures, &format!("vacuous run: entrance={at_entrance} flagged={elsewhere}"), at_entrance > 0);
    write_battery_marker(failure_log, &format!("ZOOSTATUS_CREATE_GUEST_LIVE coverage: entrance={at_entrance} flagged tiles={elsewhere} children={children}"));
    finish_test("ZOOSTATUS_CREATE_GUEST_LIVE", failures, failure_log)
}
