//! The methods of units, buildings and fences. All entity handles are one `Entity` userdata, so each method checks the
//! class of its entity.
//!
//! The game keeps a value and a pending change for every need: checks add to the change, and the next status update
//! folds it into the value. The value is what is read here, as the game's panels and predicates do, and writing it drops
//! the pending change.

use std::mem::offset_of;

use field_accessor_as_string_trait::FieldValue;
use mlua::{Table, UserDataMethods, UserDataRef, Value};
use openzt_detour::generated::{ztbuilding::SET_COST, ztthoughtmgr::ADD_THOUGHT};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::FileTimeToSystemTime;

use super::events::date_table;
use super::exhibits::Exhibit;
use super::handles::{class_of_entity, entity_by_id, tile_argument, Entity, EntityType};
use super::{placement, text};
use crate::bfgoal::{BFCogGoal, UNIT_COG_GOAL_OFFSET};
use crate::bfunit::bfunit_offsets;
use crate::encoding_utils::decode_game_text;
use crate::globals::globals;
use crate::util::{get_from_memory, low_byte_bool, ref_from_memory, virtual_method};
use crate::zthabitatmgr::ZTHabitat;
use crate::ztworld::mgr::registries_and_shows::type_satisfies;
use crate::ztanimal::ZTAnimal;
use crate::ztbuilding::ZTBuilding;
use crate::ztguest::{guest_offsets, ZTGuest};
use crate::ztstaff::ZTStaff;

const UNITS: &[&str] = &["animal", "guest", "keeper", "maintenance_worker", "tour_guide", "vehicle"];
const ANIMALS: &[&str] = &["animal"];
const GUESTS: &[&str] = &["guest"];
const ANIMALS_AND_GUESTS: &[&str] = &["animal", "guest"];
const STAFF: &[&str] = &["keeper", "maintenance_worker", "tour_guide"];
const BUILDINGS: &[&str] = &["building"];
const FENCES: &[&str] = &["fence", "tank_wall"];

/// The unit virtual `isDoingShow`.
const SLOT_IS_DOING_SHOW: u32 = 0x22c;

/// Goals below `100` belong to every `BFUnit`, and the game names three of them.
const BASE_GOAL_NAMES: [&str; 3] = ["none", "random", "special"];
const FIRST_ZT_GOAL: i32 = 100;
/// The goals from [`FIRST_ZT_GOAL`] on, after the game's own names for them.
const ZT_GOAL_NAMES: [&str; 35] = [
    "site",
    "habitat",
    "building",
    "go_to_entrance",
    "enter_building",
    "leave_building",
    "do_building",
    "eat",
    "eat_standing",
    "eating_standing",
    "habitat_duties",
    "capturing",
    "gawk",
    "leave",
    "keeper_food",
    "other_food",
    "chase",
    "avoid",
    "viewing_area",
    "guide_duties",
    "maint_duties",
    "sick",
    "drink_water",
    "target_building",
    "surface_breath",
    "trick_food",
    "enter_tank",
    "exit_tank",
    "scenery",
    "do_scenery",
    "return_to_building",
    "recover_from_water",
    "drown_in_water",
    "go_to_show",
    "return_from_show",
];

fn goal_name(id: i32) -> &'static str {
    let name = match id.checked_sub(FIRST_ZT_GOAL) {
        Some(index @ 0..) => ZT_GOAL_NAMES.get(index as usize),
        _ => usize::try_from(id).ok().and_then(|index| BASE_GOAL_NAMES.get(index)),
    };
    name.copied().unwrap_or("unknown")
}

/// A value the game keeps between two bounds of its entity's type, as a ratio of the API.
#[derive(Debug, Clone, Copy)]
pub(super) struct Scale {
    pub minimum: i32,
    pub maximum: i32,
    /// The game's value counts the opposite of the API's quantity.
    pub inverted: bool,
}

impl Scale {
    fn range(self) -> i64 {
        i64::from(self.maximum) - i64::from(self.minimum)
    }

    fn orient(self, ratio: f64) -> f64 {
        if self.inverted { 1.0 - ratio } else { ratio }
    }

