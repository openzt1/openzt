//! `BFPathFinder`: the A* search (`findPath` and its helpers `getNode`, `doChildren`, `doZChildren`, `doChild`,
//! `getBestNode`, `addOpenNode`, `makePath`), the cost, estimate and validity callbacks it runs for every neighbour,
//! `getPenultimatePos`, and the finder's storage. The finder's vtable (`0x006354a0`: `findPath`, `validate`, `cost`,
//! `estimate`) is only reached by vanilla callers such as `ZTGoalPutFood::decide`; the search calls the Rust functions
//! directly.
//!
//! ## Search
//! The open heap is a `vector<Node*>` ordered by `f` as MSVC's `make_heap`/`push_heap`/`pop_heap` order it (the
//! comparison is strictly-greater on `f`, ties break by the position the algorithm leaves them in), so the heap
//! operations are written out step for step; paths depend on the order among equal `f`. A node reached more cheaply
//! while it is already open re-makes the whole heap. The id tree (`std::map<int, Node*>`) is read here and grown through
//! vanilla's own insert, which allocates from the shared freelist. The two `if (GLOBAL_INI_DEBUG_LOGCUTOFF < 4)` dump
//! calls in `findPath` and `makePath` only write log lines and are not ported.
//!
//! ## Finder fields read here
//! `+0x08` the map (null for a map-less search), `+0x0c` the map-less bound, `+0x30` estimate mode, `+0x34` minimum
//! cost, `+0x50` 3D search, `+0x58` turn penalty (a double). A node is `0x38` bytes: grid position at `+0x18`,
//! direction at `+0x30`, height step at `+0x34`.
//!
//! ## Floating point
//! `cost` and `estimate` return their value in `ST0` at full precision and the search adds it to a double
//! (`FADD qword`), so both are typed `f64` here. `generated.rs` types them `f32`, which would round every step cost to
//! 24 bits; the two entries are therefore declared locally (`FunctionDef::new`) until the generator output is
//! corrected. Vanilla's x87 arithmetic rounds to the precision the process control word selects (24 bits in the game),
//! so the arithmetic here runs as x87 instructions too (see the `x87` module) rather than as SSE `f64`.
//!
//! ## Storage
//! The constructor, destructor, `init`, `clearLists`, `makeID` and `setNodeMax` manage the finder's own containers in
//! place, byte-compatible with vanilla (the finder is embedded in `BFAIMgr` and the search is still vanilla): the open
//! heap vector (`+0x60`), the result path list (`+0x70`, 20-byte nodes), the node array (`+0x74`, `operator_new`) and
//! the node tree (`+0x7c`, 24-byte nodes). Tree and list nodes go back onto the shared freelist (`DAT_00638008`); the
//! two container heads come from vanilla's own constructors because their slow path refills the pool.
//!
//! `LIST24_CTOR`'s `generated.rs` entry omits the one stack argument the function pops (`RET 4`), so it is declared
//! locally, as is the node tree's constructor (`0x00404fd6`, no entry).
//!
//! `getPenultimatePos`'s `generated.rs` entry lists the list pointer first; the body takes the output position first
//! and the list second, so it is declared locally as well.

use openzt_detour::{
    generated::{
        bfmap::GET_DIRECTION_1 as MAP_GET_DIRECTION,
        bfpathfinder::{CLEAR_LISTS, CONSTRUCTOR, DESTRUCTOR, FIND_PATH, INIT, MAKE_ID, SET_NODE_MAX, VALIDATE},
        bfpathfinderinfo::GET as BFPATHFINDERINFO_GET,
        bfunit::GET_PATH_COST,
        msvc_std_list_ivec3::INSERT_IVEC3,
        msvc_std_vectorint::INSERT_N as HEAP_INSERT_N,
        poolalloc::{ALLOCATE as POOL_ALLOCATE, DEALLOCATE as POOL_DEALLOCATE},
        standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::geometry::tile_at,
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
    vanilla_list::NodeList,
};

pub(crate) const ESTIMATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const [i32; 3], *const [i32; 3], *const u32) -> f64> = FunctionDef::new(0x0041_5247);
pub(crate) const COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const [i32; 3], *const u32) -> f64> = FunctionDef::new(0x0041_53e3);
const LIST_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef::new(0x0040_6db6);
const TREE_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef::new(0x0040_4fd6);
pub(crate) const GET_PENULTIMATE_POS: FunctionDef<unsafe extern "cdecl" fn(*mut i32, *const u32) -> *mut i32> = FunctionDef::new(0x0042_bb16);

mod finder {
    pub const MAP: u32 = 0x08;
    pub const MAP_BOUND: u32 = 0x0c;
    pub const ESTIMATE_MODE: u32 = 0x30;
    pub const MIN_COST: u32 = 0x34;
    pub const THREE_D: u32 = 0x50;
    pub const TURN_PENALTY: u32 = 0x58;
    pub const MAP_TILE_COUNT: u32 = 0x10;
    pub const START: u32 = 0x14;
    pub const GOAL: u32 = 0x20;
    pub const GOAL_ID: u32 = 0x2c;
    pub const MAP_SIZE: u32 = 0x38;
    pub const NODE_MAX: u32 = 0x3c;
    pub const COST_MAX: u32 = 0x40;
    pub const VECTOR_INCREMENT: u32 = 0x44;
    pub const HEURISTIC: u32 = 0x48;
    pub const DIAGONAL_MOVES: u32 = 0x4c;
    pub const HEAP_BEGIN: u32 = 0x60;
    pub const HEAP_END: u32 = 0x64;
    pub const HEAP_CAPACITY_END: u32 = 0x68;
    pub const PATH_LIST: u32 = 0x70;
    pub const NODE_ARRAY: u32 = 0x74;
    pub const NODES_USED: u32 = 0x78;
    pub const TREE_HEAD: u32 = 0x7c;
    pub const TREE_SIZE: u32 = 0x80;
    pub const TREE_FLAG: u32 = 0x84;
    pub const ERROR: u32 = 0x88;
}

