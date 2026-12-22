//! The goal paths that change the world, run for real on both sides.
//!
//! The per-class goal tests replace money, habitat and entity calls with fakes. Here each path runs as the game runs it,
//! once with every goal detour off and once with the ports, through [`super::world_effects::measure`]: what changed in the
//! world is compared, then undone and checked.
//!
//! A case a save cannot reach is named in the log as not exercised.

use std::io::Write;

use openzt_detour::{
    generated::{
        bfentity::GET_TILE,
        standalone::OPERATOR_NEW,
        ztgamemgr::GET_DATE,
        ztgoalbagdoo, ztgoalcaptureanimal, ztgoalcleaningdirt, ztgoalcleaningtank, ztgoalemptytrash, ztgoalfixfilter,
        ztgoalgawk, ztgoalgotoshow, ztgoalhealinganimal, ztgoalladderbaseinside, ztgoalladderbaseoutside,
        ztgoalladderdowninside, ztgoalladderdownoutside, ztgoalladderupinside, ztgoalladderupoutside, ztgoalleave,
        ztgoalputtingfood, ztgoalretrieveanimal, ztgoalreturnfromshow, ztgoalsweeptrash, ztgoaltranqanimal,
        ztgoalwaterdrown,
        ztanimal::DO_REPRODUCE_CHECK,
        zthabitat::{GET_GATE_TILE_IN, GET_GATE_TILE_OUT, IS_SHOW_NEIGHBOR},
        zttankexhibit::{DRAIN, SET_SALINITY, UPDATE as TANK_UPDATE},
        ztworldmgr::CREATE_SCENERY,
    },
    FunctionDef,
};
use windows::Win32::Foundation::FILETIME;

use super::{
    real_unit::{build_kind, live_type_of_kind, Kind},
    world_effects::{measure, remove, spawn, tile_centre, After, Effect, Fixture, Region},
    ztgoal_engine::{casts_to, put_on_tile, with_poisoned_engine, World},
};
use crate::{
    bfgoal::UNIT_COG_GOAL_OFFSET,
    detour_toggles,
    globals::{get_module_base, globals},
    pool_vec::PoolVec,
    reimplementation_tests::{alloc_poison, battery::detour_zoo_main::run_load_live_zoo, harness::finish_test},
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method, ZTString},
    vanilla_string::VanillaString,
    zthabitat::habitat::ZTHabitat,
    zttankfilter::TANK_FILTER_TYPE_TAG_RVA,
};

type GoalCtor = FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32>;
type GoalMethod = FunctionDef<unsafe extern "thiscall" fn(*const u32)>;
type GoalInit = FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool>;

const GOAL_BYTES: u32 = 0x20;

const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const UNIT_GOAL_TILE: u32 = 0x234;

const COG_GOAL_ID: u32 = 0x14;
const COG_SUB_GOAL_ID: u32 = 0x18;
const COG_SUB_TARGET_ID: u32 = 0x20;
const COG_SUB_TARGET_TILE: u32 = 0x28;
const COG_SUB_TARGET_POS: u32 = 0x38;

const TILE_SLOTS: [u32; 4] = [0x4, 0x8, 0xc, 0x10];
const TILE_CENTRE_SLOT: u32 = 0x10;
const TILE_WATER: u32 = 0x83;

const HABITAT_WATER_LEVEL: u32 = 0x188;
const TANK_PURITY: u32 = 0x1a8;

const BUILDING_TAG_RVA: u32 = 0x0023_8680;
const BUILDING_BYTES: u32 = 0x1a0;
const BUILDING_TRASH: u32 = 0x19c;

const KEEPER_FOOD_CATEGORY: u32 = 0x2a4;
const ANIMAL_HEALTH: u32 = 0x2b8;
const ANIMAL_BYTES: u32 = 0x3b8;
const GUEST_BYTES: u32 = 0x348;
const GUEST_HAPPINESS: u32 = 0x2a8;
const GUEST_VA_ENTER_TIME: u32 = 0x298;
const GUEST_VIEWING_DIRECTION: u32 = 0x328;
const FILTER_BYTES: u32 = 0x1a8;
const FILTER_HEALTH: u32 = 0x15c;
const GAME_MGR_ENDOWMENT_THRESHOLD: u32 = 0x148;
const GAME_MGR_ENDOWMENT_CHANCE: u32 = 0x158;

const UNIT_SLOT_GET_HABITAT: u32 = 0x24c;

fn note(log: &mut Option<std::fs::File>, line: &str) {
    if let Some(file) = log {
        let _ = file.write_all(format!("{line}\n").as_bytes());
        let _ = file.flush();
    }
}

/// What a test has covered, and what it could not.
#[derive(Default)]
struct Report {
    failures: Vec<String>,
    not_exercised: Vec<String>,
    cases: usize,
}

impl Report {
    /// Runs one case on both sides and returns what vanilla did.
    fn pair(
        &mut self,
        log: &mut Option<std::fs::File>,
        label: &str,
        live: &[Region],
        setup: &mut dyn FnMut() -> Result<Fixture, String>,
        act: &mut dyn FnMut(&Fixture, bool) -> u32,
    ) -> Option<Effect> {
        let seed = 0x51f0_c3a7 ^ (self.cases as u32).wrapping_mul(0x9e37_79b9);
        self.cases += 1;
        let mut side = |port: bool, log: &mut Option<std::fs::File>| {
            note(log, &format!("WORLD: running {label} {}", if port { "port" } else { "vanilla" }));
            measure(After::Restore, seed, live, setup, &mut |fixture| with_poisoned_engine(port, || act(fixture, port)))
        };
        let real = side(false, log);
        let port = side(true, log);
        match (real, port) {
            (Ok(mut real), Ok(mut port)) => {
                real.mask_untouched(&mut port);
                if real.difference(&port).is_some() {
                    // A second vanilla run tells a port difference from a word that never repeats.
                    match side(false, log) {
                        Ok(again) => real.mask_unstable(&again, &mut port),
                        Err(message) => self.failures.push(format!("{label}: {message}")),
                    }
                }
                if let Some(difference) = real.difference(&port) {
                    self.failures.push(format!("{label}: {difference}"));
                }
                note(log, &format!("WORLD: {label}: {}", real.summary()));
                Some(real)
            }
            (real, port) => {
                for message in [real.err(), port.err()].into_iter().flatten() {
                    self.failures.push(format!("{label}: {message}"));
                }
                None
            }
        }
    }

