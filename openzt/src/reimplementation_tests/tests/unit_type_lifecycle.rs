//! Constructor and destructor live tests for the unit and ambient entity-type classes (`bfunittype.rs`,
//! `ztunittypes.rs`, `ztanimaltype.rs`, `bfoverlaytype.rs`). The vanilla pole runs with every lifecycle detour of the
//! chain switched off, so it is vanilla from the derived class down to `BFEntityType`.
//!
//! - `UNITTYPES_CONSTRUCTORS`: every class's constructor over Rust-owned memory under three fill patterns: the whole object
//!   word for word, heap members by what they hold, and the pool freelists.
//! - `UNITTYPES_DTORS`: every destructor entry over types as constructed and over types with small and large members: the
//!   pool freelist change, the list image release, the return value and the words left behind.

use openzt_detour::generated::{
    bfoverlaytype, bfunittype, standalone::OPERATOR_NEW, ztambienttype, ztanimaltype, ztguesttype, ztguidetype, zthelicoptertype, ztkeepertype,
    ztmainttype, ztstafftype,
};

use crate::globals::get_module_base;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_rbtree::rb_int_map_insert;
use crate::vanilla_string::VanillaString;
use crate::{std_vectors, vanilla_string};

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::{c_string, string_state, tree_shape, word, FILL_PATTERNS, NAME_CASES};
use super::ztanimaltype::{expect, fail};
use super::ztscenerytype_factory::set_vector;
use super::ztunittype::{add_trick_nodes, fake_image, fill_vector, pool_delta, take_image_deletes, VECTOR_OFFSETS};

const GUARD_WORD: u32 = 0xc0de_c0de;
const GUARD_WORDS: usize = 16;

/// The words of a `BFEntityType` that hold its strings and trees.
const BASE_STRINGS: [u32; 5] = [0x10, 0x98, 0xa4, 0xdc, 0xf4];
const BASE_TREES: [u32; 4] = [0x80, 0x8c, 0xd0, 0xe8];
/// `+0x34`, the replace-colour count the `BFEntityType` port zeroes and vanilla leaves uninitialised.
const REPLACE_COLOR_COUNT: u32 = 0x34;
const UNIT_STRINGS: [u32; 2] = [0x15c, 0x168];
const LIST_IMAGE: u32 = 0x178;
const TRICK_LIST: u32 = 0x1ac;
const STAFF_STRINGS: [u32; 2] = [0x1c0, 0x1cc];
const STAFF_TOOLTIP_IDS: u32 = 0x1dc;
const GUEST_VECTORS: [u32; 2] = [0x2d0, 0x2dc];
const KEEPER_DIRT: u32 = 0x20c;
const MAINT_TASKS: u32 = 0x200;
const ANIMAL_STRINGS: [u32; 8] = [0x1b4, 0x1c0, 0x1cc, 0x3bc, 0x450, 0x45c, 0x468, 0x478];
const ANIMAL_MAPS: [u32; 3] = [0x2c0, 0x2cc, 0x2d8];
const AMBIENT_SOUND_NAME: u32 = 0x114;
/// The ambient scalar fields the port zeroes and vanilla leaves uninitialised.
const AMBIENT_SCALARS: std::ops::Range<u32> = 0x100..0x111;
const ENTITY_TYPE_VTABLE_RVA: u32 = 0x0022_e28c;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Unit,
    Guest,
    Staff,
    Keeper,
    Maint,
    Guide,
    Helicopter,
    Animal,
    Overlay,
    Ambient,
}