/// `BFPathFinderInfo`'s fields, read by `init`.
mod settings {
    pub const MAP_SIZE: u32 = 0x00;
    pub const MIN_COST: u32 = 0x04;
    pub const NODE_MAX: u32 = 0x08;
    pub const COST_MAX: u32 = 0x0c;
    pub const VECTOR_INCREMENT: u32 = 0x10;
    pub const HEURISTIC: u32 = 0x14;
    pub const ESTIMATE_FUNC: u32 = 0x18;
    pub const DIAGONAL_MOVES: u32 = 0x1c;
}

/// The finder's vtable (`findPath`, `validate`, `cost`, `estimate`).
const VTABLE_RVA: u32 = 0x0023_54a0;
const NODE_ARRAY_STRIDE: u32 = 0x38;

mod node {
    pub const POSITION: u32 = 0x18;
    pub const DIRECTION: u32 = 0x30;
    pub const HEIGHT_STEP: u32 = 0x34;
}

/// The step-length cost table: a double per `|dx| + |dy| (+ |dz|)`, indexed unchecked.
const STEP_COST_TABLE_RVA: u32 = 0x0023_5460;
/// The cost multiplier for a step onto a tile that is off the map.
const OFF_MAP_MULTIPLIER_RVA: u32 = 0x0023_5494;
/// The default position `getPenultimatePos` answers for an empty path.
const DEFAULT_POSITION_RVA: u32 = 0x0023_9370;
/// `estimate` multiplies by this float.
const ESTIMATE_SCALE: f64 = 1.0;
/// The map-less search accepts heights within this many steps of zero.
const MAPLESS_HEIGHT_LIMIT: i32 = 0xc;

/// Single `x87` operations. Vanilla computes these on the FPU stack, where each result is rounded to the mantissa the
/// control word's precision field selects (the game runs with single precision, so a result carries 24 bits). Running
/// the same instructions here gives the same rounding whatever the control word holds; SSE arithmetic would not.
mod x87 {
    use std::arch::asm;

    pub fn mul(a: f64, b: f64) -> f64 {
        let mut out = 0f64;
        unsafe { asm!("fld qword ptr [{a}]", "fmul qword ptr [{b}]", "fstp qword ptr [{o}]", a = in(reg) &a, b = in(reg) &b, o = in(reg) &mut out, out("st(0)") _, out("st(1)") _, options(nostack)) };
        out
    }

    pub fn add(a: f64, b: f64) -> f64 {
        let mut out = 0f64;
        unsafe { asm!("fld qword ptr [{a}]", "fadd qword ptr [{b}]", "fstp qword ptr [{o}]", a = in(reg) &a, b = in(reg) &b, o = in(reg) &mut out, out("st(0)") _, out("st(1)") _, options(nostack)) };
        out
    }

    pub fn sqrt(a: f64) -> f64 {
        let mut out = 0f64;
        unsafe { asm!("fld qword ptr [{a}]", "fsqrt", "fstp qword ptr [{o}]", a = in(reg) &a, o = in(reg) &mut out, out("st(0)") _, out("st(1)") _, options(nostack)) };
        out
    }
}

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn read_position(address: u32) -> [i32; 3] {
    [get_from_memory(address), get_from_memory(address + 4), get_from_memory(address + 8)]
}

/// The distances as `x87` sees them in `estimate`: three signed deltas, the height doubled.
pub(crate) fn estimate(finder: u32, from: [i32; 3], to: [i32; 3]) -> f64 {
    let dx = to[0].wrapping_sub(from[0]);
    let dy = to[1].wrapping_sub(from[1]);
    let dz = to[2].wrapping_sub(from[2]).wrapping_mul(2);
    let mode: i32 = get_from_memory(finder + finder::ESTIMATE_MODE);
    let min_cost = f64::from(get_from_memory::<i32>(finder + finder::MIN_COST));
    let three_d = get_from_memory::<u8>(finder + finder::THREE_D) != 0;
    let squared = |with_height: bool| {
        let flat = dy.wrapping_mul(dy).wrapping_add(dx.wrapping_mul(dx));
        if with_height {
            flat.wrapping_add(dz.wrapping_mul(dz))
        } else {
            flat
        }
    };
    let scaled = |distance: f64| x87::mul(x87::mul(distance, min_cost), ESTIMATE_SCALE);
    match mode {
        0 => scaled(f64::from(squared(three_d))),
        1 => {
            let flat = dy.wrapping_abs().wrapping_add(dx.wrapping_abs());
            scaled(f64::from(if three_d { flat.wrapping_add(dz.wrapping_abs()) } else { flat }))
        }
        2 => {
            let flat = dx.wrapping_abs().max(dy.wrapping_abs());
            scaled(f64::from(if three_d { flat.max(dz) } else { flat }))
        }
        _ => scaled(x87::sqrt(f64::from(squared(three_d)))),
    }
}

