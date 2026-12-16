//! `ZTScenarioSimpleGoal::eval` and its per-rule arms.
//!
//! `eval` computes the current value of a goal's rule (`rulea` picks the arm, `ruleb`/`arga`/`argb` refine it).
//! Vanilla spreads the arms over one function body and eight tail-called helpers (`eval03`, `eval04`, `eval06`,
//! `eval08`, `eval11`, `eval12`, `eval13`, `eval14`); the macOS build has one function per arm, `eval00` to `eval16`
//! and `eval99`, which is where the inline arms' names come from.
//!
//! Every arm is ported here except `eval06` and the show arms (`eval14` and `rulea` 15), which live next to the state
//! they read (`zthabitat`, [`super`]); `eval` reaches them through their detoured addresses.
//!
//! | `rulea` | arm | reads |
//! |---|---|---|
//! | 0 | `eval00` | `ZooStatus::getStatus` |
//! | 1 | `eval01` | `ZooStatus` and `ZTGameMgr` fields, admission prices, award count |
//! | 2 | `eval02` | every world entity's type id and name |
//! | 3 | `eval03` | habitat counts |
//! | 4 | `eval04` | animal types and per-animal flags |
//! | 5 | `eval05` | habitat ratings of the animals in each habitat |
//! | 6 | `eval06` | animal ratings including neighbour habitats |
//! | 7 | `eval07` | game time |
//! | 8 | `eval08` | whether an entity type is available |
//! | 9 | `eval09` | scenario goals of one class |
//! | 10 | `eval10` | one UI element's visibility |
//! | 11 | `eval11` | a list box selection |
//! | 12 | `eval12` | buildings of one kind |
//! | 13 | `eval13` | completed research |
//! | 14 | `eval14` | shows with enough tricks |
//! | 15 | `eval15` | show income |
//! | 16 | `eval16` | tank heights |
//! | 99 | `eval99` | `arga` |
//!
//! A float result is converted with `ftol_low32`, which is what vanilla's `(int)(longlong)` compiles to.

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfuimgr::GET_ELEMENT_0,
    standalone::CHECK_TRIGGER_ELE,
    uilistbox::GET_ITEM_STRING,
    ztapp::GET_APP,
    ztscenariosimplegoal::EVAL06,
};

use super::{eval_show_income, eval_show_tricks, goals::simple_offsets, goals::KEY_ARGA_RVA};
use crate::{
    globals::{get_module_base, globals},
    ztanimaltype_config,
    util::{ftol_low32, get_from_memory, low_byte_bool, ref_from_memory, virtual_method},
    vanilla_list,
    vanilla_string::{c_string_bytes, object_bytes, VanillaString},
    zthabitat::ZTHabitat,
    ztunit::building_list::BuildingList,
    zoostatus::ZooStatus,
};

pub(crate) const RULEA_STATUS: i32 = 0;
pub(crate) const RULEA_GAME_STATS: i32 = 1;
pub(crate) const RULEA_ENTITY_COUNT: i32 = 2;
pub(crate) const RULEA_HABITATS: i32 = 3;
pub(crate) const RULEA_ANIMALS: i32 = 4;
pub(crate) const RULEA_HABITAT_RATING: i32 = 5;
pub(crate) const RULEA_NEIGHBOUR_RATING: i32 = 6;
pub(crate) const RULEA_TIME: i32 = 7;
pub(crate) const RULEA_AVAILABLE: i32 = 8;
pub(crate) const RULEA_GOAL_CLASS: i32 = 9;
pub(crate) const RULEA_UI_ELEMENT: i32 = 10;
pub(crate) const RULEA_LIST_BOX: i32 = 11;
pub(crate) const RULEA_BUILDINGS: i32 = 12;
pub(crate) const RULEA_RESEARCH: i32 = 13;
pub(crate) const RULEA_SHOW_TRICKS: i32 = 14;
pub(crate) const RULEA_SHOW_INCOME: i32 = 15;
pub(crate) const RULEA_TANK_HEIGHT: i32 = 16;
pub(crate) const RULEA_CONSTANT: i32 = 99;

