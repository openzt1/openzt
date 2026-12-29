//! Exhibits and their tanks. The game keeps no identity for an exhibit: it saves none, and rebuilds them from their
//! fences on load. So one is given out here, which lasts as long as the habitat does.
//!
//! What an exhibit holds is what stands on its tiles now. The game's own tallies are refreshed only every few seconds,
//! and reading them through its getters recalculates them, so the animals are counted here as the game counts them.

use std::collections::BTreeMap;
use std::sync::Mutex;

use mlua::{MetaMethod, UserData, UserDataMethods, UserDataRef, Value};

use super::handles::{self, point_table, tile_position, Entity, EntityType};
use super::{text, units};
use crate::bfentity::geometry::get_tile;
use crate::encoding_utils::decode_game_text;
use crate::globals::globals;
use crate::util::{get_from_memory, ref_from_memory};
use crate::vanilla_string::VanillaString;
use crate::zthabitatmgr::{ZTHabitat, ZTTankExhibit};
use crate::ztanimal::ZTAnimal;

/// `ZTHabitat::setDeterioration`'s highest level.
const MAX_DETERIORATION: i32 = 2;

struct Identities {
    last: u32,
    by_habitat: BTreeMap<u32, u32>,
}

impl Identities {
    const fn new() -> Self {
        Identities { last: 0, by_habitat: BTreeMap::new() }
    }

    fn of(&mut self, habitat: u32) -> u32 {
        *self.by_habitat.entry(habitat).or_insert_with(|| {
            self.last += 1;
            self.last
        })
    }

    fn habitat(&self, id: u32) -> Option<u32> {
        self.by_habitat.iter().find(|&(_, &known)| known == id).map(|(&habitat, _)| habitat)
    }

    fn forget(&mut self, habitat: u32) {
        self.by_habitat.remove(&habitat);
    }

    /// Keeps identities up to `highest` from being given out.
    fn reserve(&mut self, highest: u32) {
        self.last = self.last.max(highest);
    }

    /// Gives `habitat` the identity it was saved with.
    fn assign(&mut self, habitat: u32, identity: u32) {
        self.by_habitat.retain(|_, &mut known| known != identity);
        self.by_habitat.insert(habitat, identity);
        self.reserve(identity);
    }
}

static IDENTITIES: Mutex<Identities> = Mutex::new(Identities::new());

/// Drops the identity of the habitat at `habitat`, which is being destroyed, so that another at its address is not
/// taken for it.
pub(crate) fn forget(habitat: u32) {
    IDENTITIES.lock().unwrap().forget(habitat);
}

pub(super) fn handle_of(habitat: u32) -> Exhibit {
    Exhibit::new(IDENTITIES.lock().unwrap().of(habitat))
}

/// The tile a save finds the exhibit of `identity` by: the one `ZTHabitat::save` writes.
pub(super) fn position_of(identity: u32) -> Option<[i32; 2]> {
    let habitat = IDENTITIES.lock().unwrap().habitat(identity)?;
    // SAFETY: an identity is forgotten when its habitat is destroyed, so this one is live.
    let tile = *unsafe { ref_from_memory::<ZTHabitat>(habitat) }.owned_tiles().first()?;
    Some(tile_position(tile))
}

/// Gives the loaded zoo's exhibits at `positions` the identities saved for them, and keeps every identity up to
/// `highest`, which saved data names, from being given to another.
pub(super) fn restore(positions: &BTreeMap<u32, [i32; 2]>, highest: u32) {
    let mut identities = IDENTITIES.lock().unwrap();
    identities.reserve(highest);
    if globals().zthabitatmgr_ptr().is_null() {
        return;
    }
    for (&identity, &[x, y]) in positions {
        let habitat = globals().zthabitatmgr().get_habitat_ptr(x, y);
        if is_exhibit(habitat) {
            identities.assign(habitat, identity);
        }
    }
}

/// Whether `habitat` is an exhibit, rather than none or the one holding the land outside them all.
pub(super) fn is_exhibit(habitat: u32) -> bool {
    // SAFETY: a non-zero habitat of the manager's is live.
    habitat != 0 && unsafe { ref_from_memory::<ZTHabitat>(habitat) }.unknown_flag_0x2c == 0
}