/// `BFPathFinder::cost`: the table cost of the step, plus the turn penalty when the direction (or, in 3D, the height
/// step) changes, times `BFUnit::getPathCost` between the two tiles. A destination off the map costs the table
/// value times the off-map multiplier.
pub(crate) unsafe fn cost(finder: u32, from_node: u32, to: [i32; 3], unit: u32) -> f64 {
    let from = read_position(from_node + node::POSITION);
    let delta = [to[0].wrapping_sub(from[0]), to[1].wrapping_sub(from[1]), to[2].wrapping_sub(from[2])];
    let three_d = get_from_memory::<u8>(finder + finder::THREE_D) != 0;
    let vertical = if three_d { delta[1].wrapping_abs().wrapping_add(delta[2].wrapping_abs()) } else { delta[1].wrapping_abs() };
    let index = vertical.wrapping_add(delta[0].wrapping_abs()) as u32;
    let mut step: f64 = get_from_memory(base().wrapping_add(STEP_COST_TABLE_RVA).wrapping_add(index.wrapping_mul(8)));

    let penalty: f64 = get_from_memory(finder + finder::TURN_PENALTY);
    if !penalty.is_nan() && penalty != 0.0 {
        let direction = unsafe { MAP_GET_DIRECTION.hooked()(delta.as_ptr() as *const _) };
        if direction != get_from_memory::<i32>(from_node + node::DIRECTION) {
            step = x87::add(step, penalty);
        }
        if three_d && delta[2] != get_from_memory::<i32>(from_node + node::HEIGHT_STEP) {
            step = x87::add(step, penalty);
        }
    }

    let map: u32 = get_from_memory(finder + finder::MAP);
    if map == 0 || unit == 0 {
        return step;
    }
    let from_tile = tile_at(map, from[0], from[1]);
    let to_tile = tile_at(map, to[0], to[1]);
    if to_tile == 0 {
        return x87::mul(step, f64::from(get_from_memory::<i32>(base() + OFF_MAP_MULTIPLIER_RVA)));
    }
    let path_cost = unsafe { GET_PATH_COST.hooked()(unit as *const u32, from_tile as i32, to_tile as i32) } as i32;
    x87::mul(f64::from(path_cost), step)
}

/// `BFPathFinder::validate`: the map's own movement rules, or for a map-less search a plain bounds check.
pub(crate) unsafe fn validate(finder: u32, from_node: u32, to: *const [i32; 3], unit: u32) -> u32 {
    let map: u32 = get_from_memory(finder + finder::MAP);
    if map != 0 {
        let three_d: i8 = get_from_memory(finder + finder::THREE_D);
        return u32::from(crate::bfmap::validate(map, read_position(from_node + node::POSITION), unsafe { *to }, unit, three_d != 0));
    }
    let [x, y, z] = unsafe { *to };
    let bound: i32 = get_from_memory(finder + finder::MAP_BOUND);
    u32::from(!(x < 0 || y < 0 || x >= bound || y >= bound || !(-MAPLESS_HEIGHT_LIMIT..=MAPLESS_HEIGHT_LIMIT).contains(&z)))
}

/// `BFPathFinder::getPenultimatePos`: drops the last step of a path list of 20-byte nodes when more than one remains,
/// then answers the step that is now last. An empty list answers the default position.
pub(crate) fn penultimate_pos(list_sentinel: u32) -> [i32; 3] {
    let steps = NodeList::path_steps(list_sentinel);
    let count = steps.len();
    if count == 0 {
        return read_position(base() + DEFAULT_POSITION_RVA);
    }
    if count > 1 {
        steps.pop_back();
    }
    read_position(steps.last() + 8)
}


/// The A* search's node fields (`0x38` bytes each; `node` above holds the three read by the cost callbacks).
mod search_node {
    pub const F: u32 = 0x00;
    pub const G: u32 = 0x08;
    pub const H: u32 = 0x10;
    pub const POSITION: u32 = 0x18;
    pub const ID: u32 = 0x24;
    pub const PARENT: u32 = 0x28;
    pub const STATE: u32 = 0x2c;
    pub const DIRECTION: u32 = 0x30;
    pub const HEIGHT_STEP: u32 = 0x34;
    pub const OPEN: u32 = 1;
    pub const CLOSED: u32 = 2;
}

/// Error codes the search leaves at `finder + 0x88`.
mod search_error {
    pub const NO_MAP: u32 = 1;
    pub const NODE_LIMIT: u32 = 2;
    pub const NO_OPEN_NODES: u32 = 3;
}

/// The turn penalty a 3D search uses (`0.1`).
const THREE_D_TURN_PENALTY: f64 = f64::from_bits(0x3fb9_9999_9999_999a);
/// `unit + 0x1bc` value that forces a 3D search, and the tile flag bit that does the same.
const UNIT_FORCES_THREE_D: u32 = 3;
const TILE_FLAGS: u32 = 0x85;
const TILE_TANK_BIT: u8 = 0x20;
const UNIT_GOAL_TILE: u32 = 0x158;
const UNIT_START_DIRECTION: u32 = 0x12c;
const UNIT_START_HEIGHT_STEP: u32 = 0x208;
const UNIT_STATE: u32 = 0x1bc;

/// `std::map<int, Node*>::insert(hint, pair)` (`0x0040a01d`, `RET 0xc`): writes the iterator of the new tree node to
/// the first argument.
const TREE_INSERT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *mut u32, u32, *const [i32; 2])> = FunctionDef::new(0x0040_a01d);

fn node_f64(node: u32, field: u32) -> f64 {
    get_from_memory(node + field)
}

fn finder_error(finder: u32) -> u32 {
    get_from_memory(finder + finder::ERROR)
}

fn set_finder_error(finder: u32, code: u32) {
    save_to_memory(finder + finder::ERROR, code);
}

/// The id a position has in the node tree: row-major, with 3D searches offset by `z + 12` whole maps.
fn node_id(finder: u32, position: [i32; 3]) -> i32 {
    let bound: i32 = get_from_memory(finder + finder::MAP_BOUND);
    if get_from_memory::<u8>(finder + finder::THREE_D) == 0 {
        bound.wrapping_mul(position[0]).wrapping_add(position[1])
    } else {
        let tiles: i32 = get_from_memory(finder + finder::MAP_TILE_COUNT);
        position[2].wrapping_add(0xc).wrapping_mul(tiles).wrapping_add(bound.wrapping_mul(position[0])).wrapping_add(position[1])
    }
}

