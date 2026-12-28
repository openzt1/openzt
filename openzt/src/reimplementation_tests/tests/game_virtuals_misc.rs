//! `GAME_VIRTUALS_MISC_LIVE`: the small virtuals of the event, manager, show-script and path-type classes against
//! vanilla. The vanilla pole runs `.vanilla()` (or the pre-detour body from the module's `live_support`) with the ports
//! it reaches switched off; the port pole runs `.hooked()`.

use std::sync::Mutex;

use openzt_detour::generated::{
    bfeventinfo::INIT as INFO_INIT,
    bfeventlistenerinterface::{GET_EVENTS, SEND_EVENT_0, SEND_EVENT_1},
    bfgamemgr::{LOAD, SAVE, SET_NEW_GAME_DEFAULTS, UPDATE_SIM},
    bfpathtypeinfo::GET_ICON_NAME,
    ztaimgr::INIT as AI_MGR_INIT,
    ztshowinfo::INIT as SHOW_INFO_INIT,
    ztshowscript::INIT as SHOW_SCRIPT_INIT,
    ztworldmgr::GET_EVENTS as WORLD_GET_EVENTS,
};

use crate::bfevent::live_support as bfevent_live_support;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::fake_object::{class, global, FakeObject, GlobalOverride};
use crate::reimplementation_tests::harness::{finish_test, with_ports_off};
use crate::reimplementation_tests::io_redirect;
use crate::util::get_from_memory;
use crate::ztshow::script::ITEM_INIT;

const PORTS: &[&str] = &["bfevent", "bfgamemgr", "ztpath", "ztaimgr", "ztshow", "ztworld"];

const JMP: u8 = 0xe9;
const AI_MGR_VTABLE_RVA: u32 = 0x0023_5324;

/// `(vtable, slot, function)` for every virtual covered here.
const SLOTS: &[(u32, u32, u32)] = &[
    (0x635568, 0x0, 0x59d86a),
    (0x6321a4, 0x0, 0x59da9f),
    (0x6321a4, 0x4, 0x59d90e),
    (0x6321a4, 0xc, 0x43f3aa),
    (0x6353cc, 0x4, 0x59d90e),
    (0x632240, 0x0, 0x59da9f),
    (0x632240, 0x4, 0x59d90e),
    (0x6353cc, 0x1c, 0x610052),
    (0x6350d0, 0x4, 0x591a50),
    (0x6350d0, 0x8, 0x47aca5),
    (0x6350d0, 0xc, 0x594cba),
    (0x6350d0, 0x14, 0x43529d),
    (0x635188, 0x4, 0x60e901),
    (0x635324, 0x3c, 0x5267b0),
    (0x6355e4, 0x0, 0x61c812),
    (0x6322b0, 0x0, 0x61c43a),
    (0x6350e8, 0x8, 0x435b7a),
];

/// The slots of the functions too short to detour.
const STUB_SLOTS: &[(u32, u32, u32)] = &[
    (0x6323c4, 0x4, 0x4781e5),
    (0x632c44, 0x10, 0x43eb4f),
    (0x6354e4, 0x8, 0x40f121),
    (0x6354e4, 0x14, 0x4f0484),
    (0x6354e4, 0x18, 0x4f0488),
];

static CALLS: Mutex<Vec<Vec<u32>>> = Mutex::new(Vec::new());

fn record(call: Vec<u32>) {
    CALLS.lock().unwrap().push(call);
}

fn calls_of(run: impl FnOnce()) -> Vec<Vec<u32>> {
    CALLS.lock().unwrap().clear();
    run();
    std::mem::take(&mut *CALLS.lock().unwrap())
}

extern "thiscall" fn record_send_event(this: u32, kind: u32, target: u32, flag: u32, value: u32, extra: u32, count: u32) {
    record(vec![this, kind & 0xffff, target, flag & 0xff, value, extra & 0xffff, count & 0xffff]);
}

#[allow(clippy::too_many_arguments)]
extern "thiscall" fn record_send_event_to(this: u32, kind: u32, target: u32, flag_b: u32, value_a: u32, flag_a: u32, value_b: u32, extra: u32, count: u32) {
    record(vec![this, kind & 0xffff, target, flag_b & 0xff, value_a, flag_a & 0xff, value_b, extra & 0xffff, count & 0xffff]);
}