/// `GLOBAL_BFUIMgr`, an object (not a pointer).
const GLOBAL_BFUIMGR_RVA: u32 = 0x0063_8de0 - 0x40_0000;
/// `GLOBAL_ZTScenarioMgr`, a pointer.
const GLOBAL_ZTSCENARIOMGR_RVA: u32 = 0x0063_8ff8 - 0x40_0000;
/// The head pointer of the node list `eval01` counts for `ruleb` 8.
const GAME_STAT_LIST_RVA: u32 = 0x0063_8fb0 - 0x40_0000;
/// `ZTHabitat`'s tank height, which `ZTTankExhibit::getTankHeight` returns.
const TANK_HEIGHT_OFFSET: u32 = 0x184;
/// The table of building class names `eval12` picks from by `arga`, `{begin, end, capacity}` strings 0x10 apart in
/// no regular order (the row for each `arga` below).
const BUILDING_NAME_RVAS: [u32; 10] = [
    0x0064_66a0 - 0x40_0000,
    0x0064_6700 - 0x40_0000,
    0x0064_66e0 - 0x40_0000,
    0x0064_66c0 - 0x40_0000,
    0x0064_6670 - 0x40_0000,
    0x0064_66f0 - 0x40_0000,
    0x0064_66b0 - 0x40_0000,
    0x0064_6690 - 0x40_0000,
    0x0064_6680 - 0x40_0000,
    0x0064_6650 - 0x40_0000,
];
/// `PTR_DAT_00639280`: the entity name `eval02` matches, four `const char*`s (`m`, `f`, `p`, `y`) indexed by `argb`.
const ENTITY_NAME_TABLE_RVA: u32 = 0x0063_9280 - 0x40_0000;
const ENTITY_NAME_TABLE_LEN: usize = 4;
/// The single-precision constant `getChildAdmissionPrice` multiplies the adult price by (0.5).
const CHILD_ADMISSION_FACTOR_RVA: u32 = 0x0063_0d54 - 0x40_0000;

/// `ZTGameMgr` fields the `rulea` 1 and 7 arms read, which `ZooStatus` embeds at `+0x10`.
mod game_mgr_offsets {
    pub const ZOO_STATUS: u32 = 0x10;
    pub const CASH: u32 = 0xc;
    pub const MONTHS: u32 = 0x15c;
    pub const YEARS: u32 = 0x160;
    pub const ADULT_ADMISSION_PRICE: u32 = ZOO_STATUS + 0x1150;
}

/// Entity and type fields the world-scanning arms read.
mod entity_offsets {
    /// A world entity's `BFEntityType*`.
    pub const ENTITY_TYPE: u32 = 0x128;
    /// The vtable slot of an entity type's id (`eval02`) and of a habitat's `isTank` (`eval16`).
    pub const TYPE_ID_SLOT: u32 = 0x20;
    /// The `std::string` holding an entity type's name.
    pub const TYPE_NAME: u32 = 0xa4;
    /// `ZTAnimalType` fields `eval04`/`eval05` compare: family, genus, species, and two more.
    pub const TYPE_FAMILY: u32 = 0x1e4;
    pub const TYPE_GENUS: u32 = 0x1e8;
    pub const TYPE_SPECIES: u32 = 0x1ec;
    pub const TYPE_FIELD_1F0: u32 = 0x1f0;
    pub const TYPE_FIELD_1F4: u32 = 0x1f4;
    pub const TYPE_FIELD_1F8: u32 = 0x1f8;
    /// A byte of the animal type `eval04`'s last case compares.
    pub const TYPE_BYTE_54: u32 = 0x54;
    /// Bytes of the animal entity `eval04` sums.
    pub const ANIMAL_BYTE_394: u32 = 0x394;
    pub const ANIMAL_BYTE_395: u32 = 0x395;
    pub const ANIMAL_BYTE_3A3: u32 = 0x3a3;
    /// An entity type's "is available" byte (`eval08`), and `BFWorldMgr`'s `getType` slot.
    pub const TYPE_AVAILABLE: u32 = 0xcc;
    pub const WORLD_GET_TYPE_SLOT: u32 = 0xc;
    /// A scenario goal's class id slot (`eval09`).
    pub const GOAL_CLASS_SLOT: u32 = 0x8;
}