/// The first tree node whose key is not below `key`, or the head when there is none.
fn tree_lower_bound(head: u32, key: i32) -> u32 {
    let mut candidate = head;
    let mut node: u32 = get_from_memory(head + 4);
    while node != 0 {
        if get_from_memory::<i32>(node + 0x10) < key {
            node = get_from_memory(node + 0xc);
        } else {
            candidate = node;
            node = get_from_memory(node + 8);
        }
    }
    candidate
}

/// `getNode`: the search node for `position`, found through the id tree or taken from the node array. Answers `0`
/// (error `2`) when the array is used up.
fn get_node(finder: u32, position: [i32; 3], unit: u32) -> u32 {
    let _ = unit;
    let id = node_id(finder, position);
    let tree = finder + finder::TREE_HEAD;
    let head: u32 = get_from_memory(tree);
    let candidate = tree_lower_bound(head, id);
    if candidate != head && !(id < get_from_memory::<i32>(candidate + 0x10)) {
        return get_from_memory(candidate + 0x14);
    }
    let used: i32 = get_from_memory(finder + finder::NODES_USED);
    if get_from_memory::<i32>(finder + finder::NODE_MAX) <= used {
        set_finder_error(finder, search_error::NODE_LIMIT);
        return 0;
    }
    let node = get_from_memory::<u32>(finder + finder::NODE_ARRAY).wrapping_add((used as u32).wrapping_mul(NODE_ARRAY_STRIDE));
    save_to_memory(finder + finder::NODES_USED, used + 1);
    let mut inserted = 0u32;
    let entry = [id, 0];
    unsafe { TREE_INSERT.original()(tree as *const u32, &mut inserted, candidate, &entry) };
    save_to_memory(inserted + 0x14, node);
    for (index, value) in position.into_iter().enumerate() {
        save_to_memory(node + search_node::POSITION + index as u32 * 4, value);
    }
    save_to_memory(node + search_node::G, 0u32);
    save_to_memory(node + search_node::ID, id);
    save_to_memory(node + search_node::G + 4, 0u32);
    let heuristic = estimate(finder, position, read_position(finder + finder::GOAL));
    save_to_memory(node + search_node::H, heuristic);
    save_to_memory(node + search_node::F, x87::add(heuristic, node_f64(node, search_node::G)));
    save_to_memory(node + search_node::STATE, 0u32);
    save_to_memory(node + search_node::PARENT, 0u32);
    node
}

fn heap_get(begin: u32, index: i32) -> u32 {
    get_from_memory(begin.wrapping_add((index as u32).wrapping_mul(4)))
}

fn heap_set(begin: u32, index: i32, node: u32) {
    save_to_memory(begin.wrapping_add((index as u32).wrapping_mul(4)), node);
}

/// The heap's order: `a` sorts after `b` when its `f` is strictly greater.
fn after(a: u32, b: u32) -> bool {
    node_f64(a, search_node::F) > node_f64(b, search_node::F)
}

/// `addOpenNode`: appends `node` to the open heap (through vanilla's `insert_n` when the buffer is full) and sifts it
/// up, then marks it open.
fn add_open_node(finder: u32, node: u32) {
    let end: u32 = get_from_memory(finder + finder::HEAP_END);
    if end == get_from_memory::<u32>(finder + finder::HEAP_CAPACITY_END) {
        unsafe { HEAP_INSERT_N.original()((finder + finder::HEAP_BEGIN) as *const i32, end as *const u32, &node, 1) };
    } else {
        if end != 0 {
            save_to_memory(end, node);
        }
        save_to_memory(finder + finder::HEAP_END, end + 4);
    }
    let begin: u32 = get_from_memory(finder + finder::HEAP_BEGIN);
    let end: u32 = get_from_memory(finder + finder::HEAP_END);
    let value = heap_get(end, -1);
    let mut hole = (end.wrapping_sub(begin) as i32 >> 2) - 1;
    while hole > 0 {
        let parent = (hole - 1) / 2;
        if !after(heap_get(begin, parent), value) {
            break;
        }
        heap_set(begin, hole, heap_get(begin, parent));
        hole = parent;
    }
    heap_set(begin, hole, value);
    save_to_memory(node + search_node::STATE, search_node::OPEN);
}

/// Sifts `value` up from `hole` while its parent sorts after it, stopping at `top`.
fn push_heap(begin: u32, mut hole: i32, top: i32, value: u32) {
    while hole > top {
        let parent = (hole - 1) / 2;
        if !after(heap_get(begin, parent), value) {
            break;
        }
        heap_set(begin, hole, heap_get(begin, parent));
        hole = parent;
    }
    heap_set(begin, hole, value);
}

/// Moves the hole at `hole` down the heap of `count` elements, promoting the smaller child each step (the left one when
/// the children tie on the right being greater), and answers where the hole ended up.
fn sift_hole_down(begin: u32, mut hole: i32, count: i32) -> i32 {
    let mut child = hole * 2 + 2;
    while child < count {
        if after(heap_get(begin, child), heap_get(begin, child - 1)) {
            child -= 1;
        }
        heap_set(begin, hole, heap_get(begin, child));
        hole = child;
        child = child * 2 + 2;
    }
    if child == count {
        heap_set(begin, hole, heap_get(begin, child - 1));
        hole = child - 1;
    }
    hole
}

/// `getBestNode`: pops the lowest-`f` node off the open heap and closes it. An empty heap sets error `3`.
fn get_best_node(finder: u32) -> u32 {
    let begin: u32 = get_from_memory(finder + finder::HEAP_BEGIN);
    let end: u32 = get_from_memory(finder + finder::HEAP_END);
    if begin == end {
        set_finder_error(finder, search_error::NO_OPEN_NODES);
        return 0;
    }
    let last = (end.wrapping_sub(begin) as i32 >> 2) - 1;
    let value = heap_get(begin, last);
    heap_set(begin, last, heap_get(begin, 0));
    let hole = sift_hole_down(begin, 0, last);
    push_heap(begin, hole, 0, value);
    let best = heap_get(begin, last);
    save_to_memory(finder + finder::HEAP_END, end - 4);
    save_to_memory(best + search_node::STATE, search_node::CLOSED);
    best
}

