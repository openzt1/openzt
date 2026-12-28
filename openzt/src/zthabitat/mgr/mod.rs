pub(crate) mod lifecycle;
pub mod load;
pub mod zthabitatmgr;
pub use zthabitatmgr::*;

use openzt_detour_macro::detour_mod;
use openzt_detour::generated::{
    zthabitat::*,
    zthabitatmgr::*,
    ztscenariosimplegoal::EVAL06,
    zthabitat::{
        SAVE as ZTHABITAT_SAVE,
        SET_NAME as ZTHABITAT_SET_NAME,
        SET_DIRTY_CHARACTERISTICS as ZTHABITAT_SET_DIRTY_CHARACTERISTICS,
        GET_OUTERMOST_TANK as ZTHABITAT_GET_OUTERMOST_TANK,
        DESTRUCTOR_0 as ZTHABITAT_DESTRUCTOR_0,
        DESTRUCTOR_1 as ZTHABITAT_DESTRUCTOR_1,
    },
    zthabitatmgr::{
        SAVE as ZTHABITATMGR_SAVE,
        LOAD as ZTHABITATMGR_LOAD,
        CREATE_HABITAT as ZTHABITATMGR_CREATE_HABITAT,
        ADD_HABITAT as ZTHABITATMGR_ADD_HABITAT,
        UPDATE as ZTHABITATMGR_UPDATE,
        RECALCULATE_CHARACTERISTICS as ZTHABITATMGR_RECALCULATE_CHARACTERISTICS,
    },
};
use tracing::error;

use crate::{
    command_console::CommandError,
    globals::{get_module_base, globals},
    lua_fn,
    util::{get_from_memory, ref_from_memory, save_to_memory},
};
use super::habitat::{ZTHabitat, ZTHabitatSuitabilityRecord};

fn command_get_zt_habitat_mgr(_args: Vec<&str>) -> Result<String, CommandError> {
    let zt_habitat_mgr = globals().zthabitatmgr();
    Ok(format!("{}", zt_habitat_mgr))
}

fn command_get_zt_habitats(_args: Vec<&str>) -> Result<String, CommandError> {
    let zt_habitat_mgr = globals().zthabitatmgr();
    let mut result_string = String::new();
    for i in 0..zt_habitat_mgr.exhibit_array.len() {
        let habitat = zt_habitat_mgr.exhibit_array.get(i);
        let habitat_location = zt_habitat_mgr.exhibit_array.get_ptr(i);
        result_string.push_str(&format!("Habitat {} ({:#x}): ", i, habitat_location));
        result_string.push_str(&format!("  popularity: {},\n", habitat.get_popularity()));
        result_string.push_str(&format!("{}\n", habitat));
    }
    Ok(result_string)
}


#[detour_mod]
pub mod hooks_zthabitatmgr {
    use super::*;
    use openzt_detour::generated::{
        standalone::FIND_BEST_RATING,
        bfentity::VF_RETURN1_1 as IS_RIGHT_SALINITY,
        zthabitat::{
            GET_ATTRACTIVENESS, GET_GATE_TILE_IN, GET_GATE_TILE_OUT, GET_GATE_TILE_PASS_IN, GET_GATE_TILE_PASS_OUT,
            GET_NEAR_CLEAR_TILE, GET_NEAREST_CLEAR_TILE, GET_NEAREST_CLEAR_WATER_TILE,
            GET_POPULARITY, GET_SHOW_INFO_ID, HAS_KEEPER_ASSIGNED, IS_SHOW_STOPPED, LISTEN,
            SET_IS_NOT_SHOW_EXHIBIT, SET_IS_SHOW_EXHIBIT, UPDATE, BLOCK_SERVICE, RECALCULATE_CHARACTERISTICS,
            GET_NUM_ADULT_ANIMALS_0, GET_NUM_ADULT_ANIMALS_1, GET_NUM_ANIMALS_1,
            RECALCULATE_VIEWING_AREAS, ADD_VIEWING_AREA, REMOVE_VIEWING_AREA, REMOVE_FROM_ALL_VAS, RECREATE_OAS, CREATE_EDGE_PAIRS,
            ADD_LAND_TILES, ADD_WATER_TILES, ADD_UNDERWATER_TILES,
            GET_LAND_TILES, GET_WATER_TILES, GET_UNDERWATER_TILES, GET_TILES_COPY,
            GET_NUM_LAND_TILES, GET_NUM_WATER_TILES, GET_NUM_UNDERWATER_TILES, GET_NUM_KEEPER_FOOD_TILES,
            GET_RANDOM_LAND_TILE, GET_RANDOM_WATER_TILE, GET_RANDOM_UNDERWATER_TILE,
            GET_SIZE, GET_HABITAT_RATING, GENERATE_FACES, GET_RANDOM_HUNGRY_ANIMAL, NEEDS_SERVICE,
            GET_SMALLEST_KEEPER_FOOD, GET_NEAREST_KEEPER_FOOD, GET_RANDOM_KEEPER_FOOD,
            GET_NEAREST_DIRT_PILE, GET_SHOW_PORTAL, HAS_PORTAL_ANIMAL, IS_SHOW_NEIGHBOR, NEEDS_SHOW_KEEPER, UPDATE_PORTALS,
            ADD_TO_BUILDING_LIST, ADDITIONAL_SCENERY_SUITABILITY_CHANGE,
            PATH_PLACED as ZTHABITAT_PATH_PLACED,
            GET_NEEDY_NESTED_TANK as ZTHABITAT_GET_NEEDY_NESTED_TANK,
            MOVE_GATE_TO_1, MOVE_GATE_TO_0,
            GET_TERRAIN_SUITABILITY, GET_OBJECT_SUITABILITY, GET_FOLIAGE_DENSITY_SUITABILITY, GET_ROCK_DENSITY_SUITABILITY,
            GET_ELEVATION_SUITABILITY, GET_SHELTER_SUITABILITY, GET_TOY_SUITABILITY, GET_TANK_DEPTH_SUITABILITY,
            GET_TANK_CLEANLINESS_SUITABILITY, GET_TANK_SALINITY_SUITABILITY, GET_COMPATIBLE_ANIMAL_RATING, CONSTRUCT_SURROUNDING_SPECIES_LIST,
            IS_SHOW_TANK, GET_SPECIES_LIST, GET_NUM_DIRT_TILES,
            SEND_EVENT, GET_EVENTS, PLAY_SHOW_START_SOUND, CREATE_NAME, CONSTRUCTOR,
        },
        zthabitatmgr::{
            DO_TANK_CHECK, ENTER_NEW_MONTH, GET_AVERAGE_HABITAT_ATTRACTIVENESS, GET_HABITAT, GET_NUM_FAMILIES, GET_NUM_SPECIES,
            GET_NUM_NON_SHOW_NON_WORLD_HABITATS, GET_NONEMPTY_NON_WORLD_HABITATS, GET_NEXT_NUM, GET_GRANDSTANDS, EMPTY_GRANDSTANDS, CLEAR, CLEAR_ALL_STAFF_HABITATS, REMOVE_ALL_HABITATS, HABITAT_TILE_CHANGED,
            HIGHLIGHT_HABITAT, REPLACE_FENCE_WITH_GATE, REPLACE_GATE, REPLACE_GATE_WITH_FENCE, SCENERY_ENTITY_CHANGE, TERRAIN_TILE_CHANGED,
            UNHIGHLIGHT_HABITAT, PATH_PLACED as ZTHABITATMGR_PATH_PLACED, PATH_REMOVED as ZTHABITATMGR_PATH_REMOVED, CHECK_ENTER_HABITAT,
            GET_OUTERMOST_TANK, GET_NEEDY_NESTED_TANK, ENTITY_ABOUT_TO_BE_PLACED, ENTITY_ABOUT_TO_BE_REMOVED, ENTITY_PLACED, ENTITY_REMOVED,
            BEFORE_ENTITY_CHANGE, TERRAIN_ABOUT_TO_BE_CHANGED, TERRAIN_CHANGED, CREATE_DOUBLE_FENCE,
            UPDATE_GATES, FORMAT_HABITAT_MESSAGE, FIND_BEST_PLACE_FOR_GATE, FIND_BETTER_GATES_FOR_NEIGHBORS, CHECK_GATE, GET_NEXT_FENCE_PAIR, PLACE_GATE,
            CHECK_EXHIBIT_MORPH, CREATE_WORLD_HABITAT_0, CREATE_WORLD_HABITAT_1, NAME_HABITAT,
        },
        zthabitatsuitabilityrecord::CONSTRUCTOR as SUITABILITY_RECORD_CONSTRUCTOR,
    };

    #[detour(SUITABILITY_RECORD_CONSTRUCTOR)]
    unsafe extern "thiscall" fn suitability_record_constructor(this: *const u32) -> *const u32 {
        ZTHabitatSuitabilityRecord::construct(this as u32) as *const u32
    }

    #[detour(SEND_EVENT)]
    unsafe extern "thiscall" fn send_event(this: *const u32, event_id: u16, unused: u32, category: u8, value: u32, value2: u16, flag: u16) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.send_event(event_id, unused, category, value, value2, flag)
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn habitat_constructor(this: *const u32, tile: *const u32, is_world: bool) -> *const u32 {
        ZTHabitat::construct(this as u32, tile as u32, is_world) as *const u32
    }

    #[detour(CREATE_NAME)]
    unsafe extern "thiscall" fn create_name(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.create_name()
    }

    #[detour(GET_EVENTS)]
    unsafe extern "thiscall" fn get_events(this: *const u32, out: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_events(out)
    }

    #[detour(PLAY_SHOW_START_SOUND)]
    unsafe extern "thiscall" fn play_show_start_sound(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.play_show_start_sound()
    }

    /// Release-safe paths back to real vanilla for the live comparison tests, same as
    /// [`update_portals_real`].
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn send_event_real(this: *const u32, event_id: u16, unused: u32, category: u8, value: u32, value2: u16, flag: u16) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { SEND_EVENT_DETOUR.call(this, event_id, unused, category, value, value2, flag) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn habitat_constructor_real(this: *const u32, tile: *const u32, is_world: bool) -> *const u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { CONSTRUCTOR_DETOUR.call(this, tile, is_world) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn create_name_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { CREATE_NAME_DETOUR.call(this) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_events_real(this: *const u32, out: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_EVENTS_DETOUR.call(this, out) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn play_show_start_sound_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { PLAY_SHOW_START_SOUND_DETOUR.call(this) })
    }

    // 00410349 BFTile * __thiscall OOAnalyzer::ZTHabitat::getGateTileIn(ZTHabitat *this)
    #[detour(GET_GATE_TILE_IN)]
    unsafe extern "thiscall" fn get_gate_tile_in(_this: *const u32) -> *const u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(tile) = super::intercept::get_gate_tile_in(_this as u32) {
            return tile as *const u32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(_this) }.gate_tile_in_ptr() as *const u32
    }

    #[detour(GET_GATE_TILE_OUT)]
    unsafe extern "thiscall" fn get_gate_tile_out(_this: *const u32) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(tile) = intercept::get_gate_tile_out(_this as u32) {
            return tile as i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(_this) }.gate_tile_out_ptr() as i32
    }

    /// Both gate-pass resolvers compose a gate-tile getter with `getAdjacentClearTile`, whose picked
    /// tile rides through as the return - the `.asm` tails never touch `EAX` and every real caller
    /// consumes it (`ZTGoalKeeperHabitat`/`ZTGoalTrickFood::decide`, `ZTGuest`/`ZTGuide::pickRandomDest`),
    /// so the detours keep `generated.rs`'s honest `BFTile*` return.
    #[detour(GET_GATE_TILE_PASS_IN)]
    unsafe extern "thiscall" fn get_gate_tile_pass_in(this: *const u32, unit: *const u32) -> *const u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(tile) = intercept::get_gate_tile_pass_in(this as u32, unit as u32) {
            return tile as *const u32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_gate_tile_pass_in(unit as u32) as *const u32
    }

    #[detour(GET_GATE_TILE_PASS_OUT)]
    unsafe extern "thiscall" fn get_gate_tile_pass_out(this: *const u32, unit: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_gate_tile_pass_out(unit as u32) as *const u32
    }

    #[detour(GET_GATE)]
    unsafe extern "thiscall" fn get_gate(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_gate() as i32
    }

    #[detour(GET_ATTRACTIVENESS)]
    unsafe extern "thiscall" fn get_attractiveness(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_attractiveness()
    }

    #[detour(HAS_KEEPER_ASSIGNED)]
    unsafe extern "thiscall" fn has_keeper_assigned(this: *const u32) -> bool {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.has_keeper_assigned()
    }

    #[detour(GET_SHOW_INFO_ID)]
    unsafe extern "thiscall" fn get_show_info_id(this: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_show_info_id() as u32
    }

    #[detour(DO_TANK_CHECK)]
    unsafe extern "stdcall" fn do_tank_check(habitat_ptr: i32) -> bool {
        unsafe { ref_from_memory::<ZTHabitat>(habitat_ptr as u32) }.do_tank_check()
    }