    /// Fails unless vanilla's side of `label` did what the case is there to compare.
    fn expect(&mut self, label: &str, effect: &Option<Effect>, what: &str, check: impl Fn(&Effect) -> bool) {
        if let Some(effect) = effect {
            if !check(effect) {
                self.failures.push(format!("{label}: vanilla did not {what} ({})", effect.summary()));
            }
        }
    }

    fn finish(mut self, test_name: &str, log: &mut Option<std::fs::File>) -> bool {
        for what in &self.not_exercised {
            note(log, &format!("{test_name}: NOT EXERCISED: {what}"));
        }
        note(log, &format!("{test_name}: {} case(s), {} not exercised", self.cases, self.not_exercised.len()));
        self.failures.truncate(16);
        super::ztanimal::rebuild_habitat_lists();
        finish_test(test_name, self.failures, log)
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The zoo
// ---------------------------------------------------------------------------------------------------------------------

fn habitat_at(tile: u32) -> u32 {
    let (x, y): (i32, i32) = (get_from_memory(tile + 0x34), get_from_memory(tile + 0x38));
    globals().zthabitatmgr().get_habitat_ptr(x, y) as u32
}

fn is_tank(habitat: u32) -> bool {
    unsafe { ref_from_memory::<ZTHabitat>(habitat) }.is_tank()
}

/// Every exhibit: the largest habitat of a zoo is the grounds outside them.
fn exhibits() -> Vec<u32> {
    World::new().habitats.into_iter().skip(1).collect()
}

fn tiles() -> Vec<u32> {
    let map = globals().ztworldmgr();
    let mut tiles = Vec::new();
    for y in 1..map.map_y_size.saturating_sub(1) {
        for x in 1..map.map_x_size.saturating_sub(1) {
            tiles.push(map.get_tile_ptr(x, y));
        }
    }
    tiles
}

fn tiles_of(habitat: u32) -> Vec<u32> {
    tiles().into_iter().filter(|&tile| habitat_at(tile) == habitat).collect()
}

fn is_dry(tile: u32) -> bool {
    get_from_memory::<u8>(tile + TILE_WATER) & 3 == 0
}

fn is_empty(tile: u32) -> bool {
    TILE_SLOTS.iter().all(|slot| get_from_memory::<u32>(tile + slot) == 0)
}

/// A dry exhibit tile with nothing on it.
fn free_exhibit_tile() -> Option<u32> {
    exhibits().into_iter().filter(|&habitat| !is_tank(habitat)).find_map(|habitat| {
        tiles_of(habitat).into_iter().find(|&tile| is_dry(tile) && is_empty(tile))
    })
}

/// Up to `limit` animal types, each with a free tile of an exhibit on land that holds one.
fn animal_homes(limit: usize) -> Vec<(u32, u32)> {
    let mut homes: Vec<(u32, u32)> = Vec::new();
    for animal in entities_of_kind(Kind::Animal) {
        let entity_type: u32 = get_from_memory(animal + ENTITY_TYPE);
        let at = entity_tile(animal);
        if homes.len() >= limit || at == 0 || !is_dry(at) || homes.iter().any(|&(other, _)| other == entity_type) {
            continue;
        }
        if let Some(tile) = tiles_of(habitat_at(at)).into_iter().find(|&tile| is_dry(tile) && is_empty(tile)) {
            homes.push((entity_type, tile));
        }
    }
    homes
}

fn entities_of(tag_rva: u32) -> Vec<u32> {
    World::new().entities.into_iter().filter(|&entity| entity != 0 && casts_to(entity, tag_rva)).collect()
}

fn entities_of_kind(kind: Kind) -> Vec<u32> {
    entities_of(kind.type_tag_rva())
}

fn entity_tile(entity: u32) -> u32 {
    (unsafe { GET_TILE.hooked()(entity as *const u32) }) as u32
}

// ---------------------------------------------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------------------------------------------

/// A unit of `kind` standing on `tile`, not added to the world.
fn stand(kind: Kind, tile: u32) -> Result<u32, String> {
    let entity_type = live_type_of_kind(kind).ok_or("the zoo has no such unit type")?;
    let unit = build_kind(kind, entity_type);
    put_on_tile(unit, tile);
    Ok(unit)
}

fn goal(ctor: &GoalCtor, unit: u32, id: i32) -> u32 {
    let goal = unsafe { OPERATOR_NEW.hooked()(GOAL_BYTES) } as u32;
    unsafe { ctor.hooked()(goal as *const u32, unit as *const u32, id) };
    goal
}

/// Gives `unit`'s cog goal the sub goal `id`, aimed at `target` and `tile`.
fn aim(unit: u32, id: i32, target: u32, tile: u32) {
    let cog = unit + UNIT_COG_GOAL_OFFSET;
    save_to_memory(cog + COG_SUB_GOAL_ID, id);
    save_to_memory(cog + COG_SUB_TARGET_ID, target);
    save_to_memory(cog + COG_SUB_TARGET_TILE, tile);
    if tile != 0 {
        for (i, word) in tile_centre(tile).into_iter().enumerate() {
            save_to_memory(cog + COG_SUB_TARGET_POS + i as u32 * 4, word);
        }
    }
}

/// A unit on `tile` with a sub goal of the class `ctor` builds.
fn unit_with_goal(kind: Kind, tile: u32, ctor: &GoalCtor, id: i32, target: u32, goal_tile: u32) -> Result<Fixture, String> {
    let unit = stand(kind, tile)?;
    aim(unit, id, target, goal_tile);
    Ok(Fixture { unit, kind: Some(kind), goal: goal(ctor, unit, id), ..Fixture::default() })
}

fn call(method: &GoalMethod, goal: u32) -> u32 {
    unsafe { method.hooked()(goal as *const u32) };
    0
}

fn ask(method: &GoalInit, goal: u32) -> u32 {
    u32::from(unsafe { method.hooked()(goal as *const u32) })
}

// =====================================================================================================================
// ZTGOAL_WORLD_FOOD_LIVE
// =====================================================================================================================

/// `PuttingFood::complete`: the food entity, cash, food-purchase statistics and habitat upkeep.
pub(crate) fn run_ztgoal_world_food_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut report = Report::default();
    // Up to two dry exhibits and a tank whose animals want food of some category.
    let mut chosen: Vec<(u32, u32, i32)> = Vec::new();
    let (mut dry, mut tanks) = (0, 0);
    for habitat in exhibits() {
        let tank = is_tank(habitat);
        if (tank && tanks >= 2) || (!tank && dry >= 3) {
            continue;
        }
        let exhibit = unsafe { ref_from_memory::<ZTHabitat>(habitat) };
        let Some(category) = (0..8).find(|&category| exhibit.get_food_to_leave(category, true) > 0) else {
            continue;
        };
        let Some(tile) = tiles_of(habitat).into_iter().find(|&tile| (tank || is_dry(tile)) && is_empty(tile)) else {
            continue;
        };
        chosen.push((habitat, tile, category));
        if tank { tanks += 1 } else { dry += 1 }
    }
    if tanks == 0 {
        report.not_exercised.push("feeding a tank: no tank exhibit wants food".to_string());
    }
    if dry == 0 {
        report.failures.push("no exhibit of the zoo wants food".to_string());
    }
    let mut placed = 0;
    for (habitat, tile, category) in chosen {
        let label = format!("PuttingFood habitat {habitat:#x} category {category} tank {}", is_tank(habitat));
        let effect = report.pair(
            failure_log,
            &label,
            &[],
            &mut || {
                let fixture = unit_with_goal(Kind::Keeper, tile, &ztgoalputtingfood::CONSTRUCTOR, 2, 0, tile)?;
                save_to_memory(fixture.unit + KEEPER_FOOD_CATEGORY, category);
                Ok(fixture)
            },
            &mut |fixture, _| call(&ztgoalputtingfood::COMPLETE, fixture.goal),
        );
        placed += effect.iter().map(|effect| effect.added.len()).sum::<usize>();
        report.expect(&label, &effect, "charge for the food", |effect| effect.added.is_empty() || effect.changed("game manager"));
    }
    if placed == 0 {
        report.failures.push("no case placed food".to_string());
    }
    report.finish("ZTGOAL_WORLD_FOOD_LIVE", failure_log)
}

// =====================================================================================================================
// ZTGOAL_WORLD_LITTER_LIVE
// =====================================================================================================================

/// An object of `scenery_type` on the middle of `tile`.
fn drop_scenery(scenery_type: i32, tile: u32) -> Result<u32, String> {
    let world = globals().ztworldmgr_ptr() as u32;
    let scenery = unsafe {
        CREATE_SCENERY.hooked()(world as *const u32, scenery_type as u32 as *const u32, 0, tile as *const u32, glam::IVec3::new(0x20, 0x20, 0))
    } as u32;
    if scenery == 0 {
        return Err("the world refused the scenery".to_string());
    }
    Ok(scenery)
}

const WORLD_SLOT_FIND_TYPES: u32 = 0x14;

/// The compost building's type, among those the zoo has loaded.
fn compost_type() -> Option<u32> {
    type FindTypes = unsafe extern "thiscall" fn(u32, *mut [u32; 3], *const u32, *const u32, *const u32);
    let world = globals().ztworldmgr_ptr() as u32;
    let find = unsafe { virtual_method::<FindTypes>(world, WORLD_SLOT_FIND_TYPES) };
    let name = VanillaString::new("compost");
    ["building", "objects"].into_iter().find_map(|class| {
        let class = VanillaString::new(class);
        let mut found = PoolVec::four_byte_elements();
        unsafe { find(world, found.out_pointer(), class.as_ptr() as *const u32, std::ptr::null(), name.as_ptr() as *const u32) };
        (found.begin() != found.end()).then(|| get_from_memory::<u32>(found.begin()))
    })
}

/// Dirt, poo and trash completion, and emptying a trash can.
pub(crate) fn run_ztgoal_world_litter_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOAL_WORLD_LITTER_LIVE";
    let mut report = Report::default();
    let Some(tile) = free_exhibit_tile() else {
        report.failures.push("no exhibit has a free tile".to_string());
        return report.finish(test_name, failure_log);
    };
    let dirt = crate::ztunittype::dirt_type();
    let dino = crate::ztunittype::dino_dirt_type();
    let trash = crate::ztunittype::trash_type();