/// A `UIElement`'s flags word, whose low bit hides it, and a list box's selected index.
const ELEMENT_FLAGS_OFFSET: u32 = 0x7c;
const LIST_BOX_SELECTION_OFFSET: u32 = 0x37c;
fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn field(goal: u32, offset: u32) -> i32 {
    get_from_memory::<i32>(goal + offset)
}

fn game_mgr() -> u32 {
    globals().ztgamemgr_ptr() as u32
}

/// `GLOBAL_ZTScenarioMgr`'s value.
pub(crate) fn scenario_mgr() -> u32 {
    get_from_memory(base() + GLOBAL_ZTSCENARIOMGR_RVA)
}

/// Every animal-type field `eval04`/`eval05`/`eval06` can filter on, by the goal's `ruleb` (1 to 6) in `eval05`/`eval06`.
fn habitat_rating_type_field(kind: i32) -> Option<u32> {
    use entity_offsets::*;
    match kind {
        1 => Some(TYPE_FAMILY),
        2 => Some(TYPE_GENUS),
        3 => Some(TYPE_SPECIES),
        4 => Some(TYPE_FIELD_1F4),
        5 => Some(TYPE_FIELD_1F8),
        6 => Some(TYPE_FIELD_1F0),
        _ => None,
    }
}

/// `ZTScenarioSimpleGoal::eval` (`0x0041d665`).
pub(crate) fn eval_goal(goal: u32) -> i32 {
    match field(goal, simple_offsets::RULEA) {
        RULEA_STATUS => eval00(goal),
        RULEA_GAME_STATS => eval01(goal),
        RULEA_ENTITY_COUNT => eval02(goal),
        RULEA_HABITATS => eval03(goal),
        RULEA_ANIMALS => eval04(goal),
        RULEA_HABITAT_RATING => eval05(goal),
        RULEA_NEIGHBOUR_RATING => unsafe { EVAL06.hooked()(goal as i32) },
        RULEA_TIME => eval07(goal),
        RULEA_AVAILABLE => eval08(goal) as i32,
        RULEA_GOAL_CLASS => eval09(goal),
        RULEA_UI_ELEMENT => eval10(goal),
        RULEA_LIST_BOX => eval11(goal) as i32,
        RULEA_BUILDINGS => eval12(goal) as i32,
        RULEA_RESEARCH => eval13(goal),
        RULEA_SHOW_TRICKS => eval_show_tricks(goal),
        RULEA_SHOW_INCOME => eval_show_income(goal),
        RULEA_TANK_HEIGHT => eval16(goal),
        RULEA_CONSTANT => eval99(goal),
        _ => 0,
    }
}

/// `eval00`: `ZooStatus::getStatus(ruleb, arga, -1)` truncated.
pub(crate) fn eval00(goal: u32) -> i32 {
    let status = unsafe { ref_from_memory::<ZooStatus>((game_mgr() + game_mgr_offsets::ZOO_STATUS) as *const u32) };
    ftol_low32(status.get_status(field(goal, simple_offsets::RULEB), field(goal, simple_offsets::ARGA), -1))
}

/// Months plus twelve times years, as the game mgr stores the elapsed time.
pub(crate) fn elapsed_months() -> i32 {
    let game_mgr = game_mgr();
    field(game_mgr, game_mgr_offsets::MONTHS).wrapping_add(field(game_mgr, game_mgr_offsets::YEARS).wrapping_mul(12))
}

/// `eval01`: a stored game statistic, once `arga` months have elapsed.
pub(crate) fn eval01(goal: u32) -> i32 {
    if elapsed_months() < field(goal, simple_offsets::ARGA) {
        return 0;
    }
    let game_mgr = game_mgr();
    let percent = |offset: u32| field(game_mgr, offset).wrapping_add(100).wrapping_mul(100) / 200;
    match field(goal, simple_offsets::RULEB) {
        0 => percent(0x6c),
        1 => percent(0x70),
        2 => field(game_mgr, 0x2c),
        3 => field(game_mgr, 0x54),
        4 => field(game_mgr, 0x30),
        5 => field(game_mgr, 0x34),
        6 => field(game_mgr, 0x38),
        7 => ftol_low32(get_from_memory::<f32>(game_mgr + game_mgr_offsets::CASH)),
        8 => game_stat_list_len(),
        9 => ftol_low32(adult_admission_price()),
        10 => ftol_low32(adult_admission_price() * get_from_memory::<f32>(base() + CHILD_ADMISSION_FACTOR_RVA)),
        11 => crate::ztawardmgr::earned_count(),
        _ => 0,
    }
}

