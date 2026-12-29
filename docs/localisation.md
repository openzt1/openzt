# Translating a mod

OpenZT mods ship their text as [Project Fluent](https://projectfluent.org/) (`.ftl`) files and refer to it by message
name. This needs the `experimental` feature, and only works in OpenZT mods (archives with a `meta.toml`).

## Layout

```
my-mod.ztd
  meta.toml                 # default_locale = "en-US" (optional, en-US if unset)
  defs/...
  locales/en-US/animals.ftl
  locales/de-DE/animals.ftl
```

Each directory under `locales/` is one locale, and all its `.ftl` files are read together. Save them as UTF-8. A `.ftl`
file directly under `locales/`, such as `locales/de-DE.ftl`, is not read, and a warning says so.

```ftl
red-panda = Red Panda
    .help = A shy climber from the Himalayas.
```

The [Fluent syntax guide](https://projectfluent.org/fluent/guide/) covers variables, selectors, terms and escaping.

## Referring to a message

| Form | Meaning |
|---|---|
| `@red-panda` | a message of this mod |
| `@red-panda.help` | one of its attributes |
| `@other.mod:snow-leopard` | a message of another mod; `:` ends the mod ID |

A reference can be written in:

- the `name` of a habitat or location;
- the text of a `[strings]` entry;
- `cNameID` and `cHelpID`, in the config files of a `combined` mod and in values a mod's patches write.

```toml
[habitats.bamboo]
name = "@bamboo-forest"
icon_path = "resources/test/icon"
icon_palette_path = "resources/test/icon.pal"

[strings]
greeting = "@greeting"
```

Any other config key that takes a string ID needs a `[strings]` entry: declare `greeting = "@greeting"` and write
`@greeting` in the config, which then means that entry. A `[strings]` entry also wins over a message of the same name in
`cNameID` and `cHelpID`. See [string-id-fields.md](string-id-fields.md#name-in-config-files).

A `mod_id` and a message name are permanent once players have saves: you can change a message's text freely, but
renaming it makes a new string, and saves holding the old one treat it as missing.

A `name` that is not a reference still displays, and logs a deprecation warning once per mod. A mod's `name` and
`description` in `meta.toml` are not translated.

## Attributes the game reads

| Attribute | Used for | Without it |
|---|---|---|
| `.long` | the long help of a `cHelpID`, habitat or location | the message's text |
| `.the` | a scenery type's name with its article ("the Rock"), used in animal complaints | the message's text |
| `.gender` | `$species-gender`, see below | empty |

`.long` and `.the` apply when the reference names a whole message; `@rock.the` and `@rock.long` can't be written in
`cNameID` or `cHelpID`.

## Languages

The game is played in the first of these that is set: `language` under `[localisation]` in `openzt.toml`, the language
of the game's `lang0.dll`, the Windows user's locale.

Each message is taken from the first of these locales of your mod that has it:

1. the game's locale;
2. the same language in another region (`de-AT` falls back to `de-DE`);
3. the mod's `default_locale`;
4. `en-US`.

If none has it, the game shows the reference as written, for example `@red-panda`.

## What the game can show

- Text is encoded in the Windows code page the game runs under. A character outside it is shown as `?` (such characters
  are reported when the mod loads, for the locales your game can show). Right-to-left scripts are not supported.
- One string holds 511 bytes ([loadstring-limits.md](loadstring-limits.md)); longer text is cut off.
- A food type (`cFood = 1`) has its name formatted with how full it is, so the message needs exactly one `%s`
  (`Meat %s`). A locale whose message doesn't is not used.

### `%` in text the game formats

The game formats food names and the strings of scenario goals, timers and triggers. In these, write `%%` for a percent
sign, and only the specifiers the game has values for:

| Text | Values |
|---|---|
| food name | one string: `%s` |
| goal text | three numbers: `value`, `arga`, `argb` |
| timer text | one number: the months |
| trigger 1, 4 and 6 messages | one number |
| trigger 3 money message | one string, the amount: `%s` |

A number is shown with `%d`, as money with `%m`, or as the game string it names with `%r`. Each takes the next value;
`%1d` to `%9d` (or `m`, `r`, `s`) take their values first, lowest digit first. These are not `printf` widths. A text that
asks for more values than there are, reads a number with `%s` or a string with a number's letter, or ends in `%`, is
shown as written and logged.

## Arguments

Most text is read by the game itself, which can't pass arguments: a message there that uses a variable is not used, and
the next locale that needs none stands in; if there is none, the reference is shown as written. Variables, and so
plurals and gender selection, work only for these strings, when a mod's config gave the game the string's ID:

| Text | Config key | Arguments |
|---|---|---|
| placed food's name | a food's `cNameID` | `$fullness`, the game's word for how full it is |
| scenario money message | a money trigger's message string (`targb`) | `$money`, already formatted |

```ftl
donated = The visitors' association gives you { $money }.
```

When the mod loads, the log says of such a message which variables it takes, and what is shown where the game reads it
itself.

A food name that uses `$fullness` is only shown as the name of a placed food. Wherever the game reads the name itself,
it shows another locale's text that needs no arguments, or else the reference, such as `@chow`. Use `%s` instead of
`$fullness` unless that is what you want.

Funding level names are passed `$money` too, but the game does not yet use it on screen.

The remaining variables belong to strings the game asks for by a fixed number, which a mod can't replace yet:

| Text | Arguments |
|---|---|
| donation | `$money` |
| murky water, habitat messages, guide and keeper habitat goals | `$habitat` |
| thoughts, unit messages, keeper and helicopter animal goals, rubble name | `$name` |
| tank fill blocker, keeper show goal | `$species`, `$species-gender` |
| messages naming two things, such as "cannot reach" | `$first`, `$second` |
| staff eaten | `$staff`, `$animal` |
| animal left exhibit | `$animal`, `$habitat` |

Fluent can't read the attributes of a message passed as a variable, so a species' `.gender` is passed beside its name:

```ftl
snow-leopard = Schneeleopard
    .gender = masculine
```

## Console commands

With the game running, connect with `./openzt.bat console` ([console.md](console.md)).

```lua
reload_translations()                     -- read every mod's .ftl files again
list_missing_translations()               -- what each locale of each mod lacks
list_missing_translations("my.mod")       -- the same for one mod
```

`reload_translations()` reads `locales/` and `default_locale` from each mod's archive and prints every problem found:
syntax errors, duplicate messages, characters that can't be shown, and references nothing serves. Edit the files, write
them back into the `.ztd`, and reload. Note that:

- text the game has already copied, such as the names of animals already placed or a panel already open, changes only
  when the game asks for it again;
- new references, and anything outside `locales/`, need a restart;
- a `combined` mod's other files are read from its archive as the game needs them, so rewriting that archive while the
  game runs can break them. Use an `openzt` mod (`ztd_type = "openzt"`) while translating, or restart.

`list_missing_translations()` prints a line per mod and locale. A locale is missing an entry (`name` or
`name.attribute`) that another locale of the mod has, or that a text refers to. `.gender` is not counted, since only
some languages need it. A missing entry still falls back as described under "Languages".