/// Rebuilds the open heap in place after a node already on it got a smaller `f` (MSVC's `make_heap`).
fn remake_heap(finder: u32) {
    let begin: u32 = get_from_memory(finder + finder::HEAP_BEGIN);
    let end: u32 = get_from_memory(finder + finder::HEAP_END);
    let bytes = end.wrapping_sub(begin) as i32;
    if (bytes & !3) < 8 {
        return;
    }
    let count = bytes >> 2;
    let mut top = (count - 2) / 2;
    loop {
        let value = heap_get(begin, top);
        let hole = sift_hole_down(begin, top, count);
        push_heap(begin, hole, top, value);
        if top == 0 {
            break;
        }
        top -= 1;
    }
}

/// `doChild`: relaxes the step from `parent` onto `to`. A node reached cheaper than before (or for the first time)
/// takes the new cost and parent and is queued, or re-sorted when it is already queued.
unsafe fn do_child(finder: u32, parent: u32, to: [i32; 3], unit: u32) {
    let node = get_node(finder, to, unit);
    if node == 0 {
        return;
    }
    let step = unsafe { cost(finder, parent, to, unit) };
    let g = x87::add(step, node_f64(parent, search_node::G));
    let state: u32 = get_from_memory(node + search_node::STATE);
    // `FCOM` leaves "not below" for equal and unordered values alike.
    let cheaper = g < node_f64(node, search_node::G);
    if state != 0 && !cheaper {
        return;
    }
    save_to_memory(node + search_node::G, g);
    save_to_memory(node + search_node::F, x87::add(g, node_f64(node, search_node::H)));
    save_to_memory(node + search_node::PARENT, parent);
    let penalty: f64 = get_from_memory(finder + finder::TURN_PENALTY);
    if !penalty.is_nan() && penalty != 0.0 {
        let from = read_position(parent + search_node::POSITION);
        let delta = [to[0].wrapping_sub(from[0]), to[1].wrapping_sub(from[1]), to[2].wrapping_sub(from[2])];
        let direction = unsafe { MAP_GET_DIRECTION.hooked()(delta.as_ptr() as *const _) };
        save_to_memory(node + search_node::DIRECTION, direction);
        save_to_memory(node + search_node::HEIGHT_STEP, delta[2]);
    }
    if get_from_memory::<u32>(node + search_node::STATE) != search_node::OPEN {
        add_open_node(finder, node);
    } else {
        remake_heap(finder);
    }
}

/// `doZChildren`: expands the neighbours of `parent` on the layer `dz` away from it, four orthogonal ones (in the order
/// west, north, east, south) or all eight with diagonal moves on. In the eight-neighbour order the tile straight above
/// or below `parent` is skipped.
unsafe fn do_layer_children(finder: u32, parent: u32, unit: u32, dz: i32) {
    let [x, y, z] = read_position(parent + search_node::POSITION);
    let z = z.wrapping_add(dz);
    let step = |to: [i32; 3]| {
        if unsafe { validate(finder, parent, &to, unit) } != 0 {
            unsafe { do_child(finder, parent, to, unit) };
        }
    };
    if get_from_memory::<u32>(finder + finder::DIAGONAL_MOVES) == 0 {
        step([x.wrapping_sub(1), y, z]);
        step([x, y.wrapping_sub(1), z]);
        step([x.wrapping_add(1), y, z]);
        step([x, y.wrapping_add(1), z]);
        return;
    }
    for dx in -1..2 {
        for dy in -1..2 {
            if dx != 0 || dy != 0 {
                step([x.wrapping_add(dx), y.wrapping_add(dy), z]);
            }
        }
    }
}

/// `doChildren`: one layer in a flat search, the layers below, level with and above `parent` in a 3D one.
unsafe fn do_children(finder: u32, parent: u32, unit: u32) {
    if get_from_memory::<u8>(finder + finder::THREE_D) == 0 {
        unsafe { do_layer_children(finder, parent, unit, 0) };
        return;
    }
    for dz in -1..2 {
        unsafe { do_layer_children(finder, parent, unit, dz) };
    }
}

/// `makePath`: follows parents from `best` into the result list (start first). A one-step result is dropped, and so
/// is one that does not begin at the start.
fn make_path(finder: u32, best: u32) {
    if get_from_memory::<u32>(finder + finder::MAP) == 0 {
        set_finder_error(finder, search_error::NO_MAP);
        return;
    }
    let sentinel: u32 = get_from_memory(finder + finder::PATH_LIST);
    let list = NodeList::path_steps(sentinel);
    list.clear();
    let mut node = best;
    while node != 0 {
        let position = read_position(node + search_node::POSITION);
        let first: u32 = get_from_memory(sentinel);
        let mut out = 0i32;
        unsafe { INSERT_IVEC3.original()(&mut out, first as i32, position.as_ptr()) };
        node = get_from_memory(node + search_node::PARENT);
    }
    if list.len() == 1 {
        list.clear();
    }
    if !list.is_empty() {
        let first_id = node_id(finder, read_position(get_from_memory::<u32>(sentinel) + 8));
        if first_id != node_id(finder, read_position(finder + finder::START)) {
            list.clear();
        }
    }
}