    /// `0.0` for a type whose bounds leave no range.
    pub(super) fn ratio(self, value: i32) -> f64 {
        if self.range() <= 0 {
            return 0.0;
        }
        let above = i64::from(value) - i64::from(self.minimum);
        self.orient((above as f64 / self.range() as f64).clamp(0.0, 1.0))
    }

    /// The game's value nearest to `ratio`, `None` outside `0.0..=1.0`.
    pub(super) fn value(self, ratio: f64) -> Option<i32> {
        if !(0.0..=1.0).contains(&ratio) {
            return None;
        }
        let above = (self.orient(ratio) * self.range().max(0) as f64).round() as i64;
        i32::try_from(i64::from(self.minimum) + above).ok()
    }
}

#[derive(Debug, Clone, Copy)]
enum Need {
    Happiness,
    Hunger,
    Health,
    Thirst,
    Bathroom,
    Energy,
}

/// The game's value of a ratio a script writes.
pub(super) fn written(scale: Scale, ratio: f64) -> mlua::Result<i32> {
    scale.value(ratio).ok_or_else(|| mlua::Error::runtime(format!("a ratio is 0 to 1, not {ratio}")))
}

impl Need {
    fn setter_name(self) -> &'static str {
        match self {
            Need::Happiness => "set_happiness",
            Need::Hunger => "set_hunger",
            Need::Health => "set_health",
            Need::Thirst => "set_thirst",
            Need::Bathroom => "set_bathroom",
            Need::Energy => "set_energy",
        }
    }

    /// Writes `value`, in the game's numbers, to an entity of one of [`Self::classes`].
    fn write(self, entity: u32, class: &str, value: i32) {
        let (animal, guest) = (ZTAnimal(entity), ZTGuest(entity));
        match (self, class) {
            (Need::Happiness, "animal") => animal.set_happiness(value),
            (Need::Hunger, "animal") => animal.set_hunger(value),
            (Need::Health, _) => animal.set_health(value),
            (Need::Happiness, _) => guest.set_need(guest_offsets::HAPPINESS, value),
            (Need::Hunger, _) => guest.set_need(guest_offsets::HUNGER, value),
            (Need::Thirst, _) => guest.set_need(guest_offsets::THIRST, value),
            (Need::Bathroom, _) => guest.set_need(guest_offsets::BATHROOM, value),
            (Need::Energy, _) => guest.set_need(guest_offsets::ENERGY, value),
        }
    }

    fn scale(self, minimum: i32, maximum: i32) -> Scale {
        Scale { minimum, maximum, inverted: matches!(self, Need::Energy) }
    }

    fn name(self) -> &'static str {
        match self {
            Need::Happiness => "happiness",
            Need::Hunger => "hunger",
            Need::Health => "health",
            Need::Thirst => "thirst",
            Need::Bathroom => "bathroom",
            Need::Energy => "energy",
        }
    }

    fn classes(self) -> &'static [&'static str] {
        match self {
            Need::Happiness | Need::Hunger => ANIMALS_AND_GUESTS,
            Need::Health => ANIMALS,
            Need::Thirst | Need::Bathroom | Need::Energy => GUESTS,
        }
    }

    /// `(value, minimum, maximum)` in the game's numbers, for an entity of one of [`Self::classes`].
    fn bounded(self, entity: u32, class: &str) -> Option<(i32, i32, i32)> {
        let (animal, guest) = (ZTAnimal(entity), ZTGuest(entity));
        match (self, class) {
            (Need::Happiness, "animal") => animal.happiness_bounded(),
            (Need::Hunger, "animal") => animal.hunger_bounded(),
            (Need::Health, _) => animal.health_bounded(),
            (Need::Happiness, _) => guest.happiness_bounded(),
            (Need::Hunger, _) => guest.hunger_bounded(),
            (Need::Thirst, _) => guest.thirst_bounded(),
            (Need::Bathroom, _) => guest.bathroom_bounded(),
            (Need::Energy, _) => guest.tiredness_bounded(),
        }
    }
}

/// An animal's happiness as `Animal:happiness` gives it, `None` for one without a type.
pub(super) fn animal_happiness(animal: u32) -> Option<f64> {
    let (value, minimum, maximum) = Need::Happiness.bounded(animal, "animal")?;
    Some(Scale { minimum, maximum, inverted: false }.ratio(value))
}

