//! Compares `ZTTankWall` (production file `openzt/src/zttankwall.rs`) against vanilla. The "real" pole runs the pre-detour
//! body through `zttankwall::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTTANKWALL_DETOURS_ENABLED`: every detour is installed.
//! - `ZTTANKWALL_FIXTURE`: over standalone walls of the live wall types (the vtable is a copy of `ZTTankWall`'s with
//!   `sendEvent` recorded): the constructor, the portal and combined-connector setters, the image and facing methods
//!   over a spread of heights and rotations, the animation tick, the portal sounds (with a fake sound manager that
//!   records the load it is asked for), `morph`, `save`/`load` and the destructor.
//!
//! Not covered: the sound's played branch (needs a sound the manager accepted), and the live habitat a wall's `morph`
//! refreshes (the fixtures stand on a tile with no tank).

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::io::Write;
use std::sync::Mutex;

use openzt_detour::generated::zttankwall::{
    IS_OPEN_PORTAL, IS_PORTAL, LOAD, MORPH, SAVE, SET_BOTH_EDGES_FENCE, SET_GATE_MIXERS, SET_IMAGES, SET_IS_COMBINED_CONNECTOR, SET_IS_OPEN_PORTAL, SET_IS_PORTAL, SET_LEFT_EDGE_FENCE, SET_MIDDLE_FENCE,
    SET_PORTAL_ANIMATION, SET_RIGHT_EDGE_FENCE, SET_WALL_HEIGHT, START_PORTAL_CLOSE_SOUND, START_PORTAL_OPEN_SOUND, UPDATE_ANIMATION, UPDATE_MIXER_FACING, VALIDATE_POSITION,
};
use tracing::error;

use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::io_redirect;
use crate::util::{get_from_memory, save_to_memory};
use crate::zttankwall::{live_support as zttankwall_live_support, test_real as real, VTABLE_ZTTANKWALL, ZTTANKWALL_SIZE};

const TANK_WALL_TYPE_VTABLE: u32 = 0x0063_05ec;
const GAME_RNG: u32 = 0x0063_8060;
const ID_COUNTER: u32 = 0x0063_8738;
const SOUND_MANAGER_RVA: u32 = 0x0023_80a8;
const MAX_FAILURES: usize = 40;
const MIXERS: [u32; 7] = [0x178, 0x1e0, 0x248, 0x2b0, 0x318, 0x380, 0x3e8];
const MAX_TYPES: usize = 10;

pub(crate) fn run_zttankwall_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKWALL_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = zttankwall_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let msg = format!("detours not enabled: {disabled:?}");
        error!("{}: {}", test_name, msg);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, msg).as_bytes());
        }
        true
    }
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn byte(address: u32) -> u8 {
    get_from_memory(address)
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

/// The `sendEvent` calls the fake vtable received: `(this, kind, tile)`.
static EVENTS: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());

extern "thiscall" fn fake_send_event(this: u32, kind: u32, _a: u32, _tag: u32, tile: u32, _b: u32, _c: u32) -> u32 {
    EVENTS.lock().unwrap().push((this, kind, tile));
    0
}

/// A copy of `ZTTankWall`'s vtable whose `sendEvent` is recorded. Both poles share it.
fn fake_vtable() -> u32 {
    static TABLE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *TABLE.get_or_init(|| {
        let mut words: Vec<u32> = (0..82).map(|slot| word(VTABLE_ZTTANKWALL + slot * 4)).collect();
        words[0] = fake_send_event as *const () as usize as u32;
        Box::leak(words.into_boxed_slice()).as_ptr() as u32
    })
}

fn take_events() -> Vec<(u32, u32, u32)> {
    std::mem::take(&mut *EVENTS.lock().unwrap())
}

/// The names `DX8SndMgr::acquire` was asked to load, in order. The fake manager answers nothing, so no sound becomes valid.
static ACQUIRED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

extern "thiscall" fn fake_acquire(_manager: u32, _sound: u32, name: u32) {
    ACQUIRED.lock().unwrap().push(name);
}

/// Points the game's sound manager at a fake whose `acquire` records the name, and restores the real one on drop.
struct FakeSoundManager {
    address: u32,
    saved: u32,
}

