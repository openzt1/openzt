//! Real-vs-port comparisons for the `GXLLEAnim` and `GXLLEAnimSet` teardown in `openzt/src/gxlleanim.rs`.
//!
//! - `GXLLEANIM_DETOURS_ENABLED`: the detours are installed.
//! - `GXLLEANIM_TEARDOWN_FIXTURE`: every case runs against the vanilla body, the Rust function and the detoured address
//!   over standalone objects whose handles hold real counted resources and whose buffers come from vanilla's pool.
//! - `GXLLEANIM_REAL_SET_LIVE`: the same three poles over an animation set vanilla loads from the game's files.

use std::{collections::BTreeMap, ffi::c_void, fmt::Debug};

use openzt_detour::generated::{
    bfresource::{PREPARE, RELEASE_2, SET_HANDLE_6},
    bfresourceptr::DELREF_0,
    gxlleanim::{DESTRUCTOR, RELEASE},
    gxlleanimset::{ATTEMPT_0 as SET_ATTEMPT, DESTRUCTOR as SET_DESTRUCTOR, RELEASE as SET_RELEASE},
};

use crate::{
    globals::get_module_base,
    gxlleanim::{self, ANIM_SIZE},
    reimplementation_tests::{harness::finish_test, synthetic_config::SyntheticConfig},
    resource_manager::{bfresourcemgr::BFResourcePtr, lazyresourcemap::get_ref_count},
    std_vectors, vanilla_pool,
    util::{get_from_memory, save_to_memory, ZTString},
};

#[derive(Clone, Copy, Debug)]
enum Pole {
    Vanilla,
    Port,
    Hooked,
}

