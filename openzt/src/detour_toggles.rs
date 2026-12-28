#![allow(dead_code)]

//! Runtime on/off switches for ported code, used by the live tests to compare a port against vanilla.
//!
//! **Detour toggles** (`reimplementation-tests` only): every `#[detour_mod]` detour registers itself from the
//! macro-generated `init_detours()`. A test can run vanilla's own body for a whole set of ported functions at once, e.g.
//! every `LOAD`/`INIT_AFTER_LOAD` port, to compare what vanilla produces with what the ports produce.
//! [`apply_env_detour_toggles`] does the same for a whole process: `OPENZT_DETOURS_OFF` (comma-separated substrings of
//! `module::NAME`, or `*`; a `!` part excludes, e.g. `*,!resource_manager`) disables the matching detours right after install and before vanilla boot, which is how a
//! vanilla baseline snapshot of the loaded types is taken from a build whose ports are installed.
//!
//! **Section toggles**: a large ported loader is split into named sections, each guarded by [`section_enabled`]. A test
//! restricts a loader to some sections with [`select_sections`] / [`with_sections`], or `OPENZT_SECTIONS`
//! (`Loader=only:a,b;Other=except:c`) for a whole process. [`bisect_sections`] turns that into a diff that points at one
//! section: it runs the port with no section, then with each section alone, and reports which words each section writes
//! and which of those words disagree with vanilla. Outside the live-test build [`section_enabled`] is always `true`.

#[cfg(any(feature = "reimplementation-tests", test))]
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};

#[cfg(feature = "reimplementation-tests")]
struct Toggle {
    module_path: &'static str,
    name: &'static str,
    address: u32,
    set_enabled: fn(bool),
    is_enabled: fn() -> bool,
}

#[cfg(feature = "reimplementation-tests")]
static TOGGLES: Mutex<Vec<Toggle>> = Mutex::new(Vec::new());

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn register(module_path: &'static str, name: &'static str, address: u32, set_enabled: fn(bool), is_enabled: fn() -> bool) {
    TOGGLES.lock().unwrap().push(Toggle { module_path, name, address, set_enabled, is_enabled });
}

/// Addresses that the live-test harness detours and no port does (or whose port is switched off): vanilla's body still
/// runs behind them, through the trampoline.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn harness_only_addresses() -> Vec<u32> {
    let toggles = TOGGLES.lock().unwrap();
    let harness = |toggle: &Toggle| toggle.module_path.contains("::reimplementation_tests::");
    let ported: std::collections::HashSet<u32> = toggles.iter().filter(|toggle| !harness(toggle) && (toggle.is_enabled)()).map(|toggle| toggle.address).collect();
    toggles.iter().filter(|toggle| harness(toggle) && !ported.contains(&toggle.address)).map(|toggle| toggle.address).collect()
}

/// Runs `body` with every enabled detour for which `select(module_path, name)` holds switched off, then switches exactly
/// those back on.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn with_disabled<R>(select: impl Fn(&str, &str) -> bool, body: impl FnOnce() -> R) -> R {
    let switched: Vec<fn(bool)> = TOGGLES
        .lock()
        .unwrap()
        .iter()
        .filter(|toggle| select(toggle.module_path, toggle.name) && (toggle.is_enabled)())
        .map(|toggle| toggle.set_enabled)
        .collect();
    switched.iter().for_each(|set_enabled| set_enabled(false));
    let result = body();
    switched.iter().for_each(|set_enabled| set_enabled(true));
    result
}

/// Whether some registered detour's module path contains `module`.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn has_module(module: &str) -> bool {
    TOGGLES.lock().unwrap().iter().any(|toggle| toggle.module_path.contains(module))
}

/// Whether some registered detour's module path contains `module` and its registered name equals `name`.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn has_detour(module: &str, name: &str) -> bool {
    TOGGLES.lock().unwrap().iter().any(|toggle| toggle.module_path.contains(module) && toggle.name == name)
}

/// Enables or disables every registered detour for which `select(module_path, name)` holds. Returns the
/// `module::NAME` of each one switched. The toggles are idempotent, so switching a detour that is
/// already in the requested state is harmless.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn set_enabled(enabled: bool, select: impl Fn(&str, &str) -> bool) -> Vec<String> {
    let started = std::time::Instant::now();
    let toggles = TOGGLES.lock().unwrap();
    let mut switched = Vec::new();
    for toggle in toggles.iter().filter(|toggle| select(toggle.module_path, toggle.name)) {
        (toggle.set_enabled)(enabled);
        switched.push(format!("{}::{}", toggle.module_path, toggle.name));
    }
    TOGGLE_COUNT.fetch_add(switched.len() as u64, std::sync::atomic::Ordering::Relaxed);
    TOGGLE_NANOS.fetch_add(started.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
    switched
}

