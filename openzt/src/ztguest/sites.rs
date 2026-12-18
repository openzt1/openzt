//! `ZTGuest`'s not-yet-seen site queries: `getNonseenHabitats`, `getNonseenAttractions`, `getNonseenGawkScenery`,
//! `getNumNonseenGawkScenery`, `getNumNonseenSites` and `pickGawkScenery`. Reads guest and world memory in place
//! through [`ZTGuest`].
//!
//! Ports read the unseen sites as Rust `Vec`s. The vanilla containers exist only for vanilla callers: the list
//! results are `list<uint>` handles (a pointer to a 12-byte head node `{next, prev, _}`, nodes `{next, prev, value}`)
//! built from the vanilla pool, and the habitat result is a `vector<int>` sized with `vector<int>::buy`, because
//! those callers free both through the pool.

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfentity::GET_TILE as BFENTITY_GET_TILE,
        msvc_std_listuint::LIST_UINT_CTOR,
        msvc_std_vectorint::BUY,
        poolalloc::{ALLOCATE, DEALLOCATE_N_12},
        ztguest::{GET_NONSEEN_ATTRACTIONS, GET_NONSEEN_GAWK_SCENERY, GET_NONSEEN_HABITATS, GET_NUM_NONSEEN_GAWK_SCENERY, GET_NUM_NONSEEN_SITES, PICK_GAWK_SCENERY},
        ztworldmgr::{GET_ATTRACTIONS, GET_GAWK_SCENERY},
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::ZTGuest;
use crate::{
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, save_to_memory},
    util::ref_from_memory,
    zthabitatmgr::ZTHabitatMgr,
    ztkeeper::{call_slot_0, unit_offsets},
};

/// `GLOBAL_ZTWorldMgr` and `GLOBAL_ZTHabitatMgr` as RVAs (the globals hold the manager pointers).
const WORLD_MGR_RVA: u32 = 0x0023_8040;
const HABITAT_MGR_RVA: u32 = 0x0023_805c;


mod fields {
    /// `ZTGuestType` word: how much a gawk scenery is worth.
    pub const TYPE_GAWK_VALUE: u32 = 0x120;
    /// Habitat virtual slot (`+0x20`) and field (`+0x4`) that exclude a habitat from the unseen list.
    pub const HABITAT_EXCLUDED_SLOT: u32 = 0x20;
    pub const HABITAT_FIELD: u32 = 0x4;
    /// Tile position words.
    pub const TILE_X: u32 = 0x34;
    pub const TILE_Y: u32 = 0x38;
}

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn world() -> u32 {
    get_from_memory(base() + WORLD_MGR_RVA)
}

/// A vanilla `list<uint>` handle: the address of the 12-byte head node.
#[derive(Clone, Copy)]
struct List(u32);

impl List {
    /// Builds an empty list in the handle slot at `slot` with the vanilla constructor and returns it.
    fn construct(slot: u32) -> List {
        let dummy = 0u8;
        unsafe { LIST_UINT_CTOR.hooked()(slot as *const c_void, &dummy as *const u8 as u32) };
        List(get_from_memory(slot))
    }

    fn values(self) -> Vec<u32> {
        let mut values = Vec::new();
        let mut node: u32 = get_from_memory(self.0);
        while node != self.0 {
            values.push(get_from_memory(node + 8));
            node = get_from_memory(node);
        }
        values
    }

    fn push_back(self, value: u32) {
        let node = unsafe { ALLOCATE.hooked()(12) } as u32;
        let last: u32 = get_from_memory(self.0 + 4);
        save_to_memory(node, self.0);
        save_to_memory(node + 4, last);
        save_to_memory(node + 8, value);
        save_to_memory(last, node);
        save_to_memory(self.0 + 4, node);
    }

    /// Frees every node and the head through the pool.
    fn free(self) {
        let mut node: u32 = get_from_memory(self.0);
        while node != self.0 {
            let next: u32 = get_from_memory(node);
            unsafe { DEALLOCATE_N_12.hooked()(node as *const u32, 1) };
            node = next;
        }
        save_to_memory(self.0, self.0);
        save_to_memory(self.0 + 4, self.0);
        unsafe { DEALLOCATE_N_12.hooked()(self.0 as *const u32, 1) };
    }
}