/// Every exhibit's habitat, in the game's order.
fn habitats() -> impl Iterator<Item = u32> {
    let mgr = (!globals().zthabitatmgr_ptr().is_null()).then(|| globals().zthabitatmgr().exhibit_array());
    mgr.into_iter().flat_map(|array| (0..array.len()).map(|index| array.get_ptr(index))).filter(|&habitat| is_exhibit(habitat))
}

pub(super) fn all() -> Vec<Exhibit> {
    habitats().map(handle_of).collect()
}

/// The habitat of the exhibit whose tile the entity at `entity` stands on.
fn habitat_under(entity: u32) -> Option<u32> {
    if globals().zthabitatmgr_ptr().is_null() {
        return None;
    }
    // SAFETY: the address is a live entity's, and this runs on the game thread.
    let tile = unsafe { get_tile(entity) };
    if tile == 0 {
        return None;
    }
    let [x, y] = tile_position(tile);
    Some(globals().zthabitatmgr().get_habitat_ptr(x, y)).filter(|&habitat| is_exhibit(habitat))
}

pub(super) fn exhibit_of(entity: u32) -> Option<Exhibit> {
    habitat_under(entity).map(handle_of)
}

/// The entities of `class` standing in the exhibit at `habitat`.
fn standing_in(habitat: u32, class: &'static str) -> impl Iterator<Item = u32> {
    handles::all_entities().filter(move |&(entity, found)| found == class && habitat_under(entity) == Some(habitat)).map(|(entity, _)| entity)
}

/// The staff's assigned habitats that are exhibits.
pub(super) fn assigned_to(staff: u32) -> Vec<Exhibit> {
    let assigned = crate::ztstaff::ZTStaff(staff).assigned_habitats();
    assigned.into_iter().filter(|&habitat| is_exhibit(habitat)).map(handle_of).collect()
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, count) = values.fold((0.0, 0u32), |(sum, count), value| (sum + value, count + 1));
    if count == 0 { 0.0 } else { sum / f64::from(count) }
}

fn deterioration_ratio(level: u32) -> f64 {
    units::Scale { minimum: 0, maximum: MAX_DETERIORATION, inverted: false }.ratio(level.try_into().unwrap_or(MAX_DETERIORATION))
}

/// An exhibit, by the identity given to its habitat, and the load it was found in.
pub(crate) struct Exhibit {
    pub identity: u32,
    load: u32,
}

impl Exhibit {
    /// The exhibit with `identity` in the world as it is now.
    pub(super) fn new(identity: u32) -> Self {
        Exhibit { identity, load: handles::current_load() }
    }

    /// A handle read from saved state.
    pub(super) fn restored(identity: u32, stale: bool) -> Self {
        Exhibit { identity, load: if stale { handles::NO_LOAD } else { handles::current_load() } }
    }

    /// Whether the handle was made in the world as it is now.
    pub(super) fn is_of_this_load(&self) -> bool {
        self.load == handles::current_load()
    }

    /// The habitat's address, an error when the handle is stale.
    pub(super) fn address(&self) -> mlua::Result<u32> {
        let identity = self.identity;
        if !self.is_of_this_load() {
            return Err(mlua::Error::runtime(format!("exhibit {identity} no longer exists: the zoo has been loaded again since")));
        }
        let habitat = IDENTITIES.lock().unwrap().habitat(identity);
        habitat.ok_or_else(|| mlua::Error::runtime(format!("exhibit {identity} no longer exists")))
    }

    fn habitat(&self) -> mlua::Result<&'static ZTHabitat> {
        // SAFETY: an identity is forgotten when its habitat is destroyed, so this one is live.
        Ok(unsafe { ref_from_memory::<ZTHabitat>(self.address()?) })
    }

    fn members(&self, class: &'static str) -> mlua::Result<Vec<Entity>> {
        Ok(standing_in(self.address()?, class).map(handles::handle_of).collect())
    }

    fn animal_count_where(&self, predicate: fn(ZTAnimal) -> bool) -> mlua::Result<usize> {
        Ok(standing_in(self.address()?, "animal").filter(|&animal| predicate(ZTAnimal(animal))).count())
    }
}