    // Cleaning up dirt pays out through the nearest compost building; the test zoo has none of its own.
    // It is bigger than a tile: the first free tile the world accepts it on.
    let compost = compost_type().and_then(|building_type| {
        let free = tiles().into_iter().filter(|&at| is_dry(at) && is_empty(at) && at != tile).step_by(7).take(400);
        free.into_iter().find_map(|at| {
            let building = spawn(building_type, at).ok()?;
            remove(building);
            Some((building_type, at))
        })
    });
    if compost.is_none() {
        report.not_exercised.push("compost income: no compost building can be placed in this zoo".to_string());
    }
    let cases: [(&str, i32, Kind, &GoalCtor, i32, &GoalMethod); 4] = [
        ("CleaningDirt dirt", dirt, Kind::Keeper, &ztgoalcleaningdirt::CONSTRUCTOR, 6, &ztgoalcleaningdirt::COMPLETE),
        ("BagDoo dirt", dirt, Kind::Maint, &ztgoalbagdoo::CONSTRUCTOR, 0xc, &ztgoalbagdoo::COMPLETE),
        ("BagDoo dino dirt", dino, Kind::Maint, &ztgoalbagdoo::CONSTRUCTOR, 0xc, &ztgoalbagdoo::COMPLETE),
        ("SweepTrash", trash, Kind::Maint, &ztgoalsweeptrash::CONSTRUCTOR, 8, &ztgoalsweeptrash::COMPLETE),
    ];
    for (label, scenery_type, kind, ctor, id, complete) in cases {
        if scenery_type == 0 {
            report.not_exercised.push(format!("{label}: the zoo has not loaded that object type"));
            continue;
        }
        let effect = report.pair(
            failure_log,
            label,
            &[],
            &mut || {
                let building = compost.map(|(building_type, at)| spawn(building_type, at)).transpose()?;
                let scenery = drop_scenery(scenery_type, tile)?;
                let mut fixture = unit_with_goal(kind, tile, ctor, id, 0, tile)?;
                fixture.spawned.extend(building);
                fixture.spawned.push(scenery);
                Ok(fixture)
            },
            &mut |fixture, _| call(complete, fixture.goal),
        );
        report.expect(label, &effect, "remove the object", |effect| effect.changed("entity "));
        if compost.is_some() && label != "SweepTrash" {
            report.expect(label, &effect, "pay the compost income", |effect| effect.changed("game manager"));
        }
    }