fn compare_poles<T: PartialEq + Debug>(failures: &mut Vec<String>, label: &str, mut case: impl FnMut(Pole) -> T) -> T {
    let vanilla = case(Pole::Vanilla);
    for pole in [Pole::Port, Pole::Hooked] {
        let other = case(pole);
        if other != vanilla && failures.len() < 20 {
            failures.push(format!("{label}: {pole:?} {other:x?} != vanilla {vanilla:x?}"));
        }
    }
    vanilla
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn set_handle(pole: Pole, slot: u32, resource: u32) {
    unsafe {
        match pole {
            Pole::Vanilla => SET_HANDLE_6.vanilla()(slot as *const u32, resource as *const u32),
            Pole::Port => gxlleanim::set_handle(slot, resource),
            Pole::Hooked => SET_HANDLE_6.hooked()(slot as *const u32, resource as *const u32),
        }
    }
}

fn release_handle(pole: Pole, slot: u32) {
    unsafe {
        match pole {
            Pole::Vanilla => RELEASE_2.vanilla()(slot as *const c_void),
            Pole::Port => gxlleanim::set_handle(slot, 0),
            Pole::Hooked => RELEASE_2.hooked()(slot as *const c_void),
        }
    }
}

fn release_anim(pole: Pole, anim: u32) {
    unsafe {
        match pole {
            Pole::Vanilla => RELEASE.vanilla()(anim as *const u32),
            Pole::Port => gxlleanim::release_anim(anim),
            Pole::Hooked => RELEASE.hooked()(anim as *const u32),
        }
    }
}

fn destruct_anim(pole: Pole, anim: u32) {
    unsafe {
        match pole {
            Pole::Vanilla => DESTRUCTOR.vanilla()(anim as *const u32),
            Pole::Port => gxlleanim::destruct_anim(anim),
            Pole::Hooked => DESTRUCTOR.hooked()(anim as *const u32),
        }
    }
}

fn release_set(pole: Pole, set: u32) {
    unsafe {
        match pole {
            Pole::Vanilla => SET_RELEASE.vanilla()(set as *const c_void),
            Pole::Port => gxlleanim::release_set(set),
            Pole::Hooked => SET_RELEASE.hooked()(set as *const c_void),
        }
    }
}

/// A resource registered in the resource map, so a release shows up in its holder count.
struct Resource {
    config: SyntheticConfig,
}

impl Resource {
    fn new() -> Self {
        Resource { config: SyntheticConfig::new("[a]\nk=1\n") }
    }

    /// Takes one holder into `slot`, as the game's lookup does.
    fn hold(&self, slot: u32) -> u32 {
        save_to_memory(slot, 0u32);
        unsafe { PREPARE.hooked()(slot as *const u32, self.config.path_cstr().as_ptr() as *const u8) };
        word(slot)
    }

    fn count(&self) -> Option<u32> {
        get_ref_count(self.config.path())
    }
}

fn drop_holder(resource: u32) {
    unsafe { DELREF_0.hooked()(resource as *const u32) }
}

/// Whether `block` of `bytes` bytes is the block last handed back to its freelist.
fn is_freelist_head(block: u32, bytes: u32) -> bool {
    if block == 0 || bytes == 0 || bytes > vanilla_pool::SMALL_BLOCK_LIMIT {
        return false;
    }
    word(get_module_base("zoo.exe") as u32 + 0x0023_8000 + ((bytes - 1) >> 3) * 4) == block
}

fn check_handles(failures: &mut Vec<String>, first: &Resource, second: &Resource) {
    let (mut slot, mut keeper) = (Box::new(0u32), Box::new(0u32));
    let (slot, keeper) = (&mut *slot as *mut u32 as u32, &mut *keeper as *mut u32 as u32);
    // 0 is no resource, 1 the slot's first resource, 2 the other one.
    for (old, new) in [(0u32, 0u32), (1, 1), (1, 0), (0, 2), (1, 2)] {
        compare_poles(failures, &format!("setHandle {old} -> {new}"), |pole| {
            let held = first.hold(slot);
            let other = second.hold(keeper);
            if old == 0 {
                save_to_memory(slot, 0u32);
                drop_holder(held);
            }
            let holders = word(other);
            set_handle(pole, slot, [0, held, other][new as usize]);
            let stored = word(slot);
            let which = if stored == 0 {
                0
            } else if stored == held {
                1
            } else if stored == other {
                2
            } else {
                3
            };
            let outcome = (which, first.count(), second.count(), word(other).wrapping_sub(holders));
            save_to_memory(other, holders);
            if stored == held && held != 0 {
                drop_holder(held);
            }
            drop_holder(other);
            outcome
        });
    }
    for held in [false, true] {
        compare_poles(failures, &format!("BFResource::release held={held}"), |pole| {
            save_to_memory(slot, 0u32);
            if held {
                first.hold(slot);
            }
            release_handle(pole, slot);
            (word(slot), first.count())
        });
    }
}

/// Writes a `GXLLEAnim` at `anim` with a `capacity`-frame buffer holding `frames` frames. Returns the buffer.
fn build_anim(anim: u32, capacity: u32, frames: u32, resource: Option<&Resource>) -> u32 {
    let buffer = std_vectors::allocate(capacity * 4);
    for (offset, value) in [(0x00, 0x1111u32), (0x04, 0x2222), (0x08, buffer), (0x0c, buffer + frames * 4), (0x10, buffer + capacity * 4), (0x14, 0), (0x18, 0xcdcd_cd01)] {
        save_to_memory(anim + offset, value);
    }
    if let Some(resource) = resource {
        resource.hold(anim + 0x14);
    }
    buffer
}

/// An animation's words with its frame buffer pointers made relative to `buffer`.
fn anim_words(anim: u32, buffer: u32) -> [u32; 7] {
    let mut words: [u32; 7] = std::array::from_fn(|index| word(anim + index as u32 * 4));
    if buffer != 0 {
        for value in &mut words[2..5] {
            *value = value.wrapping_sub(buffer);
        }
    }
    words
}

fn check_anims(failures: &mut Vec<String>, resource: &Resource) {
    let mut storage = Box::new([0u32; 7]);
    let anim = storage.as_mut_ptr() as u32;
    for (capacity, frames) in [(0u32, 0u32), (4, 3), (32, 32), (40, 10)] {
        for held in [false, true] {
            for destruct in [false, true] {
                let label = format!("GXLLEAnim {} capacity={capacity} held={held}", if destruct { "destructor" } else { "release" });
                compare_poles(failures, &label, |pole| {
                    let buffer = build_anim(anim, capacity, frames, held.then_some(resource));
                    if destruct {
                        destruct_anim(pole, anim);
                    } else {
                        release_anim(pole, anim);
                    }
                    let outcome = (anim_words(anim, buffer), resource.count(), is_freelist_head(buffer, capacity * 4));
                    if !destruct {
                        vanilla_pool::free(buffer, capacity * 4);
                    }
                    outcome
                });
            }
        }
    }
}

fn check_sets(failures: &mut Vec<String>, first: &Resource, second: &Resource) {
    const CAPACITY: u32 = 4;
    let mut set_storage = Box::new([0u32; 10]);
    let mut anim_storage = Box::new([0u32; 7 * 4]);
    let set = set_storage.as_mut_ptr() as u32;
    let anims = anim_storage.as_mut_ptr() as u32;
    for count in [0u32, 1, 3] {
        for releases in [1, 2] {
            compare_poles(failures, &format!("GXLLEAnimSet::release count={count} times={releases}"), |pole| {
                for index in 0..10 {
                    save_to_memory(set + index * 4, 0x100 + index);
                }
                save_to_memory(set + 0x10, anims);
                save_to_memory(set + 0x14, anims + count * ANIM_SIZE);
                save_to_memory(set + 0x18, anims + 4 * ANIM_SIZE);
                let buffers: Vec<u32> = (0..count)
                    .map(|index| build_anim(anims + index * ANIM_SIZE, CAPACITY, index + 1, [Some(first), None, Some(second)][index as usize]))
                    .collect();
                for _ in 0..releases {
                    release_set(pole, set);
                }
                let mut set_words: [u32; 10] = std::array::from_fn(|index| word(set + index as u32 * 4));
                for value in &mut set_words[4..7] {
                    *value = value.wrapping_sub(anims);
                }
                let elements: Vec<[u32; 7]> = (0..count).map(|index| anim_words(anims + index * ANIM_SIZE, buffers[index as usize])).collect();
                // The freed frame buffers in freelist order, by animation index.
                let mut block = word(get_module_base("zoo.exe") as u32 + 0x0023_8000 + ((CAPACITY * 4 - 1) >> 3) * 4);
                let mut freed = Vec::new();
                for _ in 0..count {
                    freed.push(buffers.iter().position(|&buffer| buffer == block));
                    if block == 0 {
                        break;
                    }
                    block = word(block);
                }
                (set_words, elements, freed, first.count(), second.count())
            });
        }
    }
}

/// `GXLLEANIM_DETOURS_ENABLED` - wiring check.
pub(crate) fn run_gxlleanim_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let failures = gxlleanim::live_support::detour_status()
        .into_iter()
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| format!("detour not enabled: {name}"))
        .collect();
    finish_test("GXLLEANIM_DETOURS_ENABLED", failures, failure_log)
}