fn add_member_methods<M: UserDataMethods<Exhibit>>(methods: &mut M) {
    methods.add_method("animals", |_, this, ()| this.members("animal"));
    methods.add_method("species", |_, this, ()| {
        let mut species: Vec<String> = Vec::new();
        for animal in standing_in(this.address()?, "animal") {
            let type_name = EntityType::of(get_from_memory(animal + handles::ENTITY_TYPE)).type_name;
            if !species.contains(&type_name) {
                species.push(type_name);
            }
        }
        Ok(species)
    });
    methods.add_method("fences", |_, this, ()| {
        let fences = globals().zthabitatmgr().fences_of(this.address()?);
        Ok(fences.into_iter().filter_map(handles::visible_handle).collect::<Vec<_>>())
    });
    methods.add_method("scenery", |_, this, ()| this.members("scenery"));
    methods.add_method("buildings", |_, this, ()| this.members("building"));
    methods.add_method("keepers", |_, this, ()| {
        let habitat = this.address()?;
        let keepers = handles::all_entities()
            .filter(|&(entity, class)| class == "keeper" && crate::ztstaff::ZTStaff(entity).is_habitat_assigned(habitat));
        Ok(keepers.map(|(entity, _)| handles::handle_of(entity)).collect::<Vec<_>>())
    });
}

fn add_animal_tally_methods<M: UserDataMethods<Exhibit>>(methods: &mut M) {
    methods.add_method("average_happiness", |_, this, ()| Ok(mean(standing_in(this.address()?, "animal").filter_map(units::animal_happiness))));
    methods.add_method("angry_animal_count", |_, this, ()| this.animal_count_where(ZTAnimal::is_angry));
    methods.add_method("sick_animal_count", |_, this, ()| this.animal_count_where(ZTAnimal::is_sick));
    methods.add_method("hungry_animal_count", |_, this, ()| this.animal_count_where(ZTAnimal::is_hungry));
    methods.add_method("attractiveness", |_, this, ()| {
        Ok(standing_in(this.address()?, "animal").map(|animal| i64::from(ZTAnimal(animal).attractiveness())).sum::<i64>())
    });
}

impl UserData for Exhibit {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("exists", |_, this, ()| Ok(this.address().is_ok()));
        methods.add_method("name", |_, this, ()| Ok(decode_game_text(&this.habitat()?.exhibit_name.bytes())));
        methods.add_method("set_name", |lua, this, name: Value| {
            let name = VanillaString::from_bytes(&text::shown_name(lua, &name)?);
            let habitat = this.habitat()?;
            super::sources::renaming_exhibit(this.address()?, || habitat.set_name(name.as_ptr() as u32));
            Ok(())
        });
        methods.add_method("entrance", |lua, this, ()| {
            let tile = this.habitat()?.gate_tile_in_ptr();
            if tile == 0 {
                return Err(mlua::Error::runtime(format!("exhibit {} has no entrance", this.identity)));
            }
            point_table(lua, tile_position(tile))
        });
        methods.add_method("tiles", |lua, this, ()| {
            this.habitat()?.owned_tiles().into_iter().map(|tile| point_table(lua, tile_position(tile))).collect::<mlua::Result<Vec<_>>>()
        });
        add_member_methods(methods);
        add_animal_tally_methods(methods);
        methods.add_method("deterioration", |_, this, ()| Ok(deterioration_ratio(this.habitat()?.deterioration)));
        methods.add_method("total_donations", |_, this, ()| Ok(f64::from(this.habitat()?.total_donations)));
        methods.add_method("donations_this_month", |_, this, ()| Ok(f64::from(this.habitat()?.current_donations)));
        methods.add_method("donations_last_month", |_, this, ()| Ok(f64::from(this.habitat()?.last_donations)));
        methods.add_method("total_upkeep", |_, this, ()| Ok(f64::from(this.habitat()?.total_upkeep)));
        methods.add_method("tank", |_, this, ()| {
            Ok(this.habitat()?.is_tank().then_some(Tank(Exhibit { identity: this.identity, load: this.load })))
        });
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: UserDataRef<Exhibit>| Ok((this.identity, this.load) == (other.identity, other.load)));
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| Ok(format!("exhibit {}", this.identity)));
    }
}

/// The water of an exhibit that is a tank, by the exhibit's handle.
pub(crate) struct Tank(pub(super) Exhibit);