    // Emptying a can: a building the zoo has on a tile it can be found on.
    let can = entities_of(BUILDING_TAG_RVA).into_iter().find_map(|building| {
        let tile = entity_tile(building);
        (tile != 0 && TILE_SLOTS.iter().any(|slot| get_from_memory::<u32>(tile + slot) == building)).then_some((building, tile))
    });
    match can {
        None => report.not_exercised.push("EmptyTrash: the zoo has no building on a tile slot".to_string()),
        Some((building, can_tile)) => {
            let label = "EmptyTrash";
            let effect = report.pair(
                failure_log,
                label,
                &[Region::new("building", building, BUILDING_BYTES)],
                &mut || {
                    save_to_memory(building + BUILDING_TRASH, 20u32);
                    unit_with_goal(Kind::Maint, can_tile, &ztgoalemptytrash::CONSTRUCTOR, 0xa, 0, can_tile)
                },
                &mut |fixture, _| call(&ztgoalemptytrash::COMPLETE, fixture.goal),
            );
            report.expect(label, &effect, "empty the can", |effect| effect.changed("building"));
        }
    }
    report.finish(test_name, failure_log)
}

// =====================================================================================================================
// ZTGOAL_WORLD_HEAL_LIVE
// =====================================================================================================================

/// `HealingAnimal::complete`: the animal's health, cash, statistics and habitat upkeep.
pub(crate) fn run_ztgoal_world_heal_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut report = Report::default();
    let sources = animal_homes(5);
    if sources.is_empty() {
        report.failures.push("the zoo has no animal on land".to_string());
    }
    for (entity_type, tile) in sources {
        let label = format!("HealingAnimal type {entity_type:#x}");
        let effect = report.pair(
            failure_log,
            &label,
            &[],
            &mut || {
                let animal = spawn(entity_type, tile)?;
                save_to_memory(animal + ANIMAL_HEALTH, 1i32);
                let target: u32 = get_from_memory(animal + ENTITY_ID);
                let mut fixture = unit_with_goal(Kind::Keeper, tile, &ztgoalhealinganimal::CONSTRUCTOR, 4, target, tile)?;
                fixture.spawned.push(animal);
                fixture.watched.push(Region::new("patient", animal, ANIMAL_BYTES));
                Ok(fixture)
            },
            &mut |fixture, _| call(&ztgoalhealinganimal::COMPLETE, fixture.goal),
        );
        report.expect(&label, &effect, "heal and charge", |effect| effect.changed("patient") && effect.changed("game manager"));
    }
    report.finish("ZTGOAL_WORLD_HEAL_LIVE", failure_log)
}

// =====================================================================================================================
// ZTGOAL_WORLD_DONATION_LIVE
// =====================================================================================================================

fn game_time() -> u64 {
    let mut date = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let now = unsafe { *GET_DATE.vanilla()(globals().ztgamemgr_ptr() as *const u32, &mut date) };
    ((now.dwHighDateTime as u64) << 32) | now.dwLowDateTime as u64
}

/// Up to `limit` viewing areas, one per exhibit, that a guest would donate at: the tile and direction to look from.
fn donation_spots(limit: usize) -> Result<Vec<(u32, u32)>, String> {
    // A guest reads an exhibit's cached average animal happiness, which is only refreshed when the habitat is dirty. An
    // exhibit last recalculated before its animals' happiness was set holds `0` until a game tick marks it dirty, so the
    // dirty flag is set here and the first read recalculates.
    for exhibit in exhibits() {
        save_to_memory::<u8>(exhibit + 0x2d, 1);
    }
    let everywhere = tiles();
    let probe = stand(Kind::Guest, everywhere[0])?;
    let mut spots = Vec::new();
    let mut seen: Vec<u32> = Vec::new();
    // Probes that found an area, saw animals, happy ones, and no crowd.
    let mut reached = [0u32; 4];
    // Guests look into an exhibit from a tile outside it.
    for (tile, direction) in everywhere.into_iter().flat_map(|tile| (0..8u32).map(move |direction| (tile, direction))) {
        put_on_tile(probe, tile);
        save_to_memory(probe + GUEST_VIEWING_DIRECTION, direction);
        let viewer = crate::ztguest::ZTGuest(probe);
        if viewer.viewing_area() != 0 {
            reached[0] += 1;
            reached[1] += u32::from(viewer.num_animals() > 0);
            reached[2] += u32::from(viewer.animal_happy() > 0);
            reached[3] += u32::from(viewer.crowd_density().is_some_and(|crowd| (crowd as i32) < 0x32));
        }
        if viewer.num_animals() == 0
            || low_byte_bool(viewer.sick_animals())
            || viewer.animal_happy() <= 0
            || !viewer.crowd_density().is_some_and(|crowd| (crowd as i32) < 0x32)
        {
            continue;
        }
        let exhibit = viewer.habitat_from_va();
        if exhibit != 0 && !seen.contains(&exhibit) {
            seen.push(exhibit);
            spots.push((tile, direction));
            if spots.len() >= limit {
                break;
            }
        }
    }
    if spots.is_empty() {
        let exhibit_detail: Vec<String> = exhibits()
            .into_iter()
            .map(|exhibit| {
                let habitat = unsafe { ref_from_memory::<ZTHabitat>(exhibit) };
                let animals: Vec<i32> = (habitat.all_animals_begin..habitat.all_animals_end)
                    .step_by(4)
                    .map(|slot| get_from_memory::<i32>(get_from_memory::<u32>(slot) + 0x2a8))
                    .collect();
                format!("{exhibit:#x} dirty {} average {} animal happiness {animals:?}", habitat.characteristics_dirty, habitat.avg_animal_happiness)
            })
            .collect();
        return Err(format!("no spot would get a donation: {reached:?} probes reached an area, animals, happiness, room; exhibits: {exhibit_detail:?}"));
    }
    Ok(spots)
}