    /// `ZTHabitat::isTank`'s base-slot port (`vtable +0x20` - see
    /// [`ZTHabitat::is_tank_base_default`]), matching the real slot's own signature
    /// (`generated.rs`'s `standalone::VF_RETURN_FALSE`, `thiscall fn(*const c_void) -> u8`) -
    /// implemented but **deliberately left un-hooked**, same precedent as this module's own
    /// `create_edge_pairs`, but for a harder reason than a suspected live bug: the address
    /// *cannot* be detoured at all. The stub is 3 bytes (`XOR AL,AL; RET`), and retour's patcher
    /// needs either 5 inline bytes or a 5-byte all-padding hot-patch area above the function -
    /// both fail here (`0x004016d4..d5` are the first 2 bytes of the next function, whose 6 direct
    /// callers would be corrupted by any inline patch; `0x004016cc..d1` are the live tail of the
    /// previous one), so `GenericDetour::new` returns `NoPatchArea` and the detour macro's own
    /// `LazyLock`-`.unwrap()` would panic the game inside `init_detours`. (`isRightSalinity`'s
    /// shared base `VF_RETURN1_1` only hooks cleanly because it is exactly 5 bytes.) A `#[detour]`
    /// on the shared stub would also fire for the ~150 other vtable slots pointing at it, so the
    /// body must stay a `self`-blind constant regardless. Real `isTank` dispatch is covered by
    /// the battery's `ZTHABITAT_IS_TANK_LIVE` instead.
    #[allow(dead_code)]
    unsafe extern "thiscall" fn is_tank(this: *const std::ffi::c_void) -> u8 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.is_tank_base_default() as u8
    }

    #[detour(IS_SHOW_STOPPED)]
    unsafe extern "fastcall" fn is_show_stopped(this: *const u32) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(stopped) = intercept::is_show_stopped(this as u32) {
            return stopped as u32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.is_show_stopped() as u32
    }

    #[detour(GET_POPULARITY)]
    unsafe extern "thiscall" fn get_popularity(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_popularity()
    }

    #[detour(GET_HABITAT)]
    unsafe extern "thiscall" fn get_habitat(this: *const u32, pos_x: i32, pos_y: i32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.get_habitat_ptr(pos_x, pos_y)
    }

    /// `ZTHabitat::isRightSalinity`'s base slot (vtable `+0x28`) is `generated.rs`'s `bfentity::VF_RETURN1_1`,
    /// a constant-`true` stub other vtables share - see [`ZTHabitat::is_right_salinity`].
    #[detour(IS_RIGHT_SALINITY)]
    unsafe extern "thiscall" fn is_right_salinity(this: *const u32, animal_type: u32) -> bool {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.is_right_salinity(animal_type as *const u32)
    }

    #[detour(LISTEN)]
    unsafe extern "thiscall" fn listen(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.listen()
    }

    #[detour(SET_IS_SHOW_EXHIBIT)]
    unsafe extern "thiscall" fn set_is_show_exhibit(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.set_is_show_exhibit()
    }

    #[detour(SET_IS_NOT_SHOW_EXHIBIT)]
    unsafe extern "thiscall" fn set_is_not_show_exhibit(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.set_is_not_show_exhibit()
    }

    #[detour(VALIDATE_POSITIONS)]
    unsafe extern "thiscall" fn validate_positions(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.validate_positions()
    }

    #[detour(REMOVE_HABITAT_TILES)]
    unsafe extern "thiscall" fn remove_habitat_tiles(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.remove_habitat_tiles()
    }

    #[detour(RESET_UNIT_AI)]
    unsafe extern "thiscall" fn reset_unit_ai(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.reset_unit_ai()
    }

    /// `other_habitat` is unused - see [`ZTHabitat::add_habitat_tiles`]'s own doc comment on why the
    /// real third parameter is always `this` in practice.
    #[detour(ADD_HABITAT_TILES)]
    unsafe extern "thiscall" fn add_habitat_tiles(this: *const u32, seed_tile: *const u32, _other_habitat: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_habitat_tiles(seed_tile as u32)
    }

    /// `ZTHabitat::resize` is fully ported (see its own doc comment), but on its main path mutates real
    /// habitat/tile state and can destroy the habitat outright (`ZTHabitatMgr::removeHabitat` on the
    /// empty-owned-tile path) - same "no synthetic-safe input" class as `fence_placed`/`create_habitat`
    /// above. Enabled for manual/interactive live verification, not covered by an automated live test.
    #[detour(RESIZE)]
    unsafe extern "thiscall" fn resize(this: *const u32, tile_ptr: i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.resize(tile_ptr as u32)
    }

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn update(this: *const u32, elapsed: u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.update(elapsed)
    }

    #[detour(RECALCULATE_CHARACTERISTICS)]
    unsafe extern "thiscall" fn recalculate_characteristics(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.recalculate_characteristics()
    }

    /// Release-safe path back to real vanilla for the live comparison test - see
    /// [`get_size_real`]'s own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn recalculate_characteristics_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { RECALCULATE_CHARACTERISTICS_DETOUR.call(this) })
    }

    #[detour(BLOCK_SERVICE)]
    unsafe extern "thiscall" fn block_service(this: *const u32, keeper: *const u32, skip_tank_depth_check: bool, check_tank_and_neighbors: bool) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("blockService", &[this as u32, keeper as u32, skip_tank_depth_check as u32, check_tank_and_neighbors as u32]) {
            return r;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.block_service(keeper as u32, skip_tank_depth_check, check_tank_and_neighbors)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) static GET_NUM_ANIMALS_OVERRIDE: std::sync::Mutex<Option<fn(u32, bool) -> Option<i32>>> =
        std::sync::Mutex::new(None);

    /// `generated.rs`'s own entry types `include_neighbors` as plain `bool` - matches real vanilla's own
    /// `TEST AL,AL` byte-only read (`ZTHabitat_getNumAnimals.asm`), no `low_byte_bool` masking needed.
    #[detour(GET_NUM_ANIMALS_0)]
    unsafe extern "thiscall" fn get_num_animals(this: *const u32, include_neighbors: bool) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(count) = (*GET_NUM_ANIMALS_OVERRIDE.lock().unwrap())
            .and_then(|hook| hook(this as u32, include_neighbors))
        {
            return count;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_animals(include_neighbors)
    }

    #[detour(GET_NUM_ANIMALS_1)]
    unsafe extern "thiscall" fn get_num_animals_by_species(this: *const u32, species_id: i32, include_neighbors: bool) -> i32 {
        #[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
        if GET_NUM_ANIMALS_BY_SPECIES_REAL_MODE.with(|m| m.get()) {
            return unsafe { GET_NUM_ANIMALS_1_DETOUR.call(this, species_id, include_neighbors) };
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_animals_by_species(species_id, include_neighbors)
    }

    // While set, `get_num_animals_by_species` runs vanilla's own body so its neighbour recursion stays vanilla.
    #[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
    thread_local! {
        static GET_NUM_ANIMALS_BY_SPECIES_REAL_MODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    #[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
    pub(crate) fn get_num_animals_by_species_real(this: *const u32, species_id: i32, include_neighbors: bool) -> i32 {
        let previous = GET_NUM_ANIMALS_BY_SPECIES_REAL_MODE.with(|m| m.replace(true));
        let result = crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_NUM_ANIMALS_1_DETOUR.call(this, species_id, include_neighbors) });
        GET_NUM_ANIMALS_BY_SPECIES_REAL_MODE.with(|m| m.set(previous));
        result
    }

    /// Same byte-only `subhabs` read as [`get_num_animals`] above (`ZTHabitat_getSize.asm`); the
    /// return is a full i32 count, not a flag.
    #[detour(GET_SIZE)]
    unsafe extern "thiscall" fn get_size(this: *const u32, subhabs: bool) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_size(subhabs)
    }

    /// Release-safe path back to real vanilla for the live comparison test - see
    /// [`get_tiles_copy_real`]'s own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_size_real(this: *const u32, subhabs: bool) -> i32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_SIZE_DETOUR.call(this, subhabs) })
    }

    #[detour(GET_NUM_ADULT_ANIMALS_0)]
    unsafe extern "thiscall" fn get_num_adult_animals(this: *const u32, include_neighbors: bool) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_adult_animals(include_neighbors)
    }

    #[detour(GET_NUM_ADULT_ANIMALS_1)]
    unsafe extern "thiscall" fn get_num_adult_animals_by_species(this: *const u32, species_id: i32, include_neighbors: bool) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_adult_animals_by_species(species_id, include_neighbors)
    }

    #[detour(GET_SPECIES_ANIMALS)]
    unsafe extern "thiscall" fn get_species_animals(this: *const u32, species_id: i32, out_vector: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_species_animals(species_id, out_vector as u32)
    }

    /// `generated.rs`'s own return type is `*const u32` (real vanilla's dead `EAX` = `this` - see
    /// [`ZTHabitat::get_adult_gender_species_animals`]'s own doc comment).
    #[detour(GET_ADULT_GENDER_SPECIES_ANIMALS)]
    unsafe extern "thiscall" fn get_adult_gender_species_animals(this: *const u32, gender_str: *const i8, species_id: i32, out_vector: *const i32) -> *const u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_adult_gender_species_animals(gender_str as u32, species_id, out_vector as u32);
        this
    }

    /// `generated.rs`'s own entry is `fastcall` (`ECX = this`, no stack args, no return).
    #[detour(CONSTRUCT_SURROUNDING_SPECIES_LIST)]
    unsafe extern "fastcall" fn construct_surrounding_species_list(this: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this as u32) }.construct_surrounding_species_list()
    }

    /// Release-safe path back to real vanilla for the live comparison test - see
    /// [`get_tiles_copy_real`]'s own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn construct_surrounding_species_list_real(this: *const i32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { CONSTRUCT_SURROUNDING_SPECIES_LIST_DETOUR.call(this) })
    }

    /// `generated.rs`'s own entry is `fastcall` (`ECX = this`) returning the picked `ZTAnimal*`
    /// (null on an empty habitat).
    #[detour(GET_RANDOM_ANIMAL)]
    unsafe extern "fastcall" fn get_random_animal(this: *const std::ffi::c_void) -> u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_animal()
    }

    /// `generated.rs`'s own entry is `thiscall` returning the picked `BFTile*` (null on an empty
    /// owned-tile list).
    #[detour(GET_RANDOM_TILE)]
    unsafe extern "thiscall" fn get_random_tile(this: *const u32) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getRandomTile", &[this as u32]) {
            return r;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_tile()
    }

    /// `generated.rs`'s own entry is `thiscall` (`BFTile*` from-tile, `EDirection`) returning the
    /// picked `BFTile*` (the `getRandomTile` fallback's result, null on an empty owned-tile list).
    #[detour(GET_RANDOM_TILE_IN_DIRECTION)]
    unsafe extern "thiscall" fn get_random_tile_in_direction(this: *const u32, from_tile: *const u32, direction: u32) -> *const i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_tile_in_direction(from_tile as u32, direction) as *const i32
    }

    /// `generated.rs`'s own entry is `thiscall` (`ZTUnit*`) returning the picked `BFTile*` (null on an
    /// empty owned-tile list).
    #[detour(GET_RANDOM_CLEAR_TILE_AHEAD)]
    unsafe extern "thiscall" fn get_random_clear_tile_ahead(this: *const u32, unit: *const u32) -> *const i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getRandomClearTileAhead", &[this as u32, unit as u32]) {
            return r as *const i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_clear_tile_ahead(unit as u32) as *const i32
    }

    /// `generated.rs`'s own entry takes the out-vector as `i32` and returns nothing.
    #[detour(ADD_CLEAR_TILES)]
    unsafe extern "thiscall" fn add_clear_tiles(this: *const u32, out_vector: i32, animal: *const u32, check_path: bool) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_clear_tiles(out_vector as u32, animal as u32, check_path)
    }

    /// The `(check_path, subhabs)` delegator - one `getRandomAnimal` draw forwarded into the
    /// animal-taking overload, returning the picked `BFTile*` (both real callers read it).
    #[detour(GET_RANDOM_CLEAR_TILE_0)]
    unsafe extern "thiscall" fn get_random_clear_tile_default(this: *const u32, check_path: bool, subhabs: bool) -> *const u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getRandomClearTile", &[this as u32, check_path as u32, subhabs as u32]) {
            return r as *const u32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_clear_tile_default(check_path, subhabs) as *const u32
    }

    /// `generated.rs`'s own entry is `thiscall` (nullable `ZTAnimal*`) returning the picked `BFTile*`
    /// (null when the candidate pool comes out empty).
    #[detour(GET_RANDOM_CLEAR_TILE_1)]
    unsafe extern "thiscall" fn get_random_clear_tile_for_animal(this: *const u32, animal: *const u32, check_path: bool, subhabs: bool) -> u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_clear_tile_for_animal(animal as u32, check_path, subhabs)
    }

    #[detour(ADD_BABY_BORN_BONUS)]
    unsafe extern "thiscall" fn add_baby_born_bonus(this: *const u32, species_type: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_baby_born_bonus(species_type as u32)
    }

    /// `generated.rs`'s own entry is `stdcall`, no `this` - see [`ZTHabitat::get_adjacent_clear_tile`]'s
    /// own doc comment for why real vanilla needs none here.
    #[detour(GET_ADJACENT_CLEAR_TILE)]
    unsafe extern "stdcall" fn get_adjacent_clear_tile(unit: *const u32, base_tile: *const u32) -> i32 {
        ZTHabitat::get_adjacent_clear_tile(unit as u32, base_tile as u32) as i32
    }

    /// `generated.rs`'s own entry is `thiscall` (`ZTUnit*`) returning the tile-as-int (`0` when
    /// nothing qualifies or the early guards fail).
    #[detour(GET_NEAREST_CLEAR_TILE)]
    unsafe extern "thiscall" fn get_nearest_clear_tile(this: *const u32, unit: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_nearest_clear_tile(unit as u32) as i32
    }

    /// `generated.rs`'s own entry is `thiscall` (`ZTUnit*` mover, nullable `ZTAnimal*`
    /// checkPath source - not a `BFTile*` ref tile, see [`ZTHabitat::get_near_clear_tile`]'s own doc
    /// comment) returning the tile-as-int.
    #[detour(GET_NEAR_CLEAR_TILE)]
    unsafe extern "thiscall" fn get_near_clear_tile(this: *const u32, unit: *const u32, animal: *const u32) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getNearClearTile", &[this as u32, unit as u32, animal as u32]) {
            return r as i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_near_clear_tile(unit as u32, animal as u32) as i32
    }

    /// `generated.rs`'s own entry is `thiscall` (`BFTile*` reference point - not a `ZTUnit*`, see
    /// [`ZTHabitat::get_nearest_clear_water_tile`]'s own doc comment) returning the tile-as-int
    /// (`0` when the guard fails or nothing qualifies).
    #[detour(GET_NEAREST_CLEAR_WATER_TILE)]
    unsafe extern "thiscall" fn get_nearest_clear_water_tile(this: *const u32, ref_tile: *const u32) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(tile) = super::intercept::get_nearest_clear_water_tile(this as u32, ref_tile as u32) {
            return tile as i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_nearest_clear_water_tile(ref_tile as u32) as i32
    }

    /// The three biome-classification filters share one `thiscall` out-param shape and the same
    /// `GET_SICKLY_ANIMALS`-style void signature - see [`ZTHabitat::add_land_tiles`]'s own doc comment
    /// for the union-vs-exclusivity note.
    #[detour(ADD_LAND_TILES)]
    unsafe extern "thiscall" fn add_land_tiles(this: *const u32, out_vector: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_land_tiles(out_vector as u32)
    }

    #[detour(ADD_WATER_TILES)]
    unsafe extern "thiscall" fn add_water_tiles(this: *const u32, out_vector: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_water_tiles(out_vector as u32)
    }

    #[detour(ADD_UNDERWATER_TILES)]
    unsafe extern "thiscall" fn add_underwater_tiles(this: *const u32, out_vector: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_underwater_tiles(out_vector as u32)
    }

    /// The three recursive biome-tile aggregators share the add-filters' `thiscall` out-param shape -
    /// see [`ZTHabitat::get_land_tiles`]'s own doc comment.
    #[detour(GET_LAND_TILES)]
    unsafe extern "thiscall" fn get_land_tiles(this: *const u32, out_vector: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_land_tiles(out_vector as u32)
    }

    #[detour(GET_WATER_TILES)]
    unsafe extern "thiscall" fn get_water_tiles(this: *const u32, out_vector: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_water_tiles(out_vector as u32)
    }

    #[detour(GET_UNDERWATER_TILES)]
    unsafe extern "thiscall" fn get_underwater_tiles(this: *const u32, out_vector: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_underwater_tiles(out_vector as u32)
    }

    /// The three biome-tile count getters share one `fastcall` shape (`ECX = this`, bare `RET`, no
    /// stack args) and each is a thin scratch-vector wrapper over the matching aggregator above -
    /// see [`ZTHabitat::get_num_land_tiles`]'s own doc comment.
    #[detour(GET_NUM_LAND_TILES)]
    unsafe extern "fastcall" fn get_num_land_tiles(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_land_tiles()
    }

    #[detour(GET_NUM_WATER_TILES)]
    unsafe extern "fastcall" fn get_num_water_tiles(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_water_tiles()
    }

    #[detour(GET_NUM_UNDERWATER_TILES)]
    unsafe extern "fastcall" fn get_num_underwater_tiles(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_underwater_tiles()
    }

    /// The three biome-tile random getters share one `fastcall` shape (`ECX = this`, bare `RET`, no
    /// stack args) and each is a thin scratch-vector + one-LCG-step wrapper over the matching
    /// aggregator above - see [`ZTHabitat::get_random_tiles_aggregating`]. `generated.rs`'s `-> i32`
    /// return is an ABI-identical wart (EAX carries a tile pointer or null), as is the u32-vs-c_void
    /// `this` spread across the three entries; each detour matches its own `FunctionDef`'s declared
    /// type verbatim and casts at the boundary (same precedent as `get_num_land_tiles` above).
    #[detour(GET_RANDOM_LAND_TILE)]
    unsafe extern "fastcall" fn get_random_land_tile(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_land_tile() as i32
    }

    #[detour(GET_RANDOM_WATER_TILE)]
    unsafe extern "fastcall" fn get_random_water_tile(this: *const std::ffi::c_void) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_water_tile() as i32
    }

    #[detour(GET_RANDOM_UNDERWATER_TILE)]
    unsafe extern "fastcall" fn get_random_underwater_tile(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_underwater_tile() as i32
    }

    #[detour(GET_ANIMALS)]
    unsafe extern "thiscall" fn get_animals(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_animals() as i32
    }

    #[detour(GET_AMOUNT_KEEPER_FOOD)]
    unsafe extern "thiscall" fn get_amount_keeper_food(this: *const u32, category: u32, include_neighbors: bool) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_amount_keeper_food(category, include_neighbors)
    }

    #[detour(GET_FOOD_TO_LEAVE)]
    unsafe extern "thiscall" fn get_food_to_leave(this: *const u32, category: u32, include_neighbors: bool) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getFoodToLeave", &[this as u32, category, include_neighbors as u32]) {
            return r as i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_food_to_leave(category as i32, include_neighbors)
    }

    #[detour(GET_NUM_KEEPER_FOOD_TILES)]
    unsafe extern "thiscall" fn get_num_keeper_food_tiles(this: *const u32, category: u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_keeper_food_tiles(category)
    }

    /// The keeper-food targeting triplet (`ZTGoalKeeperFood::decide`'s own three heuristics) - thin
    /// pointer-casting wrappers over the ports, `generated.rs`'s `-> i32` return being the established
    /// pointer-as-integer wart (EAX carries the picked food entity or null), same precedent as
    /// [`get_random_land_tile`].
    #[detour(GET_SMALLEST_KEEPER_FOOD)]
    unsafe extern "thiscall" fn get_smallest_keeper_food(this: *const u32, tile: *const u32, category: u32, include_neighbors: bool) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getSmallestKeeperFood", &[this as u32, tile as u32, category, include_neighbors as u32]) {
            return r as i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_smallest_keeper_food(tile as u32, category, include_neighbors) as i32
    }

    #[detour(GET_NEAREST_KEEPER_FOOD)]
    unsafe extern "thiscall" fn get_nearest_keeper_food(this: *const u32, tile: *const u32, category: u32, include_neighbors: bool) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getNearestKeeperFood", &[this as u32, tile as u32, category, include_neighbors as u32]) {
            return r as i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_nearest_keeper_food(tile as u32, category, include_neighbors) as i32
    }

    #[detour(GET_RANDOM_KEEPER_FOOD)]
    unsafe extern "thiscall" fn get_random_keeper_food(this: *const u32, tile: *const u32, category: u32, include_neighbors: bool) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getRandomKeeperFood", &[this as u32, tile as u32, category, include_neighbors as u32]) {
            return r as i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_keeper_food(tile as u32, category, include_neighbors) as i32
    }

    #[detour(GET_NUM_KEEPERS)]
    unsafe extern "thiscall" fn get_num_keepers(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_keepers()
    }

    #[detour(IS_BEING_SERVICED)]
    unsafe extern "thiscall" fn is_being_serviced(this: *const u32) -> u8 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("isBeingServiced", &[this as u32]) {
            return r as u8;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.is_being_serviced() as u8
    }

    #[detour(SEND_MAINT_WORKER_CLEANUP_EVENTS)]
    unsafe extern "thiscall" fn send_maint_worker_cleanup_events(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.send_maint_worker_cleanup_events()
    }

    #[detour(GET_NUM_HUNGRY_FOODLESS_ANIMALS)]
    unsafe extern "thiscall" fn get_num_hungry_foodless_animals(this: *const u32, include_neighbors: bool) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_hungry_foodless_animals(include_neighbors)
    }

    #[detour(GET_NUM_SICKLY_ANIMALS)]
    unsafe extern "thiscall" fn get_num_sickly_animals(this: *const u32, keeper: *const u32, include_neighbors: bool) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getNumSicklyAnimals", &[this as u32, keeper as u32, include_neighbors as u32]) {
            return r as i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_sickly_animals(keeper as u32, include_neighbors)
    }

    #[detour(GET_NUM_ANGRY_ANIMALS)]
    unsafe extern "thiscall" fn get_num_angry_animals(this: *const u32, include_neighbors: bool) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_angry_animals(include_neighbors)
    }

    #[detour(GET_NUM_SICK_ANIMALS)]
    unsafe extern "thiscall" fn get_num_sick_animals(this: *const u32, include_neighbors: bool) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_sick_animals(include_neighbors)
    }

    #[detour(GET_AVG_ANIMAL_HAPPINESS)]
    unsafe extern "thiscall" fn get_avg_animal_happiness(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_avg_animal_happiness()
    }

    #[detour(GET_SICKLY_ANIMALS)]
    unsafe extern "thiscall" fn get_sickly_animals(this: *const u32, out_vector: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_sickly_animals(out_vector as u32)
    }

    #[detour(GET_NEAREST_SICK_ANIMAL)]
    unsafe extern "thiscall" fn get_nearest_sick_animal(this: *const u32, keeper: i32, check_can_see: i8) -> *const i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getNearestSickAnimal", &[this as u32, keeper as u32, (check_can_see != 0) as u32]) {
            return r as *const i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_nearest_sick_animal(keeper as u32, check_can_see != 0) as *const i32
    }

    #[detour(GET_NEAREST_DIRT_PILE)]
    unsafe extern "thiscall" fn get_nearest_dirt_pile(this: *const u32, keeper: *const u32, check_can_see: bool) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getNearestDirtPile", &[this as u32, keeper as u32, check_can_see as u32]) {
            return r as i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_nearest_dirt_pile(keeper as u32, check_can_see) as i32
    }

    #[detour(GET_TERRAIN_SUITABILITY)]
    unsafe extern "thiscall" fn get_terrain_suitability(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_terrain_suitability(species)
    }

    #[detour(GET_OBJECT_SUITABILITY)]
    unsafe extern "thiscall" fn get_object_suitability(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_object_suitability(species)
    }

    #[detour(GET_FOLIAGE_DENSITY_SUITABILITY)]
    unsafe extern "thiscall" fn get_foliage_density_suitability(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_foliage_density_suitability(species)
    }

    #[detour(GET_ROCK_DENSITY_SUITABILITY)]
    unsafe extern "thiscall" fn get_rock_density_suitability(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_rock_density_suitability(species)
    }

    #[detour(GET_ELEVATION_SUITABILITY)]
    unsafe extern "thiscall" fn get_elevation_suitability(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_elevation_suitability(species)
    }

    #[detour(GET_SHELTER_SUITABILITY)]
    unsafe extern "thiscall" fn get_shelter_suitability(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_shelter_suitability(species)
    }

    #[detour(GET_TOY_SUITABILITY)]
    unsafe extern "thiscall" fn get_toy_suitability(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_toy_suitability(species)
    }

    #[detour(GET_TANK_DEPTH_SUITABILITY)]
    unsafe extern "thiscall" fn get_tank_depth_suitability(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_tank_depth_suitability(species)
    }

    #[detour(GET_TANK_CLEANLINESS_SUITABILITY)]
    unsafe extern "thiscall" fn get_tank_cleanliness_suitability(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_tank_cleanliness_suitability(species)
    }

    #[detour(GET_TANK_SALINITY_SUITABILITY)]
    unsafe extern "thiscall" fn get_tank_salinity_suitability(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_tank_salinity_suitability(species)
    }

    #[detour(GET_COMPATIBLE_ANIMAL_RATING)]
    unsafe extern "thiscall" fn get_compatible_animal_rating(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_compatible_animal_rating(species)
    }

    #[detour(GET_SPECIES_RATING)]
    unsafe extern "thiscall" fn get_species_rating(this: *const u32, species: i32) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_species_rating(species)
    }

    /// Release-safe path back to real vanilla `getSpeciesRating` for the live comparison test - see
    /// [`get_size_real`] for why `.original()` cannot be used.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn species_rating_real(this: *const u32, species: i32) -> f32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_SPECIES_RATING_DETOUR.call(this, species) })
    }

    /// Release-safe path back to real vanilla for the live comparison test, selecting one of the eleven
    /// getters by index (terrain, object, foliage, rock, elevation, shelter, toy, tank depth, tank
    /// cleanliness, tank salinity, compatible animal rating) - see [`get_size_real`] for why `.original()` cannot be used.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn suitability_getter_real(index: usize, this: *const u32, species: i32) -> f32 {
        unsafe {
            match index {
                0 => GET_TERRAIN_SUITABILITY_DETOUR.call(this, species),
                1 => GET_OBJECT_SUITABILITY_DETOUR.call(this, species),
                2 => GET_FOLIAGE_DENSITY_SUITABILITY_DETOUR.call(this, species),
                3 => GET_ROCK_DENSITY_SUITABILITY_DETOUR.call(this, species),
                4 => GET_ELEVATION_SUITABILITY_DETOUR.call(this, species),
                5 => GET_SHELTER_SUITABILITY_DETOUR.call(this, species),
                6 => GET_TOY_SUITABILITY_DETOUR.call(this, species),
                7 => GET_TANK_DEPTH_SUITABILITY_DETOUR.call(this, species),
                8 => GET_TANK_CLEANLINESS_SUITABILITY_DETOUR.call(this, species),
                9 => GET_TANK_SALINITY_SUITABILITY_DETOUR.call(this, species),
                10 => GET_COMPATIBLE_ANIMAL_RATING_DETOUR.call(this, species),
                _ => unreachable!("suitability getter index out of range"),
            }
        }
    }

    #[detour(NEEDS_SHOW_KEEPER)]
    unsafe extern "thiscall" fn needs_show_keeper(this: *const u32, keeper: *const u32) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("needsShowKeeper", &[this as u32, keeper as u32]) {
            return r;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.needs_show_keeper(keeper as u32) as u32
    }

    #[detour(GET_VIEWING_AREAS_WITH_GUESTS)]
    unsafe extern "thiscall" fn get_viewing_areas_with_guests(this: *const u32, out_vector: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_viewing_areas_with_guests(out_vector as u32)
    }

    #[detour(GET_NEAREST_VIEWING_AREA)]
    unsafe extern "thiscall" fn get_nearest_viewing_area(this: *const u32, tile: *const u32, only_with_guests: bool) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_nearest_viewing_area(tile as u32, only_with_guests) as i32
    }

    #[detour(GET_RANDOM_VIEWING_AREA)]
    unsafe extern "thiscall" fn get_random_viewing_area(this: *const u32, only_with_guests: bool) -> *const u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(va) = intercept::get_random_viewing_area(this as u32, only_with_guests) {
            return va as *const u32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_viewing_area(only_with_guests) as *const u32
    }

    #[detour(CREATE_VIEWING_AREAS)]
    unsafe extern "thiscall" fn create_viewing_areas(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.create_viewing_areas()
    }

    /// Release-safe paths back to real vanilla for the viewing-area live comparison tests - see
    /// [`get_size_real`] for why `.original()` cannot be used.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_nearest_viewing_area_real(this: *const u32, tile: *const u32, only_with_guests: bool) -> i32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_NEAREST_VIEWING_AREA_DETOUR.call(this, tile, only_with_guests) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_random_viewing_area_real(this: *const u32, only_with_guests: bool) -> *const u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_RANDOM_VIEWING_AREA_DETOUR.call(this, only_with_guests) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn create_viewing_areas_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { CREATE_VIEWING_AREAS_DETOUR.call(this) })
    }

    #[detour(HAS_BLDG)]
    unsafe extern "thiscall" fn has_bldg(this: *const u32, entity: *const u32) -> bool {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.has_bldg(entity as u32)
    }

    #[detour(REMOVE_VIEWING_AREAS)]
    unsafe extern "thiscall" fn remove_viewing_areas(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.remove_viewing_areas()
    }

    /// Real vanilla returns `&this->field_0x6c` itself (`.asm`-confirmed `LEA EAX,[ESI+0x6c]`) rather
    /// than the vector's own begin pointer - real callers dereference the result once more to reach the
    /// actual `ZTAnimal**` (see [`ZTHabitat::get_all_animals`]'s own doc comment). Reproduced here via
    /// [`Self`]'s own field offset rather than a stored constant, since it must track the struct layout.
    #[detour(GET_ALL_ANIMALS)]
    unsafe extern "thiscall" fn get_all_animals(this: *const u32, sort: i8) -> *const i32 {
        let _ = unsafe { ref_from_memory::<ZTHabitat>(this) }.get_all_animals(sort != 0);
        (this as u32 + 0x6c) as *const i32
    }

    #[detour(GET_SURROUNDING_SPECIES)]
    unsafe extern "thiscall" fn get_surrounding_species(this: *const u32) -> *const i32 {
        let _ = unsafe { ref_from_memory::<ZTHabitat>(this) }.surrounding_species();
        (this as u32 + 0x13c) as *const i32
    }

    #[detour(REMOVE_SPECIES)]
    unsafe extern "thiscall" fn remove_species(this: *const u32, species_key: i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.remove_species(species_key as u32)
    }

    #[detour(REMOVE_FOOD_TARGET)]
    unsafe extern "stdcall" fn remove_food_target(animal: *const std::ffi::c_void) -> u32 {
        ZTHabitat::remove_food_target(animal as u32) as u32
    }

    #[detour(REMOVE_FOOD_TARGET_FOR_ALL)]
    unsafe extern "thiscall" fn remove_food_target_for_all(this: *const u32, food_entity: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.remove_food_target_for_all(food_entity as u32) as u32
    }

    #[detour(HAS_PORTAL_ANIMAL)]
    unsafe extern "thiscall" fn has_portal_animal(this: *const u32, target_habitat: *const u32) -> bool {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.has_portal_animal(target_habitat as u32)
    }

    #[detour(IS_SHOW_NEIGHBOR)]
    unsafe extern "thiscall" fn is_show_neighbor(this: *const u32, neighbor: *const u32) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::intercept::is_show_neighbor(this as u32, neighbor as u32) {
            return answer;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.is_show_neighbor(neighbor as u32)
    }

    #[detour(GET_SHOW_PORTAL)]
    unsafe extern "thiscall" fn get_show_portal(this: *const u32, other: *const u32) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(portal) = super::intercept::get_show_portal(this as u32, other as u32) {
            return portal as i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_show_portal(other as u32) as i32
    }

    #[detour(UPDATE_PORTALS)]
    unsafe extern "thiscall" fn update_portals(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.update_portals()
    }

    /// Release-safe path back to real vanilla for the live comparison test, same as
    /// [`get_show_portal_real`].
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn update_portals_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { UPDATE_PORTALS_DETOUR.call(this) })
    }

    /// Release-safe path back to real vanilla for the live comparison test, same as
    /// [`update_portals_real`].
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn send_maint_worker_cleanup_events_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { SEND_MAINT_WORKER_CLEANUP_EVENTS_DETOUR.call(this) })
    }

    /// Release-safe paths back to real vanilla for the viewing-area live comparison tests, same as
    /// [`update_portals_real`].
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn remove_from_all_vas_real(this: *const u32, tile_ptr: i32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { REMOVE_FROM_ALL_VAS_DETOUR.call(this, tile_ptr) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn zthabitat_path_placed_real(this: *const u32, tile_ptr: *const std::ffi::c_void) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ZTHABITAT_PATH_PLACED_DETOUR.call(this, tile_ptr) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn zthabitatmgr_path_placed_real(this: *const u32, tile_ptr: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ZTHABITATMGR_PATH_PLACED_DETOUR.call(this, tile_ptr) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn zthabitatmgr_path_removed_real(this: *const u32, tile_ptr: i32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ZTHABITATMGR_PATH_REMOVED_DETOUR.call(this, tile_ptr) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn do_show_check_real(this: *const u32, habitat: *const i32, remove_illegal: i8) -> bool {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { DO_SHOW_CHECK_DETOUR.call(this, habitat, remove_illegal) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn mark_zoo_exterior_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { MARK_ZOO_EXTERIOR_DETOUR.call(this) })
    }

    /// Ports `ZTHabitat::getTilesCopy` - the out-param is a real `list<uint>` that `0x004f3a31`'s own
    /// body default-constructs; `RET 0x4` returns it, so the detour returns the pointer vanilla's
    /// callers read.
    #[detour(GET_TILES_COPY)]
    unsafe extern "thiscall" fn get_tiles_copy(this: *const u32, out_list: *const i32) -> *const i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_tiles_copy(out_list as u32) as *const i32
    }

    /// Release-safe path back to real vanilla for the live comparison test - see `ztawardmgr`'s
    /// `call_real` doc comments for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_tiles_copy_real(this: *const u32, out_list: *const i32) -> *const i32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_TILES_COPY_DETOUR.call(this, out_list) })
    }

    /// Release-safe path back to real vanilla for the live comparison test, same as
    /// [`get_tiles_copy_real`].
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn is_show_neighbor_real(this: *const u32, neighbor: *const u32) -> bool {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { IS_SHOW_NEIGHBOR_DETOUR.call(this, neighbor) })
    }

    /// `~ZTHabitat`'s body (`0x00458cab`); the scalar-deleting wrapper (`DESTRUCTOR_1`) and the
    /// `ZTTankExhibit` destructor both call this address, so one detour covers every habitat teardown.
    #[detour(ZTHABITAT_DESTRUCTOR_0)]
    unsafe extern "thiscall" fn zthabitat_destructor(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.destruct();
        this
    }

    /// `ZTHabitat`'s scalar-deleting wrapper (`0x00459034`, vtable slot `+0x18`): the body, then vanilla's
    /// `operator_delete` when bit 0 of `flags` is set.
    #[detour(ZTHABITAT_DESTRUCTOR_1)]
    unsafe extern "thiscall" fn zthabitat_deleting_destructor(this: *const u32, flags: u8) -> *const i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.destruct();
        if flags & 1 != 0 {
            unsafe { openzt_detour::generated::standalone::OPERATOR_DELETE.original()(this as u32) };
        }
        this as *const i32
    }

    /// Release-safe path to real vanilla `~ZTHabitat` for live comparison tests.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn zthabitat_destructor_real(this: *const u32) -> *const u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ZTHABITAT_DESTRUCTOR_0_DETOUR.call(this) })
    }

    #[detour(ADD_AMPHIBIOUS_NEIGHBOR)]
    unsafe extern "thiscall" fn add_amphibious_neighbor(this: *const u32, other: *const u32) -> u8 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_amphibious_neighbor(other as u32) as u8
    }

    #[detour(CLEAR_AMPHIBIOUS_NEIGHBORS)]
    unsafe extern "thiscall" fn clear_amphibious_neighbors(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.clear_amphibious_neighbors()
    }

    #[detour(ADD_SHOW_NEIGHBOR)]
    unsafe extern "thiscall" fn add_show_neighbor(this: *const u32, other: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_show_neighbor(other as u32) as u32
    }

    #[detour(CLEAR_SHOW_NEIGHBORS)]
    unsafe extern "thiscall" fn clear_show_neighbors(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.clear_show_neighbors()
    }

    /// Release-safe paths back to real vanilla for the neighbour-set live comparison tests.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn add_amphibious_neighbor_real(this: *const u32, other: *const u32) -> u8 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ADD_AMPHIBIOUS_NEIGHBOR_DETOUR.call(this, other) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn clear_amphibious_neighbors_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { CLEAR_AMPHIBIOUS_NEIGHBORS_DETOUR.call(this) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn add_show_neighbor_real(this: *const u32, other: *const u32) -> u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ADD_SHOW_NEIGHBOR_DETOUR.call(this, other) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn clear_show_neighbors_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { CLEAR_SHOW_NEIGHBORS_DETOUR.call(this) })
    }

    /// Low byte only is meaningful, as with vanilla's (`CONCAT31`-packed) return.
    #[detour(REMOVE_AMPHIBIOUS_NEIGHBOR)]
    unsafe extern "thiscall" fn remove_amphibious_neighbor(this: *const u32, other: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.remove_amphibious_neighbor(other as u32) as u32
    }

    #[detour(IS_AMPHIBIOUS_NEIGHBOR)]
    unsafe extern "thiscall" fn is_amphibious_neighbor(this: *const std::ffi::c_void, neighbor: u32) -> bool {
        unsafe { ref_from_memory::<ZTHabitat>(this as *const u32) }.is_amphibious_neighbor(neighbor)
    }

    #[detour(GET_CLOSE_OUTSIDE_TILE)]
    unsafe extern "thiscall" fn get_close_outside_tile(this: *const std::ffi::c_void) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this as *const u32) }.get_close_outside_tile() as i32
    }

    /// Returns `out_vector` (vanilla's `RET 4` hands the RVO target back in `EAX`).
    #[detour(GET_SURROUNDING_ANIMALS)]
    unsafe extern "thiscall" fn get_surrounding_animals(this: *const u32, out_vector: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_surrounding_animals(out_vector as u32);
        out_vector
    }

    /// Release-safe paths back to real vanilla for the neighbour-set live comparison tests.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn remove_amphibious_neighbor_real(this: *const u32, other: *const u32) -> u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { REMOVE_AMPHIBIOUS_NEIGHBOR_DETOUR.call(this, other) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn is_amphibious_neighbor_real(this: *const std::ffi::c_void, neighbor: u32) -> bool {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { IS_AMPHIBIOUS_NEIGHBOR_DETOUR.call(this, neighbor) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_close_outside_tile_real(this: *const std::ffi::c_void) -> i32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_CLOSE_OUTSIDE_TILE_DETOUR.call(this) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_surrounding_animals_real(this: *const u32, out_vector: *const u32) -> *const u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_SURROUNDING_ANIMALS_DETOUR.call(this, out_vector) })
    }

    #[detour(GET_MOST_SUITABLE_HABITAT)]
    unsafe extern "thiscall" fn get_most_suitable_habitat(this: *const u32, animal: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_most_suitable_habitat(animal as u32) as *const u32
    }

    #[detour(GENERATE_FACES)]
    unsafe extern "thiscall" fn generate_faces(this: *const u32, species_type: *const u32, smile: bool, other: *const u32) -> bool {
        #[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
        {
            if let Some(scripted) = crate::reimplementation_tests::generate_faces_recorder::intercept(this as u32, species_type as u32, smile) {
                return scripted;
            }
            if GENERATE_FACES_REAL_MODE.with(|m| m.get()) {
                return unsafe { GENERATE_FACES_DETOUR.call(this, species_type, smile, other) };
            }
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.generate_faces(species_type as u32, smile, other as u32)
    }

    // While set, `generate_faces` runs vanilla's own body (so its recursion into neighbours stays
    // vanilla too) instead of the port.
    #[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
    thread_local! {
        static GENERATE_FACES_REAL_MODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    #[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
    pub(crate) fn generate_faces_real(this: *const u32, species_type: *const u32, smile: bool, other: *const u32) -> bool {
        let previous = GENERATE_FACES_REAL_MODE.with(|m| m.replace(true));
        let result = crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GENERATE_FACES_DETOUR.call(this, species_type, smile, other) });
        GENERATE_FACES_REAL_MODE.with(|m| m.set(previous));
        result
    }

    #[detour(NEEDS_SERVICE)]
    unsafe extern "thiscall" fn needs_service(this: *const u32, keeper: *const u32, include_neighbors: bool) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("needsService", &[this as u32, keeper as u32, include_neighbors as u32]) {
            return r;
        }
        #[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
        if NEEDS_SERVICE_REAL_MODE.with(|m| m.get()) {
            return unsafe { NEEDS_SERVICE_DETOUR.call(this, keeper, include_neighbors) };
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.needs_service(keeper as u32, include_neighbors) as u32
    }

    // While set, `needs_service` runs vanilla's own body so its neighbour recursion stays vanilla.
    #[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
    thread_local! {
        static NEEDS_SERVICE_REAL_MODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    #[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
    pub(crate) fn needs_service_real(this: *const u32, keeper: *const u32, include_neighbors: bool) -> bool {
        let previous = NEEDS_SERVICE_REAL_MODE.with(|m| m.replace(true));
        let result = crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { NEEDS_SERVICE_DETOUR.call(this, keeper, include_neighbors) });
        NEEDS_SERVICE_REAL_MODE.with(|m| m.set(previous));
        crate::util::low_byte_bool(result)
    }

    #[detour(GET_RANDOM_HUNGRY_ANIMAL)]
    unsafe extern "thiscall" fn get_random_hungry_animal(this: *const u32, keeper: *const u32, include_neighbors: bool, home: *const u32) -> *const i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getRandomHungryAnimal", &[this as u32, keeper as u32, include_neighbors as u32, home as u32]) {
            return r as *const i32;
        }
        #[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
        if GET_RANDOM_HUNGRY_ANIMAL_REAL_MODE.with(|m| m.get()) {
            return unsafe { GET_RANDOM_HUNGRY_ANIMAL_DETOUR.call(this, keeper, include_neighbors, home) };
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_random_hungry_animal(keeper as u32, include_neighbors, home as u32) as *const i32
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_random_hungry_animal_real(this: *const u32, keeper: *const u32, include_neighbors: bool, home: *const u32) -> *const i32 {
        let previous = GET_RANDOM_HUNGRY_ANIMAL_REAL_MODE.with(|m| m.replace(true));
        let result = crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_RANDOM_HUNGRY_ANIMAL_DETOUR.call(this, keeper, include_neighbors, home) });
        GET_RANDOM_HUNGRY_ANIMAL_REAL_MODE.with(|m| m.set(previous));
        result
    }

    // While set, `get_random_hungry_animal` runs vanilla's own body so its neighbour recursion stays vanilla.
    #[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
    thread_local! {
        static GET_RANDOM_HUNGRY_ANIMAL_REAL_MODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    #[detour(GET_HABITAT_RATING)]
    unsafe extern "thiscall" fn get_habitat_rating(this: *const u32, animal: i32, include_neighbors: i8) -> f32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_habitat_rating(animal as u32, include_neighbors != 0)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_habitat_rating_real(this: *const u32, animal: i32, include_neighbors: i8) -> f32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_HABITAT_RATING_DETOUR.call(this, animal, include_neighbors) })
    }

    #[detour(FIND_BEST_RATING)]
    unsafe extern "cdecl" fn find_best_rating(animal: *const u32, set_container: *const i32, is_show_set: bool) -> *const i32 {
        ZTHabitat::find_best_rating(animal as u32, set_container as u32, is_show_set) as *const i32
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_most_suitable_habitat_real(this: *const u32, animal: *const u32) -> *const u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_MOST_SUITABLE_HABITAT_DETOUR.call(this, animal) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn find_best_rating_real(animal: *const u32, set_container: *const i32, is_show_set: bool) -> *const i32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { FIND_BEST_RATING_DETOUR.call(animal, set_container, is_show_set) })
    }

    /// `ZTScenarioSimpleGoal::eval06` (ICF-folded with `eval00`): `fastcall` with the goal in `ECX`.
    #[detour(EVAL06)]
    unsafe extern "fastcall" fn scenario_goal_eval06(goal: i32) -> i32 {
        ZTHabitat::scenario_goal_eval06(goal as u32) as i32
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn scenario_goal_eval06_real(goal: i32) -> u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { EVAL06_DETOUR.call(goal) as u32 })
    }

    #[detour(ADD_SHOW_UNIT)]
    unsafe extern "thiscall" fn add_show_unit(this: *const u32, unit: u32) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(res) = intercept::add_show_unit(this as u32, unit) {
            return res;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_show_unit(unit)
    }

    #[detour(REMOVE_SHOW_UNIT)]
    unsafe extern "thiscall" fn remove_show_unit(this: *const u32, unit: *const u32) -> u8 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.remove_show_unit(unit as u32)
    }

    /// Low byte only is meaningful, as with vanilla's (`CONCAT31`-packed) return.
    #[detour(REMOVE_SHOW_NEIGHBOR)]
    unsafe extern "thiscall" fn remove_show_neighbor(this: *const u32, other: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.remove_show_neighbor(other as u32) as u32
    }

    /// Low byte only is meaningful, as with vanilla's (`CONCAT31`-packed) return.
    #[detour(ADD_SHOW_PORTAL)]
    unsafe extern "thiscall" fn add_show_portal(this: *const u32, tile_a: *const u32, tile_b: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_show_portal(tile_a as u32, tile_b as u32) as u32
    }

    #[detour(REMOVE_SHOW_PORTAL)]
    unsafe extern "thiscall" fn remove_show_portal(this: *const u32, other: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.remove_show_portal(other as u32)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn add_show_portal_real(this: *const u32, tile_a: *const u32, tile_b: *const u32) -> u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ADD_SHOW_PORTAL_DETOUR.call(this, tile_a, tile_b) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn remove_show_portal_real(this: *const u32, other: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { REMOVE_SHOW_PORTAL_DETOUR.call(this, other) })
    }

    /// Release-safe paths back to real vanilla for the show-unit live comparison tests.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn add_show_unit_real(this: *const u32, unit: u32) -> u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ADD_SHOW_UNIT_DETOUR.call(this, unit) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn remove_show_unit_real(this: *const u32, unit: *const u32) -> u8 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { REMOVE_SHOW_UNIT_DETOUR.call(this, unit) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn remove_show_neighbor_real(this: *const u32, other: *const u32) -> u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { REMOVE_SHOW_NEIGHBOR_DETOUR.call(this, other) })
    }

    /// Release-safe path back to real vanilla for the live comparison test, same as
    /// [`is_show_neighbor_real`].
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_show_portal_real(this: *const u32, other: *const u32) -> i32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_SHOW_PORTAL_DETOUR.call(this, other) })
    }

    #[detour(ADD_TO_BUILDING_LIST)]
    unsafe extern "thiscall" fn add_to_building_list(this: *const u32, out_vector_ptr: *const i32, other_ptr: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_to_building_list(out_vector_ptr as u32, other_ptr as u32)
    }

    /// Release-safe path back to real vanilla for the live comparison test - see `get_tiles_copy_real`'s
    /// own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn add_to_building_list_real(this: *const u32, out_vector_ptr: *const i32, other_ptr: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ADD_TO_BUILDING_LIST_DETOUR.call(this, out_vector_ptr, other_ptr) })
    }

    #[detour(ADDITIONAL_SCENERY_SUITABILITY_CHANGE)]
    unsafe extern "thiscall" fn additional_scenery_suitability_change(this: *const u32, species_vector_ptr: *const i32, map_ptr: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.additional_scenery_suitability_change(species_vector_ptr as u32, map_ptr as u32)
    }

    /// Release-safe path back to real vanilla for the live comparison test - see `get_tiles_copy_real`'s
    /// own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn additional_scenery_suitability_change_real(this: *const u32, species_vector_ptr: *const i32, map_ptr: *const i32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ADDITIONAL_SCENERY_SUITABILITY_CHANGE_DETOUR.call(this, species_vector_ptr, map_ptr) })
    }

    #[detour(ZTHABITAT_SET_DIRTY_CHARACTERISTICS)]
    unsafe extern "thiscall" fn set_dirty_characteristics(this: *const u32) {
        #[cfg(feature = "reimplementation-tests")]
        if super::intercept::habitat_call("setDirtyCharacteristics", &[this as u32]).is_some() {
            return;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.set_dirty_characteristics()
    }

    #[detour(ACCEPT_DONATION)]
    unsafe extern "thiscall" fn accept_donation(this: *const u32, amount: f32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.accept_donation(amount)
    }

    #[detour(SET_TIME_LAST_SERVICED)]
    unsafe extern "thiscall" fn set_time_last_serviced(this: *const u32, time: u32, propagate: bool) {
        #[cfg(feature = "reimplementation-tests")]
        if super::intercept::habitat_call("setTimeLastServiced", &[this as u32, time, propagate as u32]).is_some() {
            return;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.set_time_last_serviced(time, propagate)
    }

    #[detour(SET_DETERIORATION)]
    unsafe extern "thiscall" fn set_deterioration(this: *const u32, level: u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.set_deterioration(level)
    }

    /// Release-safe path back to real vanilla for the live comparison test - see
    /// [`get_tiles_copy_real`]'s own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn set_deterioration_real(this: *const u32, level: u32) -> u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { SET_DETERIORATION_DETOUR.call(this, level) })
    }

    #[detour(TRIGGER_KEEPER_ARRIVED)]
    unsafe extern "thiscall" fn trigger_keeper_arrived(this: *const u32, keeper: *const u32, scheduled: bool) {
        #[cfg(feature = "reimplementation-tests")]
        if super::intercept::habitat_call("triggerKeeperArrived", &[this as u32, keeper as u32, scheduled as u32]).is_some() {
            return;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.trigger_keeper_arrived(keeper as u32, scheduled)
    }

    /// Detoured (byte-for-byte reproducing real vanilla's own call graph adds no new risk over baseline),
    /// but deliberately **not** exercised by an active live test - see
    /// [`ZTHabitat::trigger_death_arrived`]'s own doc comment: its `species_key == 0` branch marks every
    /// animal in the habitat with an unidentified "death arrived" flag, and this pass found no reader for
    /// that flag anywhere in the decompile corpus, so the real consequence of setting it on a live zoo's
    /// real animals is unconfirmed - same "no known safe way to exercise this live" reasoning already
    /// applied to [`ZTHabitatMgr::clear_staff_habitat`]/[`ZTHabitatMgr::can_see_habitat_from_building`].
    #[detour(TRIGGER_DEATH_ARRIVED)]
    unsafe extern "thiscall" fn trigger_death_arrived(this: *const u32, species_key: i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.trigger_death_arrived(species_key)
    }

    /// `generated.rs`'s own entry types the `file` parameter as `*const u32` rather than `*const i8` -
    /// an ABI-identical wart (both are 32-bit pointers under `thiscall`), cast at the call site rather
    /// than treated as a real signature difference (per `CLAUDE.md`'s own note on this generator
    /// quirk - never hand-edit `generated.rs` itself to "fix" it).
    #[detour(ZTHABITAT_SAVE)]
    unsafe extern "thiscall" fn zthabitat_save(this: *const u32, file: *const u32) -> bool {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.save(file as *const i8)
    }

    #[detour(ZTHABITATMGR_SAVE)]
    unsafe extern "thiscall" fn zthabitatmgr_save(this: *const u32, file: *const i8) -> bool {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.save(file)
    }

    #[detour(ZTHABITATMGR_LOAD)]
    unsafe extern "thiscall" fn zthabitatmgr_load(this: *const u32, file: *const u32, version: u32) -> bool {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.load(file, version)
    }

    /// Release-safe path back to real vanilla for the live comparison test - see
    /// [`get_size_real`]'s own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn zthabitatmgr_load_real(this: *const u32, file: *const u32, version: u32) -> bool {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ZTHABITATMGR_LOAD_DETOUR.call(this, file, version) })
    }

    #[detour(ZTHABITATMGR_ADD_HABITAT)]
    unsafe extern "thiscall" fn zthabitatmgr_add_habitat(this: *const u32, habitat_ptr: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.add_habitat(habitat_ptr as u32)
    }

    #[detour(ZTHABITATMGR_CREATE_HABITAT)]
    unsafe extern "thiscall" fn zthabitatmgr_create_habitat(this: *const u32, seed_tile: *const u8, resize_tile: *const u32, gate_tile: u32, name_ptr: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.create_habitat(seed_tile as u32, resize_tile as u32, gate_tile, name_ptr as u32)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) static GET_ZOO_ENTRANCE_TILE_OVERRIDE: std::sync::Mutex<Option<fn(u32) -> Option<u32>>> =
        std::sync::Mutex::new(None);

    #[detour(GET_ZOO_ENTRANCE_TILE)]
    unsafe extern "thiscall" fn get_zoo_entrance_tile(this: *const u32) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(tile) = (*GET_ZOO_ENTRANCE_TILE_OVERRIDE.lock().unwrap()).and_then(|hook| hook(this as u32)) {
            return tile as i32;
        }
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.get_zoo_entrance_tile_ptr() as i32
    }

    #[detour(GET_AVERAGE_HABITAT_ATTRACTIVENESS)]
    unsafe extern "fastcall" fn get_average_habitat_attractiveness(this: i32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this as u32) }.get_average_habitat_attractiveness()
    }

    #[detour(GET_NUM_FAMILIES)]
    unsafe extern "fastcall" fn get_num_families(this: i32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this as u32) }.get_num_families()
    }

    #[detour(GET_NUM_SPECIES)]
    unsafe extern "fastcall" fn get_num_species(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.get_num_species()
    }

    #[detour(GET_NUM_NON_SHOW_NON_WORLD_HABITATS)]
    unsafe extern "thiscall" fn get_num_non_show_non_world_habitats(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.get_num_non_show_non_world_habitats()
    }

    /// Release-safe path back to real vanilla for the live comparison test - see
    /// [`get_tiles_copy_real`]'s own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_num_non_show_non_world_habitats_real(this: *const u32) -> i32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_NUM_NON_SHOW_NON_WORLD_HABITATS_DETOUR.call(this) })
    }

    #[detour(CREATE_WORLD_HABITAT_0)]
    unsafe extern "thiscall" fn create_world_habitat_from_fields(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.create_world_habitat_from_fields()
    }

    #[detour(CREATE_WORLD_HABITAT_1)]
    unsafe extern "thiscall" fn create_world_habitat(this: *const u32, map_x: u32, map_y: u32, entrance_x: i32, entrance_y: i32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.create_world_habitat(map_x, map_y, entrance_x, entrance_y)
    }

    #[detour(REMOVE_ALL_HABITATS)]
    unsafe extern "thiscall" fn remove_all_habitats(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.remove_all_habitats()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn remove_all_habitats_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { REMOVE_ALL_HABITATS_DETOUR.call(this) })
    }

    #[detour(CLEAR)]
    unsafe extern "thiscall" fn clear(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.clear()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn clear_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { CLEAR_DETOUR.call(this) })
    }

    #[detour(NAME_LOADED_HABITATS)]
    unsafe extern "thiscall" fn name_loaded_habitats(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.name_loaded_habitats()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn name_loaded_habitats_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { NAME_LOADED_HABITATS_DETOUR.call(this) })
    }

    #[detour(CLEAR_ALL_STAFF_HABITATS)]
    unsafe extern "stdcall" fn clear_all_staff_habitats() {
        ZTHabitatMgr::clear_all_staff_habitats()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn clear_all_staff_habitats_real() {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { CLEAR_ALL_STAFF_HABITATS_DETOUR.call() })
    }

    #[detour(GET_NEXT_NUM)]
    unsafe extern "thiscall" fn get_next_num(this: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.get_next_num()
    }

    /// Release-safe path back to real vanilla for the live comparison test - see
    /// [`get_tiles_copy_real`]'s own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_next_num_real(this: *const u32) -> u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_NEXT_NUM_DETOUR.call(this) })
    }

    /// Free `stdcall` helper in vanilla (`generated.rs` files it under `ZTHabitatMgr`); takes the show id
    /// and the caller's `list<uint>` object.
    #[detour(GET_GRANDSTANDS)]
    unsafe extern "stdcall" fn get_grandstands(show_id: u16, out_list: *const i32) {
        ZTHabitatMgr::get_grandstands(show_id, out_list as u32)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_grandstands_real(show_id: u16, out_list: u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_GRANDSTANDS_DETOUR.call(show_id, out_list as *const i32) })
    }

    #[detour(EMPTY_GRANDSTANDS)]
    unsafe extern "thiscall" fn empty_grandstands(this: *const u32, show_id: u16) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.empty_grandstands(show_id)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn empty_grandstands_real(this: *const u32, show_id: u16) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { EMPTY_GRANDSTANDS_DETOUR.call(this, show_id) })
    }

    #[detour(IS_SHOW_TANK)]
    unsafe extern "thiscall" fn is_show_tank(this: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.is_show_tank_dispatched() as u32
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn is_show_tank_real(this: *const u32) -> u32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { IS_SHOW_TANK_DETOUR.call(this) })
    }

    /// Returns the address of the embedded species vector (`this+0x60`) after the lazy recalculate.
    #[detour(GET_SPECIES_LIST)]
    unsafe extern "thiscall" fn get_species_list(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.species_list_address() as i32
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_species_list_real(this: *const u32) -> i32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_SPECIES_LIST_DETOUR.call(this) })
    }

    #[detour(GET_NUM_DIRT_TILES)]
    unsafe extern "thiscall" fn get_num_dirt_tiles(this: *const u32, keeper: *const u32) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getNumDirtTiles", &[this as u32, keeper as u32]) {
            return r as i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_num_dirt_tiles(keeper as u32)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_num_dirt_tiles_real(this: *const u32, keeper: *const u32) -> i32 {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_NUM_DIRT_TILES_DETOUR.call(this, keeper) })
    }

    #[detour(GET_NONEMPTY_NON_WORLD_HABITATS)]
    unsafe extern "thiscall" fn get_nonempty_non_world_habitats(this: *const u32, out_vector: *const std::ffi::c_void) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.get_nonempty_non_world_habitats(out_vector as u32)
    }

    /// Release-safe path back to real vanilla for the live comparison test - see
    /// [`get_tiles_copy_real`]'s own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_nonempty_non_world_habitats_real(this: *const u32, out_vector: u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_NONEMPTY_NON_WORLD_HABITATS_DETOUR.call(this, out_vector as *const std::ffi::c_void) })
    }

    /// Real vanilla is a free `stdcall` helper taking a `ZTHabitat*` directly, not a `ZTHabitatMgr`
    /// method - see `ZTHabitat::highlight`'s own doc comment. Null-checked here rather than inside
    /// `highlight` itself, matching real vanilla's own `if (param_1 != NULL)` guard at the call boundary.
    #[detour(HIGHLIGHT_HABITAT)]
    unsafe extern "stdcall" fn highlight_habitat(habitat: *const u32, hilite: bool) {
        if habitat.is_null() {
            return;
        }
        unsafe { ref_from_memory::<ZTHabitat>(habitat) }.highlight(hilite)
    }

    /// See [`highlight_habitat`]'s own doc comment - same free-function/null-guard shape, real vanilla's
    /// `ZTHabitatMgr::unhighlightHabitat`.
    #[detour(UNHIGHLIGHT_HABITAT)]
    unsafe extern "stdcall" fn unhighlight_habitat(habitat: *const u32) {
        if habitat.is_null() {
            return;
        }
        unsafe { ref_from_memory::<ZTHabitat>(habitat) }.unhighlight()
    }

    #[detour(ENTER_NEW_MONTH)]
    unsafe extern "thiscall" fn enter_new_month(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.enter_new_month()
    }

    #[detour(DECREMENT_HABITAT_NUM)]
    unsafe extern "thiscall" fn decrement_habitat_num(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.decrement_habitat_num()
    }

    /// Release-safe path back to real vanilla for the live comparison test - see
    /// [`get_tiles_copy_real`]'s own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn decrement_habitat_num_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { DECREMENT_HABITAT_NUM_DETOUR.call(this) })
    }

    /// Both known correctness bugs are fixed (see `ZTHabitat::move_gate_to`/`move_gate_to_inner`'s own
    /// doc comments). Enabled for manual/interactive live verification - moving a gate mutates real
    /// habitat/fence state with no known synthetic-safe candidate, so this has no automated live test.
    #[detour(MOVE_GATE_TO_1)]
    unsafe extern "thiscall" fn move_gate_to(this: *const u32, tile_ptr: *const u32, direction_raw: u32) -> bool {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.move_gate_to(tile_ptr as u32, direction_raw)
    }

    /// `ZTHabitatMgr::place_gate` is fully ported (see its own doc comment, resolving the plan's own
    /// longest-standing "corrupted, needs `.asm`-level work" blocker via a macOS decompile cross-check),
    /// but converts a fence into a gate and moves it, and briefly creates/destroys a live keeper unit -
    /// same "no synthetic-safe input" class as `move_gate_to`/`create_double_fence` above. Enabled for
    /// manual/interactive live verification, not covered by an automated live test.
    #[detour(PLACE_GATE)]
    unsafe extern "thiscall" fn place_gate(
        this: *const u32,
        habitat_ptr: *const u32,
        seed_tile_ptr: *const u32,
        resize_tile_ptr: *const u32,
        gate_hint_tile_ptr: *const u32,
    ) -> bool {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.place_gate(habitat_ptr as u32, seed_tile_ptr as u32, resize_tile_ptr as u32, gate_hint_tile_ptr as u32)
    }

    /// `ZTHabitatMgr::create_double_fence` is fully ported (see its own doc comment) but calls
    /// `ZTMapView::addUndoAction` directly, making it a live-UI function in its own right regardless of
    /// its caller ([`ZTHabitatMgr::snap_tank_walls_inward`]) - same "unsafe for automated testing" class
    /// as `nameHabitat`/`morphExhibit`. Enabled for manual/interactive live verification.
    #[detour(CREATE_DOUBLE_FENCE)]
    unsafe extern "stdcall" fn create_double_fence(fence_ptr: i32) -> *const i32 {
        ZTHabitatMgr::create_double_fence(fence_ptr as u32) as *const i32
    }

    /// `ZTHabitatMgr::snap_tank_walls_inward` is fully ported (see its own doc comment) but can swap real
    /// fence positions, spawn a double fence, and post a live map-editor undo action on its own -
    /// same "unsafe for automated testing" class as `create_double_fence`/`fence_placed`. Enabled for
    /// manual/interactive live verification, not covered by an automated live test.
    #[detour(SNAP_TANK_WALLS_INWARD)]
    unsafe extern "thiscall" fn snap_tank_walls_inward(this: *const u32, tank_ptr: *const std::ffi::c_void) -> bool {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.snap_tank_walls_inward(tank_ptr as u32);
        true
    }

    /// `ZTHabitatMgr::morph_exhibit` is fully ported (see its own doc comment) but creates a real undo
    /// action and destroys/recreates real habitat state on its main path - same "unsafe for automated
    /// testing" class as `move_gate_to`/`create_double_fence`/`place_gate` above. Enabled for
    /// manual/interactive live verification, not covered by an automated live test.
    #[detour(MORPH_EXHIBIT)]
    unsafe extern "thiscall" fn morph_exhibit(this: *const u32, habitat_ptr: *const u32, tile_2_ptr: *const u32, tile_3_ptr: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.morph_exhibit(habitat_ptr as u32, tile_2_ptr as u32, tile_3_ptr as u32)
    }

    /// `ZTHabitatMgr::check_exhibit_morph` is fully ported (see its own doc comment) - a pure boundary
    /// decision over [`ZTHabitatMgr::get_habitat_ptr`] results feeding [`ZTHabitatMgr::morph_exhibit`],
    /// which no-ops for every tank-consistent habitat, so the composed path is read-only over a settled
    /// zoo.
    #[detour(CHECK_EXHIBIT_MORPH)]
    unsafe extern "thiscall" fn check_exhibit_morph(this: *const u32, tile_ptr: *const u32, direction: u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.check_exhibit_morph(tile_ptr as u32, direction)
    }

    /// Release-safe path back to real vanilla for the live comparison test - see
    /// [`get_tiles_copy_real`]'s own doc comment for why `.original()` cannot be used here.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn check_exhibit_morph_real(this: *const u32, tile_ptr: *const u32, direction: u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { CHECK_EXHIBIT_MORPH_DETOUR.call(this, tile_ptr, direction) })
    }

    /// Real vanilla is a plain free `stdcall` helper (`generated.rs`'s own signature has no `this`) -
    /// see [`crate::zthabitatmgr::ZTHabitatMgr::replace_gate_with_fence`]'s own doc comment.
    #[detour(REPLACE_GATE_WITH_FENCE)]
    unsafe extern "stdcall" fn replace_gate_with_fence(fence: *const i32) -> bool {
        ZTHabitatMgr::replace_gate_with_fence(fence as u32)
    }

    #[detour(REPLACE_FENCE_WITH_GATE)]
    unsafe extern "thiscall" fn replace_fence_with_gate(this: *const u32, fence: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.replace_fence_with_gate(fence as u32) as u32
    }

    #[detour(REPLACE_GATE)]
    unsafe extern "thiscall" fn replace_gate(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.replace_gate()
    }

    #[detour(HABITAT_TILE_CHANGED)]
    unsafe extern "thiscall" fn habitat_tile_changed(this: *const u32, tile: i32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.habitat_tile_changed(tile as u32)
    }

    #[detour(TERRAIN_TILE_CHANGED)]
    unsafe extern "thiscall" fn terrain_tile_changed(this: *const u32, tile: i32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.terrain_tile_changed(tile as u32)
    }

    #[detour(SCENERY_ENTITY_CHANGE)]
    unsafe extern "thiscall" fn scenery_entity_change(this: *const u32, tile: i32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.scenery_entity_change(tile as u32)
    }

    #[detour(ENTITY_ABOUT_TO_BE_PLACED)]
    unsafe extern "thiscall" fn entity_about_to_be_placed(this: *const u32, entity: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.entity_about_to_be_placed(entity as u32)
    }

    #[detour(ENTITY_PLACED)]
    unsafe extern "thiscall" fn entity_placed(this: *const u32, entity: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.entity_placed(entity as u32)
    }

    #[detour(ENTITY_ABOUT_TO_BE_REMOVED)]
    unsafe extern "thiscall" fn entity_about_to_be_removed(this: *const u32, entity: i32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.entity_about_to_be_removed(entity as u32)
    }

    #[detour(ENTITY_REMOVED)]
    unsafe extern "thiscall" fn entity_removed(this: *const u32, tile: *const u32, entity_type: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.entity_removed(tile as u32, entity_type as u32)
    }

    /// Real vanilla is a plain free `stdcall` helper (`generated.rs`'s own signature has no `this`) -
    /// see [`crate::zthabitatmgr::ZTHabitatMgr::before_entity_change`]'s own doc comment.
    #[detour(BEFORE_ENTITY_CHANGE)]
    unsafe extern "stdcall" fn before_entity_change(habitat_ptr: *const i32) {
        ZTHabitatMgr::before_entity_change(habitat_ptr as u32)
    }

    /// `stdcall` with `RET 0x14` (`.asm`-confirmed); the tile argument is never read.
    #[detour(AFTER_ENTITY_CHANGE)]
    unsafe extern "stdcall" fn after_entity_change(habitat_ptr: *const u32, entity_type: *const u32, _tile: *const u32, removal: bool, neighbor_pass: u8) {
        ZTHabitatMgr::after_entity_change(habitat_ptr as u32, entity_type as u32, removal, neighbor_pass != 0)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn after_entity_change_real(habitat_ptr: *const u32, entity_type: *const u32, removal: bool, neighbor_pass: u8) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { AFTER_ENTITY_CHANGE_DETOUR.call(habitat_ptr, entity_type, std::ptr::null(), removal, neighbor_pass) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn before_entity_change_real(habitat_ptr: *const i32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { BEFORE_ENTITY_CHANGE_DETOUR.call(habitat_ptr) })
    }

    #[detour(TERRAIN_ABOUT_TO_BE_CHANGED)]
    unsafe extern "thiscall" fn terrain_about_to_be_changed(this: *const u32, x: i32, y: i32, size: i32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.terrain_about_to_be_changed(x, y, size)
    }

    /// `generated.rs`'s own `TERRAIN_CHANGED` entry now correctly reflects real vanilla's own `RET 0xc` -
    /// `doDepthSuitability`'s own `.asm` pushes the identical `(x, y, size)` triple it just passed to
    /// `terrainAboutToBeChanged` moments earlier. None of the three are read anywhere in `terrainChanged`'s
    /// own decompiled body once the corrected prototype is applied (Ghidra confirms they're genuinely
    /// dead - popped for stack balance, never used) - [`ZTHabitatMgr::terrain_changed`] itself takes none,
    /// so they're accepted here and discarded, matching real vanilla's own behavior exactly rather than
    /// guessing at a use for them.
    #[detour(TERRAIN_CHANGED)]
    unsafe extern "thiscall" fn terrain_changed(this: *const u32, _x: i32, _y: i32, _size: i32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.terrain_changed()
    }

    #[detour(HILITE_AMPHIBIOUS_NEIGHBORS)]
    unsafe extern "thiscall" fn hilite_amphibious_neighbors(this: *const u32, hilite: i8) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.hilite_amphibious_neighbors(hilite != 0)
    }

    #[detour(HILITE_SHOW_NEIGHBORS)]
    unsafe extern "thiscall" fn hilite_show_neighbors(this: *const u32, hilite: i8) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.hilite_show_neighbors(hilite != 0)
    }

    #[detour(CHECK_AMPHIBIOUS_NEIGHBOR)]
    unsafe extern "thiscall" fn check_amphibious_neighbor(this: *const u32, habitat_a: *const u32, tile_a: *const u32, tile_b: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.check_amphibious_neighbor(habitat_a as u32, tile_a as u32, tile_b as u32) as u32
    }

    #[detour(UPDATE_AMPHIBIOUS_NEIGHBORS_1)]
    unsafe extern "thiscall" fn update_amphibious_neighbors_1(this: *const u32, habitat: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.update_amphibious_neighbors(habitat as u32)
    }

    #[detour(UPDATE_AMPHIBIOUS_NEIGHBORS_0)]
    unsafe extern "thiscall" fn update_amphibious_neighbors_0(this: *const u32, tile: i32, direction: u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.update_amphibious_neighbors_from_tile(tile as u32, direction)
    }

    #[detour(CHECK_SHOW_NEIGHBOR)]
    unsafe extern "thiscall" fn check_show_neighbor(this: *const u32, habitat_a: *const u32, tile_a: *const u32, tile_b: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.check_show_neighbor(habitat_a as u32, tile_a as u32, tile_b as u32) as u32
    }

    #[detour(UPDATE_SHOW_NEIGHBORS_1)]
    unsafe extern "thiscall" fn update_show_neighbors_1(this: *const u32, habitat: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.update_show_neighbors(habitat as u32)
    }

    #[detour(UPDATE_SHOW_NEIGHBORS_0)]
    unsafe extern "thiscall" fn update_show_neighbors_0(this: *const u32, tile: i32, direction: u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.update_show_neighbors_from_tile(tile as u32, direction)
    }

    #[detour(DO_SHOW_CHECK)]
    unsafe extern "thiscall" fn do_show_check(this: *const u32, habitat: *const i32, remove_illegal: i8) -> bool {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.do_show_check(habitat as u32, remove_illegal != 0)
    }

    #[detour(CAN_SEE_SHOW_FROM_BUILDING)]
    unsafe extern "thiscall" fn can_see_show_from_building(this: *const u32, building: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.can_see_show_from_building(building as u32)
    }

    #[detour(HABITAT_SEEN_FROM_BUILDING)]
    unsafe extern "thiscall" fn habitat_seen_from_building(this: *const u32, building: i32) -> *const i32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.habitat_seen_from_building(building as u32) as *const i32
    }

    #[detour(CAN_FIND_PATH)]
    unsafe extern "thiscall" fn can_find_path(this: *const u32, tile_a: *const u32, tile_b: *const u32) -> bool {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.can_find_path(tile_a as u32, tile_b as u32)
    }

    #[detour(CLEAR_PATHFINDING)]
    unsafe extern "thiscall" fn clear_pathfinding(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.clear_pathfinding()
    }

    /// Real vanilla is a plain free `stdcall` helper (no `this`) - see
    /// [`ZTHabitatMgr::clear_staff_habitat`]'s own doc comment.
    #[detour(CLEAR_STAFF_HABITAT)]
    unsafe extern "stdcall" fn clear_staff_habitat(habitat: *const u32) {
        ZTHabitatMgr::clear_staff_habitat(habitat as u32)
    }

    #[detour(GET_TANK)]
    unsafe extern "thiscall" fn get_tank(this: *const u32, tile: *const u32) -> *const i32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.get_tank(tile as u32) as *const i32
    }

    #[detour(REMOVE_HABITAT_0)]
    unsafe extern "thiscall" fn remove_habitat(this: *const u32, habitat: *const i32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.remove_habitat(habitat as u32)
    }

    #[detour(MERGE_TANKS)]
    unsafe extern "thiscall" fn merge_tanks(this: *const u32, survivor: *const u32, absorbed: *const u32, resize_tile: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.merge_tanks(survivor as u32, absorbed as u32, resize_tile as u32)
    }

    #[detour(SPLIT_TANK)]
    unsafe extern "thiscall" fn split_tank(this: *const u32, tank: *const i32, tile_a: *const u32, tile_b: *const u32, hint_tile: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.split_tank(tank as u32, tile_a as u32, tile_b as u32, hint_tile as u32) as u32
    }

    #[detour(SPLIT_TANK_INTO_LAND)]
    unsafe extern "thiscall" fn split_tank_into_land(this: *const u32, tank: *const u32, tile_a: *const u32, tile_b: *const u32, hint_tile: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.split_tank_into_land(tank as u32, tile_a as u32, tile_b as u32, hint_tile as u32) as u32
    }

    #[detour(GET_MERGE_TANK_WALLS)]
    unsafe extern "thiscall" fn get_merge_tank_walls(this: *const u32, tank: *const u32, other: *const u32, out_vector: *const std::ffi::c_void) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.get_merge_tank_walls(tank as u32, other as u32, out_vector as u32)
    }

    #[detour(ZTHABITAT_GET_OUTERMOST_TANK)]
    unsafe extern "thiscall" fn get_outermost_tank(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_outermost_tank() as *const u32
    }

    #[detour(GET_OUTERMOST_TANK)]
    unsafe extern "thiscall" fn zthabitatmgr_get_outermost_tank(this: *const u32, habitat: *const u32) -> *const u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("mgrGetOutermostTank", &[this as u32, habitat as u32]) {
            return r as *const u32;
        }
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.get_outermost_tank(habitat as u32) as *const u32
    }

    #[detour(ZTHABITAT_GET_NEEDY_NESTED_TANK)]
    unsafe extern "thiscall" fn get_needy_nested_tank(this: *const u32, keeper: *const u32) -> *const i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("getNeedyNestedTank", &[this as u32, keeper as u32]) {
            return r as *const i32;
        }
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_needy_nested_tank(keeper as u32) as *const i32
    }

    #[detour(GET_NEEDY_NESTED_TANK)]
    unsafe extern "thiscall" fn zthabitatmgr_get_needy_nested_tank(this: *const u32, habitat: *const std::ffi::c_void, keeper: *const i32) -> *const u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("mgrGetNeedyNestedTank", &[this as u32, habitat as u32, keeper as u32]) {
            return r as *const u32;
        }
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.get_needy_nested_tank(habitat as u32, keeper as u32) as *const u32
    }

    #[detour(LEADS_TO)]
    unsafe extern "thiscall" fn leads_to(this: *const u32, habitat_a: *const u32, habitat_b: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.leads_to(habitat_a as u32, habitat_b as u32) as u32
    }

    /// Real vanilla is a plain free `stdcall` helper (no `this`) - see
    /// [`ZTHabitatMgr::break_amphibious_connection`]'s own doc comment.
    #[detour(BREAK_AMPHIBIOUS_CONNECTION)]
    unsafe extern "stdcall" fn break_amphibious_connection(tile_a: *const u32, tile_b: i32) {
        ZTHabitatMgr::break_amphibious_connection(tile_a as u32, tile_b as u32)
    }

    #[detour(FENCE_REPLACED)]
    unsafe extern "thiscall" fn fence_replaced(this: *const u32, tile: *const u32, direction: u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.fence_replaced(tile as u32, direction)
    }

    /// `ZTHabitatMgr::fence_placed` is fully ported (see its own doc comment), but on its main path
    /// mutates real habitat/fence state and can destroy/recreate a habitat - same "no synthetic-safe
    /// input" class as `place_gate`/`create_habitat` above. Enabled for manual/interactive live
    /// verification, not covered by an automated live test.
    #[detour(FENCE_PLACED)]
    unsafe extern "thiscall" fn fence_placed(this: *const u32, tile: *const u32, direction: u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.fence_placed(tile as u32, direction)
    }

    /// `ZTHabitatMgr::fence_removed` is fully ported (see its own doc comment), but on its main path
    /// mutates real habitat/fence state and can destroy/merge habitats - same "no synthetic-safe input"
    /// class as `fence_placed`/`place_gate`/`create_habitat` above. Enabled for manual/interactive live
    /// verification, not covered by an automated live test. `direction` is declared `*const i32` in
    /// `generated.rs` (a real vanilla ABI wart - the C++ source passes `EDirection` through a parameter
    /// slot OOAnalyzer typed as a pointer; ABI-identical to a plain `u32`, cast at this call site).
    #[detour(FENCE_REMOVED)]
    unsafe extern "thiscall" fn fence_removed(this: *const u32, tile: *const u32, direction: *const i32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.fence_removed(tile as u32, direction as u32)
    }

    /// Real vanilla is a plain free `stdcall` helper (no `this`) - see
    /// [`ZTHabitatMgr::check_enter_habitat`]'s own doc comment.
    #[detour(CHECK_ENTER_HABITAT)]
    unsafe extern "stdcall" fn check_enter_habitat(habitat: *const u32, unit: *const u32) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(r) = super::intercept::habitat_call("checkEnterHabitat", &[habitat as u32, unit as u32]) {
            return r;
        }
        ZTHabitatMgr::check_enter_habitat(habitat as u32, unit as u32)
    }

    #[detour(RECALCULATE_DETERIORATION)]
    unsafe extern "thiscall" fn recalculate_deterioration(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.recalculate_deterioration()
    }

    #[detour(ADD_SPECIES)]
    unsafe extern "thiscall" fn add_species(this: *const u32, species_key: u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_species(species_key)
    }

    #[detour(REVISE_SPECIES_LIST)]
    unsafe extern "thiscall" fn revise_species_list(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.revise_species_list()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn add_species_real(this: *const u32, species_key: u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ADD_SPECIES_DETOUR.call(this, species_key) })
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn revise_species_list_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { REVISE_SPECIES_LIST_DETOUR.call(this) })
    }

    #[detour(GET_UNDESIRABLE_SCENERY)]
    unsafe extern "thiscall" fn get_undesirable_scenery(this: *const u32, animal: *const u32, out_vector: *const i32, flag: i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_undesirable_scenery(animal as u32, out_vector as u32, flag as u8 != 0)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn get_undesirable_scenery_real(this: *const u32, animal: *const u32, out_vector: *const i32, flag: i32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { GET_UNDESIRABLE_SCENERY_DETOUR.call(this, animal, out_vector, flag) })
    }

    /// The fifth argument is vanilla's `ph_AdditionalConditionValues` block: `+0` the owned-tile total
    /// (the percentage denominator's base), `+4`/`+5` the extra low/critical condition bytes.
    #[detour(SET_ANIMAL_CONDITIONS)]
    unsafe extern "thiscall" fn set_animal_conditions(this: *const u32, animal: *const u32, record: *const u32, histogram: *const i32, extra: *const u32) {
        let extra = extra as u32;
        let owned_tile_total: i32 = crate::util::get_from_memory(extra);
        let extra_low_bit = crate::util::get_from_memory::<u8>(extra + 4) != 0;
        let extra_critical_bit = crate::util::get_from_memory::<u8>(extra + 5) != 0;
        unsafe { ref_from_memory::<ZTHabitat>(this) }.set_animal_conditions(
            animal as u32,
            record as u32,
            histogram as u32,
            owned_tile_total,
            extra_low_bit,
            extra_critical_bit,
        )
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn set_animal_conditions_real(this: *const u32, animal: *const u32, record: *const u32, histogram: *const i32, extra: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { SET_ANIMAL_CONDITIONS_DETOUR.call(this, animal, record, histogram, extra) })
    }

    #[detour(CHECK_ESCAPABILITY)]
    unsafe extern "thiscall" fn check_escapability(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.check_escapability()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn check_escapability_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { CHECK_ESCAPABILITY_DETOUR.call(this) })
    }

    #[detour(NAME_HABITAT)]
    unsafe extern "thiscall" fn name_habitat(this: *const u32, habitat: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.name_habitat(habitat as u32)
    }

    #[detour(GET_HABITAT_NAME)]
    unsafe extern "thiscall" fn get_habitat_name(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.get_habitat_name() as i32
    }

    #[detour(ZTHABITAT_SET_NAME)]
    unsafe extern "thiscall" fn set_name(this: *const u32, name: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.set_name(name as u32)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn set_name_real(this: *const u32, name: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ZTHABITAT_SET_NAME_DETOUR.call(this, name) })
    }

    #[detour(ADD_FOUND_SPECIES)]
    unsafe extern "thiscall" fn add_found_species(this: *const u32, found_vec: *const i32, count: *const i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_found_species(found_vec as u32, count as u32)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn add_found_species_real(this: *const u32, found_vec: *const i32, count: *const i32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ADD_FOUND_SPECIES_DETOUR.call(this, found_vec, count) })
    }

    #[detour(ZTHABITATMGR_RECALCULATE_CHARACTERISTICS)]
    unsafe extern "thiscall" fn zthabitatmgr_recalculate_characteristics(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.recalculate_characteristics()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn zthabitatmgr_recalculate_characteristics_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { ZTHABITATMGR_RECALCULATE_CHARACTERISTICS_DETOUR.call(this) })
    }

    #[detour(FILL_ZOO_EXTERIOR)]
    unsafe extern "thiscall" fn fill_zoo_exterior(this: *const u32, tile: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.fill_zoo_exterior(tile as u32)
    }

    #[detour(MARK_ZOO_EXTERIOR)]
    unsafe extern "thiscall" fn mark_zoo_exterior(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.mark_zoo_exterior()
    }

    #[detour(ZTHABITATMGR_UPDATE)]
    unsafe extern "thiscall" fn zthabitatmgr_update(this: *const u32, elapsed: u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.update(elapsed)
    }

    #[detour(CAN_SEE_HABITAT_FROM_BUILDING)]
    unsafe extern "cdecl" fn can_see_habitat_from_building(habitat_ptr: u32, building_ptr: i32) -> u32 {
        unsafe { ZTHabitatMgr::can_see_habitat_from_building(habitat_ptr, building_ptr as u32) }
    }

    #[detour(CREATE_EDGE_PAIRS)]
    unsafe extern "thiscall" fn create_edge_pairs(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.create_edge_pairs()
    }

    /// Release-safe path back to real vanilla for the live comparison test, same as
    /// [`get_tiles_copy_real`].
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn create_edge_pairs_real(this: *const u32) {
        crate::zthabitat::neighbour_store::with_real_neighbour_state(|| unsafe { CREATE_EDGE_PAIRS_DETOUR.call(this) })
    }

    #[detour(RECALCULATE_VIEWING_AREAS)]
    unsafe extern "thiscall" fn recalculate_viewing_areas(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.recalculate_viewing_areas()
    }

    #[detour(ADD_VIEWING_AREA)]
    unsafe extern "thiscall" fn add_viewing_area(this: *const u32, va_ptr: u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.add_viewing_area(va_ptr)
    }

    #[detour(REMOVE_VIEWING_AREA)]
    unsafe extern "thiscall" fn remove_viewing_area(this: *const u32, va_ptr: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.remove_viewing_area(va_ptr as u32)
    }

    #[detour(REMOVE_FROM_ALL_VAS)]
    unsafe extern "thiscall" fn remove_from_all_vas(this: *const u32, tile_ptr: i32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.remove_from_all_vas(tile_ptr as u32)
    }

    #[detour(RECREATE_OAS)]
    unsafe extern "thiscall" fn recreate_oas(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.recreate_oas()
    }

    #[detour(ZTHABITAT_PATH_PLACED)]
    unsafe extern "thiscall" fn zthabitat_path_placed(this: *const u32, tile_ptr: *const std::ffi::c_void) {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.path_placed(tile_ptr as u32)
    }

    #[detour(ZTHABITATMGR_PATH_PLACED)]
    unsafe extern "thiscall" fn zthabitatmgr_path_placed(this: *const u32, tile_ptr: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.path_placed(tile_ptr as u32)
    }

    #[detour(ZTHABITATMGR_PATH_REMOVED)]
    unsafe extern "thiscall" fn zthabitatmgr_path_removed(this: *const u32, tile_ptr: i32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.path_removed(tile_ptr as u32)
    }

    #[detour(MOVE_GATE_TO_0)]
    unsafe extern "thiscall" fn move_gate_to_0(this: *const u32, fence_ptr: *const u32) -> bool {
        unsafe { ref_from_memory::<ZTHabitat>(this) }.move_gate_to_fence(fence_ptr as u32)
    }

    #[detour(UPDATE_GATES)]
    unsafe extern "thiscall" fn update_gates(this: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.update_gates()
    }

    #[detour(FORMAT_HABITAT_MESSAGE)]
    unsafe extern "stdcall" fn format_habitat_message(out_vec: *const u32, string_id: u32, habitat_ptr: i32) -> *const u32 {
        ZTHabitatMgr::format_habitat_message(out_vec as *mut u32, string_id, habitat_ptr as u32) as *const u32
    }

    #[detour(FIND_BEST_PLACE_FOR_GATE)]
    unsafe extern "thiscall" fn find_best_place_for_gate(this: *const u32, habitat_ptr: *const u32) -> u32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.find_best_place_for_gate(habitat_ptr as u32) as u32
    }

    #[detour(FIND_BETTER_GATES_FOR_NEIGHBORS)]
    unsafe extern "thiscall" fn find_better_gates_for_neighbors(this: *const u32, tank_ptr: *const u32) {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.find_better_gates_for_neighbors(tank_ptr as u32)
    }

    #[detour(CHECK_GATE)]
    unsafe extern "thiscall" fn check_gate(
        this: *const u32,
        tile_a: *const u32,
        tile_b: *const u32,
        keeper: *const u32,
        out_cost: *const i32,
        flag: bool,
    ) -> i32 {
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.check_gate(
            tile_a as u32,
            tile_b as u32,
            keeper as u32,
            out_cost as *mut i32,
            flag,
        )
    }

    #[detour(GET_NEXT_FENCE_PAIR)]
    unsafe extern "thiscall" fn get_next_fence_pair(
        this: *const u32,
        habitat_ptr: *const u32,
        cand_a: u32,
        cand_b: u32,
        check_in_zoo: bool,
    ) -> u32 {
        let cand_a_ref = unsafe { &mut *(cand_a as *mut u32) };
        let cand_b_ref = unsafe { &mut *(cand_b as *mut u32) };
        unsafe { ref_from_memory::<ZTHabitatMgr>(this) }.get_next_fence_pair(
            habitat_ptr as u32,
            cand_a_ref,
            cand_b_ref,
            check_in_zoo,
        ) as u32
    }
}



