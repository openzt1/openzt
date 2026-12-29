# Lua console and console commands

Reference for the runtime Lua console and adding commands. Linked from `AGENTS.md`.

## Lua Console (Runtime Scripting)

The console executes Lua code directly on the game thread. The runtime is [Luau](https://luau.org), not LuaJIT: there is
no `io`, `ffi`, `jit` or `bit` library (use `bit32`) and no `goto`. Luau is C++, so `openzt.dll` needs `msvcp140.dll` from
the x86 Visual C++ Redistributable, alongside the `vcruntime140.dll` it already needed.

### The client

Connect after OpenZT is running:

```bash
./openzt.bat console
```

Each line typed is run as one chunk; `quit` leaves. A line that is a single expression, such as `ping()`, shows its value.
Globals last until the game exits (or the state is reset, see "Limits"); locals last for their line only.

To run one command or a script file and exit:

```bash
./openzt.bat console --oneshot "add_cash(10000)"
./openzt.bat console --file script.lua
```

| Option | Meaning |
|---|---|
| `--oneshot <code>` | Run the code and exit |
| `--file <path>` | Run a UTF-8 script file and exit; not together with `--oneshot` |
| `--wait` | Retry until the game answers |
| `-H`, `--host <host:port>` | Address to connect to (default `127.0.0.1:8080`) |

`--oneshot` and `--file` exit with 1 if the Lua raised an error and 2 if it could not be run (no connection, unreadable or
oversized file).

The game listens on `console_listen` under `[dev]` in `openzt.toml` (default `127.0.0.1:8080`) and runs requests one at a
time in the order they arrive. Anyone who can reach that address can run Lua in the game, so it logs a warning if the
address is not loopback. A request is limited to 1 MiB. The wire format is described in `openzt-console/src/lib.rs`.

The game's terminal UI (`[tui]` in `openzt.toml`) takes the same commands.

### Results and `print`

A reply holds everything the chunk `print`ed, then all of its return values separated by tabs; if it fails, the error
follows whatever was printed. `print` writes to the client, not to the game's output, and does not call `__tostring`.

Tables are shown with sorted keys, repeated ancestors as `<cycle>` and tables nested more than 8 deep as `{...}`. A reply
longer than 1 MiB is truncated, and a table with more than 100,000 entries is not listed. Formatting is also limited in
the work it does: a table that needs more than 500,000 entry visits, or 16 MiB of copied strings, is shown as
`<too much to format>`, as are the tables after it in the same reply or `print` call.

```lua
print("cash", zoostats())            -- printed text comes first
return 1, nil, { b = 2, a = 1 }      -- 1	nil	{a = 1, b = 2}
```

### Errors

A command that succeeds returns one value, or nothing. One that fails (bad argument, failed lookup) raises a Lua error;
catch it with `pcall`. An empty list is not an error. No command returns an error as a value. A caught command error is a
userdata, so use `tostring(err)` to get its message (followed by a traceback) as a string. Errors name the chunk
`script`, followed by the line.

```lua
local ok, result = pcall(get_string, 999999)
if ok then
    print("Result: " .. result)
else
    print("Error: " .. tostring(result))
end
```

### When commands run

The game runs one queued command each time it updates the simulation. That includes the main menu, a paused game, and a
window without focus. Commands wait while:

- a dialog is open and the game lacks focus, which is the usual case when typing in the console;
- the game is minimised;
- a movie is playing;
- the game is in fullscreen and lacks focus (likely, not confirmed).

If no reply arrives within 3 seconds, the client says that the game may not be processing commands and keeps waiting;
switching to the game usually lets it continue. A command that has been sent still runs then, even if the client has
quit. The client sends `ping()` before anything else, so on a stalled game it is usually the ping that waits: the notice
then says that your command has not been sent, and quitting means it never runs. The terminal UI shows no such notice.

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

Event handlers (`require("@openzt").on`) are held to the same budget for each call. All of them together also get
`script_tick_budget_ms` under `[dev]` (default 20) in one game tick: the handlers there is no time for run in the next
tick, in order, and nothing is aborted or disabled for it.

The Lua state may hold 64 MiB. Going over raises a "not enough memory" error. If the script's globals still fill the
limit afterwards, the state is replaced by a fresh one, losing all globals, and the reply says so.

## Commands

`help()` lists every command with its usage, in name order. `help("name")` shows that command alone, and any other word
lists the commands whose name or description contains it.

```lua
help()                               -- Every command
help("get_setting")                  -- One command
help("cash")                         -- Search
ping()                               -- "pong" if the console is working
```

Most commands read or change the running game, so load a zoo first.

### Game

```lua
get_date()                           -- Current in-game date and time
zoostats()                           -- Budget, animal and guest counts, admission
add_cash(10000)                      -- Add $10000 to the budget
enable_dev_mode(true)                -- Developer mode on or off
load_game("Saved Games/zoo.zoo")     -- Load a save file without the dialog
```

### Settings

`get_setting` and `set_setting` cover the game's `AI` and `Debug` settings. `list_settings()` names those two categories
only; listing the settings of one category is not implemented.

```lua
list_settings()
get_setting("AI", "ShowAIInfo")
set_setting("AI", "ShowAIInfo", "true")
get_setting("Debug", "logCutoff")
```

### UI

```lua
click_continue()                     -- Click the continue button
ui("click_continue")                 -- The same, by callback name
ui("list")                           -- Callback names `ui` accepts
get_buy_tab()                        -- Open buy tab; fails if there is none
get_element(2075)                    -- UI element by ID (2075 is the animal tab)
hide_roofs()                         -- Hide entities tagged `roof`
```

### Entities and entity types

`list_entities` takes an entity class such as `animal`, `guest`, `scenery` or `keeper`.

```lua
list_entities()
list_entities("animal")
list_entities_2()                    -- From the world manager's second entity list
list_types()                         -- Every entity type
get_types_summary()                  -- Type counts by class
list_type_sources()                  -- Mod or ztd that defined each type
get_zt_world_mgr()

get_selected_entity()                -- Fails if nothing is selected
sel_type()                           -- Config of the selected entity's type
sel_type("-v")                       -- With more detail; sel_type(key, value) sets one
make_sel(9500)                       -- Make an entity type selectable
```

For reverse engineering, values can be read at offsets from every entity or type. The types are `ptr`, `u32` (default),
`i32`, `u16`, `i16`, `u8`, `i8`, `f32` and `bool`; give one for all offsets or one per offset. A last argument that is not
a type filters by class.

```lua
read_entity_offset(0x128, "ptr", "animal")
read_entity_type_offset(0x0, 0x4, "ptr", "u32")
get_entity_vtable_entry("0x1c")      -- Distinct vtable entries at an offset
get_entity_type_vtable_entry("0x1c")
```

### Habitats and research

```lua
list_exhibits()                      -- Every exhibit
get_zthabitatmgr()
list_research()                      -- Branches, categories and programs
current_research()                   -- Selected program and funding of each branch
force_research()                     -- The "force research" cheat
get_ztresearchmgr()
debug_research_ptr()                 -- Logs each pointer on the way to the research manager
```

`load_research()` is registered but always fails: restoring research needs a save file's stream.

### Expansions

```lua
list_expansion()                     -- Loaded expansions
get_current_expansion()              -- Fails if there is none
get_members()                        -- Expansion member sets
list_ztd_entities()                  -- Entities of each loaded ZTD
```

### Resources

The reference count commands fail for a resource that does not exist.

```lua
list_resources()                     -- BF resource directories and archives
get_bfresourcemgr()
list_resource_strings("animals")     -- Resource names, optionally by prefix
list_openzt_resource_strings()
list_openzt_mods()                   -- OpenZT mod IDs
list_openzt_locations_habitats()
list_bfterraintypeinfo()             -- Terrain types
cache_stats()                        -- Loaded resources and their memory
unload_resources()                   -- Free every loaded resource
increment_ref("animals/elephant.ai")
get_ref_count("animals/elephant.ai")
decrement_ref("animals/elephant.ai")
```

### Strings and translations

See `docs/localisation.md` for translating a mod.

```lua
get_string(9211)                     -- Game string by ID
find_strings("elephant")             -- IDs of strings containing the text
count_free_string_ids()
reload_translations()                -- Read OpenZT mods' .ftl files again
list_missing_translations()          -- Messages each locale of a mod lacks; takes a mod ID
```

### Legacy entities and extensions

Legacy entity types are `animals`, `buildings`, `fences`, `food`, `guests`, `items`, `paths`, `scenery`, `staff` and
`walls`. Extensions are defined by OpenZT mods, so the `get_extension` commands fail without one that does.

```lua
list_legacy_types()
list_legacy_entities("animals")
get_legacy_attribute("animals", "elephant", "name_id")    -- or with a subtype before the attribute

get_extension("animals.elephant")
get_extension_by_base("legacy.animals.elephant")
get_extension_tags("animals.elephant")
get_extension_attribute("animals.elephant", "attribute")
extension_has_tag("animals.elephant", "roof")             -- A boolean
list_extensions_with_tag("roof")
list_registered_tags()                                    -- Optionally by entity type
list_registered_attributes("animals")
```

### Test fixtures and profiling

`check_calc_sums_fixture()` reports whether the loaded zoo exercises every branch the live `ZooStatus` tests need, and
`fixup_calc_sums_fixture()` changes guests and animals so that it does. Both are for authoring tests.

A build with the `perf-stats` feature adds `perf_stats([top])`, `perf_stats_save(path)` and `perf_stats_reset()` for
detour timings.

## Creating Console Commands

Commands are registered with the `lua_fn!` macro, which also records the name, description and usage that `help()` shows.

### Registration Location

Put a command in the module it belongs to, in a function that only registers commands (`register_lua_commands()`, or
`init()` if the module installs nothing else), and call that function from the module's `init()`. General commands are in
`openzt/src/scripting.rs`.

Then add the function to `register_every_command` in that file's tests, and give the command an example above. The
`documented_functions_are_registered` test fails for any function that a `lua` block in this file or in `README.md`, or a
`--oneshot` example, calls without it being registered.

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
lua_fn!("list_entities", "Lists all entities in the world", "list_entities([entity_type])",
    |entity_type: Option<String>| {
        match entity_type {
            Some(class) => Ok(format!("Entities of class {}", class)),
            None => Ok("All entities".to_string()),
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