/// `GXLLEANIM_TEARDOWN_FIXTURE` - see the module documentation.
pub(crate) fn run_gxlleanim_teardown_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let (first, second) = (Resource::new(), Resource::new());
    let mut probe = Box::new(0u32);
    let probe = &mut *probe as *mut u32 as u32;
    let held = first.hold(probe);
    if held == 0 || first.count() != Some(1) {
        failures.push(format!("the test resource was not served: {held:#x}, count {:?}", first.count()));
    } else {
        drop_holder(held);
        check_handles(&mut failures, &first, &second);
        check_anims(&mut failures, &first);
        check_sets(&mut failures, &first, &second);
    }
    finish_test("GXLLEANIM_TEARDOWN_FIXTURE", failures, failure_log)
}

/// The holder count of every resource the set's animations hold, by name.
fn holder_counts(names: &[String]) -> BTreeMap<String, Option<u32>> {
    names.iter().map(|name| (name.clone(), get_ref_count(name))).collect()
}

/// `GXLLEANIM_REAL_SET_LIVE` - see the module documentation.
pub(crate) fn run_gxlleanim_real_set_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let mut storage = Box::new([0u32; 10]);
    let set = storage.as_mut_ptr() as u32;
    for name in [c"objects/smile/idle/idle.ani", c"objects/frown/idle/idle.ani"] {
        let outcome = compare_poles(&mut failures, &format!("{name:?}"), |pole| {
            storage.fill(0);
            if !unsafe { SET_ATTEMPT.hooked()(set as *const c_void, name.as_ptr()) } {
                return None;
            }
            let (begin, end) = (word(set + 0x10), word(set + 0x14));
            let anims: Vec<u32> = (begin..end).step_by(ANIM_SIZE as usize).collect();
            let names: Vec<String> = anims
                .iter()
                .map(|&anim| word(anim + 0x14))
                .filter(|&resource| resource != 0)
                .map(|resource| get_from_memory::<BFResourcePtr>(resource).bf_resource_name.copy_to_string())
                .collect();
            let frames: Vec<u32> = anims.iter().map(|&anim| word(anim + 0x0c).wrapping_sub(word(anim + 0x08))).collect();
            let before = holder_counts(&names);
            release_set(pole, set);
            let after = holder_counts(&names);
            let emptied = word(set + 0x14) == word(set + 0x10);
            let cleared = [0x00, 0x04, 0x08].iter().all(|&offset| word(set + offset) == 0);
            let handles: Vec<u32> = anims.iter().map(|&anim| word(anim + 0x14)).collect();
            unsafe { SET_DESTRUCTOR.vanilla()(set as *const c_void) };
            Some((frames, names, before, after, emptied, cleared, handles))
        });
        match outcome {
            None => failures.push(format!("{name:?}: the set did not load")),
            Some((_, names, before, after, ..)) => {
                if names.is_empty() {
                    failures.push(format!("{name:?}: the set holds no resources"));
                }
                for (resource, count) in &before {
                    let held = names.iter().filter(|name| *name == resource).count() as u32;
                    if after[resource] != count.map(|count| count.saturating_sub(held)) {
                        failures.push(format!("{resource}: holders went {count:?} -> {:?} with {held} handles released", after[resource]));
                    }
                }
            }
        }
    }
    finish_test("GXLLEANIM_REAL_SET_LIVE", failures, failure_log)
}