pub fn register_lua_commands() {
    // get_zthabitatmgr() - no args
    lua_fn!("get_zthabitatmgr", "Returns ZTHabitatMgr debug info", "get_zthabitatmgr()", || {
        match command_get_zt_habitat_mgr(vec![]) {
            Ok(result) => Ok((Some(result), None::<String>)),
            Err(e) => Ok((None::<String>, Some(e.to_string()))),
        }
    });

    // list_exhibits() - no args
    lua_fn!("list_exhibits", "Lists all zoo exhibits/habitats", "list_exhibits()", || {
        match command_get_zt_habitats(vec![]) {
            Ok(result) => Ok((Some(result), None::<String>)),
            Err(e) => Ok((None::<String>, Some(e.to_string()))),
        }
    });
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod intercept {
    use std::sync::Mutex;

    /// `(habitat, ref_tile) -> Some(water_tile_ptr)`.
    pub(crate) static GET_NEAREST_CLEAR_WATER_TILE: Mutex<Option<fn(u32, u32) -> Option<u32>>> = Mutex::new(None);
    pub(crate) static GET_GATE_TILE_IN: Mutex<Option<fn(u32) -> Option<u32>>> = Mutex::new(None);
    pub(crate) static GET_GATE_TILE_OUT: Mutex<Option<fn(u32) -> Option<u32>>> = Mutex::new(None);
    pub(crate) static GET_GATE_TILE_PASS_IN: Mutex<Option<fn(u32, u32) -> Option<u32>>> = Mutex::new(None);
    pub(crate) static IS_SHOW_STOPPED: Mutex<Option<fn(u32) -> Option<bool>>> = Mutex::new(None);
    pub(crate) static GET_RANDOM_VIEWING_AREA: Mutex<Option<fn(u32, bool) -> Option<u32>>> = Mutex::new(None);
    pub(crate) static ADD_SHOW_UNIT: Mutex<Option<fn(u32, u32) -> Option<u32>>> = Mutex::new(None);
    pub(crate) static GET_PLATFORM_POS: Mutex<Option<fn(u32) -> Option<[i32; 3]>>> = Mutex::new(None);
    pub(crate) static IS_SHOW_NEIGHBOR: Mutex<Option<fn(u32, u32) -> Option<bool>>> = Mutex::new(None);
    pub(crate) static GET_SHOW_PORTAL: Mutex<Option<fn(u32, u32) -> Option<u32>>> = Mutex::new(None);
    /// `(entry, args) -> Some(result)` scripts the answer of a `ZTHabitat`/`ZTHabitatMgr` entry point in the keeper goal tests,
    /// whichever way it is reached (vanilla's own call or Rust). `entry` is the vanilla method name (`mgr`-prefixed for
    /// `ZTHabitatMgr`'s), `args` are `this` then the arguments as `u32`s. Entries that return nothing treat `Some(_)` as handled.
    pub(crate) static HABITAT_CALL: Mutex<Option<fn(&str, &[u32]) -> Option<u32>>> = Mutex::new(None);

    pub(in crate::zthabitat) fn habitat_call(entry: &str, args: &[u32]) -> Option<u32> {
        let hook = *HABITAT_CALL.lock().unwrap();
        hook.and_then(|hook| hook(entry, args))
    }

    pub(super) fn get_nearest_clear_water_tile(habitat: u32, ref_tile: u32) -> Option<u32> {
        let hook = *GET_NEAREST_CLEAR_WATER_TILE.lock().unwrap();
        hook.and_then(|hook| hook(habitat, ref_tile))
    }

    pub(super) fn get_gate_tile_in(habitat: u32) -> Option<u32> {
        let hook = *GET_GATE_TILE_IN.lock().unwrap();
        hook.and_then(|hook| hook(habitat))
    }

    pub(super) fn get_gate_tile_out(habitat: u32) -> Option<u32> {
        let hook = *GET_GATE_TILE_OUT.lock().unwrap();
        hook.and_then(|hook| hook(habitat))
    }

    pub(super) fn get_gate_tile_pass_in(habitat: u32, unit: u32) -> Option<u32> {
        let hook = *GET_GATE_TILE_PASS_IN.lock().unwrap();
        hook.and_then(|hook| hook(habitat, unit))
    }

    pub(super) fn is_show_stopped(habitat: u32) -> Option<bool> {
        let hook = *IS_SHOW_STOPPED.lock().unwrap();
        hook.and_then(|hook| hook(habitat))
    }

    pub(super) fn get_random_viewing_area(habitat: u32, only_with_guests: bool) -> Option<u32> {
        let hook = *GET_RANDOM_VIEWING_AREA.lock().unwrap();
        hook.and_then(|hook| hook(habitat, only_with_guests))
    }

    pub(super) fn add_show_unit(habitat: u32, unit: u32) -> Option<u32> {
        let hook = *ADD_SHOW_UNIT.lock().unwrap();
        hook.and_then(|hook| hook(habitat, unit))
    }

    pub(in crate::zthabitat) fn get_platform_pos(habitat: u32) -> Option<[i32; 3]> {
        let hook = *GET_PLATFORM_POS.lock().unwrap();
        hook.and_then(|hook| hook(habitat))
    }

    pub(super) fn is_show_neighbor(habitat: u32, neighbor: u32) -> Option<bool> {
        let hook = *IS_SHOW_NEIGHBOR.lock().unwrap();
        hook.and_then(|hook| hook(habitat, neighbor))
    }

    pub(super) fn get_show_portal(habitat: u32, other: u32) -> Option<u32> {
        let hook = *GET_SHOW_PORTAL.lock().unwrap();
        hook.and_then(|hook| hook(habitat, other))
    }
}

/// Size `CreateZTHabitatMgr` (`0x464925`) passes to `operator_new`; the only `operator_new(0x70)` site in the decompile corpus.
const HABITAT_MGR_BYTES: usize = 0x70;

/// Every manager the Rust `create` detour built; the destructor wrapper frees only these through `Box`.
pub(crate) static HABITAT_MGR_ALLOCATIONS: crate::alloc_registry::AllocRegistry = crate::alloc_registry::AllocRegistry::new("ZTHabitatMgr");

/// `ZTHabitatMgr`'s and `BFMgr`'s vtables as RVAs from the `zoo.exe` base.
const HABITAT_MGR_VTABLE_RVA: u32 = 0x0023_55c8;
const BFMGR_VTABLE_RVA: u32 = 0x0023_55c0;
/// The embedded `SNDSound`.
const MGR_SOUND: u32 = 0x5c;
/// The `{begin, end, capacity_end}` vector of cell vectors.
const MGR_CELL_COLUMNS: u32 = 0x28;
/// A vector of four-byte elements.
const MGR_WORDS: u32 = 0x1c;
const VECTOR_SIZE: u32 = 0xc;
/// The size of one element of a cell vector.
const CELL_SIZE: u32 = 0x28;

/// Frees the buffer of the vector at `vector`, sized as vanilla sizes it: its whole capacity in whole elements.
fn free_vector(vector: u32, element_size: u32) {
    let begin: u32 = get_from_memory(vector);
    let capacity = get_from_memory::<u32>(vector + 8).wrapping_sub(begin);
    crate::vanilla_pool::free(begin, capacity / element_size * element_size);
}

/// `ZTHabitatMgr::~ZTHabitatMgr` (`0x0050363d`): removes every habitat, destroys the embedded sound, frees the cell
/// vectors and the two arrays, and leaves `BFMgr`'s vtable. The object's own memory is the caller's.
///
/// # Safety
/// `this` is a constructed habitat manager that nothing uses afterwards.
pub(crate) unsafe fn destruct_manager(this: u32) {
    let base = get_module_base("zoo.exe") as u32;
    save_to_memory(this, base + HABITAT_MGR_VTABLE_RVA);
    unsafe { ref_from_memory::<ZTHabitatMgr>(this as *const u32) }.remove_all_habitats();
    crate::sound::sndsound::destruct(this + MGR_SOUND, 0);
    let (begin, end): (u32, u32) = (get_from_memory(this + MGR_CELL_COLUMNS), get_from_memory(this + MGR_CELL_COLUMNS + 4));
    for column in (begin..end).step_by(VECTOR_SIZE as usize) {
        free_vector(column, CELL_SIZE);
    }
    free_vector(this + MGR_CELL_COLUMNS, VECTOR_SIZE);
    free_vector(this + MGR_WORDS, 4);
    save_to_memory(this, base + BFMGR_VTABLE_RVA);
}

/// Moves `ZTHabitatMgr`'s allocation onto `Box`. `CreateZTHabitatMgr` builds a zeroed `0x70`-byte block and constructs
/// the manager in it ([`lifecycle::construct_manager`]). The destructor body (`0x50363d`, [`destruct_manager`]) frees
/// the `PoolAlloc`-allocated arrays at `+0x1c`/`+0x28` and tears down the sound, none of which Rust owns. The scalar
/// deleting wrapper (`0x503712`, vtable slot 0) runs that body for a registered manager and then frees the shell through
/// `Box`.
/// An unregistered pointer goes to the vanilla wrapper through `<NAME>_DETOUR.call`.
mod habitat_mgr_allocator_detours {
    use openzt_detour::generated::{
        standalone::CREATE_ZTHABITAT_MGR,
        zthabitatmgr::{DESTRUCTOR_0, DESTRUCTOR_1},
    };
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use super::{destruct_manager, lifecycle::construct_manager, HABITAT_MGR_ALLOCATIONS, HABITAT_MGR_BYTES};
    use openzt_detour::generated::standalone::OPERATOR_DELETE;

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(CREATE_ZTHABITAT_MGR)]
        unsafe extern "stdcall" fn create_zt_habitat_mgr() -> *const u32 {
            let this = Box::into_raw(Box::new([0u32; HABITAT_MGR_BYTES / 4])) as *const u32;
            construct_manager(this as u32);
            HABITAT_MGR_ALLOCATIONS.register(this);
            this
        }

        #[detour(DESTRUCTOR_0)]
        unsafe extern "thiscall" fn destructor(this: *const u32) -> *const u32 {
            unsafe { destruct_manager(this as u32) };
            this
        }

        /// The scalar deleting wrapper (`0x503712`); the generator labels it `DESTRUCTOR_1`.
        #[detour(DESTRUCTOR_1)]
        unsafe extern "thiscall" fn scalar_deleting_destructor(this: *const u32, delete_flag: u8) -> *const u32 {
            unsafe { destruct_manager(this as u32) };
            if delete_flag & 1 != 0 {
                if HABITAT_MGR_ALLOCATIONS.release(this) {
                    drop(unsafe { Box::from_raw(this as *mut [u32; HABITAT_MGR_BYTES / 4]) });
                } else {
                    unsafe { OPERATOR_DELETE.original()(this as u32) };
                }
            }
            this
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise zthabitatmgr allocator detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn allocator_detour_status() -> Vec<(&'static str, bool)> {
    habitat_mgr_allocator_detours::status()
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn lifecycle_detour_status() -> Vec<(&'static str, bool)> {
    lifecycle::detour_status()
}

pub fn init() {
    register_lua_commands();

    if let Err(e) = unsafe { hooks_zthabitatmgr::init_detours() } {
        error!("Error initialising zthabitatmgr detours: {}", e);
    }
    habitat_mgr_allocator_detours::init();
    lifecycle::init();
}
