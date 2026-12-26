//! Live real-vs-port comparisons for the managers' constructors and destructors. The vanilla pole runs with every port
//! switched off except [`KEPT_ON`].
//!
//! - `MANAGER_LIFECYCLE_DETOURS_ENABLED`: the detours are installed.
//! - `BFMGR_DESTRUCTORS`: `BFMgr`'s destructor and its scalar deleting wrapper, both flag values.
//! - `MANAGER_CONSTRUCTORS`: the marketing, megatile, show and show script managers over poisoned blocks.
//! - `ZTHABITATMGR_CONSTRUCTOR`: the habitat manager over a poisoned block.
//! - `ZTHABITATMGR_INSTANTIATE`: known, unknown and empty names, with and without a manager already present.
//! - `BFWORLDMGR_LIFECYCLE`: the `BFWorldMgr` constructor and destructor, with filled containers.
//! - `ZTWORLDMGR_LIFECYCLE`: the `ZTWorldMgr` constructor and destructor, the latter with stand-ins for the global
//!   registries it empties, and the Rust-allocated manager's whole create and delete.
//! - `ZTSOUNDSCAPE_DESTRUCTOR`: what the soundscape destructor frees.

use std::sync::Mutex;

use openzt_detour::generated::{
    bfmap::CONSTRUCTOR as BFMAP_CONSTRUCTOR,
    bfmgr::{CREATE_MANAGER, DESTRUCTOR_0 as BFMGR_DELETING, DESTRUCTOR_1 as BFMGR_DESTRUCTOR, REGISTERIT},
    bfworldmgr::{CONSTRUCTOR as BFWORLD_CONSTRUCTOR, DESTRUCTOR as BFWORLD_DESTRUCTOR},
    poolalloc::ALLOCATE as POOLALLOC_ALLOCATE,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    bfscenariomgr::{GET_CROWD_AMBIENTS_NAME, GET_CROWD_CONFIG_NAME, GET_WORLD_AMBIENTS_NAME, GET_WORLD_CONFIG_NAME},
    zthabitatmgr::{CONSTRUCTOR as HABITAT_MGR_CONSTRUCTOR, INSTANTIATE},
    ztmarketingmgr::CONSTRUCTOR as MARKETING_CONSTRUCTOR,
    ztmegatilemgr::CONSTRUCTOR as MEGATILE_CONSTRUCTOR,
    ztshowmgr::CONSTRUCTOR as SHOW_MGR_CONSTRUCTOR,
    ztshowscriptmgr::CONSTRUCTOR as SCRIPT_MGR_CONSTRUCTOR,
    ztsoundscape::DESTRUCTOR as SOUNDSCAPE_DESTRUCTOR,
    ztworldmgr::{CONSTRUCTOR as WORLD_CONSTRUCTOR, CREATE as WORLD_CREATE, DESTRUCTOR_0 as WORLD_DESTRUCTOR, DESTRUCTOR_1 as WORLD_DELETING},
};

use super::bfscenariomgr::{freelist_growth, freelist_lengths};
use crate::{
    globals::get_module_base,
    reimplementation_tests::{
        delete_recorder,
        fake_object::{global, GlobalOverride},
        harness::{finish_test, with_all_ports_off, write_success_line},
    },
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
    vanilla_rbtree::{rb_int_map_find_or_insert, rb_map_find_or_insert_with, rb_tree_destroy, rb_tree_new},
    vanilla_string::{self, VanillaString},
};

/// The ports a vanilla pole keeps. Every loaded resource lives in the resource manager port's `LazyResourceMap`, which
/// vanilla's resource lookup and release cannot see.
const KEPT_ON: &[&str] = &["resource_manager"];

const SCENARIO_MGR_RVA: u32 = 0x0023_8ff8;
const NAME_STRING_RVA: u32 = 0x0024_15b0;
const SORTER_RVA: u32 = 0x0023_9628;
const SORTER_BYTES: usize = 0x1690;
const TRICK_SOUND_MAP_RVA: u32 = 0x0024_eb78;
const ITEM_MAP_RVA: u32 = 0x0023_90c8;
const CHEAT_SOUNDS_RVAS: [u32; 2] = [0x0023_e410, 0x0023_e414];
const CHEAT_FLAG_RVAS: [u32; 2] = [0x0023_e256, 0x0023_e25c];
const CHEAT_WORD_RVAS: [u32; 2] = [0x0023_8fa8, 0x0023_8fac];
const MAP_NODE: u32 = 0x18;
const ITEM_NODE: u32 = 0x20;
const ITEM_SIZE: u32 = 0x30;
const BF_WORLD_MGR_SIZE: u32 = 0xb0;
const ZT_WORLD_MGR_SIZE: u32 = 0x218;

fn module(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn new_block(size: u32, fill: u8) -> u32 {
    let memory = unsafe { OPERATOR_NEW.original()(size) } as u32;
    unsafe { std::ptr::write_bytes(memory as *mut u8, fill, size as usize) };
    memory
}

fn delete_block(block: u32) {
    unsafe { OPERATOR_DELETE.original()(block) };
}

fn pool_block(size: u32) -> u32 {
    let memory = unsafe { POOLALLOC_ALLOCATE.original()(size) } as u32;
    unsafe { std::ptr::write_bytes(memory as *mut u8, 0, size as usize) };
    memory
}

fn bytes(address: u32, length: u32) -> Vec<u8> {
    (0..length).map(|offset| get_from_memory::<u8>(address + offset)).collect()
}

fn words(address: u32, length: u32) -> Vec<u32> {
    (0..length / 4).map(|index| get_from_memory::<u32>(address + index * 4)).collect()
}

/// `[colour, parent, left is self, right is self]` of a tree head.
fn head_shape(head: u32) -> [u32; 4] {
    if head == 0 {
        return [u32::MAX; 4];
    }
    [
        u32::from(get_from_memory::<u8>(head)),
        get_from_memory(head + 4),
        u32::from(get_from_memory::<u32>(head + 8) == head),
        u32::from(get_from_memory::<u32>(head + 0xc) == head),
    ]
}

const EMPTY_HEAD: [u32; 4] = [0, 0, 1, 1];

pub(crate) fn run_manager_lifecycle_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut statuses = crate::bfmgr::live_support::detour_status();
    statuses.extend(crate::zthabitatmgr::lifecycle_detour_status());
    statuses.extend(crate::ztmegatilemgr::lifecycle_detour_status());
    statuses.extend(crate::ztshowmgr::live_support::lifecycle_detour_status());
    statuses.extend(crate::ztsoundscape::live_support::detour_status());
    statuses.extend(crate::ztworld::mgr::live_support::detour_status());
    statuses.extend(crate::ztmarketing::live_support::detour_status());
    let failures = statuses.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} detour is not enabled")).collect();
    finish_test("MANAGER_LIFECYCLE_DETOURS_ENABLED", failures, failure_log)
}

