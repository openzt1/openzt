//! Luau running inside the game, on the game thread.

use crate::reimplementation_tests::harness::finish_test;
use crate::scripting::execute_lua;
use crate::string_registry::load_string_by_id;

pub(crate) fn run_scripting_luau_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_LUAU_LIVE";
    let mut failures = Vec::new();

    let version = execute_lua("return _VERSION");
    if !version.as_ref().is_ok_and(|version| version.starts_with("Luau")) {
        failures.push(format!("_VERSION is {version:?}"));
    }

    // STRING_ID is in the game's own language DLLs.
    const STRING_ID: u32 = 9211;
    let game_string = load_string_by_id(STRING_ID);
    match &game_string {
        Some(expected) => {
            // Parenthesised to take the string alone.
            let got = execute_lua(&format!("return (get_string({STRING_ID}))"));
            if got.as_ref() != Ok(expected) {
                failures.push(format!("get_string({STRING_ID}) gave {got:?}, expected {expected:?}"));
            }
        }
        None => failures.push(format!("the game has no string {STRING_ID}")),
    }

    let globals = execute_lua("return _G");
    if !globals.as_ref().is_ok_and(|g| g.contains("_G = <cycle>") && g.contains("ping = <function>") && !g.contains("truncated")) {
        failures.push(format!("_G gave {globals:?}"));
    }

    let cases = [
        ("return ping()", "pong"),
        ("print('printed', ping()) return 1, nil", "printed\tpong\n1\tnil"),
        ("local x = 1", ""),
        // The game runs the x87 unit at 24-bit precision; the VM's doubles must not be rounded to it.
        ("local a, b = tonumber('16777216'), tonumber('1') return a + b", "16777217"),
        ("local a, b = tonumber('0.1'), tonumber('0.2') return a + b", "0.30000000000000004"),
        ("local ok, err = pcall(error, 'boom', 0) return `{ok} {err}`", "false boom"),
        ("return (pcall(get_string))", "false"),
        // A failed lookup raises, and the command's message reaches the script.
        ("local ok, err = pcall(get_string, 4294967295) return ok, string.find(tostring(err), 'not found', 1, true) ~= nil", "false\ttrue"),
        ("local kept = {} for i = 1, 50000 do kept[i] = { tostring(i) } end kept = nil collectgarbage() return 'collected'", "collected"),
    ];
    for (code, expected) in cases {
        let got = execute_lua(code);
        if got.as_deref() != Ok(expected) {
            failures.push(format!("{code:?} gave {got:?}, expected {expected:?}"));
        }
    }

    for (code, expected) in [("error('uncaught')", "uncaught"), ("get_string()", "bad argument"), ("return (", "syntax error"), ("get_extension('no.such')", "No extension 'no.such'")] {
        let got = execute_lua(code);
        if !got.as_ref().is_err_and(|err| err.contains(expected)) {
            failures.push(format!("{code:?} gave {got:?}, expected an error containing {expected:?}"));
        }
    }

    let after = execute_lua("return ping()");
    if after.as_deref() != Ok("pong") {
        failures.push(format!("the state is unusable after errors: {after:?}"));
    }

    finish_test(test_name, failures, failure_log)
}