/// `0x4f6db4`, `ZooStatus::getAdultAdmissionPrice`.
fn adult_admission_price() -> f32 {
    get_from_memory::<f32>(game_mgr() + game_mgr_offsets::ADULT_ADMISSION_PRICE)
}

/// How many nodes the list at `GAME_STAT_LIST_RVA` holds.
fn game_stat_list_len() -> i32 {
    let sentinel: u32 = get_from_memory(base() + GAME_STAT_LIST_RVA);
    vanilla_list::nodes(sentinel).count() as i32
}

/// A world entity's type, when it has one.
fn world_entity_type(entity: u32) -> Option<u32> {
    (entity != 0).then(|| get_from_memory::<u32>(entity + entity_offsets::ENTITY_TYPE)).filter(|&entity_type| entity_type != 0)
}

/// The entity at `index` of the world manager's entity vector. Vanilla reads the vector's start each time round.
fn world_entity(index: u32) -> u32 {
    get_from_memory(globals().ztworldmgr().entity_array_start() + index * 4)
}

fn world_entity_count() -> u32 {
    let world = globals().ztworldmgr();
    world.entity_array_end().wrapping_sub(world.entity_array_start()) >> 2
}

/// The entity type's id, from its virtual method.
fn entity_type_id(entity_type: u32) -> u32 {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity_type, entity_offsets::TYPE_ID_SLOT)(entity_type) }
}

/// `eval02`: entities whose type id is `arga` and/or whose type name is the `argb`th table entry, combined by `ruleb`
/// (0 id, 1 name, 2 both, 3 either).
/// An `argb` outside `0..=3` is treated as a name that matches nothing (so `ruleb` 0 and 3 still count by id, and 1
/// and 2 count nothing): vanilla indexes past the four-entry table at `0x639280` and reads an unrelated word as `char*`.
pub(crate) fn eval02(goal: u32) -> i32 {
    let arga = field(goal, simple_offsets::ARGA) as u32;
    let argb = field(goal, simple_offsets::ARGB);
    let ruleb = field(goal, simple_offsets::RULEB);
    let wanted_name = usize::try_from(argb)
        .ok()
        .filter(|&index| index < ENTITY_NAME_TABLE_LEN)
        .map(|index| get_from_memory::<u32>(base() + ENTITY_NAME_TABLE_RVA + (index as u32) * 4));
    let mut count = 0i32;
    for index in 0..world_entity_count() {
        let Some(entity_type) = world_entity_type(world_entity(index)) else {
            continue;
        };
        let id_matches = entity_type_id(entity_type) == arga;
        let name_matches = wanted_name.is_some_and(|name| object_bytes(entity_type + entity_offsets::TYPE_NAME) == c_string_bytes(name));
        count += match ruleb {
            0 => id_matches as i32,
            1 => name_matches as i32,
            2 => (id_matches && name_matches) as i32,
            3 => (id_matches || name_matches) as i32,
            _ => 0,
        };
    }
    count
}

/// `eval03` (`0x0041dcfa`): habitat counts.
pub(crate) fn eval03(goal: u32) -> i32 {
    let habitats = globals().zthabitatmgr();
    match field(goal, simple_offsets::RULEB) {
        0 => habitats.exhibit_array().len() as i32,
        1 => habitats.nonempty_non_world_habitats().len() as i32,
        2 => habitats.get_num_species(),
        3 => habitats.get_num_families(),
        4 => habitats.get_average_habitat_attractiveness(),
        _ => 0,
    }
}

