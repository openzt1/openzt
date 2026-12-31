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
//! while it is already open re-makes the whole heap. The id tree (vanilla's `std::map<int, Node*>`) is a Rust hash map
//! (`node_tree`). The two `if (GLOBAL_INI_DEBUG_LOGCUTOFF < 4)` dump
//! calls in `findPath` and `makePath` only write log lines and are not ported.
//!
//! ## Finder fields read here
//! `+0x08` the map (null for a map-less search), `+0x0c` the map-less bound, `+0x30` estimate mode, `+0x34` minimum
//! cost, `+0x50` 3D search, `+0x58` turn penalty (a double). A node is `0x38` bytes: grid position at `+0x18`,
//! direction at `+0x30`, height step at `+0x34`.
//!
//! ## Floating point
//! `cost` and `estimate` return their value in `ST0` at full precision and the search adds it to a double
//! (`FADD qword`), so both are typed `f64`, as `generated.rs` types them (an `f32` would round every step cost to
//! 24 bits). Vanilla's x87 arithmetic rounds to the precision the process control word selects (24 bits in the game),
//! so the arithmetic here runs as x87 instructions too (see the `x87` module) rather than as SSE `f64`.
//!
//! ## Storage
//! The constructor, destructor, `init`, `clearLists`, `makeID` and `setNodeMax` manage the finder's containers in place at
//! vanilla's offsets (the finder is embedded in `BFAIMgr`). Nothing in vanilla reads the heap, the node array or the id
//! tree, so Rust owns all three: the open heap vector's buffer (`+0x60`, see `heap_buffer`), the node array (`+0x74`, see
//! `node_array`) and the id tree (`+0x7c`, see `node_tree`). The result path list (`+0x70`, 20-byte nodes) stays vanilla,
//! because the unit's path list is copied from it; its nodes go back onto the shared freelist (`DAT_00638008`), and its
//! head comes from vanilla's own constructor because that constructor's slow path refills the pool.
//!
//! A finder built by vanilla's own constructor (a test's "real" pole) holds vanilla-allocated blocks and a vanilla-shaped
//! tree; the port frees and clears those the vanilla way, and `makeID` stays the vanilla-shape tree eraser that vanilla's
//! `init`, `clearLists` and destructor reach through their detoured calls.
//!