/// [`set_enabled`] without the list of names: the number of detours switched. A test that switches the same set thousands of
/// times uses this, since building a `String` per detour per call costs more than the switch itself.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn set_enabled_count(enabled: bool, select: impl Fn(&str, &str) -> bool) -> usize {
    let started = std::time::Instant::now();
    let toggles = TOGGLES.lock().unwrap();
    let mut switched = 0;
    for toggle in toggles.iter().filter(|toggle| select(toggle.module_path, toggle.name)) {
        (toggle.set_enabled)(enabled);
        switched += 1;
    }
    TOGGLE_COUNT.fetch_add(switched as u64, std::sync::atomic::Ordering::Relaxed);
    TOGGLE_NANOS.fetch_add(started.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
    switched
}

/// Makes every executable section of `zoo.exe` writable for the rest of the process and tells `retour` so, which then
/// switches a detour with one 5-byte copy instead of three protection syscalls (about 13us each way otherwise, and a
/// battery switches millions). The live-test build only: shipped builds keep their code pages read-execute.
#[cfg(all(feature = "reimplementation-tests", target_os = "windows"))]
pub(crate) fn make_game_code_writable() {
    use crate::{globals::get_module_base, util::get_from_memory};
    const SECTION_EXECUTE: u32 = 0x2000_0000;
    let base = get_module_base("zoo.exe") as u32;
    let nt = base + get_from_memory::<u32>(base + 0x3c);
    let sections: u16 = get_from_memory(nt + 6);
    let optional_size: u16 = get_from_memory(nt + 20);
    let table = nt + 24 + optional_size as u32;
    for index in 0..sections as u32 {
        let section = table + index * 40;
        let (size, rva, characteristics): (u32, u32, u32) = (get_from_memory(section + 8), get_from_memory(section + 12), get_from_memory(section + 36));
        if characteristics & SECTION_EXECUTE == 0 {
            continue;
        }
        match unsafe { retour::make_range_writable((base + rva) as *const (), size as usize) } {
            Ok(true) => {}
            Ok(false) => tracing::warn!("retour has no room to record the writable code range at {:#x}", base + rva),
            Err(e) => tracing::warn!("could not make the code section at {:#x} writable: {e}", base + rva),
        }
    }
}

/// Detours switched and time spent in [`set_enabled`], for the battery's timings file.
#[cfg(feature = "reimplementation-tests")]
pub(crate) static TOGGLE_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(feature = "reimplementation-tests")]
pub(crate) static TOGGLE_NANOS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Every registered detour as `module::NAME`, in registration order.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn registered() -> Vec<String> {
    TOGGLES.lock().unwrap().iter().map(|toggle| format!("{}::{}", toggle.module_path, toggle.name)).collect()
}

/// Whether `spec` selects `module_path::name`. `spec` is comma-separated parts: a part is a substring of `module::NAME`, or `*` for
/// everything, and a part with a leading `!` excludes what it matches (`*,!resource_manager` is every detour except the resource
/// manager's, which the game's own mod loading needs). A name is selected when some positive part matches and no excluded part does.
#[cfg(any(feature = "reimplementation-tests", test))]
fn spec_matches(spec: &str, module_path: &str, name: &str) -> bool {
    let full = format!("{module_path}::{name}");
    let matches = |part: &str| part == "*" || full.contains(part);
    let (mut included, mut excluded) = (false, false);
    for part in spec.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        match part.strip_prefix('!') {
            Some(negated) => excluded |= matches(negated),
            None => included |= matches(part),
        }
    }
    included && !excluded
}

/// Disables the detours named by `OPENZT_DETOURS_OFF`. Call after every `init()` and before vanilla boot. Returns what
/// was switched off.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn apply_env_detour_toggles() -> Vec<String> {
    match std::env::var("OPENZT_DETOURS_OFF") {
        Ok(spec) if !spec.trim().is_empty() => set_enabled(false, |module_path, name| spec_matches(&spec, module_path, name)),
        _ => Vec::new(),
    }
}

/// Which sections of one loader run.
#[cfg(any(feature = "reimplementation-tests", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SectionSelection {
    /// Only these sections run.
    Only(Vec<String>),
    /// Every section except these runs.
    Except(Vec<String>),
}

#[cfg(any(feature = "reimplementation-tests", test))]
impl SectionSelection {
    pub(crate) fn only(sections: &[&str]) -> Self {
        Self::Only(sections.iter().map(|section| section.to_string()).collect())
    }

    pub(crate) fn except(sections: &[&str]) -> Self {
        Self::Except(sections.iter().map(|section| section.to_string()).collect())
    }