/// `eval04` (`0x004f0ff2`): animals in the world, filtered by type fields (`ruleb` 0 to 9, 19), or by per-animal flag
/// bytes (`ruleb` 10 to 18). Several `ruleb` values also compare `argb`.
pub(crate) fn eval04(goal: u32) -> i32 {
    use entity_offsets::*;
    let ruleb = field(goal, simple_offsets::RULEB);
    let arga = field(goal, simple_offsets::ARGA);
    let argb = field(goal, simple_offsets::ARGB);
    let mut count = 0i32;
    for index in 0..world_entity_count() {
        let animal = world_entity(index);
        if animal == 0 {
            continue;
        }
        let Some(animal_type) = crate::ztanimal::ZTAnimal(animal).animal_type() else {
            continue;
        };
        let type_field = |offset| get_from_memory::<i32>(animal_type + offset);
        let flag = |offset| get_from_memory::<u8>(animal + offset) != 0;
        let (family, genus, species, field_1f0, field_1f4) =
            (type_field(TYPE_FAMILY), type_field(TYPE_GENUS), type_field(TYPE_SPECIES), type_field(TYPE_FIELD_1F0), type_field(TYPE_FIELD_1F4));
        count += match ruleb {
            0 => (family == arga) as i32,
            1 => (genus == arga) as i32,
            2 => (species == arga) as i32,
            3 => (field_1f4 == arga) as i32,
            4 => (field_1f0 == arga) as i32,
            5 => (family == arga && field_1f4 == argb) as i32,
            6 => (genus == arga && field_1f4 == argb) as i32,
            7 => (family == arga && field_1f0 == argb) as i32,
            8 => (genus == arga && field_1f0 == argb) as i32,
            9 => (field_1f0 == arga && field_1f4 == argb) as i32,
            10 => get_from_memory::<u8>(animal + ANIMAL_BYTE_394) as i32,
            11 => (flag(ANIMAL_BYTE_394) && family == arga) as i32,
            12 => (flag(ANIMAL_BYTE_394) && genus == arga) as i32,
            13 => get_from_memory::<u8>(animal + ANIMAL_BYTE_395) as i32,
            14 => (flag(ANIMAL_BYTE_395) && family == arga) as i32,
            15 => (flag(ANIMAL_BYTE_395) && genus == arga) as i32,
            16 => get_from_memory::<u8>(animal + ANIMAL_BYTE_3A3) as i32,
            17 => (flag(ANIMAL_BYTE_3A3) && family == arga) as i32,
            18 => (flag(ANIMAL_BYTE_3A3) && genus == arga) as i32,
            19 => (get_from_memory::<u8>(animal_type + TYPE_BYTE_54) as i32 == arga) as i32,
            _ => 0,
        };
    }
    count
}

/// `eval05`: how many of the habitats that hold animals have an average animal rating of at least `value`, filtered by
/// animal type like `eval06`. The goal's value when every such habitat qualifies (and at least one does), else `0`.
/// Vanilla dereferences a missing animal type under a type filter; the port skips that animal.
pub(crate) fn eval05(goal: u32) -> i32 {
    let ruleb = field(goal, simple_offsets::RULEB);
    let arga = field(goal, simple_offsets::ARGA);
    let value = field(goal, simple_offsets::VALUE);
    let type_field_offset = habitat_rating_type_field(ruleb);

    let mut rated_habitats = 0i32;
    let mut qualifying_habitats = 0i32;
    for habitat in globals().zthabitatmgr().nonempty_non_world_habitats() {
        let animals: Vec<u32> = unsafe { ref_from_memory::<ZTHabitat>(habitat) }.get_all_animals(false).collect();
        let mut counted = 0i32;
        let mut rating_sum = 0i32;
        for animal in animals.into_iter().filter(|&animal| animal != 0) {
            let animal = crate::ztanimal::ZTAnimal(animal);
            if let Some(offset) = type_field_offset
                && animal.animal_type().is_none_or(|animal_type| get_from_memory::<i32>(animal_type + offset) != arga)
            {
                continue;
            }
            counted += 1;
            rating_sum = rating_sum.wrapping_add(animal.habitat_rating());
        }
        if counted > 0 {
            rated_habitats += 1;
            if value <= rating_sum / counted {
                qualifying_habitats += 1;
            }
        }
    }
    if qualifying_habitats > 0 && rated_habitats <= qualifying_habitats {
        value
    } else {
        0
    }
}