/// `BFPathFinder::findPath`: A* from `start` to `goal` for `unit` over the map the finder points at. Leaves the path in
/// the finder's result list. With `partial` set a failed search still builds the path to the node nearest the goal.
/// Answers whether the goal was reached.
pub(crate) unsafe fn find_path(finder: u32, start: [i32; 3], goal: [i32; 3], unit: u32, partial: bool) -> bool {
    let map: u32 = get_from_memory(finder + finder::MAP);
    let start_tile = tile_at(map, start[0], start[1]);
    let goal_tile = tile_at(map, goal[0], goal[1]);
    if start_tile == 0 || goal_tile == 0 {
        return false;
    }
    let three_d = get_from_memory::<u32>(unit + UNIT_STATE) == UNIT_FORCES_THREE_D
        || get_from_memory::<u8>(start_tile + TILE_FLAGS) & TILE_TANK_BIT != 0
        || get_from_memory::<u8>(goal_tile + TILE_FLAGS) & TILE_TANK_BIT != 0;
    save_to_memory(finder + finder::THREE_D, u8::from(three_d));
    save_to_memory(finder + finder::TURN_PENALTY, if three_d { THREE_D_TURN_PENALTY } else { 0.0 });
    clear_lists(finder);
    set_finder_error(finder, 0);
    for (index, value) in start.into_iter().enumerate() {
        save_to_memory(finder + finder::START + index as u32 * 4, value);
    }
    for (index, value) in goal.into_iter().enumerate() {
        save_to_memory(finder + finder::GOAL + index as u32 * 4, value);
    }
    let goal_id = node_id(finder, goal);
    save_to_memory(finder + finder::GOAL_ID, goal_id);
    save_to_memory(unit + UNIT_GOAL_TILE, goal_tile);

    let mut node = get_node(finder, start, unit);
    if node == 0 {
        save_to_memory(unit + UNIT_GOAL_TILE, 0u32);
        return false;
    }
    let penalty: f64 = get_from_memory(finder + finder::TURN_PENALTY);
    if !penalty.is_nan() && penalty != 0.0 {
        save_to_memory(node + search_node::DIRECTION, get_from_memory::<u32>(unit + UNIT_START_DIRECTION));
        save_to_memory(node + search_node::HEIGHT_STEP, get_from_memory::<u32>(unit + UNIT_START_HEIGHT_STEP));
    }
    save_to_memory(node + search_node::STATE, search_node::CLOSED);
    let mut nearest = node;
    while finder_error(finder) == 0 {
        if node_f64(node, search_node::H) < node_f64(nearest, search_node::H) {
            nearest = node;
        }
        if get_from_memory::<i32>(node + search_node::ID) == goal_id {
            break;
        }
        unsafe { do_children(finder, node, unit) };
        node = get_best_node(finder);
    }
    if finder_error(finder) == 0 || partial {
        make_path(finder, nearest);
    }
    save_to_memory(unit + UNIT_GOAL_TILE, 0u32);
    finder_error(finder) == 0
}

/// Pushes a node on the 17..24-byte freelist (`DAT_00638008`), which holds both the 20-byte path nodes and the
/// 24-byte tree nodes.
fn push_freelist(node: u32) {
    NodeList::path_steps(0).free_node(node);
}

/// `BFPathFinder::makeID` (misnamed): erases the tree below `node`, right subtree first, returning each node to the
/// freelist.
fn erase_tree(mut node: u32) {
    while node != 0 {
        erase_tree(get_from_memory(node + 0xc));
        let left: u32 = get_from_memory(node + 0x8);
        push_freelist(node);
        node = left;
    }
}

/// Erases every node of the finder's tree and leaves it empty, when it holds any.
fn clear_tree(finder: u32) {
    if get_from_memory::<u32>(finder + finder::TREE_SIZE) == 0 {
        return;
    }
    let head: u32 = get_from_memory(finder + finder::TREE_HEAD);
    let mut node: u32 = get_from_memory(head + 4);
    while node != 0 {
        erase_tree(get_from_memory(node + 0xc));
        let left: u32 = get_from_memory(node + 0x8);
        push_freelist(node);
        node = left;
    }
    save_to_memory(head + 8, head);
    save_to_memory(head + 4, 0u32);
    save_to_memory(head + 0xc, head);
    save_to_memory(finder + finder::TREE_SIZE, 0u32);
}

/// Returns every node of the result path list to the freelist and links the sentinel to itself.
fn clear_path_list(finder: u32) {
    let sentinel: u32 = get_from_memory(finder + finder::PATH_LIST);
    NodeList::path_steps(sentinel).clear();
}

/// `BFPathFinder::clearLists`: empties the open heap, the result path, the node count and the node tree.
pub(crate) fn clear_lists(finder: u32) {
    save_to_memory(finder + finder::HEAP_END, get_from_memory::<u32>(finder + finder::HEAP_BEGIN));
    clear_path_list(finder);
    save_to_memory(finder + finder::NODES_USED, 0u32);
    clear_tree(finder);
}

/// `BFPathFinder::setNodeMax`: replaces the node array with `count` fresh nodes (every field at its "unvisited"
/// value) and grows the open heap's buffer to hold `count` entries when it is smaller.
pub(crate) fn set_node_max(finder: u32, count: u32) {
    save_to_memory(finder + finder::NODE_MAX, count);
    unsafe { OPERATOR_DELETE.original()(get_from_memory(finder + finder::NODE_ARRAY)) };
    let nodes = unsafe { OPERATOR_NEW.original()(count.wrapping_mul(NODE_ARRAY_STRIDE)) } as u32;
    if nodes != 0 && (count as i32) >= 1 {
        for index in 0..count {
            let node = nodes + index * NODE_ARRAY_STRIDE;
            for offset in [0x00u32, 0x04, 0x08, 0x0c, 0x10, 0x14, 0x28, 0x2c] {
                save_to_memory(node + offset, 0u32);
            }
            for offset in [0x18u32, 0x1c, 0x20, 0x24, 0x30] {
                save_to_memory(node + offset, u32::MAX);
            }
            save_to_memory(node + 0x34, 0xffff_fffeu32);
        }
    }
    save_to_memory(finder + finder::NODE_ARRAY, nodes);

    let begin: u32 = get_from_memory(finder + finder::HEAP_BEGIN);
    let capacity = (get_from_memory::<u32>(finder + finder::HEAP_CAPACITY_END).wrapping_sub(begin) as i32 >> 2) as u32;
    if capacity >= count {
        return;
    }
    let end: u32 = get_from_memory(finder + finder::HEAP_END);
    let used = end.wrapping_sub(begin) as i32 >> 2;
    let buffer = if count == 0 { 0 } else { (unsafe { POOL_ALLOCATE.original()(count.wrapping_mul(4)) }) as u32 };
    if begin != 0 {
        for index in 0..used.max(0) as u32 {
            save_to_memory(buffer + index * 4, get_from_memory::<u32>(begin + index * 4));
        }
        unsafe { POOL_DEALLOCATE.original()(begin as *const u32, capacity.wrapping_mul(4)) };
    }
    save_to_memory(finder + finder::HEAP_BEGIN, buffer);
    save_to_memory(finder + finder::HEAP_CAPACITY_END, buffer.wrapping_add(count.wrapping_mul(4)));
    save_to_memory(finder + finder::HEAP_END, buffer.wrapping_add((used as u32).wrapping_mul(4)));
}