/// `ZTGoalGawk::leftVA`: habitat donations and cash.
pub(crate) fn run_ztgoal_world_donation_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOAL_WORLD_DONATION_LIVE";
    let mut report = Report::default();
    // The loaded test zoo has no viewing areas and no paths beside its exhibits: lay the areas as placing a path on
    // each bordering tile would, and let a reload take them away.
    let inside = exhibits();
    let map = globals().ztworldmgr();
    for (x, y) in (2..map.map_x_size - 2).flat_map(|x| (2..map.map_y_size - 2).map(move |y| (x, y))) {
        let tile = map.get_tile_ptr(x, y);
        if inside.contains(&habitat_at(tile)) {
            continue;
        }
        let beside = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
            .into_iter()
            .map(|(x, y)| habitat_at(map.get_tile_ptr(x, y)))
            .find(|habitat| inside.contains(habitat));
        if let Some(habitat) = beside {
            unsafe { ref_from_memory::<ZTHabitat>(habitat) }.path_placed(tile);
        }
    }
    let spots = donation_spots(4).unwrap_or_else(|message| {
        report.failures.push(message);
        Vec::new()
    });
    let mut donated = false;
    // A short look and one long enough to reach the cap.
    for (index, (tile, direction)) in spots.into_iter().enumerate() {
        for looked_for in [1_000u64, 1u64 << 40] {
            let label = format!("leftVA spot {index} after {looked_for}");
            let effect = report.pair(
                failure_log,
                &label,
                &[],
                &mut || {
                    let guest = stand(Kind::Guest, tile)?;
                    save_to_memory(guest + GUEST_VIEWING_DIRECTION, direction);
                    let entered = game_time().saturating_sub(looked_for);
                    save_to_memory(guest + GUEST_VA_ENTER_TIME, entered as u32);
                    save_to_memory(guest + GUEST_VA_ENTER_TIME + 4, (entered >> 32) as u32);
                    Ok(Fixture { unit: guest, kind: Some(Kind::Guest), goal: goal(&ztgoalgawk::CONSTRUCTOR, guest, 112), ..Fixture::default() })
                },
                &mut |fixture, _| call(&ztgoalgawk::LEFT_VA, fixture.goal),
            );
            donated |= effect.is_some_and(|effect| effect.changed("game manager"));
        }
    }
    if !donated && report.cases > 0 {
        report.failures.push("no case donated".to_string());
    }
    if !run_load_live_zoo(failure_log) {
        report.failures.push("the live zoo did not reload after the test".to_string());
    }
    report.finish(test_name, failure_log)
}

// =====================================================================================================================
// ZTGOAL_WORLD_TANK_LIVE
// =====================================================================================================================

/// `FixFilter::complete` and `CleaningTank`: filter state, tank water level and purity.
pub(crate) fn run_ztgoal_world_tank_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut report = Report::default();
    let filters: Vec<(u32, u32)> = entities_of(TANK_FILTER_TYPE_TAG_RVA)
        .into_iter()
        .filter_map(|filter| {
            let tile = entity_tile(filter);
            (tile != 0 && get_from_memory::<u32>(tile + TILE_CENTRE_SLOT) == filter).then_some((filter, tile))
        })
        .take(3)
        .collect();
    if filters.is_empty() {
        report.not_exercised.push("FixFilter: the zoo has no tank filter on the middle of a tile".to_string());
    }
    for (index, (filter, tile)) in filters.into_iter().enumerate() {
        for worn in [1i32, 0] {
            let label = format!("FixFilter filter {index} health {worn}");
            let effect = report.pair(
                failure_log,
                &label,
                &[Region::new("filter", filter, FILTER_BYTES)],
                &mut || {
                    save_to_memory(filter + FILTER_HEALTH, worn);
                    unit_with_goal(Kind::Maint, tile, &ztgoalfixfilter::CONSTRUCTOR, 0x1b, 0, tile)
                },
                &mut |fixture, _| call(&ztgoalfixfilter::COMPLETE, fixture.goal),
            );
            report.expect(&label, &effect, "service the filter", |effect| effect.changed("filter"));
        }
    }

    let tanks: Vec<(u32, u32)> = exhibits()
        .into_iter()
        .filter(|&habitat| is_tank(habitat) && get_from_memory::<i32>(habitat + HABITAT_WATER_LEVEL) > 0)
        .filter_map(|tank| tiles_of(tank).into_iter().find(|&tile| is_empty(tile)).map(|tile| (tank, tile)))
        .collect();
    if tanks.is_empty() {
        report.not_exercised.push("CleaningTank: the zoo has no filled tank".to_string());
    }
    for (index, (tank, tile)) in tanks.into_iter().enumerate() {
        for purity in [10i32, 99] {
            let label = format!("CleaningTank tank {index} purity {purity}");
            let effect = report.pair(
                failure_log,
                &label,
                &[],
                &mut || {
                    save_to_memory(tank + TANK_PURITY, purity);
                    unit_with_goal(Kind::Keeper, tile, &ztgoalcleaningtank::CONSTRUCTOR, 0x19, 0, tile)
                },
                &mut |fixture, _| {
                    call(&ztgoalcleaningtank::CHECK_DONE, fixture.goal);
                    call(&ztgoalcleaningtank::COMPLETE, fixture.goal)
                },
            );
            if purity == 10 {
                report.expect(&label, &effect, "clean the water", |effect| effect.changed("habitat "));
            }
        }
    }
    report.finish("ZTGOAL_WORLD_TANK_LIVE", failure_log)
}

// =====================================================================================================================
// ZTGOAL_WORLD_MOVES_LIVE
// =====================================================================================================================