/// `eval07`: months (`ruleb` 0), years (1) or both as months (2).
pub(crate) fn eval07(goal: u32) -> i32 {
    let game_mgr = game_mgr();
    match field(goal, simple_offsets::RULEB) {
        0 => field(game_mgr, game_mgr_offsets::MONTHS),
        1 => field(game_mgr, game_mgr_offsets::YEARS),
        2 => elapsed_months(),
        _ => 0,
    }
}

/// `eval08` (`0x0061badd`): the goal's value when entity type `arga` exists and is marked available, else `0`.
pub(crate) fn eval08(goal: u32) -> u32 {
    let world = globals().ztworldmgr_ptr() as u32;
    let entity_type = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, i32) -> u32>(world, entity_offsets::WORLD_GET_TYPE_SLOT)(world, field(goal, simple_offsets::ARGA))
    };
    if entity_type != 0 && get_from_memory::<u8>(entity_type + entity_offsets::TYPE_AVAILABLE) != 0 {
        field(goal, simple_offsets::VALUE) as u32
    } else {
        0
    }
}

/// `eval09`: the scenario manager's goals whose class id (virtual slot `+8`) is `ruleb`.
pub(crate) fn eval09(goal: u32) -> i32 {
    let manager = scenario_mgr();
    let begin: u32 = get_from_memory(manager + 0x34);
    let count = get_from_memory::<u32>(manager + 0x38).wrapping_sub(begin) >> 2;
    let mut matching = 0i32;
    for index in 0..count {
        let begin: u32 = get_from_memory(manager + 0x34);
        let child: u32 = get_from_memory(begin + index * 4);
        if child == 0 {
            continue;
        }
        let class = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(child, entity_offsets::GOAL_CLASS_SLOT)(child) };
        if class == field(goal, simple_offsets::RULEB) as u32 {
            matching += 1;
        }
    }
    matching
}

fn ui_element(id: i32) -> u32 {
    unsafe { GET_ELEMENT_0.hooked()((base() + GLOBAL_BFUIMGR_RVA) as *const u32, id) as u32 }
}

fn trigger_element_enabled(id: i32) -> bool {
    low_byte_bool(unsafe { CHECK_TRIGGER_ELE.hooked()(id) })
}

/// `eval10`: the goal's value while UI element `arga` is shown (`ruleb` 0) or its trigger flag is set (other `ruleb`).
pub(crate) fn eval10(goal: u32) -> i32 {
    let arga = field(goal, simple_offsets::ARGA);
    let active = if field(goal, simple_offsets::RULEB) == 0 {
        let element = ui_element(arga);
        element != 0 && get_from_memory::<u32>(element + ELEMENT_FLAGS_OFFSET) & 1 == 0
    } else {
        trigger_element_enabled(arga)
    };
    if active {
        field(goal, simple_offsets::VALUE)
    } else {
        0
    }
}

/// `eval11` (`0x0061bb06`): `-2` when UI element `arga` is missing or not triggered; otherwise the list box's selected
/// index (`ruleb` 0), or `1` when the selected item's text is string `argb` and `-2` when it is not.
pub(crate) fn eval11(goal: u32) -> u32 {
    const NOT_SELECTED: u32 = -2i32 as u32;
    let arga = field(goal, simple_offsets::ARGA);
    let element = ui_element(arga);
    if element == 0 || !trigger_element_enabled(arga) {
        return NOT_SELECTED;
    }
    let selection = get_from_memory::<u32>(element + LIST_BOX_SELECTION_OFFSET);
    if field(goal, simple_offsets::RULEB) == 0 {
        return selection;
    }
    let mut wanted = [0u8; 512];
    let app = unsafe { GET_APP.hooked()() };
    let length = unsafe { LOAD_STRING.hooked()(app, field(goal, simple_offsets::ARGB) as u32 as *const u32, wanted.as_mut_ptr()) } as i32;
    if length <= 0 {
        return NOT_SELECTED;
    }
    let item = VanillaString::new("");
    let found = unsafe { GET_ITEM_STRING.hooked()(element as *const u32, selection as i32, item.as_ptr()) };
    if !found {
        return NOT_SELECTED;
    }
    let wanted_length = wanted.iter().position(|&byte| byte == 0).unwrap_or(wanted.len());
    if item.bytes() == wanted[..wanted_length] {
        1
    } else {
        NOT_SELECTED
    }
}