/// The address and class of `entity`, which has to be of one of `classes`.
fn of_class(entity: &Entity, classes: &[&str], method: &str) -> mlua::Result<(u32, &'static str)> {
    let address = entity.address()?;
    match class_of_entity(address) {
        Some(class) if classes.contains(&class) => Ok((address, class)),
        class => Err(mlua::Error::runtime(format!(
            "`{method}` is for {}, and entity {} is of class {}",
            classes.join(", "),
            entity.id,
            class.unwrap_or("none")
        ))),
    }
}

fn animal(entity: &Entity, method: &str) -> mlua::Result<ZTAnimal> {
    Ok(ZTAnimal(of_class(entity, ANIMALS, method)?.0))
}

fn guest(entity: &Entity, method: &str) -> mlua::Result<ZTGuest> {
    Ok(ZTGuest(of_class(entity, GUESTS, method)?.0))
}

fn building(entity: &Entity, method: &str) -> mlua::Result<ZTBuilding> {
    Ok(ZTBuilding(of_class(entity, BUILDINGS, method)?.0))
}

/// The entity the unit is acting on: that of its sub-goal where it has one, else that of its goal.
fn target_of(unit: u32) -> Option<Entity> {
    let cog_goal = unit + UNIT_COG_GOAL_OFFSET;
    [offset_of!(BFCogGoal, sub_target_id), offset_of!(BFCogGoal, target_id)]
        .into_iter()
        .map(|offset| get_from_memory::<u32>(cog_goal + offset as u32))
        .filter(|&id| id != 0)
        .find_map(entity_by_id)
}

/// The entity with `id` when it is of one of `classes`.
fn entity_of_class(id: u32, classes: &[&str]) -> Option<Entity> {
    if id == 0 {
        return None;
    }
    entity_by_id(id).filter(|entity| of_class(entity, classes, "").is_ok())
}

/// The name of the animal species `id`, as `EntityType:type_name` gives it.
fn species_name(id: u32) -> Option<String> {
    let entity_type = crate::ztanimaltype::type_from_id(id);
    (entity_type != 0).then(|| EntityType::of(entity_type).type_name)
}

/// A fence's condition: `1.0` for one which does not wear, `0.0` once broken.
fn condition_ratio(broken: bool, condition: i32, life: i32) -> f64 {
    if broken {
        0.0
    } else if life <= 0 {
        1.0
    } else {
        Scale { minimum: 0, maximum: life, inverted: false }.ratio(condition)
    }
}

fn calendar_date([low, high]: [u32; 2]) -> mlua::Result<(u16, u16, u16)> {
    let file_time = FILETIME { dwLowDateTime: low, dwHighDateTime: high };
    let mut time = SYSTEMTIME::default();
    // SAFETY: both structures outlive the call.
    unsafe { FileTimeToSystemTime(&file_time, &mut time) }.map_err(mlua::Error::external)?;
    Ok((time.wYear, time.wMonth, time.wDay))
}

fn add_unit_methods<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("goal", |_, this, ()| {
        let (unit, _) = of_class(this, UNITS, "goal")?;
        Ok(goal_name(get_from_memory(unit + bfunit_offsets::GOAL_ID)))
    });
    methods.add_method("target", |_, this, ()| Ok(target_of(of_class(this, UNITS, "target")?.0)));
    methods.add_method("speed", |_, this, ()| {
        let (unit, _) = of_class(this, UNITS, "speed")?;
        Ok(get_from_memory::<u32>(unit + bfunit_offsets::SPEED))
    });
    methods.add_method("is_moving", |_, this, ()| {
        let (unit, _) = of_class(this, UNITS, "is_moving")?;
        Ok(get_from_memory::<u8>(unit + bfunit_offsets::MOVING) != 0)
    });
    methods.add_method("is_in_show", |_, this, ()| {
        let (unit, _) = of_class(this, UNITS, "is_in_show")?;
        // SAFETY: the address is a live unit's, and this runs on the game thread.
        let is_doing_show = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(unit, SLOT_IS_DOING_SHOW) };
        Ok(low_byte_bool(unsafe { is_doing_show(unit) }))
    });
}