impl ZTGuest {
    /// Collects the world's scenery from `fill`, a vanilla function that appends to a list, and keeps what the guest
    /// has not seen.
    fn unseen_scenery(self, fill: unsafe fn(u32, u32)) -> Vec<u32> {
        let world = world();
        if world == 0 {
            return Vec::new();
        }
        let mut source_slot = 0u32;
        let source = List::construct(&mut source_slot as *mut u32 as u32);
        unsafe { fill(world, &source_slot as *const u32 as u32) };
        let unseen = source.values().into_iter().filter(|&scenery| !self.seen_attraction(scenery)).collect();
        source.free();
        unseen
    }

    /// Writes `values` as a fresh vanilla list into `out`'s handle slot.
    fn write_list(out: u32, values: &[u32]) -> u32 {
        let result = List::construct(out);
        for &value in values {
            result.push_back(value);
        }
        out
    }

    /// The world's attractions the guest has not seen.
    pub fn nonseen_attractions(self) -> Vec<u32> {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = overrides::answer(&overrides::GET_NONSEEN_ATTRACTIONS, |hook| hook(self.0)) {
            return answer;
        }
        self.unseen_scenery(|world, slot| unsafe { GET_ATTRACTIONS.hooked()(world as *const u32, slot as *const i32) })
    }

    /// The world's gawk scenery the guest has not seen.
    pub fn nonseen_gawk_scenery(self) -> Vec<u32> {
        self.unseen_scenery(|world, slot| unsafe { GET_GAWK_SCENERY.hooked()(world as *const u32, slot as *const i32) })
    }

    /// The non-empty, non-world habitats the guest has not seen. A habitat is skipped when its virtual `+0x20` holds
    /// and its field `+0x4` is set.
    pub fn nonseen_habitats(self) -> Vec<u32> {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = overrides::answer(&overrides::GET_NONSEEN_HABITATS, |hook| hook(self.0)) {
            return answer;
        }
        let manager: u32 = get_from_memory(base() + HABITAT_MGR_RVA);
        if manager == 0 {
            return Vec::new();
        }
        let mut habitats = unsafe { ref_from_memory::<ZTHabitatMgr>(manager as *const u32) }.nonempty_non_world_habitats();
        habitats.retain(|&habitat| {
            let excluded = low_byte_bool(call_slot_0(habitat, fields::HABITAT_EXCLUDED_SLOT)) && get_from_memory::<u32>(habitat + fields::HABITAT_FIELD) != 0;
            !excluded && !self.seen_habitat(habitat)
        });
        habitats
    }

    /// `ZTGuest::getNonseenAttractions` (`0x00427d5c`): [`Self::nonseen_attractions`] as a fresh list in `out`.
    pub fn get_nonseen_attractions(self, out: u32) -> u32 {
        Self::write_list(out, &self.nonseen_attractions())
    }

    /// `ZTGuest::getNonseenGawkScenery` (`0x0042956e`): [`Self::nonseen_gawk_scenery`] as a fresh list in `out`.
    pub fn get_nonseen_gawk_scenery(self, out: u32) -> u32 {
        Self::write_list(out, &self.nonseen_gawk_scenery())
    }

    /// `ZTGuest::getNonseenHabitats` (`0x00427b08`): [`Self::nonseen_habitats`] as a `vector<int>` written into `out`.
    pub fn get_nonseen_habitats(self, out: u32) -> u32 {
        let habitats = self.nonseen_habitats();
        let dummy = 0u32;
        unsafe { BUY.hooked()(out as *const i32, habitats.len() as i32, &dummy as *const u32 as u32) };
        let begin: u32 = get_from_memory(out);
        for (index, habitat) in habitats.iter().enumerate() {
            save_to_memory(begin + index as u32 * 4, *habitat);
        }
        save_to_memory(out + 4, begin + habitats.len() as u32 * 4);
        out
    }