use openzt_detour::{
    generated::{
        
        bfpathfinder::{CLEAR_LISTS, CONSTRUCTOR, COST, DESTRUCTOR, ESTIMATE, FIND_PATH, GET_PENULTIMATE_POS, INIT, MAKE_ID, SET_NODE_MAX, VALIDATE},
        bfpathfinderinfo::{GET as BFPATHFINDERINFO_GET, INIT as BFPATHFINDERINFO_INIT},
        bfunit::GET_PATH_COST,
        poolalloc::{ALLOCATE as POOL_ALLOCATE, DEALLOCATE as POOL_DEALLOCATE},
        standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfmap;
use crate::{
    bfentity::geometry::tile_at,
    bfinifile,
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
    vanilla_list::{self, NodeList},
    vanilla_string::VanillaString,
    zthelicopter::ATEXIT,
};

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
    pub const INITIALIZED: u32 = 0x1d;
}

/// The global `BFPathFinderInfo` singleton (`AISettings_006440a0`), its one-time init flag (`DAT_00644128`), and
/// its no-op `atexit` destructor (`0x0057e7c7`).
pub(crate) const PATHFINDER_INFO_RVA: u32 = 0x0064_40a0 - 0x40_0000;
pub(crate) const PATHFINDER_INFO_INIT_FLAG_RVA: u32 = 0x0064_4128 - 0x40_0000;
const PATHFINDER_INFO_DTOR_RVA: u32 = 0x0057_e7c7 - 0x40_0000;

/// `BFPathFinderInfo::init` (`0x0052609a`): reads the `[AI]` pathfinder settings from `zoo.ini` into `info`.
/// Always returns `true` (`AL = 1`).
pub(crate) fn pathfinder_info_init(info: u32) -> bool {
    let ai = VanillaString::new("AI");
    let ai_ptr = ai.as_ptr() as u32;
    let read_i32 = |key_name: &str, default: i32| {
        let key = VanillaString::new(key_name);
        bfinifile::read(ai_ptr, key.as_ptr() as u32, default)
    };
    save_to_memory(info + settings::MAP_SIZE, read_i32("MapSize", 20));
    save_to_memory(info + settings::MIN_COST, read_i32("MinCost", 2));
    save_to_memory(info + settings::NODE_MAX, read_i32("NodeMax", 500));
    save_to_memory(info + settings::COST_MAX, read_i32("CostMax", 300));
    save_to_memory(info + settings::VECTOR_INCREMENT, read_i32("VectorIncrement", 20));
    {
        let key = VanillaString::new("Heuristic");
        save_to_memory(info + settings::HEURISTIC, bfinifile::load_value_float(ai_ptr, key.as_ptr() as u32, 1.0));
    }
    save_to_memory(info + settings::ESTIMATE_FUNC, read_i32("EstimateFunc", 1));
    save_to_memory(info + settings::DIAGONAL_MOVES, u8::from(read_i32("AllowDiagonalMoves", 1) == 1));
    save_to_memory(info + settings::INITIALIZED, 1u8);
    true
}

/// `BFPathFinderInfo::get` (`0x00526573`): lazily initialises and returns the global `BFPathFinderInfo` singleton.
pub(crate) fn pathfinder_info_get() -> u32 {
    let flag_addr = base() + PATHFINDER_INFO_INIT_FLAG_RVA;
    let info_addr = base() + PATHFINDER_INFO_RVA;
    let flag: u8 = get_from_memory(flag_addr);
    if flag & 1 == 0 {
        save_to_memory(flag_addr, flag | 1);
        pathfinder_info_init(info_addr);
        unsafe { ATEXIT.original()((base() + PATHFINDER_INFO_DTOR_RVA) as i32) };
    }
    info_addr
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
        let direction = bfmap::direction_of_offset(delta[0], delta[1]);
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

/// The node tree (`finder+0x7c`): the position id -> search node map `getNode` consults. Rust owns it as a flat table indexed by id (a hash map for ids outside it); the
/// finder's tree head is a small block this module allocates, whose first sixteen bytes hold the empty-tree shape vanilla's
/// head has (the storage tests compare them) and whose last word points at the map. A finder built by vanilla's constructor
/// (a test's "real" pole) has a vanilla tree instead, so the cold paths ([`clear`], [`destroy`]) check
/// [`rust_blocks`] for the head and fall back to vanilla's shape for any other; only the port's own search reads a tree
/// through [`find`] and [`insert`], on finders the port built.
mod node_tree {
    use super::{finder, rust_blocks};
    use crate::util::{get_from_memory, save_to_memory};
    use std::collections::HashMap;
    use std::hash::{BuildHasherDefault, Hasher};

    /// Multiplicative hash of the id; the ids are dense row-major positions, so the default SipHash is wasted work.
    #[derive(Default)]
    pub(super) struct IdHasher(u64);

    impl Hasher for IdHasher {
        fn finish(&self) -> u64 {
            self.0
        }
        fn write(&mut self, bytes: &[u8]) {
            for &byte in bytes {
                self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        fn write_i32(&mut self, id: i32) {
            self.0 = u64::from(id as u32).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    }

    /// Ids below this are looked up in a flat table; any other id (a 3D search's offset ids, a negative one) uses the hash
    /// map. A 2D search's ids are dense row-major tile positions.
    const TABLE_LIMIT: usize = 1 << 18;

    /// The id -> node map: a table of `(generation, node)` indexed by id, emptied by bumping the generation, plus a hash map
    /// for ids outside the table.
    pub(super) struct IdMap {
        table: Vec<(u32, u32)>,
        generation: u32,
        spill: HashMap<i32, u32, BuildHasherDefault<IdHasher>>,
        len: usize,
    }

    impl Default for IdMap {
        fn default() -> Self {
            Self { table: Vec::new(), generation: 1, spill: HashMap::default(), len: 0 }
        }
    }

    impl IdMap {
        fn slot(id: i32) -> Option<usize> {
            usize::try_from(id).ok().filter(|&index| index < TABLE_LIMIT)
        }

        fn get(&self, id: i32) -> Option<u32> {
            match Self::slot(id) {
                Some(index) => self.table.get(index).filter(|entry| entry.0 == self.generation).map(|entry| entry.1),
                None => self.spill.get(&id).copied(),
            }
        }

        fn insert(&mut self, id: i32, node: u32) {
            match Self::slot(id) {
                Some(index) => {
                    if index >= self.table.len() {
                        let size = (index + 1).max(self.table.len() * 2).min(TABLE_LIMIT);
                        self.table.resize(size, (0, 0));
                    }
                    if self.table[index].0 != self.generation {
                        self.len += 1;
                    }
                    self.table[index] = (self.generation, node);
                }
                None => {
                    if self.spill.insert(id, node).is_none() {
                        self.len += 1;
                    }
                }
            }
        }

        fn clear(&mut self) {
            self.generation = self.generation.wrapping_add(1);
            if self.generation == 0 {
                self.table.fill((0, 0));
                self.generation = 1;
            }
            self.spill.clear();
            self.len = 0;
        }
    }

    /// Bytes of the head block: vanilla's sixteen plus the map pointer.
    const HEAD_BYTES: u32 = 0x14;
    const MAP_SLOT: u32 = 0x10;

    fn map<'a>(finder: u32) -> &'a mut IdMap {
        let head: u32 = get_from_memory(finder + finder::TREE_HEAD);
        unsafe { &mut *(get_from_memory::<u32>(head + MAP_SLOT) as *mut IdMap) }
    }

    /// Whether `head` is a port-built tree head. Outside the test build every finder is port-built (vanilla's
    /// constructor is detoured, and only the tests' real poles make vanilla-shaped finders), so this skips the registry.
    pub(super) fn is_rust_owned(head: u32) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        {
            head != 0 && rust_blocks::is_owned(head)
        }
        #[cfg(not(feature = "reimplementation-tests"))]
        {
            head != 0
        }
    }

    /// Gives `finder` an empty tree.
    pub(super) fn create(finder: u32) {
        let head = rust_blocks::allocate(HEAD_BYTES, 4);
        save_to_memory(head, 0u8);
        save_to_memory(head + 4, 0u32);
        save_to_memory(head + 8, head);
        save_to_memory(head + 0xc, head);
        save_to_memory(head + MAP_SLOT, Box::into_raw(Box::<IdMap>::default()) as u32);
        save_to_memory(finder + finder::TREE_HEAD, head);
        save_to_memory(finder + finder::TREE_SIZE, 0u32);
    }

    /// The node recorded for `id`.
    pub(super) fn find(finder: u32, id: i32) -> Option<u32> {
        map(finder).get(id)
    }

    /// Records `node` for `id` (which is not in the tree) and counts it.
    pub(super) fn insert(finder: u32, id: i32, node: u32) {
        map(finder).insert(id, node);
        let size: u32 = get_from_memory(finder + finder::TREE_SIZE);
        save_to_memory(finder + finder::TREE_SIZE, size + 1);
    }

    /// Empties the tree, keeping its capacity.
    pub(super) fn clear(finder: u32) {
        map(finder).clear();
        save_to_memory(finder + finder::TREE_SIZE, 0u32);
    }

    /// Frees the map and the head block.
    pub(super) fn destroy(finder: u32) {
        let head: u32 = get_from_memory(finder + finder::TREE_HEAD);
        drop(unsafe { Box::from_raw(get_from_memory::<u32>(head + MAP_SLOT) as *mut IdMap) });
        rust_blocks::release(head);
        save_to_memory(finder + finder::TREE_HEAD, 0u32);
    }

    /// Entry count, for the tests.
    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn len(finder: u32) -> usize {
        map(finder).len
    }
}

/// `getNode`: the search node for `position`, found through the id tree or taken from the node array. Answers `0`
/// (error `2`) when the array is used up.
fn get_node(finder: u32, position: [i32; 3], unit: u32) -> u32 {
    let _ = unit;
    let id = node_id(finder, position);
    if let Some(node) = node_tree::find(finder, id) {
        return node;
    }
    let used: i32 = get_from_memory(finder + finder::NODES_USED);
    if get_from_memory::<i32>(finder + finder::NODE_MAX) <= used {
        set_finder_error(finder, search_error::NODE_LIMIT);
        return 0;
    }
    let node = get_from_memory::<u32>(finder + finder::NODE_ARRAY).wrapping_add((used as u32).wrapping_mul(NODE_ARRAY_STRIDE));
    save_to_memory(finder + finder::NODES_USED, used + 1);
    node_tree::insert(finder, id, node);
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

/// `addOpenNode`: appends `node` to the open heap (growing the buffer as `insert_n` does when it is full) and sifts it
/// up, then marks it open.
fn add_open_node(finder: u32, node: u32) {
    let end: u32 = get_from_memory(finder + finder::HEAP_END);
    if end == get_from_memory::<u32>(finder + finder::HEAP_CAPACITY_END) {
        heap_buffer::push_back_full(finder + finder::HEAP_BEGIN, node);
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
        let direction = bfmap::direction_of_offset(delta[0], delta[1]);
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
        vanilla_list::insert_path_step(first, position.as_ptr() as u32);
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

/// Empties the finder's tree when it holds any. A Rust tree keeps its map; in the test build a vanilla-shaped one (a
/// finder built by a real pole's vanilla constructor) has its nodes returned to the freelist.
fn clear_tree(finder: u32) {
    if get_from_memory::<u32>(finder + finder::TREE_SIZE) == 0 {
        return;
    }
    let head: u32 = get_from_memory(finder + finder::TREE_HEAD);
    if node_tree::is_rust_owned(head) {
        node_tree::clear(finder);
        return;
    }
    #[cfg(feature = "reimplementation-tests")]
    clear_vanilla_tree(finder, head);
}

/// Empties a vanilla-shaped tree: its nodes go back to the freelist and the head is relinked to itself.
#[cfg(feature = "reimplementation-tests")]
fn clear_vanilla_tree(finder: u32, head: u32) {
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

/// Blocks the finder's containers own, allocated by Rust. Nothing in vanilla reads or frees the node array or the open
/// heap's buffer (every `BFPathFinder` method is ported), so both come from Rust's allocator and are freed there. A block is
/// freed by whoever allocated it: [`rust_blocks::release`] answers whether a block is one of ours, and the callers hand any
/// other block (one vanilla built, such as a finder constructed through the real constructor in a test) back to the
/// allocator it came from.
mod rust_blocks {
    use std::alloc::{alloc, dealloc, Layout};
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};

    /// Block address -> layout, for every block this module allocated.
    static OWNED: LazyLock<Mutex<HashMap<u32, Layout>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

    #[cfg(feature = "reimplementation-tests")]
    thread_local! {
        /// While set, callers use vanilla's allocators, so a finder built by a "real" pole (vanilla's constructor reaches
        /// the ported `init`, and vanilla's destructor frees the containers inline) owns blocks vanilla can free.
        static VANILLA_ALLOCATOR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub(super) fn vanilla_allocator() -> bool {
        #[cfg(feature = "reimplementation-tests")]
        {
            VANILLA_ALLOCATOR.with(|flag| flag.get())
        }
        #[cfg(not(feature = "reimplementation-tests"))]
        {
            false
        }
    }

    /// Runs `body` with the finder's containers allocated by vanilla's allocators.
    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn with_vanilla_allocator<R>(body: impl FnOnce() -> R) -> R {
        let previous = VANILLA_ALLOCATOR.with(|flag| flag.replace(true));
        let result = body();
        VANILLA_ALLOCATOR.with(|flag| flag.set(previous));
        result
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn is_owned(block: u32) -> bool {
        OWNED.lock().unwrap().contains_key(&block)
    }

    /// A block of `bytes` (at least `align`), or `0` when the allocation fails.
    pub(super) fn allocate(bytes: u32, align: usize) -> u32 {
        let layout = Layout::from_size_align((bytes as usize).max(align), align).expect("finder block layout");
        let block = unsafe { alloc(layout) } as u32;
        if block != 0 {
            OWNED.lock().unwrap().insert(block, layout);
        }
        block
    }

    /// Frees `block` and answers `true` when this module allocated it; answers `false` and leaves it alone otherwise.
    pub(super) fn release(block: u32) -> bool {
        match OWNED.lock().unwrap().remove(&block) {
            Some(layout) => {
                unsafe { dealloc(block as *mut u8, layout) };
                true
            }
            None => false,
        }
    }
}

/// The node array (`finder+0x74`): `0x38`-byte search nodes.
mod node_array {
    use super::{rust_blocks, NODE_ARRAY_STRIDE, OPERATOR_DELETE, OPERATOR_NEW};

    /// A block for `count` nodes, or `0` when the allocation fails (as `operator new` would answer).
    pub(super) fn allocate(count: u32) -> u32 {
        let bytes = count.wrapping_mul(NODE_ARRAY_STRIDE);
        if rust_blocks::vanilla_allocator() {
            return unsafe { OPERATOR_NEW.original()(bytes) } as u32;
        }
        rust_blocks::allocate(bytes, 8)
    }

    /// Frees a block from [`allocate`] or, for one vanilla allocated, through `operator delete`. `0` is a no-op.
    pub(super) fn free(block: u32) {
        if block != 0 && !rust_blocks::release(block) {
            unsafe { OPERATOR_DELETE.original()(block) };
        }
    }
}

/// The open heap's buffer (`finder+0x60`..`+0x68`, a `vector<Node*>`).
mod heap_buffer {
    use super::{rust_blocks, POOL_ALLOCATE, POOL_DEALLOCATE};
    use crate::util::{get_from_memory, save_to_memory};

    /// A buffer for `count` pointers; `0` for none, as the vector's allocator answers for zero.
    pub(super) fn allocate(count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        if rust_blocks::vanilla_allocator() {
            return unsafe { POOL_ALLOCATE.original()(count.wrapping_mul(4)) } as u32;
        }
        rust_blocks::allocate(count.wrapping_mul(4), 4)
    }

    /// Frees a buffer of `capacity_bytes` from [`allocate`] or, for one vanilla allocated, back to vanilla's pool.
    pub(super) fn free(block: u32, capacity_bytes: u32) {
        if block != 0 && !rust_blocks::release(block) {
            unsafe { POOL_DEALLOCATE.original()(block as *const u32, capacity_bytes) };
        }
    }

    /// `vector<Node*>::insert_n` of one element at the end of a full vector: vanilla's growth policy (the new capacity is
    /// the size plus the larger of one and the size) with the copy, the append and the release of the old buffer.
    /// `triple` is the address of the vector's begin word.
    pub(super) fn push_back_full(triple: u32, node: u32) {
        let begin: u32 = get_from_memory(triple);
        let end: u32 = get_from_memory(triple + 4);
        let capacity_end: u32 = get_from_memory(triple + 8);
        let size = end.wrapping_sub(begin) >> 2;
        let new_capacity = size.wrapping_add(size.max(1));
        let buffer = allocate(new_capacity);
        for index in 0..size {
            save_to_memory(buffer + index * 4, get_from_memory::<u32>(begin + index * 4));
        }
        save_to_memory(buffer + size * 4, node);
        free(begin, capacity_end.wrapping_sub(begin));
        save_to_memory(triple, buffer);
        save_to_memory(triple + 4, buffer + (size + 1) * 4);
        save_to_memory(triple + 8, buffer + new_capacity * 4);
    }
}

/// `BFPathFinder::setNodeMax`: replaces the node array with `count` fresh nodes (every field at its "unvisited"
/// value) and grows the open heap's buffer to hold `count` entries when it is smaller.
pub(crate) fn set_node_max(finder: u32, count: u32) {
    save_to_memory(finder + finder::NODE_MAX, count);
    node_array::free(get_from_memory(finder + finder::NODE_ARRAY));
    let nodes = node_array::allocate(count);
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
    let buffer = heap_buffer::allocate(count);
    if begin != 0 {
        for index in 0..used.max(0) as u32 {
            save_to_memory(buffer + index * 4, get_from_memory::<u32>(begin + index * 4));
        }
        heap_buffer::free(begin, capacity.wrapping_mul(4));
    }
    save_to_memory(finder + finder::HEAP_BEGIN, buffer);
    save_to_memory(finder + finder::HEAP_CAPACITY_END, buffer.wrapping_add(count.wrapping_mul(4)));
    save_to_memory(finder + finder::HEAP_END, buffer.wrapping_add((used as u32).wrapping_mul(4)));
}

/// `BFPathFinder::init`: loads the settings from `BFPathFinderInfo`, empties every container, forgets the start and
/// goal and sizes the node array.
pub(crate) fn init_finder(finder: u32) {
    let info = pathfinder_info_get();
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
    vanilla_list::construct(finder + finder::PATH_LIST, vanilla_list::LIST24_NODE_SIZE);
    node_tree::create(finder);
    save_to_memory(finder + finder::TREE_FLAG, min_cost as u8);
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
    node_array::free(get_from_memory(finder + finder::NODE_ARRAY));
    clear_tree(finder);
    let head: u32 = get_from_memory(finder + finder::TREE_HEAD);
    let rust_owned = node_tree::is_rust_owned(head);
    if rust_owned {
        node_tree::destroy(finder);
    }
    #[cfg(feature = "reimplementation-tests")]
    if !rust_owned && head != 0 {
        push_freelist(head);
    }
    let sentinel: u32 = get_from_memory(finder + finder::PATH_LIST);
    NodeList::path_steps(sentinel).clear();
    push_freelist(sentinel);
    let begin: u32 = get_from_memory(finder + finder::HEAP_BEGIN);
    if begin != 0 {
        let bytes = (get_from_memory::<u32>(finder + finder::HEAP_CAPACITY_END).wrapping_sub(begin) as i32 >> 2) as u32 * 4;
        heap_buffer::free(begin, bytes);
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(ESTIMATE)]
    unsafe extern "thiscall" fn estimate_detour(this: *const u32, from: *const glam::i32::IVec3, to: *const glam::i32::IVec3, _unit: *const u32) -> f64 {
        estimate(this as u32, unsafe { *(from as *const [i32; 3]) }, unsafe { *(to as *const [i32; 3]) })
    }

    #[detour(COST)]
    unsafe extern "thiscall" fn cost_detour(this: *const u32, node: *const u32, to: *const glam::i32::IVec3, unit: *const u32) -> f64 {
        unsafe { cost(this as u32, node as u32, *(to as *const [i32; 3]), unit as u32) }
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
    unsafe extern "cdecl" fn get_penultimate_pos_detour(out: *const u32, list: *const i32) -> *const u32 {
        let position = penultimate_pos(get_from_memory(list as u32));
        for (index, value) in position.into_iter().enumerate() {
            save_to_memory(out as u32 + index as u32 * 4, value);
        }
        out
    }

    #[detour(BFPATHFINDERINFO_INIT)]
    unsafe extern "thiscall" fn pathfinder_info_init_detour(this: *const u32) -> u32 {
        u32::from(pathfinder_info_init(this as u32))
    }

    #[detour(BFPATHFINDERINFO_GET)]
    unsafe extern "stdcall" fn pathfinder_info_get_detour() -> u32 {
        pathfinder_info_get()
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn estimate(finder: u32, from: &[i32; 3], to: &[i32; 3]) -> f64 {
            unsafe { super::ESTIMATE_DETOUR.call(finder as *const u32, from.as_ptr() as *const _, to.as_ptr() as *const _, std::ptr::null()) }
        }
        pub(crate) fn cost(finder: u32, node: u32, to: &[i32; 3], unit: u32) -> f64 {
            unsafe { super::COST_DETOUR.call(finder as *const u32, node as *const u32, to.as_ptr() as *const _, unit as *const u32) }
        }
        pub(crate) fn validate(finder: u32, node: u32, to: &[i32; 3], unit: u32) -> u32 {
            unsafe { super::VALIDATE_DETOUR.call(finder as *const u32, node as *const u32, to.as_ptr() as *const _, unit as *const u32) }
        }
        pub(crate) fn clear_lists(finder: u32) {
            unsafe { super::CLEAR_LISTS_DETOUR.call(finder as *const u32) }
        }
        pub(crate) fn set_node_max(finder: u32, count: u32) {
            super::rust_blocks::with_vanilla_allocator(|| unsafe { super::SET_NODE_MAX_DETOUR.call(finder as *const u32, count) })
        }
        pub(crate) fn init(finder: u32) {
            super::rust_blocks::with_vanilla_allocator(|| unsafe { super::INIT_DETOUR.call(finder as *const u32) })
        }
        pub(crate) fn constructor(finder: u32, map: u32, min_cost: u32) {
            super::rust_blocks::with_vanilla_allocator(|| unsafe { super::CONSTRUCTOR_DETOUR.call(finder as *const u32, map as i32, min_cost) });
        }
        pub(crate) fn destructor(finder: u32) {
            unsafe { super::DESTRUCTOR_DETOUR.call(finder as *const u32) };
        }
        pub(crate) fn find_path(finder: u32, start: &[i32; 3], goal: &[i32; 3], unit: u32, partial: bool) -> bool {
            unsafe { super::FIND_PATH_DETOUR.call(finder as *const u32, start.as_ptr(), goal.as_ptr(), unit as i32, i8::from(partial)) & 0xff != 0 }
        }
        pub(crate) fn make_id(finder: u32, node: u32) {
            unsafe { super::MAKE_ID_DETOUR.call(finder as *const u32, node) }
        }
        pub(crate) fn get_penultimate_pos(list: u32) -> [i32; 3] {
            let mut out = [0i32; 3];
            unsafe { super::GET_PENULTIMATE_POS_DETOUR.call(out.as_mut_ptr() as *const u32, list as *const i32) };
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

    /// Whether `block` is a node array the port allocated (Rust-owned), as opposed to one vanilla's `operator new` made.
    pub(crate) fn node_array_is_rust_owned(block: u32) -> bool {
        super::rust_blocks::is_owned(block)
    }

    /// Whether `block` is a heap buffer the port allocated.
    pub(crate) fn heap_buffer_is_rust_owned(block: u32) -> bool {
        super::rust_blocks::is_owned(block)
    }

    /// The port's growth of a full `vector<Node*>` by one element, on the vector whose begin word is at `triple`.
    pub(crate) fn heap_push_back_full(triple: u32, node: u32) {
        super::heap_buffer::push_back_full(triple, node)
    }

    /// Whether `finder`'s node tree is the port's own.
    pub(crate) fn tree_is_rust_owned(finder: u32) -> bool {
        super::node_tree::is_rust_owned(crate::util::get_from_memory(finder + super::finder::TREE_HEAD))
    }

    /// Records `node` for `id` in a port-built finder's tree, as `getNode` does.
    pub(crate) fn tree_insert(finder: u32, id: i32, node: u32) {
        super::node_tree::insert(finder, id, node)
    }

    /// The number of entries in a port-built finder's tree.
    pub(crate) fn tree_len(finder: u32) -> usize {
        super::node_tree::len(finder)
    }

    /// Frees a heap buffer the way the port does (a block it did not allocate goes back to vanilla's pool).
    pub(crate) fn heap_free(block: u32, capacity_bytes: u32) {
        super::heap_buffer::free(block, capacity_bytes)
    }
}