/// A spawned unit on `tile` with a goal of the class `ctor` builds, its main goal and target tile set.
fn moving_unit(kind: Kind, tile: u32, ctor: &GoalCtor, id: i32, main_goal: i32, target_tile: u32) -> Result<Fixture, String> {
    let entity_type = live_type_of_kind(kind).ok_or("the zoo has no such unit type")?;
    let unit = spawn(entity_type, tile)?;
    save_to_memory(unit + UNIT_GOAL_TILE, target_tile);
    save_to_memory(unit + UNIT_COG_GOAL_OFFSET + COG_GOAL_ID, main_goal);
    aim(unit, id, 0, target_tile);
    Ok(Fixture {
        unit,
        kind: Some(kind),
        goal: goal(ctor, unit, id),
        spawned: vec![unit],
        watched: vec![Region::new("mover", unit, kind.size())],
    })
}

/// A tank with the tile inside its gate, and a tile of an exhibit it shares shows with.
fn show_pair() -> Option<(u32, u32)> {
    let exhibits = exhibits();
    for &from in &exhibits {
        for &to in &exhibits {
            if from != to
                && is_tank(to)
                && get_from_memory::<i32>(to + HABITAT_WATER_LEVEL) > 0
                && unsafe { IS_SHOW_NEIGHBOR.hooked()(from as *const u32, to as *const u32) }
            {
                return Some((*tiles_of(from).first()?, *tiles_of(to).first()?));
            }
        }
    }
    None
}

/// The ladder and show portal moves, over a spawned unit.
pub(crate) fn run_ztgoal_world_moves_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOAL_WORLD_MOVES_LIVE";
    let mut report = Report::default();
    let tank = exhibits().into_iter().find_map(|habitat| {
        if !is_tank(habitat) || get_from_memory::<i32>(habitat + HABITAT_WATER_LEVEL) <= 0 {
            return None;
        }
        let inside = (unsafe { GET_GATE_TILE_IN.hooked()(habitat as *const u32) }) as u32;
        (inside != 0).then_some((habitat, inside))
    });
    match tank {
        None => report.not_exercised.push("ladders: the zoo has no filled tank with a gate".to_string()),
        Some((_, inside)) => {
            let outside = (unsafe { GET_GATE_TILE_OUT.hooked()(habitat_at(inside) as *const u32) }) as u32;
            // (label, goal class, sub goal id, the tile the unit starts on, init, complete)
            let ladders: [(&str, &GoalCtor, i32, u32, Option<&GoalInit>, &GoalMethod); 6] = [
                ("LadderUpOutside", &ztgoalladderupoutside::CONSTRUCTOR, 0x14, outside, Some(&ztgoalladderupoutside::INIT), &ztgoalladderupoutside::COMPLETE),
                ("LadderDownOutside", &ztgoalladderdownoutside::CONSTRUCTOR, 0x15, inside, Some(&ztgoalladderdownoutside::INIT), &ztgoalladderdownoutside::COMPLETE),
                ("LadderBaseOutside", &ztgoalladderbaseoutside::CONSTRUCTOR, 0x16, outside, Some(&ztgoalladderbaseoutside::INIT), &ztgoalladderbaseoutside::COMPLETE),
                ("LadderBaseInside", &ztgoalladderbaseinside::CONSTRUCTOR, 0x17, inside, Some(&ztgoalladderbaseinside::INIT), &ztgoalladderbaseinside::COMPLETE),
                ("LadderUpInside", &ztgoalladderupinside::CONSTRUCTOR, 0x1c, inside, Some(&ztgoalladderupinside::INIT), &ztgoalladderupinside::COMPLETE),
                ("LadderDownInside", &ztgoalladderdowninside::CONSTRUCTOR, 0x1d, inside, Some(&ztgoalladderdowninside::INIT), &ztgoalladderdowninside::COMPLETE),
            ];
            let mut moved = 0;
            for (label, ctor, id, start, init, complete) in ladders {
                if start == 0 {
                    report.not_exercised.push(format!("{label}: the tank's gate has no tile on that side"));
                    continue;
                }
                for main_goal in [0x7e, 0x7f] {
                    let label = format!("{label} main goal {main_goal:#x}");
                    let effect = report.pair(
                        failure_log,
                        &label,
                        &[],
                        &mut || moving_unit(Kind::Keeper, start, ctor, id, main_goal, inside),
                        &mut |fixture, _| {
                            let started = init.map_or(1, |init| ask(init, fixture.goal));
                            call(complete, fixture.goal);
                            started
                        },
                    );
                    moved += usize::from(effect.is_some_and(|effect| effect.changed("mover")));
                }
            }
            if moved == 0 {
                report.failures.push("no ladder case moved the unit".to_string());
            }
        }
    }

    match show_pair() {
        None => report.not_exercised.push("show portal moves: no two exhibits of the zoo share a show".to_string()),
        Some((from, to)) => {
            let cases: [(&str, &GoalCtor, i32, &GoalMethod); 2] = [
                ("GoToShow", &ztgoalgotoshow::CONSTRUCTOR, 133, &ztgoalgotoshow::COMPLETE),
                ("ReturnFromShow", &ztgoalreturnfromshow::CONSTRUCTOR, 134, &ztgoalreturnfromshow::COMPLETE),
            ];
            for (label, ctor, id, complete) in cases {
                let effect = report.pair(
                    failure_log,
                    label,
                    &[],
                    &mut || moving_unit(Kind::Animal, from, ctor, id, id, to),
                    &mut |fixture, _| call(complete, fixture.goal),
                );
                report.expect(label, &effect, "move the animal", |effect| effect.changed("mover"));
            }
        }
    }
    report.finish(test_name, failure_log)
}

// =====================================================================================================================
// ZTGOAL_WORLD_LEAVING_LIVE
// =====================================================================================================================