    /// `ZTGuest::getNumNonseenGawkScenery` (`0x00428039`): with `from_world` set, the summed gawk values of the
    /// world's unseen gawk scenery (`0` without a world); otherwise the number of entries `getNonseenGawkScenery`
    /// returns. With a positive total and both flags set, the total is cut to a hundredth (at least `1`).
    pub fn get_num_nonseen_gawk_scenery(self, from_world: bool, scaled: bool) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = overrides::answer(&overrides::GET_NUM_NONSEEN_GAWK_SCENERY, |hook| hook(self.0, from_world, scaled)) {
            return answer;
        }
        let total = if from_world {
            if world() == 0 {
                return 0;
            }
            self.nonseen_gawk_scenery().into_iter().filter(|&scenery| scenery != 0).fold(0i32, |total, scenery| {
                let entity_type: u32 = get_from_memory(scenery + unit_offsets::ENTITY_TYPE);
                total.wrapping_add(get_from_memory::<i32>(entity_type + fields::TYPE_GAWK_VALUE))
            })
        } else {
            self.nonseen_gawk_scenery().len() as i32
        };
        if total > 0 && from_world && scaled {
            let hundredth = total / 100;
            return if hundredth > 0 { hundredth } else { 1 };
        }
        total
    }

    /// `ZTGuest::getNumNonseenSites` (`0x00427c88`): unseen habitats, unseen attractions and the scaled gawk
    /// total.
    pub fn get_num_nonseen_sites(self) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        {
            if let Some(answer) = overrides::NUM_SITES.lock().ok().and_then(|hook| *hook).and_then(|hook| hook(self.0)) {
                return answer;
            }
        }
        let habitat_count = self.nonseen_habitats().len() as i32;
        let attraction_count = self.nonseen_attractions().len() as i32;
        let gawk = self.get_num_nonseen_gawk_scenery(true, true);
        gawk.wrapping_add(habitat_count).wrapping_add(attraction_count)
    }

    /// `ZTGuest::pickGawkScenery` (`0x0042945f`): the unseen gawk scenery within a squared tile distance of `1000`
    /// with the best score `((value + 100) * 10 - distance) / 200`, `0` when none scores above `-1`.
    pub fn pick_gawk_scenery(self) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = overrides::answer(&overrides::PICK_GAWK_SCENERY, |hook| hook(self.0)) {
            return answer;
        }
        let own_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.0 as *const u32) } as u32;
        // Vanilla totals the world's gawk values first and discards the result.
        self.get_num_nonseen_gawk_scenery(true, false);
        let (own_x, own_y): (i32, i32) = if own_tile == 0 { (0, 0) } else { (get_from_memory(own_tile + fields::TILE_X), get_from_memory(own_tile + fields::TILE_Y)) };
        let mut best = -1i32;
        let mut picked = 0u32;
        for scenery in self.nonseen_gawk_scenery() {
            if scenery == 0 {
                continue;
            }
            let tile = unsafe { BFENTITY_GET_TILE.hooked()(scenery as *const u32) } as u32;
            if tile == 0 {
                continue;
            }
            let dx = get_from_memory::<i32>(tile + fields::TILE_X).wrapping_sub(own_x);
            let dy = get_from_memory::<i32>(tile + fields::TILE_Y).wrapping_sub(own_y);
            let distance = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy));
            if distance < 1000 {
                let entity_type: u32 = get_from_memory(scenery + unit_offsets::ENTITY_TYPE);
                let value: i32 = get_from_memory(entity_type + fields::TYPE_GAWK_VALUE);
                let score = value.wrapping_add(100).wrapping_mul(10).wrapping_sub(distance) / 200;
                if best < score {
                    best = score;
                    picked = scenery;
                }
            }
        }
        picked
    }
}

/// Overrides the live tests install on the detours.
#[cfg(feature = "reimplementation-tests")]
pub(crate) mod overrides {
    use std::sync::Mutex;