fn uninit_copy(pole: Pole, first: u32, last: u32, dst: u32) -> u32 {
    unsafe {
        match pole {
            Pole::Vanilla => gxlleanim::UNINITIALIZED_COPY_GXLLEANIM.vanilla()(first as *const u32, last as *const u32, dst as *mut u32) as u32,
            Pole::Port => gxlleanim::uninitialized_copy_gxlleanim(first, last, dst),
            Pole::Hooked => gxlleanim::UNINITIALIZED_COPY_GXLLEANIM.hooked()(first as *const u32, last as *const u32, dst as *mut u32) as u32,
        }
    }
}

/// `GXLLEANIM_UNINITIALIZED_COPY_LIVE` - compares `msvc_std::vector_GXLLEAnim::uninitialized_copy_GXLLEAnim`
/// (`0x004bff2d`) across `.vanilla()`, the Rust port and `.hooked()` on empty, null-dst, synthetic multi-element
/// (pooled and heap frame buffers, held and null handles) and real `GXLLEAnimSet` animations.
pub(crate) fn run_gxlleanim_uninitialized_copy_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let (first, second) = (Resource::new(), Resource::new());
    let mut src_storage = Box::new([0u32; 7 * 4]);
    let mut dst_storage = Box::new([0u32; 7 * 4]);
    let src = src_storage.as_mut_ptr() as u32;
    let dst = dst_storage.as_mut_ptr() as u32;

    // Empty range: returns dst unchanged.
    compare_poles(&mut failures, "empty range", |pole| {
        dst_storage.fill(0xdead_beef);
        let ret = uninit_copy(pole, src, src, dst);
        (ret.wrapping_sub(dst), dst_storage[0])
    });

    // Null destination: skips writes, still returns count * ANIM_SIZE.
    compare_poles(&mut failures, "null dst", |pole| {
        let b0 = build_anim(src, 4, 2, Some(&first));
        let ret = uninit_copy(pole, src, src + ANIM_SIZE, 0);
        let rc = first.count();
        gxlleanim::destruct_anim(src);
        let _ = b0;
        (ret, rc)
    });

    // Synthetic multi-element copies covering empty, pooled (4, 16) and heap (40) frame buffers.
    let specs: [(u32, u32, Option<&Resource>, u8); 4] = [
        (0, 0, None, 0),
        (4, 3, Some(&first), 1),
        (16, 12, None, 0x7f),
        (40, 35, Some(&second), 0xff),
    ];
    for count in [1usize, 2, 4] {
        compare_poles(&mut failures, &format!("synthetic count={count}"), |pole| {
            let mut src_bufs = Vec::new();
            for (i, &(cap, frames, res, flag)) in specs.iter().take(count).enumerate() {
                let elem = src + i as u32 * ANIM_SIZE;
                let buf = build_anim(elem, cap, frames, res);
                save_to_memory(elem, 0x1000 + i as u32);
                save_to_memory(elem + 4, 0x2000 + i as u32);
                for f in 0..frames {
                    save_to_memory(buf + f * 4, 0x5000 + i as u32 * 100 + f);
                }
                save_to_memory(elem + 0x18, flag);
                src_bufs.push(buf);
            }
            dst_storage.fill(0xaaaa_aaaa);
            let ret = uninit_copy(pole, src, src + count as u32 * ANIM_SIZE, dst);
            let mut copied = Vec::new();
            for i in 0..count {
                let d = dst + i as u32 * ANIM_SIZE;
                let dbuf = word(d + 0x08);
                let dend = word(d + 0x0c);
                let dcap = word(d + 0x10);
                let n = dend.wrapping_sub(dbuf) / 4;
                let frames: Vec<u32> = (0..n).map(|f| word(dbuf + f * 4)).collect();
                copied.push((word(d), word(d + 4), n, dcap.wrapping_sub(dbuf), word(d + 0x14), get_from_memory::<u8>(d + 0x18), frames));
            }
            let counts = (first.count(), second.count());
            for i in 0..count {
                gxlleanim::destruct_anim(dst + i as u32 * ANIM_SIZE);
                gxlleanim::destruct_anim(src + i as u32 * ANIM_SIZE);
            }
            let after_counts = (first.count(), second.count());
            (ret.wrapping_sub(dst), copied, counts, after_counts)
        });
    }

    // Real loaded GXLLEAnimSet from the live game.
    let mut set_storage = Box::new([0u32; 10]);
    let set = set_storage.as_mut_ptr() as u32;
    let name = c"objects/smile/idle/idle.ani";
    let real_outcome = compare_poles(&mut failures, "real GXLLEAnimSet copy", |pole| {
        set_storage.fill(0);
        if !unsafe { SET_ATTEMPT.hooked()(set as *const c_void, name.as_ptr()) } {
            return None;
        }
        let (begin, end) = (word(set + 0x10), word(set + 0x14));
        let count = end.wrapping_sub(begin) / ANIM_SIZE;
        let mut copy_buf = vec![0u32; (count * 7) as usize];
        let copy_addr = copy_buf.as_mut_ptr() as u32;
        let names: Vec<String> = (0..count)
            .map(|i| word(begin + i * ANIM_SIZE + 0x14))
            .filter(|&r| r != 0)
            .map(|r| get_from_memory::<BFResourcePtr>(r).bf_resource_name.copy_to_string())
            .collect();
        let before = holder_counts(&names);
        let ret = uninit_copy(pole, begin, end, copy_addr);
        let mid = holder_counts(&names);
        let mut summary = Vec::new();
        for i in 0..count {
            let d = copy_addr + i * ANIM_SIZE;
            let dbuf = word(d + 0x08);
            let dend = word(d + 0x0c);
            let frames: Vec<u32> = (0..dend.wrapping_sub(dbuf) / 4).map(|f| word(dbuf + f * 4)).collect();
            summary.push((word(d), word(d + 4), frames, word(d + 0x14) != 0, get_from_memory::<u8>(d + 0x18)));
            gxlleanim::destruct_anim(d);
        }
        let after = holder_counts(&names);
        unsafe { SET_DESTRUCTOR.vanilla()(set as *const c_void) };
        Some((ret.wrapping_sub(copy_addr), summary, before, mid, after))
    });
    if real_outcome.is_none() {
        failures.push(format!("{name:?}: the set did not load"));
    }

    finish_test("GXLLEANIM_UNINITIALIZED_COPY_LIVE", failures, failure_log)
}