extern "thiscall" fn record_get_events(this: u32, events: u32, target: u32, kind: u32) {
    record(vec![this, events, target, kind & 0xff]);
}

extern "thiscall" fn answer_true(_this: u32) -> u32 {
    0x101
}

extern "thiscall" fn answer_false(_this: u32) -> u32 {
    0x100
}

fn fake_vtable(slots: &[(u32, usize)]) -> Vec<u32> {
    let mut vtable = vec![0u32; 0x40 / 4];
    for &(slot, function) in slots {
        vtable[slot as usize / 4] = function as u32;
    }
    vtable
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real: T, port: T) {
    if real != port && failures.len() < 30 {
        failures.push(format!("{label}: real={real:x?} port={port:x?}"));
    }
}

/// Every byte `0xcc`, so a field a port forgets to write shows up.
fn poisoned<C: crate::reimplementation_tests::fake_object::FakeClass>() -> FakeObject<C> {
    let mut object = FakeObject::<C>::new();
    object.bytes_mut().fill(0xcc);
    object
}

fn words(address: u32, count: u32) -> Vec<u32> {
    (0..count).map(|index| get_from_memory::<u32>(address + index * 4)).collect()
}

fn event_info(failures: &mut Vec<String>) {
    let [real, port] = [(); 2].map(|_| bfevent_live_support::standalone_buffer());
    for buffer in [real, port] {
        unsafe { std::ptr::write_bytes(buffer as *mut u8, 0xcc, crate::bfevent::BFEVENT_SIZE as usize) };
    }
    let real_answer = bfevent_live_support::real_info_init((real + 4) as *const u32) & 0xff;
    let port_answer = unsafe { INFO_INIT.hooked()((port + 4) as *const u32) } & 0xff;
    compare(failures, "BFEventInfo::init answer", real_answer, port_answer);
    compare(failures, "BFEventInfo::init bytes", words(real, 7), words(port, 7));
}

fn listener_virtuals(failures: &mut Vec<String>) {
    let vtable = fake_vtable(&[(0x0, record_send_event as *const () as usize), (0x4, record_send_event_to as *const () as usize), (0xc, record_get_events as *const () as usize)]);
    let listener = [vtable.as_ptr() as u32];
    let this = listener.as_ptr() as *const i32;

    let real = calls_of(|| unsafe { SEND_EVENT_1.vanilla()(this, 0x2736, 0x1234_5678, 0x57, 0x9abc_def0, 0x1122, 0x87) });
    let port = calls_of(|| unsafe { SEND_EVENT_1.hooked()(this, 0x2736, 0x1234_5678, 0x57, 0x9abc_def0, 0x1122, 0x87) });
    if real.len() != 1 {
        failures.push(format!("sendEvent: vanilla made {} calls", real.len()));
    }
    compare(failures, "sendEvent", real, port);

    let mut manager = FakeObject::<class::ZtAiMgr>::new();
    manager.write(0x8, vtable.as_ptr() as u32);
    for installed in [manager.addr(), 0] {
        let _manager = GlobalOverride::install_addr(global::ZT_AI_MGR, installed);
        let send = |target: unsafe extern "thiscall" fn(*const i32, u16, u32, u8, u32, u8, u32, u16, u16)| {
            calls_of(|| unsafe { target(this, 0x2714, 0xa1b2_c3d4, 0x55, 0x0102_0304, 0x45, 0x0506_0708, 0x99aa, 0xbbcc) })
        };
        let get = |target: unsafe extern "thiscall" fn(*const i32, u32, u32, u8)| calls_of(|| unsafe { target(this, 0x0bad_f00d, 0x77, 0x57) });
        let (real_send, real_get) = (send(unsafe { SEND_EVENT_0.vanilla() }), get(unsafe { GET_EVENTS.vanilla() }));
        let (port_send, port_get) = (send(unsafe { SEND_EVENT_0.hooked() }), get(unsafe { GET_EVENTS.hooked() }));
        let expected = usize::from(installed != 0);
        if real_send.len() != expected || real_get.len() != expected {
            failures.push(format!("manager {installed:#x}: vanilla made {} send and {} get calls", real_send.len(), real_get.len()));
        }
        compare(failures, "sendEvent to the manager", real_send, port_send);
        compare(failures, "getEvents from the manager", real_get, port_get);
    }

    let events = 0x1357_9bdfu32 as *const std::ffi::c_void;
    let world_this = listener.as_ptr() as *const u32;
    let real = calls_of(|| unsafe { WORLD_GET_EVENTS.vanilla()(world_this, events) });
    let port = calls_of(|| unsafe { WORLD_GET_EVENTS.hooked()(world_this, events) });
    if real.len() != 1 {
        failures.push(format!("ZTWorldMgr::getEvents: vanilla made {} calls", real.len()));
    }
    compare(failures, "ZTWorldMgr::getEvents", real, port);
}