fn add_need_methods<M: UserDataMethods<Entity>>(methods: &mut M) {
    for need in [Need::Happiness, Need::Hunger, Need::Health, Need::Thirst, Need::Bathroom, Need::Energy] {
        methods.add_method(need.name(), move |_, this, ()| {
            let (entity, class) = of_class(this, need.classes(), need.name())?;
            let (value, minimum, maximum) = need.bounded(entity, class).ok_or_else(|| mlua::Error::runtime(format!("entity {} has no type", this.id)))?;
            Ok(need.scale(minimum, maximum).ratio(value))
        });
        methods.add_method(need.setter_name(), move |_, this, ratio: f64| {
            let (entity, class) = of_class(this, need.classes(), need.setter_name())?;
            let (_, minimum, maximum) = need.bounded(entity, class).ok_or_else(|| mlua::Error::runtime(format!("entity {} has no type", this.id)))?;
            need.write(entity, class, written(need.scale(minimum, maximum), ratio)?);
            Ok(())
        });
    }
}

fn add_animal_methods<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("gender", |_, this, ()| {
        Ok(match animal(this, "gender")?.gender_text().as_slice() {
            b"Male" => "male",
            b"Female" => "female",
            _ => "none",
        })
    });
    methods.add_method("is_young", |_, this, ()| Ok(animal(this, "is_young")?.is_young()));
    methods.add_method("is_sick", |_, this, ()| Ok(animal(this, "is_sick")?.is_sick()));
    methods.add_method("is_sleeping", |_, this, ()| Ok(animal(this, "is_sleeping")?.is_sleeping()));
    methods.add_method("is_escaped", |_, this, ()| Ok(animal(this, "is_escaped")?.is_escaped()));
    methods.add_method("is_boxed", |_, this, ()| Ok(animal(this, "is_boxed")?.is_boxed()));
    methods.add_method("is_egg", |_, this, ()| Ok(animal(this, "is_egg")?.is_egg() != 0));
    methods.add_method("is_dying", |_, this, ()| Ok(animal(this, "is_dying")?.is_dying()));
    methods.add_method("mate", |_, this, ()| Ok(entity_of_class(animal(this, "mate")?.mate_id(), ANIMALS)));
    methods.add_method("prey", |_, this, ()| {
        let prey = animal(this, "prey")?.get_prey_unit();
        Ok(super::handles::visible_handle(prey))
    });
    methods.add_method("sell_price", |_, this, ()| Ok(f64::from(animal(this, "sell_price")?.get_sell_price())));
}

fn add_guest_methods<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("favourite_species", |_, this, ()| Ok(species_name(guest(this, "favourite_species")?.favourite_species_id())));
    methods.add_method("seen_species", |_, this, ()| {
        let mut seen: Vec<String> = Vec::new();
        for name in guest(this, "seen_species")?.seen_species_ids().into_iter().filter_map(species_name) {
            if !seen.contains(&name) {
                seen.push(name);
            }
        }
        Ok(seen)
    });
    methods.add_method("items", |_, this, ()| {
        let items = guest(this, "items")?.carried_item_ids();
        Ok(items.into_iter().filter_map(crate::ztitem::item_name).map(|name| decode_game_text(&name)).collect::<Vec<_>>())
    });
    methods.add_method("is_leaving", |_, this, ()| Ok(guest(this, "is_leaving")?.is_leaving()));
}