/// `Leave` and `WaterDrown` completion over a spawned guest: the guest, guest counters and endowment members.
pub(crate) fn run_ztgoal_world_leaving_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOAL_WORLD_LEAVING_LIVE";
    let mut report = Report::default();
    let guest_tile = entities_of_kind(Kind::Guest).into_iter().map(entity_tile).find(|&tile| tile != 0 && is_dry(tile));
    let (Some(tile), Some(guest_type)) = (guest_tile, live_type_of_kind(Kind::Guest)) else {
        report.failures.push("the zoo has no guest".to_string());
        return report.finish(test_name, failure_log);
    };
    let game_mgr = globals().ztgamemgr_ptr() as u32;
    let cases: [(&str, &GoalCtor, i32, &GoalMethod, i32, i32); 4] = [
        ("Leave with a member", &ztgoalleave::CONSTRUCTOR, 113, &ztgoalleave::COMPLETE, 100, 100),
        ("Leave unconvinced", &ztgoalleave::CONSTRUCTOR, 113, &ztgoalleave::COMPLETE, 100, 0),
        ("Leave unhappy", &ztgoalleave::CONSTRUCTOR, 113, &ztgoalleave::COMPLETE, 0, 100),
        ("WaterDrown", &ztgoalwaterdrown::CONSTRUCTOR, 132, &ztgoalwaterdrown::COMPLETE, 50, 0),
    ];
    for (label, ctor, id, complete, happiness, chance) in cases {
        let effect = report.pair(
            failure_log,
            label,
            &[],
            &mut || {
                save_to_memory(game_mgr + GAME_MGR_ENDOWMENT_THRESHOLD, 10i32);
                save_to_memory(game_mgr + GAME_MGR_ENDOWMENT_CHANCE, chance);
                let guest = spawn(guest_type, tile)?;
                save_to_memory(guest + GUEST_HAPPINESS, happiness);
                Ok(Fixture {
                    unit: guest,
                    kind: Some(Kind::Guest),
                    goal: goal(ctor, guest, id),
                    spawned: vec![guest],
                    watched: vec![Region::new("leaver", guest, GUEST_BYTES)],
                })
            },
            &mut |fixture, _| call(complete, fixture.goal),
        );
        report.expect(label, &effect, "remove the guest", |effect| effect.changed("leaver"));
    }
    report.finish(test_name, failure_log)
}

// =====================================================================================================================
// ZTGOAL_WORLD_CAPTURE_LIVE
// =====================================================================================================================

/// Tranquillising, retrieving and capturing a spawned animal.
pub(crate) fn run_ztgoal_world_capture_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut report = Report::default();
    let sources = animal_homes(3);
    if sources.is_empty() {
        report.failures.push("the zoo has no animal on land".to_string());
    }
    let cases: [(&str, &GoalCtor, i32, &GoalMethod); 3] = [
        ("TranqAnimal", &ztgoaltranqanimal::CONSTRUCTOR, 0xe, &ztgoaltranqanimal::COMPLETE),
        ("RetrieveAnimal", &ztgoalretrieveanimal::CONSTRUCTOR, 0xf, &ztgoalretrieveanimal::COMPLETE),
        ("CaptureAnimal", &ztgoalcaptureanimal::CONSTRUCTOR, 111, &ztgoalcaptureanimal::COMPLETE),
    ];
    for (entity_type, tile) in sources {
        for (name, ctor, id, complete) in cases {
            let label = format!("{name} type {entity_type:#x}");
            let effect = report.pair(
                failure_log,
                &label,
                &[],
                &mut || {
                    let animal = spawn(entity_type, tile)?;
                    let target: u32 = get_from_memory(animal + ENTITY_ID);
                    let mut fixture = unit_with_goal(Kind::Keeper, tile, ctor, id, target, tile)?;
                    fixture.spawned.push(animal);
                    fixture.watched.push(Region::new("quarry", animal, ANIMAL_BYTES));
                    Ok(fixture)
                },
                &mut |fixture, _| call(complete, fixture.goal),
            );
            if name != "CaptureAnimal" {
                report.expect(&label, &effect, "change the animal", |effect| effect.changed("quarry"));
            }
        }
    }
    report.finish("ZTGOAL_WORLD_CAPTURE_LIVE", failure_log)
}

// =====================================================================================================================
// ZTGOAL_WORLD_MATING_LIVE
// =====================================================================================================================

/// Runs `body` with every detour of the modules under `module` off when `port` is false.
fn with_module<R>(port: bool, module: &str, body: impl FnOnce() -> R) -> R {
    if !port {
        detour_toggles::set_enabled(false, |path, _| path.contains(module));
    }
    let result = body();
    if !port {
        detour_toggles::set_enabled(true, |path, _| path.contains(module));
    }
    result
}

const ANIMAL_MATE_ID: u32 = 0x2e8;
const ANIMAL_AVOID_IDS: [u32; 2] = [0x2ec, 0x2f0];
const TYPE_GENDER_NAME: u32 = 0xa4;
const ANIMAL_BIRTH_COUNTDOWN: u32 = 0x328;
const ANIMAL_MATING_TICKS: u32 = 0x330;
const ANIMAL_DEATH_TIMER: u32 = 0x34c;
const TYPE_BIRTH_PERCENT: u32 = 0x278;
const TYPE_TICKS_LIMIT: u32 = 0x27c;
const TYPE_LITTER: u32 = 0x284;
const TYPE_HAPPINESS_LIMIT: u32 = 0x378;
const ANIMAL_TYPE_BYTES: u32 = 0x460;

