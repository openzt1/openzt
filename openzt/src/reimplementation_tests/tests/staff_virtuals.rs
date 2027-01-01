//! `STAFF_VIRTUALS_LIVE`: the staff classes' virtuals that do not draw (`getGoalText`, the forwarders to `ZTUnit` and
//! `ZTStaff`, the info panel refresh and the constant one) against vanilla. The vanilla pole runs `.vanilla()` with the
//! ports it reaches switched off; the port pole runs `.hooked()`. `drawAIInfo` is compared in `bfentity_draw.rs`.

use std::sync::Mutex;

use openzt_detour::generated::{
    zthelicopter::GET_GOAL_TEXT as HELICOPTER_GOAL_TEXT,
    ztguide::{DRAW_AIINFO as GUIDE_DRAW_AIINFO, GET_GOAL_TEXT as GUIDE_GOAL_TEXT, VF_RETURN0},
    ztkeeper::{ADD_TO_MAP, GET_GOAL_TEXT as KEEPER_GOAL_TEXT},
    ztmaint::{DO_CONDITIONALS, GET_GOAL_TEXT as MAINT_GOAL_TEXT},
    ztstaff::{CLEAR_GOAL, DO_AMBIENT_ANIMS, DRAW_AIINFO as STAFF_DRAW_AIINFO, FORCE_UIUPDATE, GET_GOAL_TEXT as STAFF_GOAL_TEXT, INTO_NEW_TILE, UPDATE_GOALS},
};

use super::ztguide_habitats::{fake_viewing_area, viewing_area_slots};
use super::real_unit::{live_animal_types, owned_ambient_state, place_at, sample_tiles, with_rand_seed};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::fake_object::{class, FakeObject};
use crate::reimplementation_tests::harness::{finish_test, with_ports_off};
use crate::util::{function_at, get_from_memory, save_to_memory};
use crate::vanilla_list;
use crate::vanilla_string;
use crate::ztshowmgr::ztshowmgr::lock_show_store;
use crate::ztunit::live_support::intercept;

pub(super) const PORTS: &[&str] = &["ztstaff", "ztguide", "ztkeeper", "ztmaint", "zthelicopter", "ztunit", "bfunit", "bfentity"];
/// The staff family's own ports, for the forwarders whose `ZTUnit` callee both poles stub.
const STAFF_PORTS: &[&str] = &["ztstaff", "ztguide", "ztkeeper", "ztmaint", "zthelicopter"];
const MAX_FAILURES: usize = 30;

const STAFF_VTABLE: u32 = 0x62ed84;
const KEEPER_VTABLE: u32 = 0x62f3e4;
const MAINT_VTABLE: u32 = 0x62ea54;
const GUIDE_VTABLE: u32 = 0x62f714;
const HELICOPTER_VTABLE: u32 = 0x62f0b4;
/// The class outside the staff family whose `+0x44` holds the constant virtual.
const OTHER_VTABLE: u32 = 0x63536c;

const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const GOAL: u32 = 0x170;
const STATE: u32 = 0x174;
const COG_TARGET_ID: u32 = 0x17c;
const COG_TARGET_TILE: u32 = 0x180;
const TARGET_TILE: u32 = 0x234;
const PREDATOR_CHECK: u32 = 0x24c;
const SHOW_ID: u32 = 0x254;
const COUNTDOWN: u32 = 0x28c;
const BEHAVIOR_NAME: u32 = 0x54;
const TILE_FLAGS_85: u32 = 0x85;