    fn allows(&self, section: &str) -> bool {
        match self {
            Self::Only(sections) => sections.iter().any(|candidate| candidate == section),
            Self::Except(sections) => !sections.iter().any(|candidate| candidate == section),
        }
    }
}

#[cfg(any(feature = "reimplementation-tests", test))]
static SECTIONS_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(any(feature = "reimplementation-tests", test))]
static SECTIONS: Mutex<Vec<(String, SectionSelection)>> = Mutex::new(Vec::new());

/// Whether the section `section` of the ported loader `loader` should run. A loader with no selection runs every section.
#[cfg(any(feature = "reimplementation-tests", test))]
pub(crate) fn section_enabled(loader: &str, section: &str) -> bool {
    if !SECTIONS_ACTIVE.load(Ordering::Relaxed) {
        return true;
    }
    SECTIONS.lock().unwrap().iter().find(|(name, _)| name == loader).is_none_or(|(_, selection)| selection.allows(section))
}

#[cfg(not(any(feature = "reimplementation-tests", test)))]
#[inline(always)]
pub(crate) fn section_enabled(_loader: &str, _section: &str) -> bool {
    true
}

/// Restricts `loader` to `selection`, replacing any earlier selection for it.
#[cfg(any(feature = "reimplementation-tests", test))]
pub(crate) fn select_sections(loader: &str, selection: SectionSelection) {
    let mut sections = SECTIONS.lock().unwrap();
    sections.retain(|(name, _)| name != loader);
    sections.push((loader.to_string(), selection));
    SECTIONS_ACTIVE.store(true, Ordering::Relaxed);
}

/// Clears every section selection.
#[cfg(any(feature = "reimplementation-tests", test))]
pub(crate) fn reset_sections() {
    SECTIONS.lock().unwrap().clear();
    SECTIONS_ACTIVE.store(false, Ordering::Relaxed);
}

/// Runs `body` with `loader` restricted to `selection`, then restores the selection that was in force before.
#[cfg(any(feature = "reimplementation-tests", test))]
pub(crate) fn with_sections<R>(loader: &str, selection: SectionSelection, body: impl FnOnce() -> R) -> R {
    let previous: Option<SectionSelection> = SECTIONS.lock().unwrap().iter().find(|(name, _)| name == loader).map(|(_, selection)| selection.clone());
    select_sections(loader, selection);
    let result = body();
    match previous {
        Some(selection) => select_sections(loader, selection),
        None => {
            let mut sections = SECTIONS.lock().unwrap();
            sections.retain(|(name, _)| name != loader);
            SECTIONS_ACTIVE.store(!sections.is_empty(), Ordering::Relaxed);
        }
    }
    result
}

/// Parses `Loader=only:a,b;Other=except:c`. A malformed entry is skipped.
#[cfg(any(feature = "reimplementation-tests", test))]
fn parse_section_spec(spec: &str) -> Vec<(String, SectionSelection)> {
    spec.split(';')
        .filter_map(|entry| {
            let (loader, rest) = entry.split_once('=')?;
            let (mode, sections) = rest.split_once(':')?;
            let sections: Vec<String> = sections.split(',').map(str::trim).filter(|section| !section.is_empty()).map(str::to_string).collect();
            let selection = match mode.trim() {
                "only" => SectionSelection::Only(sections),
                "except" => SectionSelection::Except(sections),
                _ => return None,
            };
            Some((loader.trim().to_string(), selection))
        })
        .collect()
}

/// Applies `OPENZT_SECTIONS`. Returns the loaders restricted.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn apply_env_section_toggles() -> Vec<String> {
    let Ok(spec) = std::env::var("OPENZT_SECTIONS") else {
        return Vec::new();
    };
    parse_section_spec(&spec)
        .into_iter()
        .map(|(loader, selection)| {
            select_sections(&loader, selection);
            loader
        })
        .collect()
}

/// What running one section of a port alone did, against vanilla's result.
#[cfg(any(feature = "reimplementation-tests", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SectionVerdict {
    pub section: String,
    /// Word indexes the section changes relative to running no section at all.
    pub written: Vec<usize>,
    /// The subset of `written` whose value differs from vanilla's.
    pub mismatched: Vec<usize>,
}