    pub type NumSites = fn(this: u32) -> Option<i32>;
    pub static NUM_SITES: Mutex<Option<NumSites>> = Mutex::new(None);
    pub type Sites = fn(this: u32) -> Option<Vec<u32>>;
    pub static GET_NONSEEN_HABITATS: Mutex<Option<Sites>> = Mutex::new(None);
    pub static GET_NONSEEN_ATTRACTIONS: Mutex<Option<Sites>> = Mutex::new(None);
    pub static GET_NUM_NONSEEN_GAWK_SCENERY: Mutex<Option<fn(u32, bool, bool) -> Option<i32>>> = Mutex::new(None);
    pub static PICK_GAWK_SCENERY: Mutex<Option<fn(u32) -> Option<u32>>> = Mutex::new(None);
    pub static CHECK_LEAVE_ZOO: Mutex<Option<fn(u32) -> Option<bool>>> = Mutex::new(None);

    /// The installed override's answer, if there is one and it gives one.
    pub fn answer<F: Copy, R>(hook: &Mutex<Option<F>>, call: impl FnOnce(F) -> Option<R>) -> Option<R> {
        let installed = *hook.lock().unwrap();
        installed.and_then(call)
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_NONSEEN_HABITATS)]
    unsafe extern "thiscall" fn get_nonseen_habitats(this: *const u32, out: *const u32) -> *const u32 {
        ZTGuest(this as u32).get_nonseen_habitats(out as u32) as *const u32
    }

    #[detour(GET_NONSEEN_ATTRACTIONS)]
    unsafe extern "thiscall" fn get_nonseen_attractions(this: *const u32, out: *const i32) -> *const i32 {
        ZTGuest(this as u32).get_nonseen_attractions(out as u32) as *const i32
    }

    #[detour(GET_NONSEEN_GAWK_SCENERY)]
    unsafe extern "thiscall" fn get_nonseen_gawk_scenery(this: *const u32, out: *const i32) -> *const i32 {
        ZTGuest(this as u32).get_nonseen_gawk_scenery(out as u32) as *const i32
    }

    #[detour(GET_NUM_NONSEEN_GAWK_SCENERY)]
    unsafe extern "thiscall" fn get_num_nonseen_gawk_scenery(this: *const u32, from_world: bool, scaled: bool) -> i32 {
        ZTGuest(this as u32).get_num_nonseen_gawk_scenery(from_world, scaled)
    }

    #[detour(GET_NUM_NONSEEN_SITES)]
    unsafe extern "thiscall" fn get_num_nonseen_sites(this: *const u32) -> i32 {
        ZTGuest(this as u32).get_num_nonseen_sites()
    }

    #[detour(PICK_GAWK_SCENERY)]
    unsafe extern "thiscall" fn pick_gawk_scenery(this: *const u32) -> *const i32 {
        ZTGuest(this as u32).pick_gawk_scenery() as *const i32
    }

    /// Live-test access to the real vanilla bodies.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_nonseen_habitats(this: u32, out: u32) -> u32 {
            unsafe { super::GET_NONSEEN_HABITATS_DETOUR.call(this as *const u32, out as *const u32) as u32 }
        }
        pub(crate) fn get_nonseen_attractions(this: u32, out: u32) -> u32 {
            unsafe { super::GET_NONSEEN_ATTRACTIONS_DETOUR.call(this as *const u32, out as *const i32) as u32 }
        }
        pub(crate) fn get_nonseen_gawk_scenery(this: u32, out: u32) -> u32 {
            unsafe { super::GET_NONSEEN_GAWK_SCENERY_DETOUR.call(this as *const u32, out as *const i32) as u32 }
        }
        pub(crate) fn get_num_nonseen_gawk_scenery(this: u32, from_world: bool, scaled: bool) -> i32 {
            unsafe { super::GET_NUM_NONSEEN_GAWK_SCENERY_DETOUR.call(this as *const u32, from_world, scaled) }
        }
        pub(crate) fn get_num_nonseen_sites(this: u32) -> i32 {
            unsafe { super::GET_NUM_NONSEEN_SITES_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn pick_gawk_scenery(this: u32) -> u32 {
            unsafe { super::PICK_GAWK_SCENERY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

/// Registers the unseen-site detours.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztguest site detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) use super::detours::test_real as real;

    pub fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