fn add_building_methods<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("price", |_, this, ()| Ok(f64::from(building(this, "price")?.price())));
    methods.add_method("users", |_, this, ()| {
        let users = building(this, "users")?.user_ids();
        Ok(users.into_iter().filter_map(|id| entity_of_class(id, UNITS)).collect::<Vec<_>>())
    });
    methods.add_method("total_user_count", |_, this, ()| Ok(building(this, "total_user_count")?.total_users()));
    methods.add_method("user_count_this_month", |_, this, ()| Ok(building(this, "user_count_this_month")?.this_month_users()));
    methods.add_method("user_count_last_month", |_, this, ()| Ok(building(this, "user_count_last_month")?.last_month_users()));
    methods.add_method("total_income", |_, this, ()| Ok(f64::from(building(this, "total_income")?.total_income())));
    methods.add_method("income_this_month", |_, this, ()| Ok(f64::from(building(this, "income_this_month")?.this_month_income())));
    methods.add_method("income_last_month", |_, this, ()| Ok(f64::from(building(this, "income_last_month")?.last_month_income())));
    methods.add_method("total_upkeep", |_, this, ()| Ok(f64::from(building(this, "total_upkeep")?.total_upkeep())));
    methods.add_method("built_on", |lua, this, ()| date_table(lua, calendar_date(building(this, "built_on")?.construction_date())?));
    methods.add_method("upgrade_level", |_, this, ()| Ok(building(this, "upgrade_level")?.upgrade_index()));
}

fn add_fence_methods<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("is_broken", |_, this, ()| {
        let (fence, _) = of_class(this, FENCES, "is_broken")?;
        // SAFETY: the address is a live fence's.
        Ok(unsafe { crate::ztfence::is_broken(fence) })
    });
    methods.add_method("condition", |_, this, ()| {
        let (fence, _) = of_class(this, FENCES, "condition")?;
        // SAFETY: the address is a live fence's.
        let (broken, bounds) = unsafe { (crate::ztfence::is_broken(fence), crate::ztfence::condition_and_life(fence)) };
        let (condition, life) = bounds.ok_or_else(|| mlua::Error::runtime(format!("entity {} has no fence type", this.id)))?;
        Ok(condition_ratio(broken, condition, life))
    });
}

/// The condition a fence of `life` is given for `ratio` of it, which leaves one of any ratio above `0.0` unbroken.
fn condition_of_ratio(ratio: f64, life: i32) -> mlua::Result<i32> {
    let condition = written(Scale { minimum: 0, maximum: life, inverted: false }, ratio)?;
    Ok(if ratio > 0.0 { condition.max(1) } else { 0 })
}

/// The need of the building which sells the item record at `item`, under which its buyer carries it. A building that
/// satisfies several is taken for the one the item itself changes.
fn need_of_item(item: u32, name: &str) -> Option<&'static [u8]> {
    const HUNGER_DELTA: u32 = 0xc;
    const THIRST_DELTA: u32 = 0x10;
    const TRASH_ITEM_ID: u32 = 0x18a6;
    if get_from_memory::<u32>(item) == TRASH_ITEM_ID {
        return Some(b"trash");
    }
    let changes = |offset| get_from_memory::<i32>(item + offset) != 0;
    let mut needs: [&[u8]; 4] = [b"gift", b"fungift", b"food", b"drink"];
    needs.sort_by_key(|&need| !((need == b"food" && changes(HUNGER_DELTA)) || (need == b"drink" && changes(THIRST_DELTA))));
    super::handles::types_of(Some("building")).find_map(|building| {
        let entity_type = building.resolve().ok()?;
        let sells = building.property("sells").ok()?;
        let FieldValue::List(sold) = sells else { return None };
        if !sold.iter().any(|sold| matches!(sold, FieldValue::Text(sold) if decode_game_text(sold) == name)) {
            return None;
        }
        // SAFETY: the type is loaded.
        needs.into_iter().find(|need| unsafe { type_satisfies(entity_type, need) })
    })
}

fn add_unit_writers<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("walk_to", |_, this, tile: Table| {
        let tile = tile_argument(&tile)?;
        let (unit, class) = of_class(this, UNITS, "walk_to")?;
        placement::walk_to(unit, class, tile)
    });
}

fn add_animal_writers<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("set_sick", |_, this, sick: bool| {
        animal(this, "set_sick")?.set_sick(sick);
        Ok(())
    });
    methods.add_method("kill", |_, this, ()| {
        animal(this, "kill")?.kill();
        Ok(())
    });
}