/// Which destructor entry a teardown goes through: the body, or the scalar deleting form with its flags.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Entry {
    Body,
    Deleting(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Members {
    Constructed,
    Small,
    Large,
}

impl Class {
    const ALL: [Class; 10] = [
        Class::Unit,
        Class::Guest,
        Class::Staff,
        Class::Keeper,
        Class::Maint,
        Class::Guide,
        Class::Helicopter,
        Class::Animal,
        Class::Overlay,
        Class::Ambient,
    ];

    fn extent(self) -> u32 {
        match self {
            Class::Unit => 0x144,
            Class::Guest => 0x2e8,
            Class::Staff => 0x1f4,
            Class::Keeper => 0x218,
            Class::Maint => 0x214,
            Class::Guide => 0x20c,
            Class::Helicopter => 0x1fc,
            Class::Animal => 0x49c,
            Class::Overlay => 0x100,
            Class::Ambient => 0x120,
        }
    }

    fn vtable_rva(self) -> u32 {
        match self {
            Class::Unit => 0x0022_e4d8,
            Class::Guest => 0x0022_e330,
            Class::Staff => 0x0022_e630,
            Class::Keeper => 0x0022_e7d8,
            Class::Maint => 0x0022_e704,
            Class::Guide => 0x0022_e8ac,
            Class::Helicopter => 0x0022_e980,
            Class::Animal => 0x0023_0268,
            Class::Overlay => 0x0022_e58c,
            Class::Ambient => 0x0022_e1e8,
        }
    }

    fn is_unit_type(self) -> bool {
        !matches!(self, Class::Unit | Class::Overlay | Class::Ambient)
    }

    fn is_staff_type(self) -> bool {
        matches!(self, Class::Staff | Class::Keeper | Class::Maint | Class::Guide | Class::Helicopter)
    }

    /// The offsets of the strings a constructed type holds.
    fn strings(self) -> Vec<u32> {
        let mut strings = BASE_STRINGS.to_vec();
        if self.is_unit_type() {
            strings.extend(UNIT_STRINGS);
        }
        if self.is_staff_type() {
            strings.extend(STAFF_STRINGS);
        }
        match self {
            Class::Animal => strings.extend(ANIMAL_STRINGS),
            Class::Ambient => strings.push(AMBIENT_SOUND_NAME),
            _ => {}
        }
        strings
    }

    fn trees(self) -> Vec<u32> {
        let mut trees = BASE_TREES.to_vec();
        if self == Class::Animal {
            trees.extend(ANIMAL_MAPS);
        }
        trees
    }
}

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// Runs `body` with every lifecycle detour of these classes and of their bases switched off.
fn with_vanilla<R>(body: impl FnOnce() -> R) -> R {
    crate::ztunittypes::live_support::with_vanilla_lifecycle(|| {
        crate::ztanimaltype::live_support::real::with_vanilla_lifecycle(|| {
            crate::bfoverlaytype::live_support::overlay_real::with_vanilla_lifecycle(|| {
                crate::bfoverlaytype::live_support::ambient_real::with_vanilla_lifecycle(body)
            })
        })
    })
}

macro_rules! by_class {
    ($class:expr, $pole:ident, $entry:ident ($($argument:expr),*)) => {
        match $class {
            Class::Unit => bfunittype::$entry.$pole()($($argument as _),*) as u32,
            Class::Guest => ztguesttype::$entry.$pole()($($argument as _),*) as u32,
            Class::Staff => ztstafftype::$entry.$pole()($($argument as _),*) as u32,
            Class::Keeper => ztkeepertype::$entry.$pole()($($argument as _),*) as u32,
            Class::Maint => ztmainttype::$entry.$pole()($($argument as _),*) as u32,
            Class::Guide => ztguidetype::$entry.$pole()($($argument as _),*) as u32,
            Class::Helicopter => zthelicoptertype::$entry.$pole()($($argument as _),*) as u32,
            Class::Animal => ztanimaltype::$entry.$pole()($($argument as _),*) as u32,
            Class::Overlay => bfoverlaytype::$entry.$pole()($($argument as _),*) as u32,
            Class::Ambient => ztambienttype::$entry.$pole()($($argument as _),*) as u32,
        }
    };
}

/// The constructor's arguments: the type name, the subtype name and the empty config path.
struct Names {
    type_name: VanillaString,
    subtype: VanillaString,
    path: Vec<u8>,
}

impl Names {
    fn new(type_name: &str, subtype: &str) -> Self {
        Self { type_name: VanillaString::new(type_name), subtype: VanillaString::new(subtype), path: c_string("") }
    }
}

/// The class's vanilla constructor. Call it under [`with_vanilla`].
fn construct_vanilla(class: Class, this: u32, names: &Names) -> u32 {
    let (type_name, subtype, path) = (names.type_name.as_ptr(), names.subtype.as_ptr(), names.path.as_ptr());
    unsafe { by_class!(class, vanilla, CONSTRUCTOR(this, type_name, subtype, path)) }
}

/// The class's constructor through its address, so the detour runs.
fn construct_port(class: Class, this: u32, names: &Names) -> u32 {
    let (type_name, subtype, path) = (names.type_name.as_ptr(), names.subtype.as_ptr(), names.path.as_ptr());
    unsafe { by_class!(class, hooked, CONSTRUCTOR(this, type_name, subtype, path)) }
}

/// The guide's and helicopter's `DESTRUCTOR_1` is the body and `DESTRUCTOR_0` the deleting form; the other classes are the
/// other way round.
macro_rules! destroy {
    ($pole:ident, $class:expr, $entry:expr, $this:expr) => {
        match ($class, $entry) {
            (Class::Guide, Entry::Body) => ztguidetype::DESTRUCTOR_1.$pole()($this as _) as u32,
            (Class::Guide, Entry::Deleting(flags)) => ztguidetype::DESTRUCTOR_0.$pole()($this as _, flags) as u32,
            (Class::Helicopter, Entry::Body) => zthelicoptertype::DESTRUCTOR_1.$pole()($this as _) as u32,
            (Class::Helicopter, Entry::Deleting(flags)) => zthelicoptertype::DESTRUCTOR_0.$pole()($this as _, flags) as u32,
            (class, Entry::Body) => by_class_body!(class, $pole, DESTRUCTOR_0($this)),
            (class, Entry::Deleting(flags)) => by_class_body!(class, $pole, DESTRUCTOR_1($this, flags)),
        }
    };
}

macro_rules! by_class_body {
    ($class:expr, $pole:ident, $entry:ident ($this:expr $(, $flags:expr)?)) => {
        match $class {
            Class::Unit => bfunittype::$entry.$pole()($this as _ $(, $flags)?) as u32,
            Class::Guest => ztguesttype::$entry.$pole()($this as _ $(, $flags)?) as u32,
            Class::Staff => ztstafftype::$entry.$pole()($this as _ $(, $flags)?) as u32,
            Class::Keeper => ztkeepertype::$entry.$pole()($this as _ $(, $flags)?) as u32,
            Class::Maint => ztmainttype::$entry.$pole()($this as _ $(, $flags)?) as u32,
            Class::Animal => ztanimaltype::$entry.$pole()($this as _ $(, $flags)?) as u32,
            Class::Overlay => bfoverlaytype::$entry.$pole()($this as _ $(, $flags)?) as u32,
            Class::Ambient => ztambienttype::$entry.$pole()($this as _ $(, $flags)?) as u32,
            Class::Guide | Class::Helicopter => unreachable!("handled by the caller"),
        }
    };
}

fn destroy_vanilla(class: Class, entry: Entry, this: u32) -> u32 {
    with_vanilla(|| unsafe { destroy!(vanilla, class, entry, this) })
}

fn destroy_port(class: Class, entry: Entry, this: u32) -> u32 {
    unsafe { destroy!(hooked, class, entry, this) }
}

/// Rust-owned memory of a class's extent set to `fill`, followed by guard words.
struct Block {
    words: Box<[u32]>,
    extent: u32,
}

impl Block {
    fn new(extent: u32, fill: u32) -> Self {
        let extent_words = extent as usize / 4;
        let mut words = vec![fill; extent_words + GUARD_WORDS];
        words[extent_words..].fill(GUARD_WORD);
        Self { words: words.into_boxed_slice(), extent }
    }

    fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }

    fn guard_intact(&self) -> bool {
        self.words[self.extent as usize / 4..].iter().all(|&word| word == GUARD_WORD)
    }
}

