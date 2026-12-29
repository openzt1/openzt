# Scripting a mod

OpenZT mods can ship [Luau](https://luau.org/) scripts that react to the game, read and change it, keep state with the
zoo and define behaviour functions. This needs the `experimental` feature, and only works in OpenZT mods (archives with a
`meta.toml` and `ztd_type = "openzt"` or `"combined"`).

[`openzt.luau`](openzt.luau) is the reference: every function, method, event and configuration key, with its meaning and
range. This guide covers how the pieces fit together.

## Layout

```
my-mod.ztd
  meta.toml
  scripts/main.luau        run once, at startup
  scripts/scoring.luau     require("./scoring")
  locales/en-US/text.ftl   what the mod shows (see localisation.md)
```

`scripts/main.luau` runs once, after all mods' resources and the entity and item types have loaded and before any zoo, in
dependency order. It registers event handlers and behaviour functions, and sets up entity types.

The API is a module:

```lua
--!strict
local zoo = require("@openzt")
```

For completion and type checking, point a `require` alias at `openzt.luau`, for example with a `.luaurc` beside your
scripts:

```json
{ "aliases": { "openzt": "../openzt" } }
```

`require` reaches only `@openzt` and your own mod's scripts (`./`, `../` and `@self/` paths, within `scripts/`).

## Seeing what happens

`print` and `zoo.log` write to the OpenZT log with your mod's ID. They are logged at the `info` level, and the default
level is `warn`, so set this in `openzt.toml` while you develop:

```toml
[logging]
level = "info"
```

Errors are logged at `error` whatever the level. The console (`./openzt.bat console`, see [console.md](console.md)) has
the same API, in a state of its own, so you can try a call in a running game:

```lua
local zoo = require("@openzt")
return #zoo.animals()
```

## Limits and failures

Each mod has its own Luau state, without files, processes, the network, `loadstring`, `getfenv`, `setfenv` or
`collectgarbage`.

- A `main.luau` that fails disables the mod's script; the game and other mods carry on. Mods depending on it still run.
- A handler that fails 5 times in a row is disabled.
- A call that runs longer than `script_time_budget_ms` (`[dev]` in `openzt.toml`), or a mod whose data passes 64 MiB,
  disables the mod's script. The memory limit is per mod.
- All handlers together get `script_tick_budget_ms` (20 ms) of a tick; the rest run in the next ticks, in order.

A mod listed under `disabled` in `openzt.toml`, by its ID or its archive's name, runs no scripts.

## Events

```lua
zoo.on("animal_born", function(event)
    zoo.message(zoo.text("born", { name = event.animal:name() }))
end)
```

Events are observations: they are delivered at the tick after they happen, and nothing a handler does can cancel one. So
a subject may already be gone: check `exists()` where that matters.

Loading a zoo, starting one and leaving one raise nothing but `zoo_loaded`.

A handler that changes the cash raises another `money_changed` at the next tick. Don't answer that one, or your mod pays
itself for ever:

```lua
zoo.on("money_changed", function(event)
    if event.mod == nil and event.reason == "donations" then
        zoo.cash.add(event.amount)
    end
end)
```

## Handles

Entities, exhibits, tanks and entity types are handles with methods. A handle to an entity or exhibit goes stale when its
object leaves the world, and when another zoo is loaded or started; a stale handle raises on everything but `exists()`.
An entity's `id()` means something only until the next load. To keep an object across a save, put its handle in your
saved table.

## Keeping state

```lua
local saved = zoo.saved({ visits = 0 })
```

One table per mod, saved with the zoo. After a load or a new game its contents are the defaults with what the zoo saved
over them, key by key at the top level. It holds plain data and handles; a value which can't be saved (a function, say)
is left out of the save and logged. A mod can keep 256 KiB.

You may hold on to a table inside it, as they are filled in place:

```lua
local saved = zoo.saved({ seen = {} })
local seen = saved.seen -- good in every zoo
```

A table at a path the defaults give stays good, unless a zoo saved something other than a table there. Any other is only
good while the zoo loaded has a table at its path, so look it up when you use it. Don't freeze the saved table: it can't
be filled then, and saving keeps what the zoo had.

`main.luau` runs before any zoo, so what it writes to the table does not reach one: read and write it in handlers.

The data of a mod which is disabled or has failed is kept. A mod which is no longer installed is named to the player when
the zoo loads, and its data is dropped at the next save.

A cap on guests set with `zoo.status.set_max_guests` is saved the same way.

## Changing entity types

```lua
local lion = zoo.find_type("animal", "lion")
if lion then
    lion:set("attractiveness", 40)
end
```

A type is named by `type_name` and `subtype_name`, the configuration's `zt_type` and `zt_sub_type`. For scenery,
buildings, paths, food and rubble the `zt_type` is only a category, so `type_name` is the configuration's `zt_sub_type`
and `subtype_name` is empty.

- Set in `main.luau` what should hold in every zoo. The game reads types from their configuration again when it sets a
  zoo up, and OpenZT applies these writes again after it.
- Set in a `zoo_loaded` handler what depends on the zoo, such as availability.
- Loading a zoo unlocks what its research and the player's rewards give, after `main.luau`'s writes. Lock such a type
  in `zoo_loaded`.
- A write made later, from a handler, a behaviour function or the console, lasts for that zoo only. Nothing is saved.

Settings the game keeps once for all types, such as `cSicklyAnimalPct` and the `c*Check` intervals, aren't available.

## Text

A mod can't show a literal string. Everything shown takes a text from your locale files, made with `zoo.text`:

```ftl
inspector-record = The inspector scores your zoo { $score }, its best yet, and leaves a grant.
```

```lua
zoo.message(zoo.text("inspector-record", { score = 72 }))
```

See [localisation.md](localisation.md). Names read from the game can be passed as arguments.

## Randomness and walking

Use `zoo.random(low, high)`, the game's generator, rather than `math.random`.

`unit:walk_to(tile)` returning true means there is a path and the unit has set off. Its own AI can turn it elsewhere at
once, so don't rely on it arriving.

## Behaviour functions

A function can be called from a unit's behaviour data, beside the game's own functions:

```lua
zoo.behavior("sulk", function(unit, call)
    if call.first_tick then
        local exhibit = unit:exhibit()
        local crowded = exhibit ~= nil and #exhibit:animals() > 4
        if not crowded or zoo.random(1, 100) > call:number(1) then
            return "next"
        end
        call.data.ticks = 0
    end
    call.data.ticks += 1
    return if call.data.ticks > 60 then "next" else "running"
end)
```

Add the call to a behaviour set with a patch, naming it `mod_id.name`:

```toml
[patches.lion_sulk]
operation = "append_value"
target = "animals/lion.ai"
section = 'BehaviorSet\<set>'
key = "f"
value = "my_mod.sulk(50)"
```

**Put your calls at the end of a set.** A call nothing answers discards the rest of its set. That happens when your mod
is removed, disabled or has failed, and in the game without OpenZT; and a save keeps the call after the mod is gone. A
call placed early in a set cuts off everything after it.

A function runs every tick for every unit running the call, so keep it cheap. `call.data` isn't saved: after a load the
call starts again with `first_tick`. A function can't `remove`, `move_to` or `walk_to` its own unit. When it removes
another entity (`remove`, `fire`), that happens after all units have been updated; the handle stays valid until then.

## Example

[`openzt/resources/test/scripting-inspector`](../openzt/resources/test/scripting-inspector) is a whole mod: each month
it scores every exhibit, pays a grant when the average is a new best and warns about an exhibit which scores badly. It
uses events, exhibits, saved state, cash and messages.