fn add_guest_writers<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("give_item", |_, this, item: UserDataRef<EntityType>| {
        let guest = guest(this, "give_item")?;
        if item.class != "item" {
            return Err(mlua::Error::runtime(format!("{} is not an item", *item)));
        }
        let record = item.resolve()?;
        Ok(need_of_item(record, &item.type_name).is_some_and(|need| guest.give_item(record, need)))
    });
    methods.add_method("think", |_, this, thought: Value| {
        // The console's strings have no ID to be saved as, so only a text will do here.
        let Value::UserData(thought) = thought else {
            return Err(mlua::Error::runtime("a thought is saved, so it is a text from zoo.text, not a string"));
        };
        let thought = text::borrowed(&thought)?;
        let guest = guest(this, "think")?;
        let manager = globals().ztthoughtmgr_ptr() as *const u32;
        if manager.is_null() {
            return Err(mlua::Error::runtime("this game keeps no thoughts"));
        }
        let id = thought.string_id()?;
        // SAFETY: the manager and the guest are live, and this runs on the game thread.
        unsafe { ADD_THOUGHT.hooked()(manager, id, guest.0 as *const u32, std::ptr::null(), std::ptr::null()) };
        Ok(())
    });
    methods.add_method("leave", |_, this, ()| {
        guest(this, "leave")?.decide_to_leave();
        Ok(())
    });
}

fn staff(entity: &Entity, method: &str) -> mlua::Result<ZTStaff> {
    Ok(ZTStaff(of_class(entity, STAFF, method)?.0))
}

fn add_staff_writers<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("assign", |_, this, exhibit: UserDataRef<Exhibit>| {
        let staff = staff(this, "assign")?;
        let habitat = exhibit.address()?;
        // SAFETY: the address is a live exhibit's.
        let refused = unsafe { ref_from_memory::<ZTHabitat>(habitat) }.block_service(staff.0, true, true);
        if refused == 0 {
            staff.assign_habitat(habitat);
        }
        Ok(staff.is_habitat_assigned(habitat))
    });
    methods.add_method("unassign", |_, this, exhibit: UserDataRef<Exhibit>| {
        staff(this, "unassign")?.remove_assigned_habitat(exhibit.address()?);
        Ok(())
    });
    methods.add_method("fire", |_, this, ()| placement::remove(staff(this, "fire")?.0));
}

fn add_building_writers<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("set_price", |_, this, price: f64| {
        let building = of_class(this, BUILDINGS, "set_price")?.0;
        // Narrowed first: a large enough `f64` becomes infinity.
        if !(price as f32).is_finite() {
            return Err(mlua::Error::runtime(format!("a price is a number, not {}", price as f32)));
        }
        // SAFETY: the address is a live building's; the game keeps the price within the type's limits.
        unsafe { SET_COST.original()(building as *const u32, price as f32) };
        Ok(())
    });
}

fn add_fence_writers<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("break_down", |_, this, ()| {
        let (fence, _) = of_class(this, FENCES, "break_down")?;
        // SAFETY: the address is a live fence's.
        unsafe {
            if !crate::ztfence::is_broken(fence) {
                if !crate::ztfence::can_deteriorate(fence) {
                    return Err(mlua::Error::runtime(format!("entity {} is a fence that does not break", this.id)));
                }
                crate::ztfence::set_broken(fence, true);
            }
        }
        Ok(())
    });
    methods.add_method("repair", |_, this, ()| {
        let (fence, _) = of_class(this, FENCES, "repair")?;
        // SAFETY: the address is a live fence's.
        unsafe { crate::ztfence::set_healthy(fence) };
        Ok(())
    });
    methods.add_method("set_condition", |_, this, ratio: f64| {
        let (fence, _) = of_class(this, FENCES, "set_condition")?;
        // SAFETY: the address is a live fence's.
        unsafe {
            let life = crate::ztfence::condition_and_life(fence).map_or(0, |(_, life)| life);
            if life <= 0 || !(crate::ztfence::is_broken(fence) || crate::ztfence::can_deteriorate(fence)) {
                return Err(mlua::Error::runtime(format!("entity {} is a fence that does not wear", this.id)));
            }
            crate::ztfence::set_condition(fence, condition_of_ratio(ratio, life)?);
        }
        Ok(())
    });
}

fn add_writers<M: UserDataMethods<Entity>>(methods: &mut M) {
    add_unit_writers(methods);
    add_animal_writers(methods);
    add_guest_writers(methods);
    add_staff_writers(methods);
    add_building_writers(methods);
    add_fence_writers(methods);
}