/// The successful path of `ZTAnimal::doReproduceCheck`: a male with a mate, a passed birth roll, the births, the
/// habitat's bonus and the message.
pub(crate) fn run_ztgoal_world_mating_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOAL_WORLD_MATING_LIVE";
    let mut report = Report::default();
    let animals = entities_of_kind(Kind::Animal);
    let habitat_of = |animal: u32| unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(animal, UNIT_SLOT_GET_HABITAT)(animal) };
    let is_male = |animal: u32| {
        let entity_type: u32 = get_from_memory(animal + ENTITY_TYPE);
        get_from_memory::<u8>(get_from_memory::<u32>(entity_type + TYPE_GENDER_NAME)) == b'm'
    };
    let mut tried: Vec<(u32, u32)> = Vec::new();
    let mut births = 0;
    for &animal in animals.iter().filter(|&&animal| is_male(animal)) {
        let entity_type: u32 = get_from_memory(animal + ENTITY_TYPE);
        let habitat = habitat_of(animal);
        if births > 1 || tried.len() >= 16 || habitat == 0 || get_from_memory::<u8>(habitat + 0x2c) != 0 {
            continue;
        }
        if tried.contains(&(entity_type, habitat)) {
            continue;
        }
        tried.push((entity_type, habitat));
        // The mate and the habitat's other animals are written too.
        let neighbours: Vec<u32> = animals.iter().copied().filter(|&other| habitat_of(other) == habitat).collect();
        let mut live = vec![Region::new("type", entity_type, ANIMAL_TYPE_BYTES)];
        live.extend(neighbours.iter().map(|&other| Region::new("neighbour", other, ANIMAL_BYTES)));
        let mut setup = || {
            save_to_memory(entity_type + TYPE_BIRTH_PERCENT, 100i32);
            let litter: i32 = get_from_memory(entity_type + TYPE_LITTER);
            save_to_memory(entity_type + TYPE_LITTER, litter.clamp(1, 2));
            save_to_memory(entity_type + TYPE_HAPPINESS_LIMIT, i32::MIN);
            save_to_memory(animal + ANIMAL_MATING_TICKS, get_from_memory::<i32>(entity_type + TYPE_TICKS_LIMIT));
            save_to_memory(animal + ANIMAL_BIRTH_COUNTDOWN, 0i32);
            save_to_memory(animal + ANIMAL_DEATH_TIMER, 1i32 << 30);
            for &other in &neighbours {
                save_to_memory(other + ANIMAL_MATE_ID, 0u32);
                for avoid in ANIMAL_AVOID_IDS {
                    save_to_memory(other + avoid, 0u32);
                }
            }
            Ok(Fixture::default())
        };
        let mut act = |_: &Fixture, port: bool| {
            with_module(port, "::ztanimal::", || unsafe { DO_REPRODUCE_CHECK.hooked()(animal as *const u32) });
            0
        };
        // The first birth of a type fills a vanilla cache that draws from the game's generator.
        let warm_up = measure(After::Restore, 1, &live, &mut setup, &mut |fixture| act(fixture, false));
        if let Err(message) = warm_up {
            report.failures.push(format!("mating warm-up type {entity_type:#x}: {message}"));
            continue;
        }
        let label = format!("doReproduceCheck type {entity_type:#x}");
        let effect = report.pair(failure_log, &label, &live, &mut setup, &mut act);
        births += effect.map_or(0, |effect| effect.added.len());
    }
    if births == 0 {
        report.failures.push(format!("no mating produced a birth over {} male(s)", tried.len()));
    }
    report.finish(test_name, failure_log)
}

// =====================================================================================================================
// ZTGOAL_WORLD_TANK_DRAIN_LIVE
// =====================================================================================================================

const DRAIN_TANK_NAME: &str = "Drain Tank";
const APP_INIT_SUCCESS: u32 = 0x0023_8148 + 0x440;
const TANK_WATER_TYPE: u32 = 0x18c;
const TICK_MILLISECONDS: u32 = 100;

/// A tank drained to empty as the game does it: `drain`, then `update` until the water is gone, with a new water type
/// staged so that the tank refills with it. Removing the water removes the tank's owned transients, which nothing puts
/// back, so each side starts from a reloaded zoo and the test leaves one behind.
pub(crate) fn run_ztgoal_world_tank_drain_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOAL_WORLD_TANK_DRAIN_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let mut sides = Vec::new();
    for port in [false, false, true] {
        if !run_load_live_zoo(failure_log) {
            failures.push("the live zoo did not reload".to_string());
            break;
        }
        let Some(tank) = exhibits().into_iter().find(|&habitat| {
            is_tank(habitat) && unsafe { ref_from_memory::<ZTHabitat>(habitat) }.exhibit_name.copy_to_string() == DRAIN_TANK_NAME
        }) else {
            note(failure_log, &format!("{test_name}: NOT EXERCISED: the zoo has no {DRAIN_TANK_NAME:?}"));
            break;
        };
        let base = get_module_base("zoo.exe") as u32;
        let initialised: u8 = get_from_memory(base + APP_INIT_SUCCESS);
        let start_level: i32 = get_from_memory(tank + HABITAT_WATER_LEVEL);
        let water_type: i32 = get_from_memory(tank + TANK_WATER_TYPE);
        note(failure_log, &format!("{test_name}: draining {}", if port { "port" } else { "vanilla" }));
        let result = measure(
            After::Reload,
            0x0dd5_eed1,
            &[],
            &mut || Ok(Fixture::default()),
            &mut |_| {
                alloc_poison::set_poison(true);
                let ticks = with_module(port, "::zthabitat::", || unsafe {
                    // `drain` empties the tank at once when the app counts as initialised: held back here, the water
                    // leaves a level a tick and the last tick refills the tank with the staged type.
                    save_to_memory(base + APP_INIT_SUCCESS, 0u8);
                    SET_SALINITY.hooked()(tank as *const u32, if water_type == 0 { 100 } else { 0 });
                    DRAIN.hooked()(tank as *const u32);
                    save_to_memory(base + APP_INIT_SUCCESS, 1u8);
                    let mut ticks = 0;
                    // The tick that takes the last level swaps the type and refills.
                    while get_from_memory::<i32>(tank + TANK_WATER_TYPE) == water_type && ticks < 200 {
                        TANK_UPDATE.hooked()(tank as *const u32, TICK_MILLISECONDS);
                        ticks += 1;
                    }
                    ticks
                });
                alloc_poison::set_poison(false);
                ticks
            },
        );
        save_to_memory(base + APP_INIT_SUCCESS, initialised);
        match result {
            Ok(effect) => sides.push((start_level, effect)),
            Err(message) => failures.push(format!("{}: {message}", if port { "port" } else { "vanilla" })),
        }
    }
    if let [(level, real), (_, again), (_, port)] = &mut sides[..] {
        real.mask_unstable(again, port);
        note(failure_log, &format!("{test_name}: from level {level} in {} tick(s): {}", real.answer, real.summary()));
        if *level <= 0 || real.answer == 0 || real.answer >= 200 {
            failures.push(format!("the drain did not run (level {level}, {} tick(s))", real.answer));
        }
        if let Some(difference) = real.difference(port) {
            failures.push(difference);
        }
    }
    if !run_load_live_zoo(failure_log) {
        failures.push("the live zoo did not reload after the test".to_string());
    }
    finish_test(test_name, failures, failure_log)
}