fn game_mgr(failures: &mut Vec<String>) {
    let file = 0u32;
    let file = &file as *const u32;
    let [mut real, mut port] = [(); 2].map(|_| poisoned::<class::ZtGameMgr>());
    let (real_this, port_this) = (real.addr() as *const u32, port.addr() as *const u32);

    with_ports_off(PORTS, || unsafe { SET_NEW_GAME_DEFAULTS.vanilla()(real_this, std::ptr::null(), true) });
    unsafe { SET_NEW_GAME_DEFAULTS.hooked()(port_this, std::ptr::null(), true) };
    compare(failures, "BFGameMgr::setNewGameDefaults", real.bytes(), port.bytes());

    for delta in [1, 1000, 0xffff_fff0, 0x20] {
        unsafe {
            UPDATE_SIM.vanilla()(real_this, delta);
            UPDATE_SIM.hooked()(port_this, delta);
        }
        compare(failures, "BFGameMgr::updateSim", real.bytes(), port.bytes());
    }

    let saved = |target: unsafe extern "thiscall" fn(*const u32, *const u32) -> bool, this: *const u32| {
        io_redirect::begin_capture();
        let answer = unsafe { target(this, file) };
        (answer, io_redirect::end_capture())
    };
    let live = globals().ztgamemgr_ptr() as *const u32;
    for (label, real_this, port_this) in [("fake", real_this, port_this), ("live", live, live)] {
        let real_saved = saved(unsafe { SAVE.vanilla() }, real_this);
        let port_saved = saved(unsafe { SAVE.hooked() }, port_this);
        if real_saved.1.len() != 4 {
            failures.push(format!("BFGameMgr::save {label}: vanilla wrote {} bytes", real_saved.1.len()));
        }
        compare(failures, &format!("BFGameMgr::save {label}"), real_saved, port_saved);
    }

    let stream = 0x0a0b_0c0du32.to_le_bytes().to_vec();
    for version in [0, 0x48, 0x49, 0x1000] {
        for bytes in [stream.clone(), stream[..2].to_vec()] {
            let load = |target: unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool, this: *const u32| {
                io_redirect::begin_replay(bytes.clone());
                let answer = unsafe { target(this, file, version) };
                let position = io_redirect::replay_position();
                io_redirect::end_replay();
                (answer, position)
            };
            real.bytes_mut().fill(0xcc);
            port.bytes_mut().fill(0xcc);
            let real_load = load(unsafe { LOAD.vanilla() }, real_this);
            let port_load = load(unsafe { LOAD.hooked() }, port_this);
            let label = format!("BFGameMgr::load version {version:#x}, {} bytes", bytes.len());
            compare(failures, &label, real_load, port_load);
            compare(failures, &label, real.bytes(), port.bytes());
        }
    }
}

fn path_type_icon_name(failures: &mut Vec<String>) {
    let mut info = poisoned::<class::BfPathTypeInfo>();
    info.write(0x20, 0x1234_5678u32);
    let this = info.addr() as *const u32;
    for index in [0, 3, -1] {
        let real = unsafe { GET_ICON_NAME.vanilla()(this, index) };
        compare(failures, "BFPathTypeInfo::getIconName", real, unsafe { GET_ICON_NAME.hooked()(this, index) });
    }
}