pub(super) fn add_methods<M: UserDataMethods<Entity>>(methods: &mut M) {
    add_writers(methods);
    add_unit_methods(methods);
    add_need_methods(methods);
    add_animal_methods(methods);
    add_guest_methods(methods);
    methods.add_method("monthly_wage", |_, this, ()| Ok(f64::from(ZTStaff(of_class(this, STAFF, "monthly_wage")?.0).monthly_wage())));
    methods.add_method("assigned_exhibits", |_, this, ()| Ok(super::exhibits::assigned_to(of_class(this, STAFF, "assigned_exhibits")?.0)));
    add_building_methods(methods);
    add_fence_methods(methods);
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Scale = Scale { minimum: -100, maximum: 100, inverted: false };
    const INVERTED: Scale = Scale { minimum: 0, maximum: 100, inverted: true };

    #[test]
    fn values_become_ratios_of_their_type_s_range() {
        for (value, expected) in [(-100, 0.0), (0, 0.5), (100, 1.0), (-150, 0.0), (150, 1.0)] {
            assert_eq!(PLAIN.ratio(value), expected, "{value}");
        }
        for (value, expected) in [(0, 1.0), (25, 0.75), (100, 0.0), (-5, 1.0), (120, 0.0)] {
            assert_eq!(INVERTED.ratio(value), expected, "{value}");
        }
        for maximum in [10, 5] {
            assert_eq!(Scale { minimum: 10, maximum, inverted: false }.ratio(10), 0.0, "no range up to {maximum}");
        }
    }

    #[test]
    fn ratios_become_values_of_their_type_s_range() {
        for (ratio, expected) in [(0.0, -100), (0.5, 0), (0.753, 51), (1.0, 100)] {
            assert_eq!(PLAIN.value(ratio), Some(expected), "{ratio}");
        }
        for (ratio, expected) in [(0.0, 100), (0.75, 25), (1.0, 0)] {
            assert_eq!(INVERTED.value(ratio), Some(expected), "{ratio}");
        }
        for ratio in [-0.01, 1.01, f64::NAN] {
            assert_eq!(PLAIN.value(ratio), None, "{ratio}");
        }
        for scale in [PLAIN, INVERTED] {
            for value in scale.minimum..=scale.maximum {
                assert_eq!(scale.value(scale.ratio(value)), Some(value), "{scale:?}");
            }
        }
    }

    #[test]
    fn a_fence_s_condition_is_of_its_life() {
        for (broken, condition, life, expected) in
            [(false, 40, 40, 1.0), (false, 10, 40, 0.25), (false, 0, 40, 0.0), (true, 40, 40, 0.0), (false, 0, 0, 1.0), (true, 0, 0, 0.0)]
        {
            assert_eq!(condition_ratio(broken, condition, life), expected, "{broken} {condition} {life}");
        }
    }

    #[test]
    fn only_a_ratio_of_none_leaves_a_fence_no_condition() {
        for (ratio, expected) in [(0.0, 0), (0.001, 1), (0.25, 10), (1.0, 40)] {
            assert_eq!(condition_of_ratio(ratio, 40).unwrap(), expected, "{ratio}");
        }
        for ratio in [-0.1, 1.1, f64::NAN] {
            assert!(condition_of_ratio(ratio, 40).is_err(), "{ratio}");
        }
    }

    #[test]
    fn goals_go_by_the_game_s_names() {
        for (id, expected) in [(0, "none"), (1, "random"), (2, "special"), (3, "unknown"), (-1, "unknown")] {
            assert_eq!(goal_name(id), expected, "{id}");
        }
        for (id, expected) in [(99, "unknown"), (100, "site"), (113, "leave"), (134, "return_from_show"), (135, "unknown")] {
            assert_eq!(goal_name(id), expected, "{id}");
        }
    }

    #[test]
    fn building_dates_are_calendar_dates() {
        // 2001-01-01 00:00:00 as a FILETIME.
        let ticks: u64 = 126_227_808_000_000_000;
        assert_eq!(calendar_date([ticks as u32, (ticks >> 32) as u32]).unwrap(), (2001, 1, 1));
    }
}
