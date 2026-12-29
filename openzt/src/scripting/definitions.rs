//! The published definition file, `docs/openzt.luau`, held to what is registered.

const DEFINITIONS: &str = include_str!("../../../docs/openzt.luau");

/// The members of the table type `name` of the definition file, each with what follows its colon.
fn members(name: &str) -> Vec<(&'static str, &'static str)> {
    let opening = format!("export type {name} = ");
    let mut lines = DEFINITIONS.lines().skip_while(|line| !(line.starts_with(&opening) && line.ends_with('{')));
    assert!(lines.next().is_some(), "the definition file has no table type `{name}`");
    lines
        .take_while(|line| *line != "}")
        .filter_map(|line| line.strip_prefix("    ")?.split_once(':'))
        .filter(|(member, _)| !member.is_empty() && member.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'_'))
        .map(|(member, rest)| (member, rest.trim()))
        .collect()
}

/// The fields the definition file gives the event `name`, with whether each may be nil.
pub(crate) fn payload_of(name: &str) -> Vec<(&'static str, bool)> {
    let (_, payload) = members("Events").into_iter().find(|(event, _)| *event == name).unwrap_or_else(|| panic!("no event `{name}` is defined"));
    let fields = payload.split_once('{').and_then(|(_, rest)| rest.split_once('}')).map_or("", |(fields, _)| fields);
    fields
        .split(',')
        .filter_map(|field| field.split_once(':'))
        .map(|(field, field_type)| (field.trim(), field_type.trim().ends_with('?')))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use field_accessor_as_string_trait::FieldAccessorAsStringTrait;
    use mlua::{ffi, Function, Lua, Table, UserData, Value};

    use super::*;
    use crate::bfentitytype::{
        BFEntityType, BFUnitType, ZTAnimalType, ZTBuildingType, ZTFenceType, ZTFoodType, ZTGuestType, ZTGuideType, ZTHelicopterType, ZTKeeperType, ZTMaintType,
        ZTPathType, ZTRubbleType, ZTSceneryType, ZTStaffType, ZTTankFilterType, ZTTankWallType, ZTUnitType,
    };
    use crate::scripting::exhibits::{Exhibit, Tank};
    use crate::scripting::handles::{Entity, EntityType, CLASSES};
    use crate::scripting::sandbox::{load_script, sandbox, ScriptFiles};
    use crate::scripting::{behaviors, events, limited_lua};
    use crate::ztitem::ZTItem;

    const BEGIN: &str = "-- BEGIN GENERATED KEYS\n";
    const END: &str = "-- END GENERATED KEYS\n";

    fn keys<T: FieldAccessorAsStringTrait>() -> Vec<&'static str> {
        let mut names = Vec::new();
        T::type_field_names(&mut names);
        names
    }

    type Keys = fn() -> Vec<&'static str>;

    /// Each alias, the one whose keys it adds to, and the structure whose keys it names.
    const KEY_TYPES: [(&str, Option<&str>, Keys); 19] = [
        ("BFEntityKey", None, keys::<BFEntityType>),
        ("SceneryKey", Some("BFEntityKey"), keys::<ZTSceneryType>),
        ("TankFilterKey", Some("SceneryKey"), keys::<ZTTankFilterType>),
        ("BuildingKey", Some("SceneryKey"), keys::<ZTBuildingType>),
        ("PathKey", Some("SceneryKey"), keys::<ZTPathType>),
        ("FoodKey", Some("SceneryKey"), keys::<ZTFoodType>),
        ("RubbleKey", Some("SceneryKey"), keys::<ZTRubbleType>),
        ("FenceKey", Some("SceneryKey"), keys::<ZTFenceType>),
        ("TankWallKey", Some("FenceKey"), keys::<ZTTankWallType>),
        ("BFUnitKey", Some("BFEntityKey"), keys::<BFUnitType>),
        ("UnitKey", Some("BFUnitKey"), keys::<ZTUnitType>),
        ("AnimalKey", Some("UnitKey"), keys::<ZTAnimalType>),
        ("GuestKey", Some("UnitKey"), keys::<ZTGuestType>),
        ("StaffKey", Some("UnitKey"), keys::<ZTStaffType>),
        ("KeeperKey", Some("StaffKey"), keys::<ZTKeeperType>),
        ("MaintenanceWorkerKey", Some("StaffKey"), keys::<ZTMaintType>),
        ("TourGuideKey", Some("StaffKey"), keys::<ZTGuideType>),
        ("VehicleKey", Some("StaffKey"), keys::<ZTHelicopterType>),
        ("ItemKey", None, keys::<ZTItem>),
    ];

    fn generated_keys() -> String {
        let mut text = String::new();
        for (alias, parent, names) in KEY_TYPES {
            let inherited: BTreeSet<&str> = parent
                .and_then(|parent| KEY_TYPES.iter().find(|(alias, _, _)| *alias == parent))
                .map_or_else(BTreeSet::new, |(_, _, names)| names().into_iter().collect());
            let all = names();
            assert!(inherited.iter().all(|name| all.contains(name)), "{alias} lacks some of its parent's keys");
            let own: BTreeSet<&str> = all.into_iter().filter(|name| !inherited.contains(name)).collect();
            text.push_str(&format!("export type {alias} ="));
            if let Some(parent) = parent {
                text.push_str(&format!(" {parent}"));
            }
            let mut line = 0;
            for (index, name) in own.iter().enumerate() {
                let word = if parent.is_none() && index == 0 { format!("\"{name}\"") } else { format!("| \"{name}\"") };
                if index == 0 || line + word.len() + 1 > 116 {
                    text.push_str("\n   ");
                    line = 3;
                }
                text.push(' ');
                text.push_str(&word);
                line += word.len() + 1;
            }
            text.push('\n');
        }
        text
    }

    #[test]
    fn each_class_s_keys_are_those_its_type_answers() {
        let file = DEFINITIONS.replace("\r\n", "\n");
        let (before, rest) = file.split_once(BEGIN).expect("the start of the generated keys");
        let (found, after) = rest.split_once(END).expect("the end of the generated keys");
        let expected = generated_keys();
        // Set to write the keys into the file, after a type's fields change.
        if found != expected && std::env::var_os("OPENZT_WRITE_DEFINITIONS").is_some() {
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/openzt.luau");
            std::fs::write(path, format!("{before}{BEGIN}{expected}{END}{after}")).unwrap();
            return;
        }
        assert!(found == expected, "docs/openzt.luau is out of date: run `openzt.bat test` with OPENZT_WRITE_DEFINITIONS=1 set");
    }

    #[test]
    fn it_is_luau_with_nothing_left_to_settle() {
        limited_lua().load(DEFINITIONS).into_function().unwrap();
        for marker in ["(check)", "(find)", "Draft"] {
            assert!(!DEFINITIONS.contains(marker), "{marker} is left");
        }
    }

    fn declared(types: &[&str]) -> BTreeSet<String> {
        types.iter().flat_map(|name| members(name)).map(|(member, _)| member.to_string()).collect()
    }

    fn assert_same(what: &str, registered: BTreeSet<String>, declared: BTreeSet<String>) {
        let undeclared: Vec<&String> = registered.difference(&declared).collect();
        let unregistered: Vec<&String> = declared.difference(&registered).collect();
        assert!(undeclared.is_empty() && unregistered.is_empty(), "{what}: not defined {undeclared:?}, not registered {unregistered:?}");
    }

    fn names_in(table: &Table) -> BTreeSet<String> {
        table.pairs::<String, Value>().map(|pair| pair.unwrap().0).collect()
    }

    #[test]
    fn the_module_has_what_is_defined() {
        let lua = limited_lua();
        let files: ScriptFiles = [("main.luau".to_string(), "return require('@openzt')".as_bytes().into())].into();
        sandbox(&lua, "test.definitions", Arc::new(files.clone())).unwrap();
        let zoo: Table = load_script(&lua, &files, "main.luau").unwrap().call(()).unwrap();
        assert_same("Zoo", names_in(&zoo), declared(&["Zoo"]));
        assert_same("Cash", names_in(&zoo.get("cash").unwrap()), declared(&["Cash"]));
        assert_same("Status", names_in(&zoo.get("status").unwrap()), declared(&["Status"]));
    }

    /// The methods and fields a userdata answers: its `__index` is the table of them, or a function closing over tables.
    fn answered_by(lua: &Lua, value: impl UserData + mlua::MaybeSend + mlua::MaybeSync + 'static) -> BTreeSet<String> {
        let userdata = lua.create_userdata(value).unwrap();
        let index: Function = match userdata.metatable().unwrap().get::<Value>("__index").unwrap() {
            Value::Table(methods) => return names_in(&methods),
            Value::Function(index) => index,
            other => panic!("__index is a {}", other.type_name()),
        };
        let names = lua.create_table().unwrap();
        // SAFETY: only the two values passed are on the stack, the function at 1 and the table at 2, and it is left empty.
        unsafe {
            lua.exec_raw::<()>((index, names.clone()), |state| {
                for upvalue in 1.. {
                    if ffi::lua_getupvalue(state, 1, upvalue).is_null() {
                        break;
                    }
                    if ffi::lua_istable(state, -1) != 0 {
                        ffi::lua_pushnil(state);
                        while ffi::lua_next(state, -2) != 0 {
                            ffi::lua_pop(state, 1);
                            ffi::lua_pushvalue(state, -1);
                            ffi::lua_pushboolean(state, 1);
                            ffi::lua_rawset(state, 2);
                        }
                    }
                    ffi::lua_pop(state, 1);
                }
                ffi::lua_settop(state, 0);
            })
        }
        .unwrap();
        names_in(&names)
    }

    #[test]
    fn each_handle_has_the_methods_defined() {
        let lua = limited_lua();
        let entity_type = EntityType { class: "animal", type_name: "lion".into(), subtype_name: "m".into(), address: 0 };
        assert_same("Entity", answered_by(&lua, Entity::new(1)), declared(&["Entity", "Unit", "Animal", "Guest", "Staff", "Building", "Fence"]));
        assert_same("EntityType", answered_by(&lua, entity_type), declared(&["EntityType"]));
        assert_same("Exhibit", answered_by(&lua, Exhibit::new(1)), declared(&["Exhibit"]));
        assert_same("Tank", answered_by(&lua, Tank(Exhibit::new(1))), declared(&["Tank"]));
        assert_same("Call", answered_by(&lua, behaviors::sample_call(&lua)), declared(&["Call"]));
    }

    #[test]
    fn the_events_and_classes_are_those_registered() {
        let registered: BTreeSet<String> = events::NAMES.iter().map(|name| name.to_string()).collect();
        assert_same("Events", registered, declared(&["Events"]));
        assert_eq!(payload_of("money_changed"), [("amount", false), ("reason", false), ("mod", true)]);
        assert_eq!(payload_of("zoo_loaded"), []);

        let classes = DEFINITIONS.split_once("export type EntityClass =").and_then(|(_, rest)| rest.split_once("export type")).expect("EntityClass").0;
        let classes: Vec<&str> = classes.split('"').skip(1).step_by(2).collect();
        assert_eq!(classes, CLASSES);
    }
}