fn ai_mgr_init(failures: &mut Vec<String>) {
    let [real, port] = [(); 2].map(|_| {
        let mut manager = poisoned::<class::ZtAiMgr>();
        manager.write(0, get_module_base("zoo.exe") as u32 + AI_MGR_VTABLE_RVA);
        manager
    });
    let real_answer = with_ports_off(PORTS, || unsafe { AI_MGR_INIT.vanilla()(real.addr() as *const u32) });
    let port_answer = unsafe { AI_MGR_INIT.hooked()(port.addr() as *const u32) };
    compare(failures, "ZTAIMgr::init answer", real_answer, port_answer);
    compare(failures, "ZTAIMgr::init bytes", real.bytes(), port.bytes());

    for function in [answer_true as *const () as usize, answer_false as *const () as usize] {
        let vtable = fake_vtable(&[(0x38, function)]);
        let manager = [vtable.as_ptr() as u32];
        let real = unsafe { AI_MGR_INIT.vanilla()(manager.as_ptr()) };
        compare(failures, "ZTAIMgr::init forwarded answer", real, unsafe { AI_MGR_INIT.hooked()(manager.as_ptr()) });
    }
}

fn show_inits(failures: &mut Vec<String>) {
    for frequency in [0x5a, 1, -1] {
        let [real, port] = [(); 2].map(|_| {
            let mut info = poisoned::<class::ZtShowInfo>();
            info.write(0x68, frequency);
            info
        });
        let real_answer = with_ports_off(PORTS, || unsafe { SHOW_INFO_INIT.vanilla()(real.addr() as *const u32) }) & 0xff;
        let port_answer = unsafe { SHOW_INFO_INIT.hooked()(port.addr() as *const u32) } & 0xff;
        compare(failures, &format!("ZTShowInfo::init answer, frequency {frequency}"), real_answer, port_answer);
        compare(failures, &format!("ZTShowInfo::init bytes, frequency {frequency}"), real.bytes(), port.bytes());
    }

    let [real, port] = [(); 2].map(|_| poisoned::<class::ZtShowScript>());
    let real_answer = unsafe { SHOW_SCRIPT_INIT.vanilla()(real.addr() as *const u32) } & 0xff;
    let port_answer = unsafe { SHOW_SCRIPT_INIT.hooked()(port.addr() as *const u32) } & 0xff;
    compare(failures, "ZTShowScript::init answer", real_answer, port_answer);
    compare(failures, "ZTShowScript::init bytes", real.bytes(), port.bytes());

    let [real, port] = [(); 2].map(|_| poisoned::<class::ZtShowScriptItem>());
    let real_answer = unsafe { ITEM_INIT.vanilla()(real.addr() as *const u32) };
    let port_answer = unsafe { ITEM_INIT.hooked()(port.addr() as *const u32) };
    compare(failures, "ZTShowScriptItem::init answer", real_answer, port_answer);
    compare(failures, "ZTShowScriptItem::init bytes", real.bytes(), port.bytes());
}

pub(crate) fn run_game_virtuals_misc_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "GAME_VIRTUALS_MISC_LIVE";
    let mut failures: Vec<String> = Vec::new();

    for &(_, _, function) in SLOTS {
        // A detour that was never installed leaves both poles running vanilla.
        if get_from_memory::<u8>(function) != JMP {
            failures.push(format!("{function:#x} is not detoured"));
        }
    }
    for &(vtable, slot, function) in SLOTS.iter().chain(STUB_SLOTS) {
        let held = get_from_memory::<u32>(vtable + slot);
        if held != function {
            failures.push(format!("vtable {vtable:#x} slot {slot:#x} holds {held:#x}, not {function:#x}"));
        }
    }

    event_info(&mut failures);
    listener_virtuals(&mut failures);
    game_mgr(&mut failures);
    path_type_icon_name(&mut failures);
    ai_mgr_init(&mut failures);
    show_inits(&mut failures);

    finish_test(test_name, failures, failure_log)
}