impl Tank {
    fn tank(&self) -> mlua::Result<&'static ZTTankExhibit> {
        let habitat = self.0.address()?;
        // SAFETY: the handle is only made for a tank, and a habitat stays the class it was built as.
        Ok(unsafe { ref_from_memory::<ZTTankExhibit>(habitat) })
    }
}

fn purity_scale() -> units::Scale {
    units::Scale { minimum: 0, maximum: ZTTankExhibit::max_water_purity(), inverted: false }
}

fn add_tank_writers<M: UserDataMethods<Tank>>(methods: &mut M) {
    methods.add_method("set_height", |_, this, height: i32| {
        let tank = this.tank()?;
        let (lowest, highest) = tank.height_limits();
        if !(lowest..=highest).contains(&height) {
            return Err(mlua::Error::runtime(format!("tank {} is {lowest} to {highest} high, not {height}", this.0.identity)));
        }
        tank.set_tank_height(height);
        Ok(())
    });
    methods.add_method("set_filled", |_, this, filled: bool| {
        let tank = this.tank()?;
        if filled {
            tank.fill();
        } else {
            tank.drain();
        }
        if *tank.is_filled() != filled {
            let refusal = if filled { "filled" } else { "drained" };
            return Err(mlua::Error::runtime(format!("something in tank {} keeps it from being {refusal}", this.0.identity)));
        }
        Ok(())
    });
    methods.add_method("set_purity", |_, this, ratio: f64| {
        let tank = this.tank()?;
        tank.set_water_purity(units::written(purity_scale(), ratio)?);
        Ok(())
    });
}

impl UserData for Tank {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("height", |_, this, ()| Ok(this.tank()?.get_tank_height() as i32));
        methods.add_method("water_level", |_, this, ()| Ok(this.tank()?.get_water_level() as i32));
        methods.add_method("is_filled", |_, this, ()| Ok(*this.tank()?.is_filled()));
        methods.add_method("water", |_, this, ()| Ok(if *this.tank()?.current_water_type() == 0 { "fresh" } else { "salt" }));
        methods.add_method("purity", |_, this, ()| Ok(purity_scale().ratio(this.tank()?.get_water_purity())));
        add_tank_writers(methods);
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: UserDataRef<Tank>| Ok((this.0.identity, this.0.load) == (other.0.identity, other.0.load)));
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| Ok(format!("tank of exhibit {}", this.0.identity)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identity_lasts_as_long_as_its_habitat_and_is_never_reused() {
        let mut identities = Identities::new();
        let (first, second) = (identities.of(0x1000), identities.of(0x2000));
        assert_ne!(first, second);
        assert_eq!(identities.of(0x1000), first);
        assert_eq!(identities.habitat(second), Some(0x2000));
        identities.forget(0x1000);
        assert_eq!(identities.habitat(first), None);
        assert!(![first, second].contains(&identities.of(0x1000)), "another habitat at the same address");
    }

    #[test]
    fn a_stale_exhibit_raises() {
        for exhibit in [Exhibit::new(u32::MAX), Exhibit::restored(1, true)] {
            let error = exhibit.address().unwrap_err().to_string();
            assert!(error.contains("no longer exists"), "{error}");
        }
    }

    #[test]
    fn a_saved_identity_goes_to_the_habitat_at_its_tile_and_is_not_reused() {
        let mut identities = Identities::new();
        let taken = identities.of(0x1000);
        identities.assign(0x2000, taken);
        assert_eq!((identities.habitat(taken), identities.by_habitat.len()), (Some(0x2000), 1));
        identities.assign(0x3000, 9);
        identities.reserve(12);
        assert_eq!(identities.of(0x4000), 13);
    }

    #[test]
    fn deterioration_levels_become_ratios() {
        for (level, expected) in [(0, 0.0), (1, 0.5), (2, 1.0), (7, 1.0), (u32::MAX, 1.0)] {
            assert_eq!(deterioration_ratio(level), expected, "{level}");
        }
    }

    #[test]
    fn an_average_of_nothing_is_nothing() {
        assert_eq!(mean(std::iter::empty()), 0.0);
        assert_eq!(mean([0.25, 0.75].into_iter()), 0.5);
    }
}
