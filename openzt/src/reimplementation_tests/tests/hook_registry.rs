//! Checks on `openzt-detour`'s hooked-address -> trampoline registry, which `FunctionDef::vanilla()` reads. A lookup
//! that misses falls back to the raw address, so every real-vs-port test would compare the port with itself and pass.

use openzt_detour::generated::zoostatus::INIT;

use crate::reimplementation_tests::harness::finish_test;

/// `HOOK_REGISTRY_ROUTES_VANILLA` - runs in debug and release: nothing overflowed the registry, and `.vanilla()` on a
/// hooked address is not the address itself.
pub(crate) fn run_hook_registry_routes_vanilla_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures: Vec<String> = Vec::new();

    let overflow = openzt_detour::registry_overflow_count();
    if overflow != 0 {
        failures.push(format!("{overflow} address(es) failed to register in the hook registry (capacity overflow)"));
    }
    let vanilla = retour::Function::to_ptr(&unsafe { INIT.vanilla() }) as usize;
    if vanilla == INIT.address as usize {
        failures.push(format!("ZooStatus INIT ({vanilla:#010x}): .vanilla() is the hooked address, not a trampoline"));
    }

    finish_test("HOOK_REGISTRY_ROUTES_VANILLA", failures, failure_log)
}