impl FakeSoundManager {
    fn install() -> Self {
        let address = get_module_base("zoo.exe") as u32 + SOUND_MANAGER_RVA;
        let mut table = vec![0u32; 0x40];
        table[0x10 / 4] = fake_acquire as *const () as usize as u32;
        let table = Box::leak(table.into_boxed_slice()).as_ptr() as u32;
        let manager = { let mut o = FakeObject::<class::DxSndMgr>::new(); o[0] = table; o.leak() };
        let saved = word(address);
        save_to_memory(address, manager);
        ACQUIRED.lock().unwrap().clear();
        Self { address, saved }
    }
}

impl Drop for FakeSoundManager {
    fn drop(&mut self) {
        save_to_memory(self.address, self.saved);
    }
}

/// The words a mixer's state is made of, without pointers into the entity's own buffers: the first link of each link
/// array, the flag bytes, the virtual position, the set and animation indices.
fn observe_mixer(mixer: u32) -> Vec<u32> {
    let first_entry = |begin_offset: u32| -> Vec<u32> {
        let (begin, end) = (word(mixer + begin_offset), word(mixer + begin_offset + 4));
        if begin == 0 || end <= begin {
            vec![0]
        } else {
            vec![word(begin), word(begin + 4), u32::from(byte(begin + 8)), (end - begin) / 12]
        }
    };
    let mut parts = first_entry(0);
    parts.extend(first_entry(0x0c));
    parts.extend([0x58u32, 0x4c, 0x61, 0x62, 0x63, 0x64].iter().map(|&offset| u32::from(byte(mixer + offset))));
    parts.extend([0x40u32, 0x44, 0x48, 0x58, 0x5c].iter().map(|&offset| word(mixer + offset)));
    parts
}

/// Everything a wall method can change: the entity (as `ztfood::observe` reads it), the fence fields, the wall's own
/// fields (a sound pointer is only "made or not"), the draw records (the mixer as an offset into the entity), and every
/// mixer.
fn observe_wall(entity: u32) -> Vec<Vec<u32>> {
    let mut parts = super::ztfood::observe(entity);
    parts.push((0x158..0x178).step_by(4).map(|offset| word(entity + offset)).collect());
    parts.push(vec![word(GAME_RNG), u32::from(byte(entity + 0xd5)), u32::from(byte(entity + 0x146))]);
    let mut wall: Vec<u32> = [0x450u32, 0x451, 0x452, 0x464, 0x465, 0x466].iter().map(|&offset| u32::from(byte(entity + offset))).collect();
    wall.extend([word(entity + 0x454), word(entity + 0x468), u32::from(word(entity + 0x46c) != 0), u32::from(word(entity + 0x470) != 0)]);
    parts.push(wall);
    let (begin, end) = (word(entity + 0x458), word(entity + 0x45c));
    let mut records = vec![if begin == 0 { 0 } else { end.wrapping_sub(begin) / 16 }];
    if begin != 0 && end > begin {
        for record in (begin..end).step_by(16) {
            records.extend([word(record), word(record + 4), word(record + 8), word(record + 12).wrapping_sub(entity)]);
        }
    }
    parts.push(records);
    for mixer in MIXERS {
        parts.push(observe_mixer(entity + mixer));
    }
    parts
}

fn compare_parts(failures: &mut Vec<String>, label: &str, real_parts: Vec<Vec<u32>>, port_parts: Vec<Vec<u32>>) {
    for (index, (real_part, port_part)) in real_parts.into_iter().zip(port_parts).enumerate() {
        compare(failures, &format!("{label} part {index}"), real_part, port_part);
    }
}

/// Runs `real_call` over the real fixture and `port_call` over the port fixture from the same RNG seed, comparing
/// everything `observe_wall` reads after each, and the events each sent.
fn compare_call(failures: &mut Vec<String>, label: &str, entities: (u32, u32), seed: u32, real_call: impl FnOnce(), port_call: impl FnOnce()) {
    take_events();
    save_to_memory(GAME_RNG, seed);
    real_call();
    let real_parts = observe_wall(entities.0);
    let real_acquired = std::mem::take(&mut *ACQUIRED.lock().unwrap());
    let real_events: Vec<(u32, u32)> = take_events().into_iter().map(|event| (event.1, event.2)).collect();
    save_to_memory(GAME_RNG, seed);
    port_call();
    compare_parts(failures, label, real_parts, observe_wall(entities.1));
    compare(failures, &format!("{label} sounds loaded"), real_acquired, std::mem::take(&mut *ACQUIRED.lock().unwrap()));
    let port_events: Vec<(u32, u32)> = take_events().into_iter().map(|event| (event.1, event.2)).collect();
    compare(failures, &format!("{label} events"), real_events, port_events);
}