/// `BFPathFinder::init`: loads the settings from `BFPathFinderInfo`, empties every container, forgets the start and
/// goal and sizes the node array.
pub(crate) fn init_finder(finder: u32) {
    let info = unsafe { BFPATHFINDERINFO_GET.original()() };
    save_to_memory(finder + finder::MAP_SIZE, get_from_memory::<u32>(info + settings::MAP_SIZE));
    save_to_memory(finder + finder::MIN_COST, get_from_memory::<u32>(info + settings::MIN_COST));
    save_to_memory(finder + finder::COST_MAX, get_from_memory::<u32>(info + settings::COST_MAX));
    save_to_memory(finder + finder::VECTOR_INCREMENT, get_from_memory::<u32>(info + settings::VECTOR_INCREMENT));
    save_to_memory(finder + finder::HEURISTIC, get_from_memory::<u32>(info + settings::HEURISTIC));
    save_to_memory(finder + finder::ESTIMATE_MODE, get_from_memory::<u32>(info + settings::ESTIMATE_FUNC));
    save_to_memory(finder + finder::DIAGONAL_MOVES, u32::from(get_from_memory::<u8>(info + settings::DIAGONAL_MOVES)));
    save_to_memory(finder + finder::HEAP_END, get_from_memory::<u32>(finder + finder::HEAP_BEGIN));
    clear_path_list(finder);
    for offset in 0..6u32 {
        save_to_memory(finder + finder::START + offset * 4, u32::MAX);
    }
    let width: i32 = get_from_memory(finder + finder::MAP_BOUND);
    let goal_x: i32 = get_from_memory(finder + finder::GOAL);
    let goal_y: i32 = get_from_memory(finder + finder::GOAL + 4);
    let goal_z: i32 = get_from_memory(finder + finder::GOAL + 8);
    let goal_id = if get_from_memory::<u8>(finder + finder::THREE_D) == 0 {
        width.wrapping_mul(goal_x).wrapping_add(goal_y)
    } else {
        goal_z.wrapping_add(0xc).wrapping_mul(get_from_memory::<i32>(finder + finder::MAP_TILE_COUNT)).wrapping_add(width.wrapping_mul(goal_x)).wrapping_add(goal_y)
    };
    save_to_memory(finder + finder::GOAL_ID, goal_id);
    save_to_memory(finder + finder::ERROR, 0u32);
    clear_tree(finder);
    save_to_memory(finder + finder::NODES_USED, 0u32);
    set_node_max(finder, get_from_memory(info + settings::NODE_MAX));
    save_to_memory(finder + finder::TURN_PENALTY, 0u32);
    save_to_memory(finder + finder::THREE_D, 0u8);
    save_to_memory(finder + finder::TURN_PENALTY + 4, 0u32);
}

/// `BFPathFinder::BFPathFinder`: builds the containers' heads through vanilla's constructors, points the finder at
/// `map` (null for a map-less search; the bound then comes from the settings) and runs `init`.
pub(crate) fn construct(finder: u32, map: u32, min_cost: u32) {
    for offset in 0..6u32 {
        save_to_memory(finder + finder::START + offset * 4, 0u32);
    }
    for offset in [finder::HEAP_BEGIN, finder::HEAP_END, finder::HEAP_CAPACITY_END] {
        save_to_memory(finder + offset, 0u32);
    }
    unsafe {
        LIST_CTOR.original()((finder + finder::PATH_LIST) as *const u32, 0);
        TREE_CTOR.original()((finder + finder::TREE_HEAD) as *const u32, 0);
    }
    save_to_memory(finder + finder::TREE_SIZE, 0u32);
    save_to_memory(finder + finder::TREE_FLAG, min_cost as u8);
    let head: u32 = get_from_memory(finder + finder::TREE_HEAD);
    save_to_memory(head, 0u8);
    save_to_memory(head + 4, 0u32);
    save_to_memory(head + 8, head);
    save_to_memory(head + 0xc, head);
    save_to_memory(finder, base() + VTABLE_RVA);
    save_to_memory(finder + finder::NODE_ARRAY, 0u32);
    save_to_memory(finder + finder::MIN_COST, min_cost);
    save_to_memory(finder + finder::MAP_BOUND, 0u32);
    save_to_memory(finder + finder::MAP, map);
    if map == 0 {
        let size: u32 = get_from_memory(finder + finder::MAP_SIZE);
        save_to_memory(finder + finder::MAP_BOUND, size);
        save_to_memory(finder + finder::MAP_TILE_COUNT, size.wrapping_mul(size));
    } else {
        let height: u32 = get_from_memory(map + 0x30);
        save_to_memory(finder + finder::MAP_BOUND, height);
        save_to_memory(finder + finder::MAP_TILE_COUNT, get_from_memory::<u32>(map + 0x2c).wrapping_mul(height));
    }
    init_finder(finder);
}