/// The word at `offset` of a constructed type with the parts that are allowed to differ between the poles masked out, or
/// `None` for a word that is compared through what it points at.
fn plain_word(class: Class, this: u32, offset: u32) -> Option<u32> {
    if class.strings().iter().any(|&string| (string..string + 12).contains(&offset)) {
        return None;
    }
    for tree in class.trees() {
        if offset == tree {
            return None;
        }
        // The comparator byte: an empty class nothing reads.
        if offset == tree + 8 {
            return Some(word(this + offset) & 0xffff_ff00);
        }
    }
    if class.is_unit_type() && offset == TRICK_LIST {
        return None;
    }
    if class == Class::Maint && [MAINT_TASKS, MAINT_TASKS + 8, MAINT_TASKS + 16].contains(&offset) {
        return None;
    }
    Some(word(this + offset))
}

/// `(start bit, finish bit, words used, words allocated, the four task bits)` of the maintenance `vector<bool>`.
fn task_bits(this: u32) -> (u32, u32, u32, u32, u32) {
    let vector = this + MAINT_TASKS;
    let start = word(vector);
    (word(vector + 4), word(vector + 12), word(vector + 8).wrapping_sub(start), word(vector + 16).wrapping_sub(start), word(start) & 0xf)
}

fn compare_constructed(failures: &mut Vec<String>, label: &str, class: Class, real: u32, port: u32, fill: u32) {
    for offset in (0..class.extent()).step_by(4) {
        if offset == REPLACE_COLOR_COUNT {
            expect(failures, &format!("{label}: vanilla leaves +0x34"), word(real + offset), fill);
            expect(failures, &format!("{label}: port zeroes +0x34"), word(port + offset), 0);
            continue;
        }
        if class == Class::Ambient && AMBIENT_SCALARS.contains(&offset) {
            // The padding after the flag byte at +0x110 is left alone by both.
            let zeroed = if offset == 0x110 { fill & 0xffff_ff00 } else { 0 };
            expect(failures, &format!("{label}: vanilla leaves +{offset:#x}"), word(real + offset), fill);
            expect(failures, &format!("{label}: port zeroes +{offset:#x}"), word(port + offset), zeroed);
            continue;
        }
        let (real_word, port_word) = (plain_word(class, real, offset), plain_word(class, port, offset));
        if real_word != port_word {
            fail(failures, format!("{label}: word +{offset:#x} real={real_word:x?} port={port_word:x?}"));
        }
    }
    for string in class.strings() {
        expect(failures, &format!("{label}: string +{string:#x}"), string_state(port + string), string_state(real + string));
    }
    for tree in class.trees() {
        expect(failures, &format!("{label}: tree +{tree:#x}"), tree_shape(port + tree), tree_shape(real + tree));
    }
    if class == Class::Animal {
        for map in ANIMAL_MAPS {
            for (pole, this) in [("real", real), ("port", port)] {
                expect(failures, &format!("{label}: {pole} comparator +{map:#x}"), get_from_memory::<u8>(this + map + 8), ((this + map) >> 24) as u8);
            }
        }
    }
    if class.is_unit_type() {
        for (pole, this) in [("real", real), ("port", port)] {
            let head = word(this + TRICK_LIST);
            expect(failures, &format!("{label}: {pole} trick list head"), (head != 0 && word(head) == head, head != 0 && word(head + 4) == head), (true, true));
        }
    }
    if class == Class::Maint {
        expect(failures, &format!("{label}: task availability"), task_bits(port), task_bits(real));
    }
}

