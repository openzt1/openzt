//! Real-vs-port comparisons for the sound mixer ports: `GXMixer`'s constructor, `setBase`, `setPlaying`,
//! `advanceSet` and `getTotalTime`, the `GXMixerLink` constructor and destructor, the mixer queue's construction, the
//! reallocating `vector<GXMixerLink>` insert and the `DX8Sound` constructor.
//!
//! - `SOUND_MIXER_DETOURS_ENABLED`: the `DX8Sound` and mixer detours are installed.
//! - `SOUND_MIXER_FIXTURE`: every case runs against the vanilla body, the Rust function and the detoured address over
//!   standalone objects. The animation sets the links point at are stand-ins holding the words these functions read.

use std::{ffi::c_void, fmt::Debug};

use openzt_detour::generated::{
    dx8sound::CONSTRUCTOR as SOUND_CONSTRUCTOR,
    gxmixer::{ADVANCE_SET, CONSTRUCTOR, GET_TOTAL_TIME, SET_BASE, SET_PLAYING},
    gxmixerlink::{CONSTRUCTOR as LINK_CONSTRUCTOR, DESTRUCTOR as LINK_DESTRUCTOR, DURATION as LINK_DURATION},
    msvc_std_dequegxmixerchain::INIT_0X40E4D6,
};

use crate::{
    bfentity::destroy_mixer,
    gxmixer::{self, live_support::build_fake_mixer},
    msvc_deque::{MsvcDeque, MIXER_QUEUE_BLOCK_BYTES},
    reimplementation_tests::harness::finish_test,
    std_vectors::{self, MIXER_LINK_SIZE},
    util::{get_from_memory, save_to_memory},
    ztbuilding::ZTBuilding,
};

#[derive(Clone, Copy, Debug)]
enum Pole {
    Vanilla,
    Port,
    Hooked,
}