const ANIMAL_TAG_RVA: u32 = 0x0023_8690;
const WORLD_MGR_RVA: u32 = 0x0023_8040;
const STAFF_PANEL_DIRTY_RVA: u32 = 0x0023_885c;
const STAFF_LIST_RVA: u32 = 0x0023_9474;
const FAKE_SHOW_ID: u16 = 0xfff0;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn word(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

/// One fixture of each staff class, built by vanilla's constructors.
pub(super) struct Staff {
    pub(super) staff: u32,
    pub(super) keeper: u32,
    pub(super) maint: u32,
    pub(super) guide: u32,
    pub(super) helicopter: u32,
}

impl Staff {
    /// `None` when the live zoo lacks one of the types.
    pub(super) fn build() -> Option<Self> {
        let keeper_type = crate::ztkeeper::live_support::find_keeper_type()?;
        let maint_type = crate::ztmaint::live_support::find_maint_type()?;
        let guide_type = crate::ztguide::live_support::find_guide_type()?;
        let helicopter_type = crate::zthelicopter::live_support::find_helicopter_type()?;
        Some(Self {
            staff: crate::ztstaff::live_support::build_standalone_staff(keeper_type).0,
            keeper: crate::ztkeeper::live_support::build_standalone_keeper(keeper_type).0,
            maint: crate::ztmaint::live_support::build_standalone_maint(maint_type).0,
            guide: crate::ztguide::live_support::build_standalone_guide(guide_type).0,
            helicopter: crate::zthelicopter::live_support::build_standalone_helicopter(helicopter_type).0,
        })
    }

    /// `(class, unit)` in `ZTStaff`, `ZTKeeper`, `ZTMaint`, `ZTGuide`, `ZTHelicopter` order.
    pub(super) fn all(&self) -> [(&'static str, u32); 5] {
        [("ZTStaff", self.staff), ("ZTKeeper", self.keeper), ("ZTMaint", self.maint), ("ZTGuide", self.guide), ("ZTHelicopter", self.helicopter)]
    }

    pub(super) fn destroy(self) {
        crate::zthelicopter::live_support::destroy_standalone_helicopter(crate::zthelicopter::ZTHelicopter(self.helicopter));
        crate::ztguide::live_support::destroy_standalone_guide(crate::ztguide::ZTGuide(self.guide));
        crate::ztmaint::live_support::destroy_standalone_maint(crate::ztmaint::ZTMaint(self.maint));
        crate::ztkeeper::live_support::destroy_standalone_keeper(crate::ztkeeper::ZTKeeper(self.keeper));
        crate::ztstaff::live_support::destroy_standalone_staff(crate::ztstaff::ZTStaff(self.staff));
    }
}

/// Runs `body` with `writes` (`(address, value)` words) in place, then puts the old words back.
fn with_words<R>(writes: &[(u32, u32)], body: impl FnOnce() -> R) -> R {
    let saved: Vec<u32> = writes.iter().map(|&(address, _)| word(address)).collect();
    for &(address, value) in writes {
        save_to_memory(address, value);
    }
    let result = body();
    for (&(address, _), value) in writes.iter().zip(saved).rev() {
        save_to_memory(address, value);
    }
    result
}

/// What `getGoalText` left in its out string: `(text, capacity, terminator, returned the out pointer)`.
type Text = (Vec<u8>, u32, u8, bool);

fn goal_text(address: u32, unit: u32) -> Text {
    let target: extern "thiscall" fn(u32, u32) -> u32 = unsafe { function_at(address) };
    let mut out = [0xcdcd_cdcdu32; 3];
    let string = out.as_mut_ptr() as u32;
    let returned = target(unit, string);
    let [begin, _, capacity]: [u32; 3] = get_from_memory(string);
    let end = word(string + 4);
    let result = (vanilla_string::object_bytes(string), capacity.wrapping_sub(begin), get_from_memory(end), returned == string);
    vanilla_string::free_buffer(string);
    result
}

/// One `getGoalText` call: the unit and the words set for it.
struct TextCase {
    label: String,
    real: u32,
    port: u32,
    unit: u32,
    writes: Vec<(u32, u32)>,
    seed: u32,
}

impl TextCase {
    fn run(&self, address: u32) -> Text {
        with_words(&self.writes, || with_rand_seed(self.seed, || goal_text(address, self.unit)))
    }
}

/// Live entity ids by whether the entity is an animal: `(animal entity, another entity's id)`.
fn live_animal_and_other() -> (Option<u32>, u32) {
    let world = globals().ztworldmgr();
    let tag = module_address(ANIMAL_TAG_RVA);
    let is_animal = |entity: u32| {
        let entity_type = word(entity + ENTITY_TYPE);
        let is_cast_class: extern "thiscall" fn(u32, u32) -> u8 = unsafe { function_at(word(word(entity_type) + 0x1c)) };
        is_cast_class(entity_type, tag) != 0
    };
    let entities: Vec<u32> = (world.entity_array_start()..world.entity_array_end()).step_by(4).map(word).filter(|&entity| entity != 0 && word(entity + ENTITY_TYPE) != 0).collect();
    let animal = entities.iter().copied().find(|&entity| is_animal(entity));
    let other = entities.iter().copied().find(|&entity| !is_animal(entity)).map_or(0, |entity| word(entity + ENTITY_ID));
    (animal, other)
}

/// The texts of every class over its goals, cog goal states and targets.
fn compare_goal_texts(staff: &Staff, failures: &mut Vec<String>) -> String {
    let (animal, other_id) = live_animal_and_other();
    let Some(animal) = animal else {
        failures.push("getGoalText: the live world holds no animal".to_string());
        return String::new();
    };
    let animal_id = word(animal + ENTITY_ID);
    let ids = [animal_id, other_id, 0];
    macro_rules! poles {
        ($definition:expr) => {
            (unsafe { $definition.vanilla() } as usize as u32, unsafe { $definition.hooked() } as usize as u32)
        };
    }
    let mut cases: Vec<TextCase> = Vec::new();
    let mut case = |label: String, (real, port): (u32, u32), unit: u32, writes: Vec<(u32, u32)>, seed: u32| {
        cases.push(TextCase { label, real, port, unit, writes: writes.into_iter().map(|(offset, value)| (unit + offset, value)).collect(), seed });
    };

    case("ZTStaff".into(), poles!(STAFF_GOAL_TEXT), staff.staff, vec![(GOAL, 0x6f)], 1);

    let goals = [0u32, 1, 0x65, 0x6a, 0x67, 0x68, 0x69, 0x6f, 0x75, 0x76, 0x77, 0x7e, 0x7f];
    let tiles: Vec<u32> = {
        let world = globals().ztworldmgr();
        let habitats = globals().zthabitatmgr();
        let all = || (0..world.map_y_size).flat_map(move |y| (0..world.map_x_size).map(move |x| (x, y)));
        let inside = all().filter(|&(x, y)| habitats.get_habitat_ptr(x as i32, y as i32) != 0).step_by(37).take(6);
        inside.chain(sample_tiles(4)).map(|(x, y)| world.get_tile_ptr(x, y)).collect()
    };
    for &goal in &goals {
        for id in ids {
            case(format!("ZTHelicopter goal {goal:#x} animal {id}"), poles!(HELICOPTER_GOAL_TEXT), staff.helicopter, vec![(GOAL, goal), (crate::ztstaff::staff_offsets::ESCAPED_ANIMAL, id)], 1);
        }
    }
    for state in 0..=0x1cu32 {
        for &goal in &goals {
            let writes = vec![(GOAL, goal), (STATE, state)];
            case(format!("ZTMaint goal {goal:#x} state {state:#x}"), poles!(MAINT_GOAL_TEXT), staff.maint, writes.clone(), 1);
            // The goals that read the target tile or the show are covered below with their targets set.
            if [0x65, 0x7e].contains(&goal) || state == 0x13 {
                continue;
            }
            for id in ids {
                let mut writes = writes.clone();
                writes.extend([(COG_TARGET_ID, id), (crate::ztstaff::staff_offsets::ESCAPED_ANIMAL, id)]);
                case(format!("ZTKeeper goal {goal:#x} state {state:#x} target {id}"), poles!(KEEPER_GOAL_TEXT), staff.keeper, writes, 1);
            }
        }
    }
    for &tile in &tiles {
        for goal in [0x65u32, 0x7e] {
            case(format!("ZTKeeper goal {goal:#x} tile {tile:#x}"), poles!(KEEPER_GOAL_TEXT), staff.keeper, vec![(GOAL, goal), (STATE, 0), (TARGET_TILE, tile)], 1);
        }
    }

    // The one keeper type with its own text for states 5 and 6.
    let mut type_vtable = Box::new([0u32; 0x40]);
    extern "thiscall" fn specialist_type_id(_this: u32) -> u32 {
        0x254f
    }
    type_vtable[0x20 / 4] = specialist_type_id as *const () as u32;
    let specialist_type = Box::new(type_vtable.as_ptr() as u32);
    for state in [5u32, 6] {
        let writes = vec![(GOAL, 0), (STATE, state), (ENTITY_TYPE, &*specialist_type as *const u32 as u32)];
        case(format!("ZTKeeper specialist state {state}"), poles!(KEEPER_GOAL_TEXT), staff.keeper, writes, 1);
    }

    // A show whose current species is a live animal type, an unknown type, or none.
    let species_ids: Vec<u32> = live_animal_types(2)
        .into_iter()
        .map(|animal_type| {
            let type_id: extern "thiscall" fn(u32) -> u32 = unsafe { function_at(word(word(animal_type) + 0x20)) };
            type_id(animal_type)
        })
        .collect();
    let species: Vec<u32> = species_ids.iter().copied().chain([0x0fff_fff0]).collect();
    let mut shows: Vec<Box<[u32; 0x2c]>> = Vec::new();
    for (count, index) in [(0usize, 0u32), (species.len(), 0), (species.len(), 1), (species.len(), species.len() as u32 - 1)] {
        let mut show = Box::new([0u32; 0x2c]);
        let begin = species.as_ptr() as u32;
        show[0x50 / 4] = begin;
        show[0x54 / 4] = begin + count as u32 * 4;
        show[0xa4 / 4] = index;
        shows.push(show);
    }
    // `u16` show id in the low half, the tank mode in the next word left as it is.
    let show_word = |id: u16| (word(staff.keeper + SHOW_ID) & 0xffff_0000) | u32::from(id);
    let mut show_cases = Vec::new();
    for (number, _) in shows.iter().enumerate() {
        let id = FAKE_SHOW_ID + number as u16;
        case(format!("ZTKeeper show {number}"), poles!(KEEPER_GOAL_TEXT), staff.keeper, vec![(GOAL, 0), (STATE, 0x13), (SHOW_ID, show_word(id))], 1);
        show_cases.push(id);
    }
    case("ZTKeeper no show".into(), poles!(KEEPER_GOAL_TEXT), staff.keeper, vec![(GOAL, 0), (STATE, 0x13), (SHOW_ID, show_word(FAKE_SHOW_ID - 1))], 1);

    static SPEAK: [u8; 7] = *b"bSpeak\0";
    let speak = SPEAK.as_ptr() as u32;
    for goal in [0u32, 1, 0x76, 0x77] {
        for speaking in [false, true] {
            let mut writes = vec![(GOAL, goal), (COG_TARGET_TILE, 0)];
            if speaking {
                writes.extend([(BEHAVIOR_NAME, speak), (BEHAVIOR_NAME + 4, speak + 6)]);
            }
            case(format!("ZTGuide goal {goal:#x} speaking {speaking}"), poles!(GUIDE_GOAL_TEXT), staff.guide, writes, 1);
        }
    }
    // Viewing areas planted in every slot of two tiles: an exhibit's, and the world habitat's.
    let habitats: Vec<u32> = {
        let exhibits = globals().zthabitatmgr().exhibit_array();
        let all: Vec<u32> = (0..exhibits.len()).map(|index| exhibits.get_ptr(index)).collect();
        let is_world = |habitat: u32| get_from_memory::<u8>(habitat + 0x2c) != 0;
        let world_habitat = {
            let world = globals().ztworldmgr();
            let manager = globals().zthabitatmgr();
            (0..world.map_y_size)
                .flat_map(|y| (0..world.map_x_size).map(move |x| (x, y)))
                .map(|(x, y)| manager.get_habitat_ptr(x as i32, y as i32))
                .find(|&habitat| habitat != 0 && is_world(habitat))
        };
        all.iter().copied().find(|&habitat| !is_world(habitat)).into_iter().chain(world_habitat).collect()
    };
    let mut planted = Vec::new();
    let mut guide_tiles = vec![0];
    for (number, (x, y)) in sample_tiles(5).into_iter().enumerate().skip(1) {
        let slots = viewing_area_slots(x, y);
        if let Some(&habitat) = habitats.get(number - 1) {
            let area = fake_viewing_area(habitat, true);
            for slot in 0..8 {
                planted.push((slots + slot * 4, area));
            }
        }
        guide_tiles.push(globals().ztworldmgr().get_tile_ptr(x, y));
    }
    for &tile in &guide_tiles {
        for seed in [1u32, 2, 3, 77] {
            case(format!("ZTGuide guiding at tile {tile:#x} seed {seed}"), poles!(GUIDE_GOAL_TEXT), staff.guide, vec![(GOAL, 0x76), (COG_TARGET_TILE, tile)], seed);
        }
    }
    let saved_slots: Vec<u32> = planted.iter().map(|&(address, _)| word(address)).collect();
    for &(address, area) in &planted {
        save_to_memory(address, area);
    }

    for (&id, show) in show_cases.iter().zip(&shows) {
        lock_show_store().registered_shows.insert(id, show.as_ptr() as u32);
    }
    let flags = [0u8, 1];
    let saved_flag: u8 = get_from_memory(animal + crate::ztanimal::animal_offsets::EGG);
    let (mut compared, mut texts) = (0, std::collections::BTreeSet::new());
    for flag in flags {
        save_to_memory(animal + crate::ztanimal::animal_offsets::EGG, flag);
        let real: Vec<Text> = with_ports_off(PORTS, || cases.iter().map(|case| case.run(case.real)).collect());
        for (case, real) in cases.iter().zip(real) {
            let port = case.run(case.port);
            compared += 1;
            texts.insert(real.0.clone());
            if real != port && failures.len() < MAX_FAILURES {
                let text = |result: &Text| format!("{:?} capacity {} end {} out {}", String::from_utf8_lossy(&result.0), result.1, result.2, result.3);
                failures.push(format!("getGoalText {}: real {} port {}", case.label, text(&real), text(&port)));
            }
        }
    }
    save_to_memory(animal + crate::ztanimal::animal_offsets::EGG, saved_flag);
    for id in show_cases {
        lock_show_store().registered_shows.remove(&id);
    }

    // The shows and the guided habitats must have reached their own texts, not only the empty or missing ones.
    let show_text = |number: u16| {
        let case = cases.iter().find(|case| case.label == format!("ZTKeeper show {number}"));
        lock_show_store().registered_shows.insert(FAKE_SHOW_ID + number, shows[number as usize].as_ptr() as u32);
        let text = case.map(|case| case.run(case.port).0);
        lock_show_store().registered_shows.remove(&(FAKE_SHOW_ID + number));
        text
    };
    if show_text(1) == show_text(0) {
        failures.push(format!("getGoalText: no show case named a species (ids {species_ids:x?})"));
    }
    let guided = cases.iter().filter(|case| case.label.starts_with("ZTGuide guiding")).filter(|case| !case.run(case.port).0.is_empty()).count();
    if guided == 0 {
        failures.push(format!("getGoalText: no guide case reached a habitat (habitats {habitats:x?})"));
    }
    for (&(address, _), value) in planted.iter().zip(saved_slots) {
        save_to_memory(address, value);
    }
    if texts.len() < 20 {
        failures.push(format!("getGoalText: only {} distinct texts", texts.len()));
    }
    format!("{compared} goal texts ({} distinct, {guided} guided habitats)", texts.len())
}

static FORWARDED: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

fn record_update_goals(unit: u32) -> bool {
    FORWARDED.lock().unwrap().push((unit, 0));
    true
}

fn record_into_new_tile(unit: u32, direction: u32) -> bool {
    FORWARDED.lock().unwrap().push((unit, direction));
    true
}

/// `updateGoals` and `intoNewTile` with `ZTUnit`'s ports stubbed: what each pole hands on.
fn compare_forwarded(staff: &Staff, failures: &mut Vec<String>) {
    let take = || std::mem::take(&mut *FORWARDED.lock().unwrap());
    *intercept::UPDATE_GOALS.lock().unwrap() = Some(record_update_goals);
    *intercept::INTO_NEW_TILE.lock().unwrap() = Some(record_into_new_tile);
    for (class, unit) in staff.all() {
        let this = unit as *const u32;
        take();
        with_ports_off(STAFF_PORTS, || unsafe { UPDATE_GOALS.vanilla()(this) });
        let real = take();
        unsafe { UPDATE_GOALS.hooked()(this) };
        let port = take();
        if real != port || real != [(unit, 0)] {
            failures.push(format!("{class} updateGoals: real {real:x?} port {port:x?}"));
        }
        for direction in [0u32, 3, 7] {
            with_ports_off(STAFF_PORTS, || unsafe { INTO_NEW_TILE.vanilla()(this, direction) });
            let real = take();
            unsafe { INTO_NEW_TILE.hooked()(this, direction) };
            let port = take();
            if real != port || real != [(unit, direction)] {
                failures.push(format!("{class} intoNewTile({direction}): real {real:x?} port {port:x?}"));
            }
        }
    }
    *intercept::UPDATE_GOALS.lock().unwrap() = None;
    *intercept::INTO_NEW_TILE.lock().unwrap() = None;
}

/// Whether two words agree: equal, or both heap pointers.
fn equivalent(real: u32, port: u32) -> bool {
    real == port || (crate::reimplementation_tests::tests::load_equivalence::strict_pointer(real) && crate::reimplementation_tests::tests::load_equivalence::strict_pointer(port))
}

/// `clearGoal` and `doAmbientAnims` on twin fixtures.
fn compare_twins(failures: &mut Vec<String>) -> usize {
    let (Some(first), Some(second)) = (Staff::build(), Staff::build()) else {
        return 0;
    };
    let world = globals().ztworldmgr();
    let tiles: Vec<(u32, u32)> = sample_tiles(3);
    let sizes = [0x294u32, 0x2ac, 0x2c4, 0x2a4, 0x2ac];
    let mut ambient_started = 0;
    // A caller's list that would start a behavior of its own if it were handed on.
    static NAME: [u8; 12] = *b"bStaffProbe\0";
    let name = NAME.as_ptr() as u32;
    let entry = [i32::MIN as u32, i32::MAX as u32, name, name + 11, name + 12];
    let begin = entry.as_ptr() as u32;
    let list = [begin, begin + 20, begin + 20];
    for (index, (((class, real), (_, port)), size)) in first.all().into_iter().zip(second.all()).zip(sizes).enumerate() {
        for &(x, y) in &tiles {
            let tile = world.get_tile_ptr(x, y);
            for unit in [real, port] {
                place_at(unit, (x, y));
            }
            // `ZTGuide` overrides `clearGoal`.
            if class != "ZTGuide" {
                let saved_mark: u8 = get_from_memory(tile + TILE_FLAGS_85);
                let run = |unit: u32, target: unsafe extern "thiscall" fn(*const u32)| {
                    save_to_memory(unit + GOAL, 0x69u32);
                    save_to_memory(unit + TARGET_TILE, tile);
                    save_to_memory(tile + TILE_FLAGS_85, saved_mark | 0x4);
                    with_rand_seed(5, || unsafe { target(unit as *const u32) });
                    let mark: u8 = get_from_memory(tile + TILE_FLAGS_85);
                    save_to_memory(tile + TILE_FLAGS_85, saved_mark);
                    mark
                };
                let real_mark = with_ports_off(PORTS, || run(real, unsafe { CLEAR_GOAL.vanilla() }));
                let port_mark = run(port, unsafe { CLEAR_GOAL.hooked() });
                let differing: Vec<String> = (0..size / 4)
                    .map(|offset| (offset * 4, word(real + offset * 4), word(port + offset * 4)))
                    .filter(|&(_, real, port)| !equivalent(real, port))
                    .map(|(offset, real, port)| format!("+{offset:#x} {real:#x}/{port:#x}"))
                    .collect();
                if (real_mark != port_mark || !differing.is_empty() || word(real + GOAL) == 0x69) && failures.len() < MAX_FAILURES {
                    failures.push(format!("{class} clearGoal at ({x},{y}): mark {real_mark:#x}/{port_mark:#x}, goal {:#x}, {differing:?}", word(real + GOAL)));
                }
            }
            // The helicopter overrides `doAmbientAnims`.
            if index != 4 {
                let before = owned_ambient_state(real);
                with_ports_off(PORTS, || with_rand_seed(9, || unsafe { DO_AMBIENT_ANIMS.vanilla()(real as *const u32, list.as_ptr()) }));
                with_rand_seed(9, || unsafe { DO_AMBIENT_ANIMS.hooked()(port as *const u32, list.as_ptr()) });
                let (real_state, port_state) = (owned_ambient_state(real), owned_ambient_state(port));
                ambient_started += usize::from(real_state != before);
                if real_state != port_state && failures.len() < MAX_FAILURES {
                    failures.push(format!("{class} doAmbientAnims: real {real_state:?} port {port_state:?}"));
                }
            }
        }
    }
    first.destroy();
    second.destroy();
    ambient_started
}

/// The staff panel's dirty byte after `forceUIUpdate` from clear.
fn forced_update(target: unsafe extern "thiscall" fn(*const u32), unit: u32) -> u8 {
    let flag = module_address(STAFF_PANEL_DIRTY_RVA);
    let saved: u8 = get_from_memory(flag);
    save_to_memory(flag, 0u8);
    unsafe { target(unit as *const u32) };
    let after = get_from_memory(flag);
    save_to_memory(flag, saved);
    after
}

static PREDATOR_CALLS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
static PREDATOR_ANSWER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

extern "thiscall" fn record_find_predator(this: u32, argument: u32) -> u32 {
    PREDATOR_CALLS.lock().unwrap().push((this, argument));
    PREDATOR_ANSWER.load(std::sync::atomic::Ordering::SeqCst)
}

/// `ZTMaint::doConditionals` over the countdown, the predator goal and the predator search's answer.
fn compare_conditionals(staff: &Staff, failures: &mut Vec<String>) {
    let maint_type = word(staff.maint + ENTITY_TYPE);
    let mut unit = FakeObject::<class::AnyUnit>::new();
    let mut vtable = vec![0u32; 0x400 / 4];
    vtable[0x2fc / 4] = record_find_predator as *const () as u32;
    unit.write(0, vtable.as_ptr() as u32);
    unit.write(ENTITY_TYPE as usize, maint_type);
    let address = unit.addr();
    for countdown in [0i32, 3] {
        for goal in [0u32, 0x75] {
            for answer in [0u32, 1] {
                PREDATOR_ANSWER.store(answer, std::sync::atomic::Ordering::SeqCst);
                let run = |target: unsafe extern "thiscall" fn(*const i32)| {
                    save_to_memory(address + COUNTDOWN, countdown);
                    save_to_memory(address + GOAL, goal);
                    save_to_memory(address + PREDATOR_CHECK, 0xaau8);
                    PREDATOR_CALLS.lock().unwrap().clear();
                    unsafe { target(address as *const i32) };
                    (word(address + COUNTDOWN), get_from_memory::<u8>(address + PREDATOR_CHECK), std::mem::take(&mut *PREDATOR_CALLS.lock().unwrap()))
                };
                let real = with_ports_off(PORTS, || run(unsafe { DO_CONDITIONALS.vanilla() }));
                let port = run(unsafe { DO_CONDITIONALS.hooked() });
                if real != port && failures.len() < MAX_FAILURES {
                    failures.push(format!("ZTMaint doConditionals countdown {countdown} goal {goal:#x} answer {answer}: real {real:x?} port {port:x?}"));
                }
            }
        }
    }
}

/// `ZTMaint::getTerrainCost` over the tiles around a placed worker.
fn compare_terrain_cost(staff: &Staff, failures: &mut Vec<String>) {
    let world = globals().ztworldmgr();
    let definition = crate::ztmaint::GET_TERRAIN_COST;
    let mut costs = std::collections::BTreeSet::new();
    for (x, y) in sample_tiles(6) {
        place_at(staff.maint, (x, y));
        let tiles: Vec<u32> = sample_tiles(20).into_iter().chain([(x, y)]).map(|(x, y)| world.get_tile_ptr(x, y)).collect();
        let this = staff.maint as *const i32;
        let real: Vec<i32> = with_ports_off(PORTS, || tiles.iter().map(|&tile| unsafe { definition.vanilla()(this, tile as *const u32) }).collect());
        for (&tile, real) in tiles.iter().zip(real) {
            let port = unsafe { definition.hooked()(this, tile as *const u32) };
            costs.insert(real);
            if real != port && failures.len() < MAX_FAILURES {
                failures.push(format!("ZTMaint getTerrainCost from ({x},{y}) to {tile:#x}: real {real} port {port}"));
            }
        }
    }
    if costs.len() < 2 {
        failures.push(format!("ZTMaint getTerrainCost answered only {costs:?}"));
    }
}

/// `ZTKeeper::addToMap`: the result, the tile's and the global staff list, then removal.
fn compare_add_to_map(staff: &Staff, failures: &mut Vec<String>) {
    let world = globals().ztworldmgr();
    let mut listed = 0;
    for (x, y) in sample_tiles(4) {
        let tile = world.get_tile_ptr(x, y);
        let run = |target: unsafe extern "thiscall" fn(*const u32) -> bool| {
            let unit = staff.keeper;
            place_at(unit, (x, y));
            let added = unsafe { target(unit as *const u32) };
            let on_tile = vanilla_list::nodes(word(tile)).any(|node| vanilla_list::value(node) == unit);
            let in_staff = vanilla_list::nodes(word(module_address(STAFF_LIST_RVA))).any(|node| vanilla_list::value(node) == unit);
            if added {
                crate::ztstaff::ZTStaff(unit).remove_from_map(false);
            }
            (added, on_tile, in_staff)
        };
        let real = with_ports_off(&["ztstaff", "ztkeeper"], || run(unsafe { ADD_TO_MAP.vanilla() }));
        let port = run(unsafe { ADD_TO_MAP.hooked() });
        listed += u32::from(real.2);
        if real != port {
            failures.push(format!("ZTKeeper addToMap at ({x},{y}): (added, on tile, in staff list) real {real:?} port {port:?}"));
        }
    }
    if listed == 0 {
        failures.push("ZTKeeper addToMap: no placement reached the staff list".to_string());
    }
}

pub(crate) fn run_staff_virtuals_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STAFF_VIRTUALS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(staff) = Staff::build() else {
        return finish_test(test_name, vec!["the live world lacks a staff type".to_string()], failure_log);
    };
    if word(module_address(WORLD_MGR_RVA)) == 0 {
        return finish_test(test_name, vec!["no world manager".to_string()], failure_log);
    }

    let slots: [(u32, u32, &[u32]); 16] = [
        (STAFF_GOAL_TEXT.address, 0x318, &[STAFF_VTABLE]),
        (KEEPER_GOAL_TEXT.address, 0x318, &[KEEPER_VTABLE]),
        (MAINT_GOAL_TEXT.address, 0x318, &[MAINT_VTABLE]),
        (GUIDE_GOAL_TEXT.address, 0x318, &[GUIDE_VTABLE]),
        (HELICOPTER_GOAL_TEXT.address, 0x318, &[HELICOPTER_VTABLE]),
        (VF_RETURN0.address, 0x324, &[STAFF_VTABLE, MAINT_VTABLE, GUIDE_VTABLE, HELICOPTER_VTABLE]),
        (VF_RETURN0.address, 0x44, &[OTHER_VTABLE]),
        (STAFF_DRAW_AIINFO.address, 0x64, &[STAFF_VTABLE, HELICOPTER_VTABLE]),
        (GUIDE_DRAW_AIINFO.address, 0x64, &[KEEPER_VTABLE, MAINT_VTABLE, GUIDE_VTABLE]),
        (CLEAR_GOAL.address, 0x174, &[STAFF_VTABLE, KEEPER_VTABLE, MAINT_VTABLE, HELICOPTER_VTABLE]),
        (DO_AMBIENT_ANIMS.address, 0x48, &[STAFF_VTABLE, KEEPER_VTABLE, MAINT_VTABLE, GUIDE_VTABLE]),
        (INTO_NEW_TILE.address, 0x150, &[STAFF_VTABLE, KEEPER_VTABLE, MAINT_VTABLE, GUIDE_VTABLE, HELICOPTER_VTABLE]),
        (FORCE_UIUPDATE.address, 0x2d0, &[STAFF_VTABLE, KEEPER_VTABLE, MAINT_VTABLE, GUIDE_VTABLE, HELICOPTER_VTABLE]),
        (UPDATE_GOALS.address, 0x38, &[STAFF_VTABLE]),
        (ADD_TO_MAP.address, 0x74, &[KEEPER_VTABLE]),
        (DO_CONDITIONALS.address, 0x2c, &[MAINT_VTABLE]),
    ];
    for (address, slot, vtables) in slots {
        for &vtable in vtables {
            let held = word(vtable + slot);
            if held != address {
                failures.push(format!("vtable {vtable:#x} slot {slot:#x} holds {held:#x}, not {address:#x}"));
            }
        }
    }

    let texts = compare_goal_texts(&staff, &mut failures);
    compare_forwarded(&staff, &mut failures);
    for (class, unit) in staff.all() {
        let this = unit as *const u32;
        let real = with_ports_off(PORTS, || (forced_update(unsafe { FORCE_UIUPDATE.vanilla() }, unit), unsafe { VF_RETURN0.vanilla()(this, 7) }));
        let port = (forced_update(unsafe { FORCE_UIUPDATE.hooked() }, unit), unsafe { VF_RETURN0.hooked()(this, 7) });
        if real != port {
            failures.push(format!("{class} (forceUIUpdate byte, VF_RETURN0): real {real:?} port {port:?}"));
        }
    }
    let ambient_started = compare_twins(&mut failures);
    if ambient_started == 0 {
        failures.push("doAmbientAnims: no case started a behavior".to_string());
    }
    compare_conditionals(&staff, &mut failures);
    compare_terrain_cost(&staff, &mut failures);
    compare_add_to_map(&staff, &mut failures);
    staff.destroy();

    tracing::info!("{test_name}: {texts}, {ambient_started} ambient starts");
    failures.truncate(MAX_FAILURES);
    finish_test(test_name, failures, failure_log)
}