/// Bisects a port that is split into `sections` against vanilla's normalized result `vanilla`. `run` executes the port
/// over a fresh fixture and returns the same normalized words; it is called once with no section enabled and once per
/// section with only that section enabled.
///
/// A word a section writes is a word that differs between "no section" and "this section alone". The section is
/// responsible for that word, so a mismatch with vanilla there is the section's bug. Words no section writes are not
/// reported: they hold the fixture's seed and need no port. Sections that write the same word are each judged on it.
#[cfg(any(feature = "reimplementation-tests", test))]
pub(crate) fn bisect_sections(loader: &str, sections: &[&str], vanilla: &[u32], mut run: impl FnMut() -> Vec<u32>) -> Vec<SectionVerdict> {
    let none = with_sections(loader, SectionSelection::only(&[]), &mut run);
    sections
        .iter()
        .map(|&section| {
            let alone = with_sections(loader, SectionSelection::only(&[section]), &mut run);
            let written: Vec<usize> = (0..alone.len().max(none.len())).filter(|&i| alone.get(i) != none.get(i)).collect();
            let mismatched = written.iter().copied().filter(|&i| alone.get(i) != vanilla.get(i)).collect();
            SectionVerdict { section: section.to_string(), written, mismatched }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    static SERIAL: Mutex<()> = Mutex::new(());

    /// A stand-in loader: three sections each writing a few words of a 6-word result.
    fn fake_loader(bug_in_b: bool) -> Vec<u32> {
        let mut words = vec![0u32; 6];
        if section_enabled("fake", "a") {
            words[0] = 1;
            words[1] = 2;
        }
        if section_enabled("fake", "b") {
            words[2] = if bug_in_b { 99 } else { 3 };
        }
        if section_enabled("fake", "c") {
            words[3] = 4;
            words[5] = 6;
        }
        words
    }

    #[test]
    fn no_selection_runs_every_section() {
        let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        reset_sections();
        assert!(section_enabled("fake", "a"));
        assert_eq!(fake_loader(false), vec![1, 2, 3, 4, 0, 6]);
    }

    #[test]
    fn only_and_except_select_sections() {
        let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        reset_sections();
        select_sections("fake", SectionSelection::only(&["b"]));
        assert!(!section_enabled("fake", "a"));
        assert!(section_enabled("fake", "b"));
        assert!(section_enabled("other", "a"), "another loader is unaffected");
        select_sections("fake", SectionSelection::except(&["b"]));
        assert!(section_enabled("fake", "a"));
        assert!(!section_enabled("fake", "b"));
        reset_sections();
        assert!(section_enabled("fake", "b"));
    }

    #[test]
    fn with_sections_restores_the_previous_selection() {
        let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        reset_sections();
        with_sections("fake", SectionSelection::only(&["a"]), || {
            assert!(!section_enabled("fake", "b"));
            with_sections("fake", SectionSelection::only(&["b"]), || assert!(section_enabled("fake", "b")));
            assert!(!section_enabled("fake", "b"), "the outer selection comes back");
        });
        assert!(section_enabled("fake", "b"));
        assert!(!SECTIONS_ACTIVE.load(Ordering::Relaxed), "the fast path is restored");
    }

    #[test]
    fn bisect_points_at_the_buggy_section() {
        let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        reset_sections();
        let vanilla = fake_loader(false);
        let verdicts = bisect_sections("fake", &["a", "b", "c"], &vanilla, || fake_loader(true));
        assert_eq!(verdicts[0], SectionVerdict { section: "a".into(), written: vec![0, 1], mismatched: vec![] });
        assert_eq!(verdicts[1], SectionVerdict { section: "b".into(), written: vec![2], mismatched: vec![2] });
        assert_eq!(verdicts[2], SectionVerdict { section: "c".into(), written: vec![3, 5], mismatched: vec![] });
        assert!(section_enabled("fake", "a"), "bisecting leaves no selection behind");
    }

    #[test]
    fn spec_parsing() {
        let parsed = parse_section_spec("A=only:x,y; B = except:z ;bad;C=what:q");
        assert_eq!(parsed, vec![("A".to_string(), SectionSelection::only(&["x", "y"])), ("B".to_string(), SectionSelection::except(&["z"]))]);
    }

    #[test]
    fn detour_spec_matching() {
        assert!(spec_matches("*", "openztlib::ztanimaltype::detours", "LOAD"));
        assert!(spec_matches("ztanimaltype", "openztlib::ztanimaltype::detours", "LOAD"));
        assert!(spec_matches("x, ztanimaltype::detours::LOAD", "openztlib::ztanimaltype::detours", "LOAD"));
        assert!(!spec_matches("ztguest", "openztlib::ztanimaltype::detours", "LOAD"));
        assert!(!spec_matches("", "openztlib::ztanimaltype::detours", "LOAD"));
        assert!(spec_matches("*,!resource_manager", "openztlib::ztanimaltype::detours", "LOAD"));
        assert!(!spec_matches("*,!resource_manager", "openztlib::resource_manager::hooks", "CONSTRUCTOR"));
        assert!(!spec_matches("!resource_manager", "openztlib::ztanimaltype::detours", "LOAD"), "a spec with only exclusions selects nothing");
    }
}