/// Runs `case` against the vanilla body, then the port and the detoured address, and records any difference.
fn compare_poles<T: PartialEq + Debug>(failures: &mut Vec<String>, label: &str, mut case: impl FnMut(Pole) -> T) {
    let vanilla = case(Pole::Vanilla);
    for pole in [Pole::Port, Pole::Hooked] {
        let other = case(pole);
        if other != vanilla && failures.len() < 20 {
            failures.push(format!("{label}: {pole:?} {other:x?} != vanilla {vanilla:x?}"));
        }
    }
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

/// A stand-in animation set: `anims` animation entries at `+0x10..+0x14`, the stamp at `+0x1c` and the reference
/// count at `+0x20`.
struct Sets {
    sets: Vec<Box<[u32; 16]>>,
    _anims: Box<[u32; 7 * 8]>,
}

const BASE_REFCOUNT: u32 = 1000;

impl Sets {
    fn new() -> Self {
        let anims = Box::new([0u32; 7 * 8]);
        let begin = anims.as_ptr() as u32;
        let sets = [3u32, 5, 1]
            .into_iter()
            .map(|count| {
                let mut set = Box::new([0u32; 16]);
                set[4] = begin;
                set[5] = begin + count * 0x1c;
                set
            })
            .collect();
        Sets { sets, _anims: anims }
    }

    fn address(&self, index: usize) -> u32 {
        self.sets[index].as_ptr() as u32
    }

    fn reset(&self) {
        for index in 0..self.sets.len() {
            save_to_memory(self.address(index) + 0x1c, 0u32);
            save_to_memory(self.address(index) + 0x20, BASE_REFCOUNT);
        }
    }

    fn counts(&self) -> Vec<u32> {
        (0..self.sets.len()).flat_map(|index| [word(self.address(index) + 0x1c), word(self.address(index) + 0x20)]).collect()
    }

    /// A set's index, so logs do not depend on where the stand-ins are.
    fn name(&self, address: u32) -> u32 {
        (0..self.sets.len()).find(|&index| self.address(index) == address).map_or(address, |index| index as u32)
    }

    /// `count` links cycling through the sets, `{anim, sound, flag}`, the flag word's upper bytes left dirty.
    /// `variant` 1 changes the last link's sound and 2 its flag byte.
    fn links(&self, count: u32, variant: u32) -> Vec<[u32; 3]> {
        (0..count)
            .map(|index| {
                let last = index + 1 == count;
                let sound = 100 + index + u32::from(last && variant == 1);
                let flag = 0xcdcd_cd00 | ((index & 1) + u32::from(last && variant == 2) * 2);
                [self.address(index as usize % 3), sound, flag]
            })
            .collect()
    }
}

/// A `{begin, end, cap}` header over Rust-owned links, for the functions that only read a vector.
struct Source {
    header: Box<[u32; 3]>,
    _links: Vec<[u32; 3]>,
}

impl Source {
    fn new(links: Vec<[u32; 3]>) -> Self {
        let begin = links.as_ptr() as u32;
        let end = begin + links.len() as u32 * MIXER_LINK_SIZE;
        Source { header: Box::new([begin, end, end]), _links: links }
    }

    fn address(&self) -> u32 {
        self.header.as_ptr() as u32
    }
}

/// Fills the vector at `vector` with copies of `links` in a buffer from vanilla's allocator with `spare` free slots.
fn fill(vector: u32, links: &[[u32; 3]], spare: u32) {
    let capacity = links.len() as u32 + spare;
    let begin = std_vectors::allocate(capacity * MIXER_LINK_SIZE);
    for (index, link) in links.iter().enumerate() {
        std_vectors::mixer_link_copy(begin + index as u32 * MIXER_LINK_SIZE, link.as_ptr() as u32);
    }
    save_to_memory(vector, begin);
    save_to_memory(vector + 4, begin + links.len() as u32 * MIXER_LINK_SIZE);
    save_to_memory(vector + 8, begin + capacity * MIXER_LINK_SIZE);
}

/// The element count, capacity and every link's set, sound and flag byte.
fn vector_log(sets: &Sets, vector: u32) -> Vec<u32> {
    let [begin, end, capacity]: [u32; 3] = get_from_memory(vector);
    let mut log = vec![(end - begin) / MIXER_LINK_SIZE, (capacity - begin) / MIXER_LINK_SIZE];
    for link in (begin..end).step_by(MIXER_LINK_SIZE as usize) {
        log.extend([sets.name(word(link)), word(link + 4), u32::from(get_from_memory::<u8>(link + 8))]);
    }
    log
}

/// The queue's two iterators relative to their blocks and table, and the table's size.
fn deque_shape(deque: u32) -> Vec<u32> {
    let map = word(deque + 0x20);
    let mut shape = vec![word(deque + 0x24)];
    for iterator in [deque, deque + 0x10] {
        let [cur, first, last, node]: [u32; 4] = get_from_memory(iterator);
        shape.extend([cur - first, last - first, node - map, u32::from(word(node) == first)]);
    }
    shape
}

fn queued_chains(sets: &Sets, deque: u32) -> Vec<Vec<u32>> {
    let [mut element, _, mut block_end, mut node]: [u32; 4] = get_from_memory(deque);
    let end = word(deque + 0x10);
    let mut chains = Vec::new();
    while element != end {
        chains.push(vector_log(sets, element));
        element += MIXER_LINK_SIZE;
        if element == block_end {
            node += 4;
            element = word(node);
            block_end = element + MIXER_QUEUE_BLOCK_BYTES;
        }
    }
    chains
}

fn mixer_log(sets: &Sets, mixer: u32) -> Vec<Vec<u32>> {
    let mut log = vec![vector_log(sets, mixer), vector_log(sets, mixer + 0xc), deque_shape(mixer + 0x18)];
    log.push((0x40..0x60).step_by(4).map(|offset| word(mixer + offset)).collect());
    log.push((0x60..0x65).map(|offset| u32::from(get_from_memory::<u8>(mixer + offset))).collect());
    log.extend(queued_chains(sets, mixer + 0x18));
    log.push(sets.counts());
    log
}

/// A mixer with its time state dirtied, one of the animations selected and both link arrays filled. Boxed so a queue
/// can be pushed onto it as onto an entity at `mixer - 0x74`.
struct Mixer(Box<[u32; 0x1a]>);

impl Mixer {
    fn new(playing: (&[[u32; 3]], u32), base: (&[[u32; 3]], u32)) -> Self {
        let mut words = Box::new([0u32; 0x1a]);
        let mixer = words.as_mut_ptr() as u32;
        gxmixer::construct(mixer);
        fill(mixer, playing.0, playing.1);
        fill(mixer + 0xc, base.0, base.1);
        for (offset, value) in [(0x4c, 1u32), (0x50, 11), (0x54, 12), (0x58, 1), (0x5c, 13)] {
            save_to_memory(mixer + offset, value);
        }
        for (offset, value) in [(0x60, 0u8), (0x63, 1), (0x64, 7)] {
            save_to_memory(mixer + offset, value);
        }
        Mixer(words)
    }

    fn address(&self) -> u32 {
        self.0.as_ptr() as u32
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        unsafe { destroy_mixer(self.address()) };
    }
}

fn set_base(pole: Pole, mixer: u32, links: u32, play_now: bool) {
    match pole {
        Pole::Vanilla => unsafe { SET_BASE.vanilla()(mixer as *const u32, links as *const i32, i8::from(play_now)) },
        Pole::Port => gxmixer::set_base(mixer, links, play_now),
        Pole::Hooked => unsafe { SET_BASE.hooked()(mixer as *const u32, links as *const i32, i8::from(play_now)) },
    }
}

fn set_playing(pole: Pole, mixer: u32, links: u32) -> bool {
    match pole {
        Pole::Vanilla => unsafe { SET_PLAYING.vanilla()(mixer as *const u32, links as *const c_void) },
        Pole::Port => gxmixer::set_playing(mixer, links),
        Pole::Hooked => unsafe { SET_PLAYING.hooked()(mixer as *const u32, links as *const c_void) },
    }
}

fn advance_set(pole: Pole, mixer: u32) {
    match pole {
        Pole::Vanilla => unsafe { ADVANCE_SET.vanilla()(mixer as *const u32) },
        Pole::Port => gxmixer::advance_set(mixer),
        Pole::Hooked => unsafe { ADVANCE_SET.hooked()(mixer as *const u32) },
    }
}

fn check_set_base_and_set_playing(failures: &mut Vec<String>) {
    let sets = Sets::new();
    for playing in [0u32, 1, 2, 4] {
        for base in [0u32, 1, 2, 4] {
            for source in [0u32, 1, 2, 4] {
                for variant in [0u32, 1, 2] {
                    for spare in [0u32, 2] {
                        for play_now in [false, true] {
                            let label = format!("setBase playing={playing} base={base} source={source} variant={variant} spare={spare} play={play_now}");
                            compare_poles(failures, &label, |pole| {
                                sets.reset();
                                let links = Source::new(sets.links(source, variant));
                                let mixer = Mixer::new((&sets.links(playing, 0), spare), (&sets.links(base, 0), spare));
                                set_base(pole, mixer.address(), links.address(), play_now);
                                mixer_log(&sets, mixer.address())
                            });
                        }
                        let label = format!("setPlaying playing={playing} base={base} source={source} variant={variant} spare={spare}");
                        compare_poles(failures, &label, |pole| {
                            sets.reset();
                            let links = Source::new(sets.links(source, variant));
                            let mixer = Mixer::new((&sets.links(playing, 0), spare), (&sets.links(base, 0), spare));
                            let changed = set_playing(pole, mixer.address(), links.address());
                            (changed, mixer_log(&sets, mixer.address()))
                        });
                    }
                }
            }
        }
    }
    for playing in [0u32, 1, 3] {
        for base in [0u32, 1, 3] {
            // The mixer's own arrays as the source: the playing one (never differs) and the base one.
            for offset in [0u32, 0xc] {
                for play_now in [false, true] {
                    compare_poles(failures, &format!("setBase from +{offset:#x} playing={playing} base={base} play={play_now}"), |pole| {
                        sets.reset();
                        let mixer = Mixer::new((&sets.links(playing, 0), 1), (&sets.links(base, 1), 1));
                        set_base(pole, mixer.address(), mixer.address() + offset, play_now);
                        mixer_log(&sets, mixer.address())
                    });
                }
                compare_poles(failures, &format!("setPlaying from +{offset:#x} playing={playing} base={base}"), |pole| {
                    sets.reset();
                    let mixer = Mixer::new((&sets.links(playing, 0), 1), (&sets.links(base, 1), 1));
                    let changed = set_playing(pole, mixer.address(), mixer.address() + offset);
                    (changed, mixer_log(&sets, mixer.address()))
                });
            }
        }
    }
}

/// `advanceSet` through queues of several blocks and on into the empty-queue path.
fn check_advance_set(failures: &mut Vec<String>) {
    let sets = Sets::new();
    for chains in [0u32, 1, 2, 3, 41, 42, 43, 85] {
        for base in [0u32, 1, 2] {
            compare_poles(failures, &format!("advanceSet chains={chains} base={base}"), |pole| {
                sets.reset();
                let mixer = Mixer::new((&sets.links(1, 0), 0), (&sets.links(base, 0), 0));
                let entity = ZTBuilding(mixer.address().wrapping_sub(0x74));
                for chain in 0..chains {
                    let links = Source::new(sets.links(1 + chain % 3, chain % 2));
                    entity.queue_chain(links.address());
                }
                let mut log = Vec::new();
                for _ in 0..chains + 2 {
                    save_to_memory(mixer.address() + 0x60, 0u8);
                    save_to_memory(mixer.address() + 0x63, 0u8);
                    advance_set(pole, mixer.address());
                    log.push(mixer_log(&sets, mixer.address()));
                }
                log
            });
        }
    }
}

fn check_total_time(failures: &mut Vec<String>) {
    // `(frames, count byte, has data)`: loaded animations only, as a stand-in cannot be acquired.
    let anims = [(3u32, 0u8, true), (5, 1, true), (1, 3, true), (200, 0, true)];
    for duration in [0u32, 1, 100, 0x0200_0000, u32::MAX] {
        for index in 0..5u32 {
            for set_index in [0u32, 1, 2] {
                let fake = build_fake_mixer(2, &anims, 0);
                for anim in 0..anims.len() as u32 {
                    save_to_memory(fake.anim_base + anim * 0x1c, duration.wrapping_add(anim));
                }
                save_to_memory(fake.mixer + 0x4c, index);
                save_to_memory(fake.mixer + 0x58, set_index);
                compare_poles(failures, &format!("getTotalTime duration={duration} index={index} set={set_index}"), |pole| match pole {
                    Pole::Vanilla => unsafe { GET_TOTAL_TIME.vanilla()(fake.mixer as *const u32) as u32 },
                    Pole::Port => unsafe { gxmixer::get_total_time(fake.mixer) },
                    Pole::Hooked => unsafe { GET_TOTAL_TIME.hooked()(fake.mixer as *const u32) as u32 },
                });
            }
        }
    }
}

fn check_constructors(failures: &mut Vec<String>) {
    compare_poles(failures, "GXMixer::GXMixer", |pole| {
        let mut words = Box::new([0xabab_abab_u32; 0x1a]);
        let mixer = words.as_mut_ptr() as u32;
        let returned = match pole {
            Pole::Vanilla => unsafe { CONSTRUCTOR.vanilla()(mixer as *const u32) as u32 },
            Pole::Port => gxmixer::construct(mixer),
            Pole::Hooked => unsafe { CONSTRUCTOR.hooked()(mixer as *const u32) as u32 },
        };
        let links: Vec<u32> = words[..6].to_vec();
        let state: Vec<u32> = words[0x10..].to_vec();
        let shape = deque_shape(mixer + 0x18);
        unsafe { destroy_mixer(mixer) };
        (returned == mixer, links, shape, state)
    });

    // 2000 elements take a block table over the small-block limit.
    for count in [0u32, 1, 41, 42, 43, 83, 84, 300, 1300, 2000] {
        compare_poles(failures, &format!("deque init {count}"), |pole| {
            let mut words = Box::new([0xabab_abab_u32; 10]);
            let deque = words.as_mut_ptr() as u32;
            match pole {
                Pole::Vanilla => unsafe { INIT_0X40E4D6.vanilla()(deque as *const u32, count) },
                Pole::Port => MsvcDeque::new(deque, MIXER_QUEUE_BLOCK_BYTES).init(count, MIXER_LINK_SIZE),
                Pole::Hooked => unsafe { INIT_0X40E4D6.hooked()(deque as *const u32, count) },
            }
            let shape = deque_shape(deque);
            MsvcDeque::new(deque, MIXER_QUEUE_BLOCK_BYTES).destroy();
            shape
        });
    }

    compare_poles(failures, "DX8Sound::DX8Sound", |pole| {
        let mut words = Box::new([0xabab_abab_u32; 9]);
        let sound = words.as_mut_ptr() as u32;
        let returned = match pole {
            Pole::Vanilla => unsafe { SOUND_CONSTRUCTOR.vanilla()(sound as *const u32) as u32 },
            Pole::Port => crate::dx8sound::construct(sound),
            Pole::Hooked => unsafe { SOUND_CONSTRUCTOR.hooked()(sound as *const u32) as u32 },
        };
        (returned == sound, *words)
    });
}

fn check_links(failures: &mut Vec<String>) {
    let sets = Sets::new();
    for flag in [0u8, 1, 0xff] {
        for sound in [0u32, 0x1234_5678] {
            compare_poles(failures, &format!("link ctor/dtor flag={flag} sound={sound:#x}"), |pole| {
                sets.reset();
                let mut words = Box::new([0xeeee_eeee_u32; 3]);
                let link = words.as_mut_ptr() as u32;
                let anim = sets.address(0);
                let returned = match pole {
                    Pole::Vanilla => unsafe { LINK_CONSTRUCTOR.vanilla()(link as *const c_void, anim as i32, flag, sound as i32) as u32 },
                    Pole::Port => gxmixer::construct_link(link, anim, flag, sound),
                    Pole::Hooked => unsafe { LINK_CONSTRUCTOR.hooked()(link as *const c_void, anim as i32, flag, sound as i32) as u32 },
                };
                let built = (returned == link, sets.name(words[0]), words[1], words[2], sets.counts());
                match pole {
                    Pole::Vanilla => unsafe { LINK_DESTRUCTOR.vanilla()(link as *const c_void) },
                    Pole::Port => std_vectors::mixer_link_release(link),
                    Pole::Hooked => unsafe { LINK_DESTRUCTOR.hooked()(link as *const c_void) },
                }
                (built, sets.counts())
            });
        }
    }
    compare_poles(failures, "link dtor without an animation", |pole| {
        let words = Box::new([0u32, 5, 6]);
        let link = words.as_ptr() as u32;
        match pole {
            Pole::Vanilla => unsafe { LINK_DESTRUCTOR.vanilla()(link as *const c_void) },
            Pole::Port => std_vectors::mixer_link_release(link),
            Pole::Hooked => unsafe { LINK_DESTRUCTOR.hooked()(link as *const c_void) },
        }
        *words
    });
}

fn check_link_duration(failures: &mut Vec<String>) {
    // Loaded animations with varied frame counts, count bytes and mspf, plus out-of-range indices.
    let anims = [(5u32, 0u8, true), (4, 1, true), (3, 2, true), (10, 0, true)];
    let mspf = [40u32, 75, 100, 0];
    let fake = build_fake_mixer(1, &anims, 0);
    for (index, &ms) in mspf.iter().enumerate() {
        save_to_memory(fake.anim_base + index as u32 * 0x1c, ms);
    }
    let link_words = Box::new([fake.set, 0u32, 0u32]);
    let link = link_words.as_ptr() as u32;
    for index in [0u32, 1, 2, 3, 4, 99, u32::MAX] {
        compare_poles(failures, &format!("GXMixerLink::duration({index})"), |pole| match pole {
            Pole::Vanilla => unsafe { LINK_DURATION.vanilla()(link as *const u32, index) },
            Pole::Port => unsafe { gxmixer::link_duration(link, index) },
            Pole::Hooked => unsafe { LINK_DURATION.hooked()(link as *const u32, index) },
        });
    }
}

fn check_insert(failures: &mut Vec<String>) {
    let sets = Sets::new();
    for length in [0u32, 1, 2, 5, 11] {
        for position in [0, length / 2, length] {
            for count in [0u32, 1, 2, 6] {
                compare_poles(failures, &format!("insert length={length} position={position} count={count}"), |pole| {
                    sets.reset();
                    let value = [sets.address(2), 0x77, 0xcdcd_cd01];
                    let mut header = Box::new([0u32; 3]);
                    let vector = header.as_mut_ptr() as u32;
                    if length != 0 {
                        fill(vector, &sets.links(length, 0), 0);
                    }
                    let at = word(vector) + position * MIXER_LINK_SIZE;
                    match pole {
                        Pole::Vanilla => unsafe { std_vectors::MIXER_LINKS_INSERT_N.vanilla()(vector as *const u32, at as *const std::ffi::c_void, value.as_ptr().cast(), count) },
                        Pole::Port => std_vectors::mixer_links_insert_n(vector, at, value.as_ptr() as u32, count),
                        Pole::Hooked => unsafe { std_vectors::MIXER_LINKS_INSERT_N.hooked()(vector as *const u32, at as *const std::ffi::c_void, value.as_ptr().cast(), count) },
                    }
                    let log = (vector_log(&sets, vector), sets.counts());
                    std_vectors::mixer_links_destroy(vector);
                    (log, sets.counts())
                });
            }
        }
    }
}

/// `SOUND_MIXER_DETOURS_ENABLED` - wiring check.
pub(crate) fn run_sound_mixer_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let failures = crate::dx8sound::live_support::detour_status()
        .into_iter()
        .chain(gxmixer::live_support::detour_status())
        .chain(crate::msvc_deque::live_support::detour_status())
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| format!("detour not enabled: {name}"))
        .collect();
    finish_test("SOUND_MIXER_DETOURS_ENABLED", failures, failure_log)
}

/// `SOUND_MIXER_FIXTURE` - see the module documentation.
pub(crate) fn run_sound_mixer_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    check_constructors(&mut failures);
    check_links(&mut failures);
    check_link_duration(&mut failures);
    check_insert(&mut failures);
    check_total_time(&mut failures);
    check_set_base_and_set_playing(&mut failures);
    check_advance_set(&mut failures);
    finish_test("SOUND_MIXER_FIXTURE", failures, failure_log)
}