/// `GXLLEANIM_DELETING_DTOR_LIVE`: compares `GXLLEAnim::scalar_deleting_destructor` (`0x0060e4f5`,
/// `msvc_std_vector_deleter::VECTOR_DELETER`) across `.vanilla()`, `gxlleanim::destruct_anim_deleting`, and
/// `.hooked()` for both `flags = 0` (in-place) and `flags = 1` (heap-allocated via `operator new`).
pub(crate) fn run_gxlleanim_deleting_dtor_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{gxlleanim::SCALAR_DELETING_DESTRUCTOR_0X60E4F5, standalone::OPERATOR_NEW};
    use crate::reimplementation_tests::{delete_recorder, harness::with_ports_off};

    let mut failures = Vec::new();
    let resource = Resource::new();
    let mut probe = Box::new(0u32);
    let probe_addr = &mut *probe as *mut u32 as u32;
    let held = resource.hold(probe_addr);
    if held == 0 || resource.count() != Some(1) {
        failures.push(format!("the test resource was not served: {held:#x}, count {:?}", resource.count()));
        return finish_test("GXLLEANIM_DELETING_DTOR_LIVE", failures, failure_log);
    }
    drop_holder(held);

    let mut storage = Box::new([0u32; 7]);
    for flags in [0u8, 1u8] {
        for (capacity, frames) in [(0u32, 0u32), (4, 3), (40, 10)] {
            for is_held in [false, true] {
                let label = format!("GXLLEAnim deleting dtor flags={flags} cap={capacity} held={is_held}");
                let mut observed = Vec::new();
                compare_poles(&mut failures, &label, |pole| {
                    let anim = if flags == 0 {
                        storage.as_mut_ptr() as u32
                    } else {
                        (unsafe { OPERATOR_NEW.original()(ANIM_SIZE) }) as u32
                    };
                    let buffer = build_anim(anim, capacity, frames, is_held.then_some(&resource));
                    let captured = delete_recorder::capture(|| match pole {
                        Pole::Vanilla => with_ports_off(&["gxlleanim", "std_vectors"], || unsafe {
                            SCALAR_DELETING_DESTRUCTOR_0X60E4F5.vanilla()(anim as *const u32, flags) as u32
                        }),
                        Pole::Port => gxlleanim::destruct_anim_deleting(anim, flags),
                        Pole::Hooked => unsafe { SCALAR_DELETING_DESTRUCTOR_0X60E4F5.hooked()(anim as *const u32, flags) as u32 },
                    });
                    let words = if flags == 0 { Some(anim_words(anim, buffer)) } else { None };
                    match captured {
                        Some((ret, deleted)) => {
                            let freed_self = deleted.contains(&anim);
                            let deleted_tags: Vec<Option<u8>> = deleted
                                .iter()
                                .map(|&p| {
                                    if p == anim {
                                        Some(0)
                                    } else if buffer != 0 && p == buffer {
                                        Some(1)
                                    } else {
                                        None
                                    }
                                })
                                .collect();
                            observed.push((pole, true, freed_self));
                            Some((ret == anim, words, resource.count(), is_freelist_head(buffer, capacity * 4), deleted_tags))
                        }
                        None => {
                            observed.push((pole, false, false));
                            None
                        }
                    }
                });
                let expect_free = flags & 1 != 0;
                for (pole, installed, freed_self) in observed {
                    if !installed {
                        failures.push(format!("{label} ({pole:?}): operator_delete recorder could not be installed"));
                    } else if freed_self != expect_free {
                        failures.push(format!("{label} ({pole:?}): expected freed_self={expect_free}, got {freed_self}"));
                    }
                }
            }
        }
    }

    finish_test("GXLLEANIM_DELETING_DTOR_LIVE", failures, failure_log)
}