pub(crate) fn run_bfmgr_destructors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMGR_DESTRUCTORS";
    let mut failures = Vec::new();
    for flags in [None, Some(0u8), Some(1)] {
        let run = |port: bool| {
            let block = new_block(8, 0xa5);
            let captured = delete_recorder::capture(|| unsafe {
                match flags {
                    None => {
                        let function = if port { BFMGR_DESTRUCTOR.hooked() } else { BFMGR_DESTRUCTOR.vanilla() };
                        function(block as *const u32) as u32
                    }
                    Some(flags) => {
                        let function = if port { BFMGR_DELETING.hooked() } else { BFMGR_DELETING.vanilla() };
                        function(block as *const u32, flags) as u32
                    }
                }
            });
            captured.map(|(returned, deleted)| {
                let deleting = flags.is_some_and(|flags| flags & 1 != 0);
                let left = (!deleting).then(|| {
                    let left = bytes(block, 8);
                    delete_block(block);
                    left
                });
                (returned == block, left, deleted.iter().map(|&pointer| pointer == block).collect::<Vec<_>>())
            })
        };
        let (Some(real), Some(port)) = (run(false), run(true)) else {
            failures.push("the operator_delete recorder could not be installed".to_string());
            break;
        };
        // The plain destructor leaves `EAX` unspecified.
        let same = if flags.is_none() { (&real.1, &real.2) == (&port.1, &port.2) } else { real == port };
        if !same {
            failures.push(format!("flags {flags:?}: real={real:x?} port={port:x?}"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

type Constructor = unsafe extern "thiscall" fn(*const u32) -> *const u32;

/// Constructs a `size`-byte object over a poisoned block. The tree heads at each `(head, comparator)` pair of offsets
/// are checked, freed and blanked.
fn construct(definition: &openzt_detour::FunctionDef<Constructor>, port: bool, size: u32, trees: &[(u32, u32)]) -> (bool, Vec<u8>, Vec<([u32; 4], bool)>) {
    let block = new_block(size, 0xa5);
    let returned = if port {
        unsafe { definition.hooked()(block as *const u32) as u32 }
    } else {
        with_all_ports_off(KEPT_ON, || unsafe { definition.vanilla()(block as *const u32) as u32 })
    };
    let mut left = bytes(block, size);
    let mut shapes = Vec::new();
    for &(head_offset, comparator_offset) in trees {
        let head: u32 = get_from_memory(block + head_offset);
        // The comparator byte is the top byte of the object the constructor ran on.
        let owner = block + head_offset - 4;
        let top_byte = get_from_memory::<u8>(block + comparator_offset) == (owner >> 24) as u8;
        shapes.push((head_shape(head), top_byte));
        if head != 0 {
            vanilla_pool::free(head, MAP_NODE);
        }
        left[head_offset as usize..head_offset as usize + 4].fill(0);
        left[comparator_offset as usize] = 0;
    }
    delete_block(block);
    (returned == block, left, shapes)
}

pub(crate) fn run_manager_constructors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let cases: [(&str, openzt_detour::FunctionDef<Constructor>, u32, &[(u32, u32)]); 4] = [
        ("marketing", MARKETING_CONSTRUCTOR, 0x10, &[]),
        ("megatile", MEGATILE_CONSTRUCTOR, 0x24, &[]),
        ("show", SHOW_MGR_CONSTRUCTOR, 0x44, &[(0x28, 0x30), (0x38, 0x40)]),
        ("show script", SCRIPT_MGR_CONSTRUCTOR, 0x10, &[(0x4, 0xc)]),
    ];
    for (label, definition, size, trees) in cases {
        let (real, port) = (construct(&definition, false, size, trees), construct(&definition, true, size, trees));
        if real != port {
            failures.push(format!("{label}: real={real:x?} port={port:x?}"));
        }
        if real.2.iter().any(|shape| *shape != (EMPTY_HEAD, true)) {
            failures.push(format!("{label}: vanilla left unexpected trees {:x?}", real.2));
        }
    }
    finish_test("MANAGER_CONSTRUCTORS", failures, failure_log)
}

pub(crate) fn run_zthabitatmgr_constructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let run = |port: bool| {
        let block = new_block(0x70, 0xa5);
        let returned = if port {
            unsafe { HABITAT_MGR_CONSTRUCTOR.hooked()(block as *const u32) as u32 }
        } else {
            with_all_ports_off(KEPT_ON, || unsafe { HABITAT_MGR_CONSTRUCTOR.vanilla()(block as *const u32) as u32 })
        };
        let mut left = bytes(block, 0x70);
        let sound: u32 = get_from_memory(block + 0x60);
        let sound_vtable = (sound != 0).then(|| get_from_memory::<u32>(sound));
        left[0x60..0x64].fill(0);
        crate::sound::sndsound::destruct(block + 0x5c, 0);
        delete_block(block);
        (returned == block, left, sound_vtable)
    };
    let (real, port) = (run(false), run(true));
    let mut failures = Vec::new();
    if real != port {
        failures.push(format!("real={real:x?} port={port:x?}"));
    }
    if real.2.is_none() {
        failures.push("vanilla loaded no sound, so that path is not covered".to_string());
    }
    finish_test("ZTHABITATMGR_CONSTRUCTOR", failures, failure_log)
}

const FACTORY_NAME: &str = "openzt_test_habitat_mgr";
const FACTORY_RESULT: u32 = 0x00ab_cd00;

unsafe extern "C" fn test_factory() -> u32 {
    FACTORY_RESULT
}

pub(crate) fn run_zthabitatmgr_instantiate_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTHABITATMGR_INSTANTIATE";
    let mut failures = Vec::new();
    let known = VanillaString::new(FACTORY_NAME);
    let unknown = VanillaString::new("openzt_test_no_such_mgr");
    let empty = VanillaString::new("");
    // The registry keeps the entry: a second registration of the name is refused.
    unsafe { REGISTERIT.vanilla()(known.as_ptr(), test_factory as *const u32) };

    let name_string = module(NAME_STRING_RVA);
    let saved_name: [u32; 3] = get_from_memory(name_string);
    let long = "a name much longer than the factory's own, to be cut short";
    // (label, stored name before, existing manager, name argument: `None` passes the stored string itself)
    let cases: [(&str, &str, u32, Option<&VanillaString>); 7] = [
        ("empty store", "", 0, Some(&known)),
        ("longer stored name", long, 0, Some(&known)),
        ("shorter stored name", "ab", 0, Some(&known)),
        ("manager present", "kept", 0x1234, Some(&known)),
        ("unknown name", "kept", 0, Some(&unknown)),
        ("empty name", "kept", 0, Some(&empty)),
        ("the stored string", FACTORY_NAME, 0, None),
    ];
    for (label, stored, existing, name) in cases {
        let run = |port: bool| {
            // Always with a buffer, as the game's string has: vanilla writes through null without one.
            let first = stored.as_ptr() as u32;
            vanilla_string::construct_range(name_string, first, first + stored.len() as u32);
            let argument = name.map_or(name_string, |name| name.as_ptr() as u32);
            let manager = GlobalOverride::install_addr(global::ZT_HABITAT_MGR, existing);
            let returned = unsafe {
                if port {
                    INSTANTIATE.hooked()(argument as *const i8) as u32
                } else {
                    with_all_ports_off(KEPT_ON, || INSTANTIATE.vanilla()(argument as *const i8) as u32)
                }
            };
            let created: u32 = get_from_memory(module(global::ZT_HABITAT_MGR));
            drop(manager);
            let [begin, end, capacity]: [u32; 3] = get_from_memory(name_string);
            let outcome = (returned, created, vanilla_string::range_bytes(begin, end), capacity.wrapping_sub(begin));
            vanilla_string::free_buffer(name_string);
            outcome
        };
        let (real, port) = (run(false), run(true));
        if real != port {
            failures.push(format!("{label}: real={real:x?} port={port:x?}"));
        }
        if label == "empty store" && real.1 != FACTORY_RESULT {
            failures.push(format!("vanilla did not reach the test factory: {real:x?}"));
        }
    }
    save_to_memory(name_string, saved_name);
    finish_test(test_name, failures, failure_log)
}

/// Runs `body` with the game's water animation sets replaced by empty ones, which `BFMap`'s destructor then releases
/// in their place.
fn keeping_water_animations<R>(body: impl FnOnce() -> R) -> R {
    let sorter = module(SORTER_RVA) as *mut u8;
    let saved = bytes(sorter as u32, SORTER_BYTES as u32);
    unsafe { std::ptr::write_bytes(sorter, 0, SORTER_BYTES) };
    let result = body();
    unsafe { std::ptr::copy_nonoverlapping(saved.as_ptr(), sorter, SORTER_BYTES) };
    result
}

/// The comparator bytes of `BFMap`'s trees in a `BFWorldMgr`, which its constructor copies from whatever the stack holds.
const BFMAP_STACK_BYTES: [usize; 3] = [0x4c, 0x5c, 0x78];

/// The offsets of `BFMap`'s bytes in a `BFWorldMgr` that are not the constructor's choice: those that differ between two
/// vanilla constructions, its allocations, and [`BFMAP_STACK_BYTES`].
fn bfmap_noise(construct: impl Fn() -> u32, destroy: impl Fn(u32)) -> Vec<usize> {
    let (first, second) = (construct(), construct());
    let (a, b) = (bytes(first, BF_WORLD_MGR_SIZE), bytes(second, BF_WORLD_MGR_SIZE));
    destroy(first);
    destroy(second);
    (0x8..0x80).filter(|&offset| a[offset] != b[offset]).chain(BFMAP_STACK_BYTES).collect()
}

fn vanilla_bf_world_mgr() -> u32 {
    let block = new_block(BF_WORLD_MGR_SIZE, 0xa5);
    with_all_ports_off(KEPT_ON, || unsafe { BFWORLD_CONSTRUCTOR.vanilla()(block as *const u32) });
    block
}

fn destroy_bf_world_mgr(block: u32) {
    keeping_water_animations(|| unsafe { BFWORLD_DESTRUCTOR.hooked()(block as *const u32, 0) });
    delete_block(block);
}

#[derive(Debug, PartialEq)]
struct Teardown {
    growth: Vec<i64>,
    /// Each deleted pointer as its index among the object's own blocks.
    deleted: Vec<Option<usize>>,
    /// The object's words the destructor changed: zero and code addresses as they are, other pointers as `u32::MAX`.
    changed: Vec<(u32, u32)>,
}

fn changed_words(before: &[u32], after: &[u32]) -> Vec<(u32, u32)> {
    let image = module(0)..module(0x0030_0000);
    before
        .iter()
        .zip(after)
        .enumerate()
        .filter(|(_, (old, new))| old != new)
        .map(|(index, (_, &new))| (index as u32 * 4, if new == 0 || image.contains(&new) { new } else { u32::MAX }))
        .collect()
}

fn destroy_filled_bf_world_mgr(port: bool, flags: u32) -> Option<Teardown> {
    let block = new_block(BF_WORLD_MGR_SIZE, 0xa5);
    unsafe { BFWORLD_CONSTRUCTOR.hooked()(block as *const u32) };
    for key in [5, 2, 9, 1, 7] {
        rb_int_map_find_or_insert(block + 0x8c, key);
    }
    for key in [3, 1, 2] {
        rb_int_map_find_or_insert(block + 0xa4, key);
    }
    let large = new_block(0x90, 0);
    save_to_memory(block + 0x98, [large, large, large + 0x90]);
    let small = pool_block(0x20);
    save_to_memory(block + 0x80, [small, small, small + 0x20]);
    let owned = [block, large, small];

    let before = words(block, BF_WORLD_MGR_SIZE);
    let lists = freelist_lengths();
    let captured = keeping_water_animations(|| {
        delete_recorder::capture(|| unsafe {
            if port {
                BFWORLD_DESTRUCTOR.hooked()(block as *const u32, flags) as u32
            } else {
                with_all_ports_off(KEPT_ON, || BFWORLD_DESTRUCTOR.vanilla()(block as *const u32, flags) as u32)
            }
        })
    });
    let growth = freelist_growth(lists, freelist_lengths());
    let (_, deleted) = captured?;
    let changed = if flags & 1 == 0 { changed_words(&before, &words(block, BF_WORLD_MGR_SIZE)) } else { Vec::new() };
    if flags & 1 == 0 {
        delete_block(block);
    }
    Some(Teardown { growth, deleted: deleted.iter().map(|pointer| owned.iter().position(|block| block == pointer)).collect(), changed })
}

pub(crate) fn run_bfworldmgr_lifecycle_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFWORLDMGR_LIFECYCLE";
    let mut failures = Vec::new();

    let noise = bfmap_noise(vanilla_bf_world_mgr, destroy_bf_world_mgr);
    let construct = |port: bool| {
        let block = if port {
            let block = new_block(BF_WORLD_MGR_SIZE, 0xa5);
            unsafe { BFWORLD_CONSTRUCTOR.hooked()(block as *const u32) };
            block
        } else {
            vanilla_bf_world_mgr()
        };
        let mut left = bytes(block, BF_WORLD_MGR_SIZE);
        for &offset in &noise {
            left[offset] = 0;
        }
        let mut trees = Vec::new();
        for offset in [0x8c, 0xa4] {
            let head: u32 = get_from_memory(block + offset);
            let top_byte = get_from_memory::<u8>(block + offset + 8) == (block >> 24) as u8;
            trees.push((head_shape(head), get_from_memory::<u32>(block + offset + 4), top_byte));
            left[offset as usize..offset as usize + 4].fill(0);
            left[offset as usize + 8] = 0;
        }
        destroy_bf_world_mgr(block);
        (left, trees)
    };
    let (real, port) = (construct(false), construct(true));
    if real != port {
        failures.push(format!("constructor: real={real:x?} port={port:x?}"));
    }
    if real.1.iter().any(|tree| *tree != (EMPTY_HEAD, 0, true)) {
        failures.push(format!("constructor: vanilla left unexpected trees {:x?}", real.1));
    }

    // The first teardown of a kind also releases what earlier tests left cached in the game's globals.
    destroy_filled_bf_world_mgr(false, 1);
    for flags in [0, 1] {
        let (Some(real), Some(port)) = (destroy_filled_bf_world_mgr(false, flags), destroy_filled_bf_world_mgr(true, flags)) else {
            failures.push("the operator_delete recorder could not be installed".to_string());
            break;
        };
        if real != port {
            failures.push(format!("destructor flags {flags}: real={real:x?} port={port:x?}"));
        }
        if real.growth.iter().sum::<i64>() < 10 || !real.deleted.contains(&Some(1)) {
            failures.push(format!("destructor flags {flags}: vanilla did not free the containers: {real:?}"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

#[derive(Debug, PartialEq)]
struct Mixer {
    /// The two link vectors: capacity, and each link's animation set (as an offset in the manager), sound and flag.
    links: Vec<(u32, Vec<(u32, u32, u8)>)>,
    /// Block table size, the offsets of both iterators in their blocks, and the blocks between them.
    queue: [u32; 4],
}

fn mixer_state(owner: u32, mixer: u32) -> Mixer {
    let links = [0, 0xc]
        .map(|offset| {
            let [begin, end, capacity]: [u32; 3] = get_from_memory(mixer + offset);
            let entries = (begin..end)
                .step_by(0xc)
                .map(|link| (get_from_memory::<u32>(link).wrapping_sub(owner), get_from_memory(link + 4), get_from_memory(link + 8)))
                .collect();
            (capacity.wrapping_sub(begin), entries)
        })
        .to_vec();
    let start: [u32; 4] = get_from_memory(mixer + 0x18);
    let finish: [u32; 4] = get_from_memory(mixer + 0x28);
    let queue = [get_from_memory(mixer + 0x3c), start[0].wrapping_sub(start[1]), finish[0].wrapping_sub(finish[1]), finish[3].wrapping_sub(start[3])];
    Mixer { links, queue }
}

#[derive(Debug, PartialEq)]
struct WorldState {
    plain: Vec<u8>,
    mixers: Vec<Mixer>,
    /// Frame count of every animation in each set.
    anims: Vec<Vec<u32>>,
    sounds: Vec<Option<u32>>,
    water_effects: (u32, u32, Vec<u8>),
    trees: Vec<([u32; 4], u32)>,
}

const ANIM_SETS: [u32; 2] = [0x190, 0x1b8];
const SOUNDS: [u32; 2] = [0x1e0, 0x1e8];
/// Offset and length of the manager's pointer-valued ranges outside `BFMap`.
const POINTER_RANGES: [(usize, usize); 15] = [
    (0x8c, 4),
    (0x94, 1),
    (0xa4, 4),
    (0xac, 1),
    (0xc0, 0x18),
    (0xd8, 0x24),
    (0x128, 0x18),
    (0x140, 0x24),
    (0x1a0, 0xc),
    (0x1c8, 0xc),
    (0x1e4, 4),
    (0x1ec, 4),
    (0x1f8, 0xc),
    (0x190 + 0x1c, 4),
    (0x1b8 + 0x1c, 4),
];

fn world_state(block: u32, noise: &[usize]) -> WorldState {
    let mut plain = bytes(block, ZT_WORLD_MGR_SIZE);
    for &offset in noise {
        plain[offset] = 0;
    }
    for (offset, length) in POINTER_RANGES {
        plain[offset..offset + length].fill(0);
    }
    let [begin, end, capacity]: [u32; 3] = get_from_memory(block + 0x1f8);
    WorldState {
        plain,
        mixers: [0xc0, 0x128].map(|offset| mixer_state(block, block + offset)).into_iter().collect(),
        anims: ANIM_SETS
            .map(|set| {
                let [first, last]: [u32; 2] = get_from_memory(block + set + 0x10);
                (first..last).step_by(0x1c).map(|anim| (get_from_memory::<u32>(anim + 0xc) - get_from_memory::<u32>(anim + 0x8)) / 4).collect()
            })
            .to_vec(),
        sounds: SOUNDS
            .map(|sound| {
                let inner: u32 = get_from_memory(block + sound + 4);
                (inner != 0).then(|| get_from_memory(inner))
            })
            .to_vec(),
        water_effects: (end.wrapping_sub(begin), capacity.wrapping_sub(begin), bytes(begin, end.wrapping_sub(begin))),
        trees: [0x8c, 0xa4].map(|offset| (head_shape(get_from_memory(block + offset)), get_from_memory(block + offset + 4))).to_vec(),
    }
}

fn construct_world_mgr(port: bool) -> u32 {
    let block = new_block(ZT_WORLD_MGR_SIZE, 0xa5);
    if port {
        unsafe { WORLD_CONSTRUCTOR.hooked()(block as *const u32) };
    } else {
        with_all_ports_off(KEPT_ON, || unsafe { WORLD_CONSTRUCTOR.vanilla()(block as *const u32) });
    }
    block
}

static SOUND_CALLS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

unsafe extern "thiscall" fn record_sound_delete(sound: u32, flags: u8) {
    SOUND_CALLS.lock().unwrap().push((get_from_memory(sound + 4), u32::from(flags)));
}

unsafe extern "thiscall" fn record_sound_stop(sound: u32) {
    SOUND_CALLS.lock().unwrap().push((get_from_memory(sound + 4), 0x60));
}

/// Stand-ins for the registries `~ZTWorldMgr` empties, installed until [`Registries::restore`].
struct Registries {
    trick_sounds: [u32; 2],
    items: [u32; 2],
    cheat_sounds: [u32; 2],
    cheat_flags: [u8; 2],
    cheat_words: [u32; 2],
}

impl Registries {
    fn install() -> Self {
        let saved = Self {
            trick_sounds: get_from_memory(module(TRICK_SOUND_MAP_RVA)),
            items: get_from_memory(module(ITEM_MAP_RVA)),
            cheat_sounds: CHEAT_SOUNDS_RVAS.map(|rva| get_from_memory(module(rva))),
            cheat_flags: CHEAT_FLAG_RVAS.map(|rva| get_from_memory(module(rva))),
            cheat_words: CHEAT_WORD_RVAS.map(|rva| get_from_memory(module(rva))),
        };
        rb_tree_new(module(TRICK_SOUND_MAP_RVA), MAP_NODE);
        rb_tree_new(module(ITEM_MAP_RVA), ITEM_NODE);
        CHEAT_SOUNDS_RVAS.iter().for_each(|&rva| save_to_memory(module(rva), 0u32));
        CHEAT_FLAG_RVAS.iter().for_each(|&rva| save_to_memory(module(rva), 1u8));
        CHEAT_WORD_RVAS.iter().for_each(|&rva| save_to_memory(module(rva), 7u32));
        saved
    }

    fn cheats() -> Vec<u32> {
        let flags = CHEAT_FLAG_RVAS.map(|rva| u32::from(get_from_memory::<u8>(module(rva))));
        flags.into_iter().chain(CHEAT_WORD_RVAS.map(|rva| get_from_memory(module(rva)))).collect()
    }

    fn restore(self) {
        rb_tree_destroy(module(TRICK_SOUND_MAP_RVA), MAP_NODE);
        rb_tree_destroy(module(ITEM_MAP_RVA), ITEM_NODE);
        save_to_memory(module(TRICK_SOUND_MAP_RVA), self.trick_sounds);
        save_to_memory(module(ITEM_MAP_RVA), self.items);
        for (rva, value) in CHEAT_SOUNDS_RVAS.into_iter().zip(self.cheat_sounds) {
            save_to_memory(module(rva), value);
        }
        for (rva, value) in CHEAT_FLAG_RVAS.into_iter().zip(self.cheat_flags) {
            save_to_memory(module(rva), value);
        }
        for (rva, value) in CHEAT_WORD_RVAS.into_iter().zip(self.cheat_words) {
            save_to_memory(module(rva), value);
        }
    }
}

/// Fills the stand-in registries, adding every block they own to `owned`.
fn fill_registries(vtable: &[u32; 25], sounds: &mut [[u32; 2]; 3], owned: &mut Vec<u32>) {
    for (index, sound) in sounds.iter_mut().enumerate() {
        *sound = [vtable.as_ptr() as u32, index as u32];
        let node = rb_int_map_find_or_insert(module(TRICK_SOUND_MAP_RVA), [4, 1, 3][index]);
        save_to_memory(node + 0x14, sound.as_ptr() as u32);
    }
    let mut keys = ["openzt test item with a long name", "item b"].map(|name| {
        let first = name.as_ptr() as u32;
        let mut key = [0u32; 3];
        vanilla_string::construct_range(key.as_mut_ptr() as u32, first, first + name.len() as u32);
        key
    });
    // The map is ordered by the key's buffer address, which depends on what was freed before; give the items the keys in
    // that order, so both poles tear them down in the same one.
    keys.sort_by_key(|key| key[0]);
    for (index, key) in keys.into_iter().enumerate() {
        let item = new_block(ITEM_SIZE, 0);
        vanilla_string::construct_reserved(item + 0x24, if index == 0 { 0x100 } else { 8 });
        owned.push(get_from_memory(item + 0x24));
        owned.push(item);
        rb_map_find_or_insert_with(module(ITEM_MAP_RVA), key[0], ITEM_NODE, |node| {
            save_to_memory(node + 0x14, [key[1], key[2]]);
            save_to_memory(node + 0x1c, item);
        });
    }
}

#[derive(Debug, PartialEq)]
struct WorldTeardown {
    teardown: Teardown,
    sound_calls: Vec<(u32, u32)>,
    cheats: Vec<u32>,
    /// Size and head shape of the trick sound and item maps afterwards.
    registries: Vec<(u32, [u32; 4])>,
}

fn destroy_world_mgr(port: bool) -> Option<WorldTeardown> {
    let mut vtable = [0u32; 25];
    vtable[0] = record_sound_delete as *const () as u32;
    vtable[0x60 / 4] = record_sound_stop as *const () as u32;
    let mut sounds = [[0u32; 2]; 3];

    let block = construct_world_mgr(true);
    let mut owned = vec![block];
    let registries = Registries::install();
    fill_registries(&vtable, &mut sounds, &mut owned);
    let events = pool_block(0x54);
    save_to_memory(block + 0xb4, [events, events, events + 0x54]);
    let ambient = pool_block(0x40);
    save_to_memory(block + 0x20c, [ambient, ambient, ambient + 0x40]);
    for key in [2, 8, 4] {
        rb_int_map_find_or_insert(block + 0x8c, key);
    }
    owned.extend([0x1e4, 0x1ec, 0x1f8, 0x1a0, 0x1c8, 0xc0, 0xcc, 0x128, 0x134].map(|offset| get_from_memory::<u32>(block + offset)));

    SOUND_CALLS.lock().unwrap().clear();
    let before = words(block, ZT_WORLD_MGR_SIZE);
    let lists = freelist_lengths();
    let captured = keeping_water_animations(|| {
        delete_recorder::capture(|| unsafe {
            if port {
                WORLD_DESTRUCTOR.hooked()(block as *const u32);
            } else {
                with_all_ports_off(KEPT_ON, || WORLD_DESTRUCTOR.vanilla()(block as *const u32));
            }
        })
    });
    let growth = freelist_growth(lists, freelist_lengths());
    let cheats = Registries::cheats();
    let left = [TRICK_SOUND_MAP_RVA, ITEM_MAP_RVA].map(|rva| (get_from_memory::<u32>(module(rva) + 4), head_shape(get_from_memory(module(rva))))).to_vec();
    let changed = changed_words(&before, &words(block, ZT_WORLD_MGR_SIZE));
    registries.restore();
    delete_block(block);
    let (_, deleted) = captured?;
    let deleted = deleted.iter().map(|pointer| owned.iter().position(|block| block == pointer)).collect();
    let sound_calls = std::mem::take(&mut *SOUND_CALLS.lock().unwrap());
    Some(WorldTeardown { teardown: Teardown { growth, deleted, changed }, sound_calls, cheats, registries: left })
}

pub(crate) fn run_ztworldmgr_lifecycle_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTWORLDMGR_LIFECYCLE";
    let mut failures = Vec::new();

    let destroy = |block: u32| {
        let registries = Registries::install();
        keeping_water_animations(|| unsafe { WORLD_DESTRUCTOR.hooked()(block as *const u32) });
        registries.restore();
        delete_block(block);
    };
    // Warm the animation and sound caches, so both compared constructions find them loaded.
    destroy(construct_world_mgr(false));
    let noise = bfmap_noise(vanilla_bf_world_mgr, destroy_bf_world_mgr);
    let construct = |port: bool| {
        let block = construct_world_mgr(port);
        let state = world_state(block, &noise);
        destroy(block);
        state
    };
    let (real, port) = (construct(false), construct(true));
    if real != port {
        failures.push(format!("constructor: real={real:x?} port={port:x?}"));
    }
    if real.mixers.iter().any(|mixer| mixer.links[0].1.is_empty() && mixer.links[1].1.is_empty()) || real.anims.iter().any(Vec::is_empty) {
        failures.push(format!("constructor: vanilla loaded no animation, so that path is not covered: {real:?}"));
    }

    destroy_world_mgr(false);
    let (Some(real), Some(port)) = (destroy_world_mgr(false), destroy_world_mgr(true)) else {
        failures.push("the operator_delete recorder could not be installed".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    if real != port {
        failures.push(format!("destructor: real={real:x?} port={port:x?}"));
    }
    if real.sound_calls.len() != 6 || real.cheats != [0, 0, 0, 0] || real.teardown.deleted.iter().filter(|index| index.is_some()).count() < 4 {
        failures.push(format!("destructor: vanilla did not reach the registries: {real:?}"));
    }

    // A manager built by the create detour and deleted through its own wrapper.
    let registries = Registries::install();
    let allocations = crate::ztworld::mgr::WORLD_MGR_ALLOCATIONS.owned_count();
    let manager = unsafe { WORLD_CREATE.hooked()() };
    if !crate::ztworld::mgr::WORLD_MGR_ALLOCATIONS.owns(manager) {
        failures.push("the create detour did not register its manager".to_string());
    }
    keeping_water_animations(|| unsafe { WORLD_DELETING.hooked()(manager, 1) });
    if crate::ztworld::mgr::WORLD_MGR_ALLOCATIONS.owned_count() != allocations {
        failures.push("the deleting destructor did not release its manager".to_string());
    }
    registries.restore();

    // Real-vs-port comparison of the scalar deleting wrapper (`0x57cefb`) on vanilla-allocated blocks,
    // for both flag=0 (destroy only) and flag=1 (destroy + operator_delete).
    for delete_flag in [0u8, 1u8] {
        let run_deleting = |port: bool| -> Option<(bool, bool)> {
            let block = construct_world_mgr(true);
            let registries = Registries::install();
            let captured = keeping_water_animations(|| {
                delete_recorder::capture(|| unsafe {
                    if port {
                        WORLD_DELETING.hooked()(block as *const u32, delete_flag) as u32
                    } else {
                        with_all_ports_off(KEPT_ON, || WORLD_DELETING.vanilla()(block as *const u32, delete_flag) as u32)
                    }
                })
            });
            registries.restore();
            let (ret, deleted) = captured?;
            let freed_self = deleted.contains(&block);
            if !freed_self {
                delete_block(block);
            }
            Some((ret == block, freed_self))
        };
        let van = run_deleting(false);
        let port = run_deleting(true);
        if van != port || van != Some((true, delete_flag & 1 != 0)) {
            failures.push(format!("deleting destructor (flag={delete_flag}): real={van:?} port={port:?}"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// Builds and initialises a soundscape, then returns what its destructor frees.
fn destroy_soundscape(port: bool, names: [u32; 4]) -> Option<(Vec<i64>, Vec<Option<usize>>)> {
    let soundscape = crate::ztsoundscape::live_support::allocate_uninitialized();
    let this = soundscape as u32;
    unsafe {
        std::ptr::write_bytes(soundscape as *mut u8, 0, 0x54);
        (*soundscape).construct();
        (*soundscape).init(names[0] as *const u8, names[1] as *const u8, names[2] as *const u8, names[3] as *const u8);
    }
    let owned: Vec<u32> = [0x10, 0x18, 0x40, 0x4c, 0x50].iter().map(|&offset| get_from_memory(this + offset)).collect();
    let lists = freelist_lengths();
    let captured = delete_recorder::capture(|| unsafe {
        if port {
            SOUNDSCAPE_DESTRUCTOR.hooked()(this as *const std::ffi::c_void);
        } else {
            with_all_ports_off(KEPT_ON, || SOUNDSCAPE_DESTRUCTOR.vanilla()(this as *const std::ffi::c_void));
        }
    });
    let growth = freelist_growth(lists, freelist_lengths());
    crate::ztsoundscape::live_support::destroy_standalone(soundscape);
    let (_, deleted) = captured?;
    Some((growth, deleted.iter().map(|pointer| owned.iter().position(|block| block == pointer)).collect()))
}

pub(crate) fn run_ztsoundscape_destructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSOUNDSCAPE_DESTRUCTOR";
    let scenario: u32 = get_from_memory(module(SCENARIO_MGR_RVA));
    if scenario == 0 {
        write_success_line(failure_log, &format!("{test_name} (skipped: ZTScenarioMgr not initialized)"));
        return false;
    }
    let names = unsafe {
        [
            GET_CROWD_AMBIENTS_NAME.hooked()(scenario as i32) as u32,
            GET_WORLD_AMBIENTS_NAME.hooked()(scenario as i32) as u32,
            GET_CROWD_CONFIG_NAME.hooked()(scenario as i32) as u32,
            GET_WORLD_CONFIG_NAME.hooked()(scenario as i32) as u32,
        ]
    };
    let mut failures = Vec::new();
    destroy_soundscape(false, names);
    let (Some(real), Some(port)) = (destroy_soundscape(false, names), destroy_soundscape(true, names)) else {
        failures.push("the operator_delete recorder could not be installed".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    if real != port {
        failures.push(format!("real={real:?} port={port:?}"));
    }
    if !real.1.contains(&Some(3)) {
        failures.push(format!("vanilla freed no ambients, so that path is not covered: {real:?}"));
    }
    finish_test(test_name, failures, failure_log)
}

const BFMAP_SIZE: u32 = 0x78;
const BFMAP_TILE_SIZE: u32 = 0x8c;

fn destroy_bfmap_case(mode: u8, populated: bool) -> Option<Teardown> {
    let block = new_block(BFMAP_SIZE, 0xa5);
    crate::bfmap::construct(block);
    let mut owned = Vec::new();
    if populated {
        // 2-tile new[] array with count header at tiles - 4.
        let raw_tiles = new_block(4 + BFMAP_TILE_SIZE * 2, 0);
        save_to_memory(raw_tiles, 2u32);
        let tiles = raw_tiles + 4;
        for index in 0..2 {
            let tile = tiles + index * BFMAP_TILE_SIZE;
            crate::vanilla_list::construct(tile, crate::vanilla_list::WORD_NODE_SIZE);
            crate::vanilla_list::push_back(get_from_memory(tile), 0x100 + index);
        }
        save_to_memory(block + 0x38, tiles);
        owned.push(raw_tiles);

        // Header vector<u32> at +0x0.
        let header_buf = pool_block(0x10);
        save_to_memory(block, [header_buf, header_buf + 8, header_buf + 0x10]);

        // Shadow set at +0x68 and overlay list at +0x64, plus second list at +0x48.
        crate::bfmap::add_shadow(block, 0x1000);
        crate::bfmap::add_shadow(block, 0x2000);
        crate::vanilla_list::push_back(get_from_memory(block + 0x64), 0x3000);
        crate::vanilla_list::push_back(get_from_memory(block + 0x48), 0x4000);

        // Populate tree44 at +0x3c and +0x4c with one 44-byte node each.
        for offset in [0x3c, 0x4c] {
            let head: u32 = get_from_memory(block + offset);
            let node = vanilla_pool::allocate_small(0x2c);
            unsafe { std::ptr::write_bytes(node as *mut u8, 0, 0x2c) };
            save_to_memory(node, 1u8);
            save_to_memory(node + 4, head);
            save_to_memory(head + 4, node);
            save_to_memory(head + 8, node);
            save_to_memory(head + 0xc, node);
            save_to_memory(block + offset + 4, 1u32);
        }
    }

    let before = words(block, BFMAP_SIZE);
    let lists = freelist_lengths();
    let captured = keeping_water_animations(|| {
        delete_recorder::capture(|| unsafe {
            match mode {
                0 => with_all_ports_off(KEPT_ON, || crate::bfmap::BFMAP_DESTRUCTOR.vanilla()(block as *const u32)),
                1 => crate::bfmap::destruct(block),
                _ => crate::bfmap::BFMAP_DESTRUCTOR.hooked()(block as *const u32),
            }
        })
    });
    let growth = freelist_growth(lists, freelist_lengths());
    let changed = changed_words(&before, &words(block, BFMAP_SIZE));
    delete_block(block);
    let (_, deleted) = captured?;
    Some(Teardown {
        growth,
        deleted: deleted.iter().map(|pointer| owned.iter().position(|entry| entry == pointer)).collect(),
        changed,
    })
}

pub(crate) fn run_bfmap_destructor_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMAP_DESTRUCTOR_LIVE";
    let mut failures = Vec::new();
    // Warm up Sorter::releaseAnis once before comparing.
    destroy_bfmap_case(0, false);
    for (label, populated) in [("empty", false), ("populated", true)] {
        let (Some(real), Some(port), Some(hooked)) = (
            destroy_bfmap_case(0, populated),
            destroy_bfmap_case(1, populated),
            destroy_bfmap_case(2, populated),
        ) else {
            failures.push(format!("{label}: the operator_delete recorder could not be installed"));
            break;
        };
        if real != port {
            failures.push(format!("{label} port mismatch: real={real:x?} port={port:x?}"));
        }
        if real != hooked {
            failures.push(format!("{label} hooked mismatch: real={real:x?} hooked={hooked:x?}"));
        }
        if populated && (!real.deleted.contains(&Some(0)) || real.growth.iter().sum::<i64>() < 10) {
            failures.push(format!("{label}: vanilla did not free expected blocks: {real:?}"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// `BFMAP_CONSTRUCTOR_LIVE`: compares `BFMap::BFMap` (`0x004625af`) across `.vanilla()`, `bfmap::construct`, and
/// `.hooked()` on a poisoned `0x78`-byte block, verifying all written fields, tree/list sentinels, and freelist growth.
pub(crate) fn run_bfmap_constructor_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMAP_CONSTRUCTOR_LIVE";
    let mut failures = Vec::new();

    let run = |mode: u8| {
        let block = new_block(BFMAP_SIZE, 0xa5);
        let lists = freelist_lengths();
        let returned = keeping_water_animations(|| unsafe {
            match mode {
                0 => with_all_ports_off(KEPT_ON, || BFMAP_CONSTRUCTOR.vanilla()(block as *const u32) as u32),
                1 => crate::bfmap::construct(block),
                _ => BFMAP_CONSTRUCTOR.hooked()(block as *const u32) as u32,
            }
        });
        let growth = freelist_growth(lists, freelist_lengths());
        let mut left = bytes(block, BFMAP_SIZE);
        let trees = [0x3cu32, 0x4c, 0x68].map(|offset| {
            let head: u32 = get_from_memory(block + offset);
            let size: u32 = get_from_memory(block + offset + 4);
            (head_shape(head), size)
        });
        let list_sentinels = [0x48u32, 0x64].map(|offset| {
            let sentinel: u32 = get_from_memory(block + offset);
            sentinel != 0 && get_from_memory::<u32>(sentinel) == sentinel && get_from_memory::<u32>(sentinel + 4) == sentinel
        });
        // Mask the 5 heap sentinel pointers and the 3 uninitialized comparator stack bytes (+0x44, +0x54, +0x70).
        for offset in [0x3cusize, 0x48, 0x4c, 0x64, 0x68] {
            left[offset..offset + 4].fill(0);
        }
        for offset in [0x44usize, 0x54, 0x70] {
            left[offset] = 0;
        }
        keeping_water_animations(|| crate::bfmap::destruct(block));
        delete_block(block);
        (returned == block, left, trees, list_sentinels, growth)
    };

    // Warm up Sorter::acquireAnis once before comparing.
    run(0);
    let (real, port, hooked) = (run(0), run(1), run(2));
    if real != port {
        failures.push(format!("port mismatch: real={real:x?} port={port:x?}"));
    }
    if real != hooked {
        failures.push(format!("hooked mismatch: real={real:x?} hooked={hooked:x?}"));
    }
    if !real.0 || real.2.iter().any(|&(shape, size)| shape != EMPTY_HEAD || size != 0) || real.3.iter().any(|&ok| !ok) {
        failures.push(format!("vanilla did not produce expected empty map state: {real:x?}"));
    }
    finish_test(test_name, failures, failure_log)
}

/// `BFMGR_LOOKUP_CREATE_LIVE`: compares `BFMgr::lookup` (`0x004bdd7a`) and `BFMgr::createManager` (`0x004bdd91`)
/// across `.vanilla()`, Rust port, and `.hooked()` on registered, unregistered, and empty names.
pub(crate) fn run_bfmgr_lookup_create_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMGR_LOOKUP_CREATE_LIVE";
    let mut failures = Vec::new();
    let known = VanillaString::new(FACTORY_NAME);
    let habitat = VanillaString::new("ZTHabitatMgr");
    let unknown = VanillaString::new("openzt_test_no_such_mgr");
    let empty = VanillaString::new("");
    unsafe { REGISTERIT.vanilla()(known.as_ptr(), test_factory as *const u32) };

    for (label, name) in [("test_factory", &known), ("ZTHabitatMgr", &habitat), ("unknown", &unknown), ("empty", &empty)] {
        for flag in [false, true] {
            let real = with_all_ports_off(KEPT_ON, || unsafe { crate::bfmgr::LOOKUP_FULL.vanilla()(name.as_ptr() as *const i8, u32::from(flag)) });
            let port = crate::bfmgr::lookup(name.as_ptr() as u32, flag);
            let hooked = unsafe { crate::bfmgr::LOOKUP_FULL.hooked()(name.as_ptr() as *const i8, u32::from(flag)) };
            if real != port || real != hooked {
                failures.push(format!("lookup {label} flag={flag}: real={real:#x} port={port:#x} hooked={hooked:#x}"));
            }
            if (label == "test_factory" || label == "ZTHabitatMgr") && real == 0 {
                failures.push(format!("lookup {label} flag={flag}: expected non-zero factory"));
            }
        }
    }

    for (label, name) in [("test_factory", &known), ("unknown", &unknown), ("empty", &empty)] {
        let real = with_all_ports_off(KEPT_ON, || unsafe { CREATE_MANAGER.vanilla()(name.as_ptr() as *const i8) });
        let port = crate::bfmgr::create_manager(name.as_ptr() as u32);
        let hooked = unsafe { CREATE_MANAGER.hooked()(name.as_ptr() as *const i8) };
        if real != port || real != hooked {
            failures.push(format!("createManager {label}: real={real:#x} port={port:#x} hooked={hooked:#x}"));
        }
        if label == "test_factory" && real != FACTORY_RESULT {
            failures.push(format!("createManager {label}: expected {FACTORY_RESULT:#x}, got {real:#x}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}