/// `UNITTYPES_CONSTRUCTORS`
pub(crate) fn run_unittypes_constructors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UNITTYPES_CONSTRUCTORS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let mut runs = 0u32;
    for class in Class::ALL {
        for (type_name, subtype) in NAME_CASES {
            let names = Names::new(type_name, subtype);
            for fill in FILL_PATTERNS {
                let label = format!("{class:?} type={type_name:?} subtype={subtype:?} fill={fill:#x}");
                let (real_block, port_block) = (Block::new(class.extent(), fill), Block::new(class.extent(), fill));
                let (real, port) = (real_block.address(), port_block.address());

                let before = pool_lengths();
                let real_returned = with_vanilla(|| construct_vanilla(class, real, &names));
                let after_real = pool_lengths();
                let port_returned = construct_port(class, port, &names);
                let after_port = pool_lengths();

                expect(&mut failures, &format!("{label}: real returns this"), real_returned, real);
                expect(&mut failures, &format!("{label}: port returns this"), port_returned, port);
                expect(&mut failures, &format!("{label}: vtable"), word(port), module_address(class.vtable_rva()));
                expect(&mut failures, &format!("{label}: constructor pool change"), pool_delta(&after_real, &after_port), pool_delta(&before, &after_real));
                compare_constructed(&mut failures, &label, class, real, port, fill);
                expect(&mut failures, &format!("{label}: guards intact"), (real_block.guard_intact(), port_block.guard_intact()), (true, true));

                destroy_vanilla(class, Entry::Body, real);
                destroy_port(class, Entry::Body, port);
                expect(&mut failures, &format!("{label}: pool freelists balanced"), pool_lengths(), before);
                runs += 1;
            }
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}

/// Replaces the string at `slot` with a pool buffer of `bytes`.
fn replace_string(slot: u32, bytes: u32) {
    vanilla_string::free_buffer(slot);
    set_vector(slot, bytes);
}

/// Gives the constructed type at `this` members for its destructor to free. Returns the list image planted, or `0`.
fn populate(class: Class, this: u32, members: Members) -> u32 {
    if members == Members::Constructed {
        return 0;
    }
    let large = members == Members::Large;
    let bytes = if large { 200 } else { 16 };
    let mut image = 0;
    if class.is_unit_type() {
        for vector in VECTOR_OFFSETS {
            fill_vector(this, vector, if large { 8 } else { 1 }, 1);
        }
        add_trick_nodes(this, if large { 3 } else { 1 });
        image = fake_image();
        save_to_memory(this + LIST_IMAGE, image);
    }
    if class.is_staff_type() {
        set_vector(this + STAFF_TOOLTIP_IDS, bytes);
        for string in STAFF_STRINGS {
            replace_string(this + string, bytes + 8);
        }
    }
    match class {
        Class::Guest => {
            for (index, vector) in GUEST_VECTORS.into_iter().enumerate() {
                set_vector(this + vector, bytes + 8 * index as u32);
            }
        }
        Class::Keeper => set_vector(this + KEEPER_DIRT, bytes),
        Class::Maint => std_vectors::bool_resize(this + MAINT_TASKS, if large { 2000 } else { 64 }, false),
        Class::Animal => {
            for string in ANIMAL_STRINGS {
                replace_string(this + string, bytes);
            }
            set_vector(this + crate::ztanimal::animal_offsets::TARGET_UNIT_ID, bytes);
            for map in ANIMAL_MAPS {
                for key in 0..if large { 11 } else { 2 } {
                    rb_int_map_insert(this + map, key, key as u32);
                }
            }
        }
        Class::Ambient => replace_string(this + AMBIENT_SOUND_NAME, bytes),
        _ => {}
    }
    image
}

struct Teardown {
    address: u32,
    returned: u32,
    freed: Vec<i64>,
    image_deletes: Vec<(bool, u32)>,
    built: Vec<u32>,
    after: Vec<u32>,
}

/// `UNITTYPES_DTORS`
pub(crate) fn run_unittypes_dtors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UNITTYPES_DTORS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    take_image_deletes();

    let (type_name, subtype) = NAME_CASES[2];
    let names = Names::new(type_name, subtype);
    let (mut runs, mut freeing_runs, mut compared_words, mut image_deletes) = (0u32, 0u32, 0u32, 0u32);
    for class in Class::ALL {
        let extent = class.extent();
        for entry in [Entry::Body, Entry::Deleting(0), Entry::Deleting(1)] {
            for members in [Members::Constructed, Members::Small, Members::Large] {
                let label = format!("{class:?} {entry:?} {members:?}");
                let mut run_pole = |destroy: fn(Class, Entry, u32) -> u32| {
                    let owned = (entry != Entry::Deleting(1)).then(|| Block::new(extent, 0xa5a5_a5a5));
                    let address = match &owned {
                        Some(block) => block.address(),
                        None => unsafe { OPERATOR_NEW.original()(extent) as u32 },
                    };
                    construct_port(class, address, &names);
                    let image = populate(class, address, members);
                    let words = || (0..extent).step_by(4).map(|offset| word(address + offset)).collect::<Vec<_>>();
                    let built = words();
                    let before = pool_lengths();
                    let returned = destroy(class, entry, address);
                    let freed = pool_delta(&before, &pool_lengths());
                    let deletes = take_image_deletes().into_iter().map(|(object, flags)| (object == image, flags)).collect::<Vec<_>>();
                    image_deletes += deletes.len() as u32;
                    // `Deleting(1)` leaves nothing to read.
                    let after = if entry == Entry::Deleting(1) { Vec::new() } else { words() };
                    Teardown { address, returned, freed, image_deletes: deletes, built, after }
                };
                let real = run_pole(destroy_vanilla);
                let port = run_pole(destroy_port);

                freeing_runs += real.freed.iter().any(|&change| change != 0) as u32;
                expect(&mut failures, &format!("{label}: pool freelist change"), port.freed, real.freed);
                expect(&mut failures, &format!("{label}: list image deletes"), port.image_deletes, real.image_deletes);
                // Vanilla's bodies leave whatever their last helper left in `EAX`.
                if entry != Entry::Body {
                    expect(&mut failures, &format!("{label}: real returns this"), real.returned, real.address);
                }
                expect(&mut failures, &format!("{label}: port returns this"), port.returned, port.address);
                runs += 1;
                if entry == Entry::Deleting(1) {
                    continue;
                }

                expect(&mut failures, &format!("{label}: vtable left behind"), port.after[0], module_address(ENTITY_TYPE_VTABLE_RVA));
                for index in 0..real.after.len() {
                    // Words that differ between the two builds are pointers (or the documented uninitialised words): only
                    // whether they changed is comparable.
                    let matches = if real.built[index] == port.built[index] {
                        real.after[index] == port.after[index]
                    } else {
                        (real.after[index] == real.built[index]) == (port.after[index] == port.built[index])
                    };
                    if !matches {
                        fail(&mut failures, format!("{label}: word +{:#x} real={:#x} port={:#x}", index * 4, real.after[index], port.after[index]));
                    }
                    compared_words += 1;
                }
            }
        }
    }
    if freeing_runs == 0 || compared_words == 0 || image_deletes == 0 {
        fail(&mut failures, format!("vacuous run: runs={runs} freeing={freeing_runs} words={compared_words} images={image_deletes}"));
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: runs={runs} freeing runs={freeing_runs} words compared={compared_words} image deletes={image_deletes}"),
    );
    finish_test(test_name, failures, failure_log)
}