fn wall_types() -> Vec<u32> {
    let world = globals().ztworldmgr();
    let types: Vec<u32> = (world.entity_type_array_start..world.entity_type_array_end).step_by(4).map(word).filter(|&entity_type| entity_type != 0 && word(entity_type) == TANK_WALL_TYPE_VTABLE).collect();
    let named_gate = |&entity_type: &u32| {
        let (begin, end) = (word(entity_type + 0xa4), word(entity_type + 0xa8));
        begin != 0 && end != begin && byte(begin) == b'g'
    };
    let mut chosen: Vec<u32> = types.iter().copied().filter(|entity_type| !named_gate(entity_type)).take(MAX_TYPES - 3).collect();
    chosen.extend(types.iter().copied().filter(named_gate).take(3));
    chosen
}

fn set_both(entities: (u32, u32), offset: u32, value: u8) {
    save_to_memory(entities.0 + offset, value);
    save_to_memory(entities.1 + offset, value);
}

fn set_both_word(entities: (u32, u32), offset: u32, value: u32) {
    save_to_memory(entities.0 + offset, value);
    save_to_memory(entities.1 + offset, value);
}

/// `ZTTANKWALL_FIXTURE`.
pub(crate) fn run_zttankwall_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKWALL_FIXTURE";
    let mut failures: Vec<String> = Vec::new();
    let types = wall_types();
    if types.is_empty() {
        failures.push("no live tank wall type".to_string());
    }
    let allocate = || Box::leak(vec![0xcdcd_cdcdu32; ZTTANKWALL_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
    let saved_seed = word(GAME_RNG);
    let saved_id = word(ID_COUNTER);
    let (mut gates, mut records, mut sounds, mut portal_ticks) = (0usize, 0usize, 0usize, 0usize);
    let sound_manager = FakeSoundManager::install();
    take_events();

    for &entity_type in &types {
        let label = format!("type {entity_type:#x}");
        let seed = 0x2468_ace1 ^ entity_type;
        let entities = (allocate(), allocate());
        let (r, p) = entities;
        compare_call(&mut failures, &format!("{label} constructor"), entities, seed, || real::constructor(r, entity_type), || unsafe {
            openzt_detour::generated::zttankwall::CONSTRUCTOR.hooked()(p as *const u32, entity_type as i32);
        });
        compare(&mut failures, &format!("{label} constructor vtable"), word(r), word(p));
        compare(&mut failures, &format!("{label} constructor vtable value"), word(p), VTABLE_ZTTANKWALL);
        save_to_memory(r, fake_vtable());
        save_to_memory(p, fake_vtable());
        gates += usize::from({
            let (begin, end) = (word(entity_type + 0xa4), word(entity_type + 0xa8));
            begin != 0 && end != begin && byte(begin) == b'g'
        });

        for rotation in [0u32, 2, 4, 6] {
            set_both_word(entities, 0x12c, rotation);
            for height in [0i32, 1, 2, 3, 4, 7] {
                for portal in [0u8, 1] {
                    let case = format!("{label} rot {rotation} height {height} portal {portal}");
                    set_both(entities, 0x450, portal);
                    compare_call(&mut failures, &format!("{case} setWallHeight"), entities, seed, || real::set_wall_height(r, height), || unsafe { SET_WALL_HEIGHT.hooked()(p as *const u32, height) });
                    records += word(r + 0x45c).wrapping_sub(word(r + 0x458)) as usize / 16;
                    compare_call(&mut failures, &format!("{case} setImages"), entities, seed, || real::set_images(r), || unsafe { SET_IMAGES.hooked()(p as *const u32) });
                    compare_call(&mut failures, &format!("{case} updateMixerFacing"), entities, seed, || real::update_mixer_facing(r), || unsafe { UPDATE_MIXER_FACING.hooked()(p as *const u32) });
                    compare_call(&mut failures, &format!("{case} setGateMixers"), entities, seed, || real::set_gate_mixers(r), || unsafe { SET_GATE_MIXERS.hooked()(p as *const u32) });
                    for combined in [0u8, 1] {
                        set_both(entities, 0x466, combined);
                        let case = format!("{case} combined {combined}");
                        compare_call(&mut failures, &format!("{case} setMiddleFence"), entities, seed, || real::set_middle_fence(r), || unsafe { SET_MIDDLE_FENCE.hooked()(p as *const u32) });
                        compare_call(&mut failures, &format!("{case} setLeftEdgeFence"), entities, seed, || real::set_left_edge_fence(r), || unsafe { SET_LEFT_EDGE_FENCE.hooked()(p as *const u32) });
                        compare_call(&mut failures, &format!("{case} setRightEdgeFence"), entities, seed, || real::set_right_edge_fence(r), || unsafe { SET_RIGHT_EDGE_FENCE.hooked()(p as *const u32) });
                        compare_call(&mut failures, &format!("{case} setBothEdgesFence"), entities, seed, || real::set_both_edges_fence(r), || unsafe { SET_BOTH_EDGES_FENCE.hooked()(p as *const u32) });
                        // The combined-connector setter dispatches on the variant the setters above left behind.
                        for variant in [0u32, 1, 2, 3] {
                            set_both_word(entities, 0x468, variant);
                            set_both(entities, 0x466, combined);
                            compare_call(&mut failures, &format!("{case} variant {variant} setIsCombinedConnector"), entities, seed, || real::set_is_combined_connector(r, combined == 0), || unsafe {
                                SET_IS_COMBINED_CONNECTOR.hooked()(p as *const u32, combined == 0)
                            });
                        }
                    }
                    for flag in [false, true] {
                        compare_call(&mut failures, &format!("{case} setPortalAnimation {flag}"), entities, seed, || real::set_portal_animation(r, flag), || unsafe { SET_PORTAL_ANIMATION.hooked()(p as *const u32, flag) });
                    }
                    for snap in [false, true] {
                        compare_call(&mut failures, &format!("{case} validatePosition {snap}"), entities, seed, || real::validate_position(r, snap), || unsafe { VALIDATE_POSITION.hooked()(p as *const u32, snap) });
                    }
                    for (open, animating) in [(0u8, 0u8), (0, 1), (1, 1), (1, 0)] {
                        for step in [0u32, 33, 5_000_000] {
                            let establish = |entity: u32| {
                                save_to_memory(entity + 0x451, open);
                                save_to_memory(entity + 0x452, animating);
                                save_to_memory(entity + 0x449, 0u8);
                                real::set_portal_animation(entity, open == 0);
                            };
                            take_events();
                            save_to_memory(GAME_RNG, seed);
                            establish(r);
                            real::update_animation(r, step);
                            let real_parts = observe_wall(r);
                            save_to_memory(GAME_RNG, seed);
                            establish(p);
                            unsafe { UPDATE_ANIMATION.hooked()(p as *const u32, step) };
                            compare_parts(&mut failures, &format!("{case} updateAnimation open {open} animating {animating} step {step}"), real_parts, observe_wall(p));
                            portal_ticks += usize::from(portal == 1 && animating == 1);
                        }
                    }
                    compare(&mut failures, &format!("{case} isPortal"), real::is_portal(r), unsafe { IS_PORTAL.hooked()(p as *const u32) });
                    compare(&mut failures, &format!("{case} isOpenPortal"), real::is_open_portal(r), unsafe { IS_OPEN_PORTAL.hooked()(p as *const u32) });
                }
            }
        }

        // Portal state: every transition, with and without the sound.
        for start_open in [0u8, 1] {
            for (open, play) in [(false, false), (true, false), (false, true), (true, true)] {
                set_both(entities, 0x450, 1);
                set_both(entities, 0x451, start_open);
                set_both(entities, 0x452, 0);
                set_both_word(entities, 0x454, 3);
                let case = format!("{label} open {start_open}->{open} sound {play}");
                compare_call(&mut failures, &format!("{case} setIsOpenPortal"), entities, seed, || real::set_is_open_portal(r, open, play), || unsafe { SET_IS_OPEN_PORTAL.hooked()(p as *const u32, open, play) });
                sounds += ACQUIRED.lock().unwrap().len() + usize::from(word(r + 0x46c) != 0) + usize::from(word(r + 0x470) != 0);
            }
        }
        for sound_call in 0..2 {
            let label = format!("{label} {} sound", if sound_call == 0 { "open" } else { "close" });
            compare_call(&mut failures, &label, entities, seed, || if sound_call == 0 { real::start_portal_open_sound(r) } else { real::start_portal_close_sound(r) }, || unsafe {
                if sound_call == 0 {
                    START_PORTAL_OPEN_SOUND.hooked()(p as *const u32)
                } else {
                    START_PORTAL_CLOSE_SOUND.hooked()(p as *const u32)
                }
            });
        }
        for portal in [1u8, 0, 0, 1] {
            let flag = portal != 0;
            set_both(entities, 0x451, 1);
            set_both(entities, 0x452, 1);
            compare_call(&mut failures, &format!("{label} setIsPortal {flag}"), entities, seed, || real::set_is_portal(r, flag), || unsafe { SET_IS_PORTAL.hooked()(p as *const u32, flag) });
        }

        // `morph` to the same and to another wall type.
        for &new_type in types.iter().take(3) {
            for has_height in [0u8, 1] {
                set_both(entities, 0x464, has_height);
                compare_call(&mut failures, &format!("{label} morph to {new_type:#x} height flag {has_height}"), entities, seed, || real::morph(r, new_type, false), || unsafe {
                    MORPH.hooked()(p as *const u32, new_type as *const u32, false)
                });
            }
        }

        // Save: the bytes and the result, then load them back at the versions either side of the portal flags.
        for (portal, open) in [(0u8, 0u8), (1, 0), (1, 1)] {
            set_both(entities, 0x450, portal);
            set_both(entities, 0x451, open);
            io_redirect::begin_capture();
            let real_ok = real::save(r, std::ptr::null());
            let real_bytes = io_redirect::end_capture();
            io_redirect::begin_capture();
            let port_ok = unsafe { SAVE.hooked()(p as *const u32, std::ptr::null()) };
            let port_bytes = io_redirect::end_capture();
            compare(&mut failures, &format!("{label} portal {portal} open {open} save"), (real_ok, real_bytes.clone()), (port_ok, port_bytes));

            for version in [0x36u32, 0x64, 0x65, 0x70] {
                for cut in [0usize, 1, 2, 4, 20] {
                    if real_bytes.len() < cut {
                        continue;
                    }
                    let bytes = real_bytes[..real_bytes.len() - cut].to_vec();
                    let loaded = (allocate(), allocate());
                    for entity in [loaded.0, loaded.1] {
                        save_to_memory(GAME_RNG, seed);
                        real::constructor(entity, entity_type);
                        save_to_memory(entity, fake_vtable());
                    }
                    take_events();
                    save_to_memory(GAME_RNG, seed);
                    save_to_memory(ID_COUNTER, 1000u32);
                    io_redirect::begin_replay(bytes.clone());
                    let real_ok = real::load(loaded.0, std::ptr::null(), version);
                    let real_used = io_redirect::replay_position();
                    io_redirect::end_replay();
                    let real_parts = observe_wall(loaded.0);
                    let real_counter = word(ID_COUNTER);
                    save_to_memory(GAME_RNG, seed);
                    save_to_memory(ID_COUNTER, 1000u32);
                    io_redirect::begin_replay(bytes);
                    let port_ok = unsafe { LOAD.hooked()(loaded.1 as *const u32, std::ptr::null(), version) };
                    let port_used = io_redirect::replay_position();
                    io_redirect::end_replay();
                    let load_label = format!("{label} portal {portal} open {open} load v={version:#x} cut={cut}");
                    compare(&mut failures, &format!("{load_label} result/consumed/counter"), (real_ok, real_used, real_counter), (port_ok, port_used, word(ID_COUNTER)));
                    compare_parts(&mut failures, &load_label, real_parts, observe_wall(loaded.1));
                    real::destructor(loaded.0);
                    real::destructor(loaded.1);
                    take_events();
                }
            }
        }

        // The destructor reaches the same state and releases the same things (checked last: it frees the mixers).
        real::destructor(r);
        unsafe { openzt_detour::generated::zttankwall::DESTRUCTOR_0.hooked()(p as *const u32) };
        compare(&mut failures, &format!("{label} destructor vtable"), word(r), word(p));
        compare(&mut failures, &format!("{label} destructor sounds"), (word(r + 0x46c), word(r + 0x470)), (word(p + 0x46c), word(p + 0x470)));
    }
    drop(sound_manager);
    save_to_memory(GAME_RNG, saved_seed);
    save_to_memory(ID_COUNTER, saved_id);
    if gates == 0 {
        failures.push("no live gate wall type: the ladder and platform paths went untested".to_string());
    }
    for (count, what) in [(records, "no draw record was built"), (sounds, "no portal sound slot was reached"), (portal_ticks, "no animating portal was ticked")] {
        if count == 0 {
            failures.push(what.to_string());
        }
    }
    tracing::info!("{test_name}: types={} gates={gates} records={records} sounds={sounds} portalTicks={portal_ticks}", types.len());
    finish_test(test_name, failures, failure_log)
}
