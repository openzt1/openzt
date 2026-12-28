# Lua console and console commands

Reference for the runtime Lua console and adding commands. Linked from `AGENTS.md`.

## Lua Console (Runtime Scripting)

The console executes Lua code directly on the game thread. The runtime is [Luau](https://luau.org), not LuaJIT: there is
no `io`, `ffi`, `jit` or `bit` library (use `bit32`) and no `goto`. Luau is C++, so `openzt.dll` needs `msvcp140.dll` from
the x86 Visual C++ Redistributable, alongside the `vcruntime140.dll` it already needed.

Connect after OpenZT is running:

```bash
./openzt.bat console
```

To run one command or a script file and exit:

```bash
./openzt.bat console --oneshot "add_cash(10000)"
./openzt.bat console --file script.lua
```

`--wait` retries until the game answers, and `-H <host:port>` picks another address. `--oneshot` and `--file` exit with 1
if the Lua raised an error and 2 if it could not be run (no connection, unreadable or oversized file).

The game listens on `console_listen` under `[dev]` (default `127.0.0.1:8080`) and runs requests one at a time in the
order they arrive. Anyone who can reach that address can run Lua in the game, so it logs a warning if the address is not
loopback. A request is limited to 1 MiB. The wire format is described in `openzt-console/src/lib.rs`.

A reply holds everything the chunk `print`ed, then all of its return values separated by tabs; if it fails, the error
follows whatever was printed. Tables are shown with sorted keys, repeated ancestors as `<cycle>` and tables nested more
than 8 deep as `{...}`. A reply longer than 1 MiB is truncated, and a table with more than 100,000 entries is not listed.

### When commands run

The game runs one queued command each time it updates the simulation. That includes the main menu, a paused game, and a
window without focus. Commands wait while:

- a dialog is open and the game lacks focus, which is the usual case when typing in the console;
- the game is minimised;
- a movie is playing;
- the game is in fullscreen and lacks focus (likely, not confirmed).

If no reply arrives within 3 seconds, the client says that the game may not be processing commands and keeps waiting;
switching to the game usually lets it continue. A queued command still runs then, even if the client has quit.

The queue is run by a hook on `ZTApp::updateSim`, ahead of its own early return (no game running, or the simulation
held). `BFGameApp::doEachLoop` (`0x0041a5ff`, app vtable `+0x30`) calls `updateSim` (`+0x48`) whenever enough real time
has passed. `doEachLoop` is run by `WinMain` and by the message loop in `BFUIMgr::confirmDialog` (`0x004ff63c`), which
calls it only while the window is active (`DAT_006385ec`).

### Limits

A chunk that runs longer than `script_time_budget_ms` under `[dev]` (default 5000) is aborted with a Lua error. `pcall`
can catch that error, but the next call, return or loop iteration raises it again, and the chunk fails however it ends.
Commands are never interrupted, and the time of one taking 100 ms or more (such as `load_game`) is not counted, for the
first 16 such commands of a chunk. A single long call into Luau's libraries that runs no Lua, such as `table.move` over
billions of indices, cannot be interrupted.

The Lua state may hold 64 MiB. Going over raises a "not enough memory" error. If the script's globals still fill the
limit afterwards, the state is replaced by a fresh one, losing all globals, and the reply says so.

**Example Commands**:
```lua
-- List all available functions
help()

-- Search for specific functions
help("cash")

-- Game management
get_date()                           -- Get current in-game date
add_cash(10000)                      -- Add $10000 to budget
enable_dev_mode(true)                -- Enable developer mode
zoostats()                           -- Display zoo statistics

-- Settings
get_setting("AI", "cKeeperMaxTiredness")
set_setting("AI", "cKeeperMaxTiredness", "100")
list_settings()                      -- List all settings

-- Entity management
get_selected_entity()                -- Get selected entity details
sel_type()                           -- Get selected entity type config
sel_type("-v")                       -- Verbose entity type info
make_sel(9500)                       -- Make entity type selectable

-- World/Habitat info
list_entities()                      -- List all entities in world
list_exhibits()                      -- List all exhibits/habitats
get_zt_world_mgr()                   -- World manager debug info

-- Expansions
list_expansion()                     -- List loaded expansions
get_current_expansion()              -- Get active expansion
get_members()                        -- List expansion member sets

-- Resources
list_resources()                     -- List BF resource directories
list_openzt_mods()                   -- List OpenZT mod IDs
reload_translations()                -- Read OpenZT mods' .ftl files again
list_missing_translations()          -- Messages each locale of a mod lacks
get_string(9211)                     -- Get game string by ID

-- UI
ui("click_continue")                 -- Click continue button
continue()                           -- Shorthand for above
get_buy_tab()                        -- Get current buy tab
```

**Error Handling**:

A command that succeeds returns one value, or nothing. One that fails (bad argument, failed lookup) raises a Lua
error; catch it with `pcall`. An empty list is not an error. The error is a userdata, so use `tostring(err)` to get its
message (followed by a traceback) as a string.

```lua
local ok, result = pcall(get_string, 999999)
if ok then
    print("Result: " .. result)
else
    print("Error: " .. tostring(result))
end
```

**Migration Note**: The old command-style syntax (e.g., `add_cash 1000`) is deprecated. Use Lua function calls (e.g., `add_cash(1000)`) instead.

## Creating Console Commands

Adding new console commands to OpenZT is done using the `lua_fn!` macro in `openzt/src/scripting.rs`. This macro handles function registration, metadata for `help()`, and Lua integration automatically.

### Registration Location

All commands are registered in the `init()` function in `openzt/src/scripting.rs` (around line 136). Add your command at the end of this function, before the closing brace.

### Command Patterns

**No Arguments:**
```rust
lua_fn!("ping", "Test console connectivity", "ping()", || {
    Ok("pong".to_string())
});
```

**Single Argument:**
```rust
lua_fn!("get_string", "Get game string by ID", "get_string(id)", |id: u32| {
    Ok(format!("String: {}", id))
});
```

**Multiple Arguments:**
```rust
lua_fn!("set_setting", "Set a configuration value", "set_setting(section, key, value)",
    |section: String, key: String, value: String| {
        Ok(format!("Set {}.{} = {}", section, key, value))
    }
);
```

**Optional Arguments:**
```rust
lua_fn!("help", "List functions or search by keyword", "help([search_term])",
    |search: Option<String>| {
        match search {
            Some(term) => Ok(format!("Searching for: {}", term)),
            None => Ok("All functions:".to_string()),
        }
    }
);
```

### Return Values and Errors

The body returns `mlua::Result<T>`, where `T` is a `CommandValue`: a single value such as `String`, `bool` or `u32`, or
`()` for nothing. Tuples and nested `Result`s do not compile. Add an impl in `scripting.rs` for a new value type.

Report a failure, including a failed lookup, by returning `Err`. Never return it as text or as a second value.

```rust
lua_fn!("get_entity", "Get entity by ID", "get_entity(id)", |id: u32| {
    find_entity(id)
        .map(|entity| entity.name)
        .ok_or_else(|| mlua::Error::runtime(format!("Entity {} not found", id)))
});
```