/// `BFPathFinder::~BFPathFinder`: empties the containers and hands every block back to its allocator.
pub(crate) fn destruct(finder: u32) {
    save_to_memory(finder, base() + VTABLE_RVA);
    clear_lists(finder);
    unsafe { OPERATOR_DELETE.original()(get_from_memory(finder + finder::NODE_ARRAY)) };
    clear_tree(finder);
    let head: u32 = get_from_memory(finder + finder::TREE_HEAD);
    if head != 0 {
        push_freelist(head);
    }
    let sentinel: u32 = get_from_memory(finder + finder::PATH_LIST);
    NodeList::path_steps(sentinel).clear();
    push_freelist(sentinel);
    let begin: u32 = get_from_memory(finder + finder::HEAP_BEGIN);
    if begin != 0 {
        let bytes = (get_from_memory::<u32>(finder + finder::HEAP_CAPACITY_END).wrapping_sub(begin) as i32 >> 2) as u32 * 4;
        unsafe { POOL_DEALLOCATE.original()(begin as *const u32, bytes) };
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(ESTIMATE)]
    unsafe extern "thiscall" fn estimate_detour(this: *const u32, from: *const [i32; 3], to: *const [i32; 3], _unit: *const u32) -> f64 {
        estimate(this as u32, unsafe { *from }, unsafe { *to })
    }

    #[detour(COST)]
    unsafe extern "thiscall" fn cost_detour(this: *const u32, node: *const u32, to: *const [i32; 3], unit: *const u32) -> f64 {
        unsafe { cost(this as u32, node as u32, *to, unit as u32) }
    }

    #[detour(VALIDATE)]
    unsafe extern "thiscall" fn validate_detour(this: *const u32, node: *const u32, to: *const glam::i32::IVec3, unit: *const u32) -> u32 {
        unsafe { validate(this as u32, node as u32, to as *const [i32; 3], unit as u32) }
    }

    #[detour(CLEAR_LISTS)]
    unsafe extern "thiscall" fn clear_lists_detour(this: *const u32) {
        clear_lists(this as u32);
    }

    #[detour(MAKE_ID)]
    unsafe extern "thiscall" fn make_id_detour(_this: *const u32, node: u32) {
        erase_tree(node);
    }

    #[detour(SET_NODE_MAX)]
    unsafe extern "thiscall" fn set_node_max_detour(this: *const u32, count: u32) {
        set_node_max(this as u32, count);
    }

    #[detour(INIT)]
    unsafe extern "thiscall" fn init_detour(this: *const u32) {
        init_finder(this as u32);
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, map: i32, min_cost: u32) -> *const u32 {
        construct(this as u32, map as u32, min_cost);
        this
    }

    #[detour(DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        destruct(this as u32);
        this
    }

    #[detour(FIND_PATH)]
    unsafe extern "thiscall" fn find_path_detour(this: *const u32, start: *const i32, goal: *const i32, unit: i32, partial: i8) -> u32 {
        let read = |position: *const i32| [get_from_memory(position as u32), get_from_memory(position as u32 + 4), get_from_memory(position as u32 + 8)];
        u32::from(unsafe { find_path(this as u32, read(start), read(goal), unit as u32, partial != 0) })
    }

    #[detour(GET_PENULTIMATE_POS)]
    unsafe extern "cdecl" fn get_penultimate_pos_detour(out: *mut i32, list: *const u32) -> *mut i32 {
        let position = penultimate_pos(get_from_memory(list as u32));
        for (index, value) in position.into_iter().enumerate() {
            save_to_memory(out as u32 + index as u32 * 4, value);
        }
        out
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn estimate(finder: u32, from: &[i32; 3], to: &[i32; 3]) -> f64 {
            unsafe { super::ESTIMATE_DETOUR.call(finder as *const u32, from, to, std::ptr::null()) }
        }
        pub(crate) fn cost(finder: u32, node: u32, to: &[i32; 3], unit: u32) -> f64 {
            unsafe { super::COST_DETOUR.call(finder as *const u32, node as *const u32, to, unit as *const u32) }
        }
        pub(crate) fn validate(finder: u32, node: u32, to: &[i32; 3], unit: u32) -> u32 {
            unsafe { super::VALIDATE_DETOUR.call(finder as *const u32, node as *const u32, to.as_ptr() as *const _, unit as *const u32) }
        }
        pub(crate) fn clear_lists(finder: u32) {
            unsafe { super::CLEAR_LISTS_DETOUR.call(finder as *const u32) }
        }
        pub(crate) fn set_node_max(finder: u32, count: u32) {
            unsafe { super::SET_NODE_MAX_DETOUR.call(finder as *const u32, count) }
        }
        pub(crate) fn init(finder: u32) {
            unsafe { super::INIT_DETOUR.call(finder as *const u32) }
        }
        pub(crate) fn constructor(finder: u32, map: u32, min_cost: u32) {
            unsafe { super::CONSTRUCTOR_DETOUR.call(finder as *const u32, map as i32, min_cost) };
        }
        pub(crate) fn destructor(finder: u32) {
            unsafe { super::DESTRUCTOR_DETOUR.call(finder as *const u32) };
        }
        pub(crate) fn find_path(finder: u32, start: &[i32; 3], goal: &[i32; 3], unit: u32, partial: bool) -> bool {
            unsafe { super::FIND_PATH_DETOUR.call(finder as *const u32, start.as_ptr(), goal.as_ptr(), unit as i32, i8::from(partial)) & 0xff != 0 }
        }
        pub(crate) fn get_penultimate_pos(list: u32) -> [i32; 3] {
            let mut out = [0i32; 3];
            unsafe { super::GET_PENULTIMATE_POS_DETOUR.call(out.as_mut_ptr(), list as *const u32) };
            out
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfpathfinder detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