/// `eval12` (`0x0061bc41`): over the buildings of class `arga` (a name table), restricted to entity type id `argb` when
/// that is positive, a total of `ruleb`: 0 count; 1/3/5/7/9 the largest of one field, 2/4/6/8/10 the sum of it.
/// The fields are ints at `+0x18c`/`+0x190`/`+0x19c` and floats at `+0x1a0`/`+0x1b0` (truncated).
/// An `arga` outside the ten-entry name table gives `0`: vanilla looks up the empty name instead and crashes in
/// `getBuildingList` (`0x00413e43`) when that lookup yields a bad list.
pub(crate) fn eval12(goal: u32) -> u32 {
    let arga = field(goal, simple_offsets::ARGA);
    let argb = field(goal, simple_offsets::ARGB);
    let ruleb = field(goal, simple_offsets::RULEB);
    let Some(&name_rva) = usize::try_from(arga).ok().and_then(|index| BUILDING_NAME_RVAS.get(index)) else {
        return 0;
    };
    let buildings = BuildingList::named((base() + name_rva) as *const i32);

    let mut total = 0i32;
    for building in buildings.buildings().filter(|&building| building != 0) {
        if argb > 0 {
            let entity_type: u32 = get_from_memory(building + entity_offsets::ENTITY_TYPE);
            if entity_type_id(entity_type) != argb as u32 {
                continue;
            }
        }
        let int_field = |offset| get_from_memory::<i32>(building + offset);
        let truncated_float = |offset| ftol_low32(get_from_memory::<f32>(building + offset));
        let (value, sums) = match ruleb {
            0 => {
                total = total.wrapping_add(1);
                continue;
            }
            1 => (int_field(0x18c), false),
            2 => (int_field(0x18c), true),
            3 => (int_field(0x190), false),
            4 => (int_field(0x190), true),
            5 => (truncated_float(0x1a0), false),
            6 => (truncated_float(0x1a0), true),
            7 => (truncated_float(0x1b0), false),
            8 => (truncated_float(0x1b0), true),
            9 => (int_field(0x19c), false),
            10 => (int_field(0x19c), true),
            _ => continue,
        };
        total = if sums { total.wrapping_add(value) } else { total.max(value) };
    }
    total as u32
}

/// `eval13` (`0x0061bf58`): how many of the research ids in the goal's own `arga` list are completed.
pub(crate) fn eval13(goal: u32) -> i32 {
    let config = get_from_memory::<u32>(goal + simple_offsets::CONFIG);
    let section = get_from_memory::<u32>(goal + simple_offsets::SECTION);
    let ids = unsafe { ztanimaltype_config::int_list(config, section, base() + KEY_ARGA_RVA) };
    let research = globals().ztresearchmgr();
    (0..(ids.end().wrapping_sub(ids.begin()) >> 2))
        .map(|index| get_from_memory::<i32>(ids.begin() + index * 4))
        .filter(|&id| research.is_completed(id))
        .count() as i32
}

/// `eval16`: tanks whose height is at most (`ruleb` 0), at least (1) or exactly (2) `arga`.
pub(crate) fn eval16(goal: u32) -> i32 {
    let habitats = globals().zthabitatmgr();
    let arga = field(goal, simple_offsets::ARGA);
    let ruleb = field(goal, simple_offsets::RULEB);
    let mut count = 0i32;
    for index in 0..habitats.exhibit_array().len() {
        let habitat_ptr = habitats.exhibit_array().get_ptr(index);
        if habitat_ptr == 0 || !unsafe { ref_from_memory::<ZTHabitat>(habitat_ptr) }.is_tank() {
            continue;
        }
        let height = get_from_memory::<i32>(habitat_ptr + TANK_HEIGHT_OFFSET);
        count += match ruleb {
            0 => (height <= arga) as i32,
            1 => (height >= arga) as i32,
            2 => (height == arga) as i32,
            _ => 0,
        };
    }
    count
}

/// `eval99`: the constant `arga`.
pub(crate) fn eval99(goal: u32) -> i32 {
    field(goal, simple_offsets::ARGA)
}
