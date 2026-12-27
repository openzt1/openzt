//! Redirects `ZTHabitat::generateFaces` (`0x004d9953`, via [`intercept`] from the port's own detour in
//! `hooks_zthabitatmgr`, since two detours cannot share an address), `ZTAnimal::addFace` and the two
//! `ZTWorldMgr::playSmileSound`/`playFrownSound` stubs into one ordered in-memory record, so
//! `ZTHABITAT_AFTER_ENTITY_CHANGE_MATCHES_REAL_LIVE` can compare which faces and sounds real vanilla
//! `afterEntityChange` and the port each request - without spawning faces or playing audio whose state
//! would couple the two runs. `generateFaces` returns a scripted value derived from its arguments. Same
//! thread-local capture-window shape as `send_event_recorder.rs`; the port reaches these detours through
//! `.hooked()`.

use std::cell::{Cell, RefCell};

/// Vanilla `afterEntityChange` reaches the world manager's sounds through its own inline thunks
/// (`MOV EAX,[ECX+0x1e0]; ADD ECX,0x1e0; JMP [EAX+0x2c]` and the `+0x1e8` twin) rather than through
/// `ZTWorldMgr::playSmileSound`/`playFrownSound` (`0x004dbf90`/`0x005acf8a`), which have the same bodies at
/// other addresses (`PLAY_SMILE_SOUND_0`/`PLAY_FROWN_SOUND_0`). Hooking these two lets the recorder see the real
/// function's sounds.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    GenerateFaces { habitat: u32, species_type: u32, smile: bool },
    AnimalFace { animal: u32, smile: bool },
    SmileSound { world: u32 },
    FrownSound { world: u32 },
}

thread_local! {
    static REDIRECT_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static ANIMAL_FACE_CAPTURE_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static RECORDED: RefCell<Vec<Recorded>> = const { RefCell::new(Vec::new()) };
    static SCRIPTED_TRUE_RESULTS: Cell<bool> = const { Cell::new(false) };
    static PROBE: RefCell<Option<Box<dyn FnMut(u32)>>> = const { RefCell::new(None) };
}

/// Runs `probe` with the habitat of every captured `generateFaces` request, so a test can look at the state the caller
/// was in when it asked. `None` removes it.
pub fn set_probe(probe: Option<Box<dyn FnMut(u32)>>) {
    PROBE.with(|p| *p.borrow_mut() = probe);
}

/// The value a captured `generateFaces` call returns when scripted-true results are on (otherwise always
/// `false`): a pure function of its arguments, so both sides of a comparison see the same flags.
fn scripted_result(species_type: u32, smile: bool) -> bool {
    ((species_type >> 4) as u8 ^ smile as u8) & 1 == 1
}

pub fn begin_capture(scripted_true_results: bool) {
    SCRIPTED_TRUE_RESULTS.with(|s| s.set(scripted_true_results));
    RECORDED.with(|r| r.borrow_mut().clear());
    REDIRECT_ACTIVE.with(|a| a.set(true));
}

pub fn end_capture() -> Vec<Recorded> {
    REDIRECT_ACTIVE.with(|a| a.set(false));
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// Records (instead of executing) every per-animal face request `generateFaces` makes, leaving
/// `generateFaces` itself un-intercepted - for comparing real vs port bodies.
pub fn begin_animal_face_capture() {
    RECORDED.with(|r| r.borrow_mut().clear());
    ANIMAL_FACE_CAPTURE_ACTIVE.with(|a| a.set(true));
}

pub fn end_animal_face_capture() -> Vec<Recorded> {
    ANIMAL_FACE_CAPTURE_ACTIVE.with(|a| a.set(false));
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// Called first by the `GENERATE_FACES` detour: while a capture window is open, records the request
/// and returns the scripted value instead of running `generateFaces`.
pub fn intercept(habitat: u32, species_type: u32, smile: bool) -> Option<bool> {
    if !REDIRECT_ACTIVE.with(|a| a.get()) {
        return None;
    }
    record(Recorded::GenerateFaces { habitat, species_type, smile });
    PROBE.with(|p| {
        if let Some(probe) = p.borrow_mut().as_mut() {
            probe(habitat);
        }
    });
    Some(SCRIPTED_TRUE_RESULTS.with(|s| s.get()) && scripted_result(species_type, smile))
}

/// Called first by `ZTAnimal::add_face` (the production `addFace` port): while an animal-face capture window is open,
/// records the request and returns `true` so the face is not added.
pub fn intercept_animal_face(animal: u32, smile: bool) -> bool {
    if !ANIMAL_FACE_CAPTURE_ACTIVE.with(|a| a.get()) {
        return false;
    }
    record(Recorded::AnimalFace { animal, smile });
    true
}

/// Called first by `ZTWorldMgr::play_smile_sound` (the production `playSmileSound` port): while a
/// capture window is open, records the request and returns `true` so the sound is not played.
pub fn intercept_smile_sound(world: u32) -> bool {
    if !REDIRECT_ACTIVE.with(|a| a.get()) {
        return false;
    }
    record(Recorded::SmileSound { world });
    true
}

/// Called first by `ZTWorldMgr::play_frown_sound` (the production `playFrownSound` port): while a
/// capture window is open, records the request and returns `true` so the sound is not played.
pub fn intercept_frown_sound(world: u32) -> bool {
    if !REDIRECT_ACTIVE.with(|a| a.get()) {
        return false;
    }
    record(Recorded::FrownSound { world });
    true
}

fn record(event: Recorded) {
    RECORDED.with(|r| r.borrow_mut().push(event));
}

pub fn init() {
    // All four `ZTWorldMgr::playSmileSound`/`playFrownSound` addresses are detoured by
    // `ztworld::mgr::update_and_events`, which calls `intercept_smile_sound`/`intercept_frown_sound`.
}
