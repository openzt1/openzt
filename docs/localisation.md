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
| `.long` | the long help of a `cHelpID`, habitat or location; an animal message about a female | the message's text |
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

If none has it, the game shows the reference as written, for example `@red-panda`. A replaced game string
("Replacing game strings") stays the game's own instead.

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

The game's other variables belong to its own strings, which you replace by name (next section).

Fluent can't read the attributes of a message passed as a variable, so a species' `.gender` is passed beside its name:

```ftl
snow-leopard = Schneeleopard
    .gender = masculine
```

So `$species-gender` is only set for a species whose name is a mod's message. It is empty for the game's own animals, so
give a selector on it a default that reads well without a gender.

## Replacing game strings

A message with one of the names below replaces that string of the game, in every mod that has `locales/`. No reference or
config is needed:

```ftl
game-donation = Der Besucherverein spendet Ihnen { $money }.
game-thought-animal-happy = { $name } sieht glücklich aus.
game-thought-hungry = Ich habe Hunger.
```

Names starting with `game-` are reserved for this: one that is not listed here replaces nothing, and a warning says so.

- A locale without the message falls back as under "Languages". If no mod has it in any of those locales, the game's own
  string is used.
- If two mods have the same name, the one later in the load order wins, and a warning names both.
- A message that uses variables is shown where OpenZT writes the text. Anywhere else the game reads that string itself,
  it shows its own. It may use only the variables listed for its name; otherwise it is not used.
- A message without variables replaces the string everywhere, so it must have the same `%` specifiers as the game's
  string in the language being played, in the same order: usually one `%s` where the English string names something, two
  for a message naming two things, and none otherwise. A message that doesn't is not used, and the log says what was
  expected. `find_strings("text")` in the console shows a game string with its specifiers.
- `game-staff-eaten`, `game-animal-escaped-into-exhibit`, `game-rubble-name`, `game-marine-show-soon` and
  `game-show-ended` may also write `%1s` and `%2s`, which stand for the first and second name wherever they are put.
- For the animal messages, the game has a second string for female animals. `.long` serves it; without one, the
  message's value does.

```ftl
game-animal-very-sick = { $name } ist sehr krank. Er braucht einen Pfleger.
    .long = { $name } ist sehr krank. Sie braucht einen Pfleger.
```

Names are permanent: they won't be renamed or removed.

### Notices

| Name | Arguments | When the game shows it |
|---|---|---|
| `game-donation` | `$money` | a foundation gives the zoo money |
| `game-no-donation` | - | no foundation gives anything |
| `game-water-too-murky` | `$habitat` | the water of a tank is too dirty to see into |
| `game-tank-fill-blocked` | `$species`, `$species-gender` | a tank can't be filled while an animal of this species is in it |
| `game-exhibit-unreachable-by-staff` | `$habitat` | staff can't get to an exhibit |
| `game-exhibit-entrance-blocked` | `$habitat` | the gate of an exhibit is blocked |
| `game-marine-show-soon` | `$habitat` | a show will start shortly |
| `game-show-ended` | `$habitat` | a show is over |
| `game-cannot-reach` | `$first`, `$second` | a keeper or animal (`$first`) can't get to something (`$second`) |
| `game-healing-delays-show` | `$first`, `$second` | an animal (`$first`) is being healed and will miss the show in `$second` |
| `game-staff-eaten` | `$staff`, `$animal` | an animal eats a member of staff |
| `game-animal-escaped-into-exhibit` | `$animal`, `$habitat` | a loose animal walks into another exhibit |
| `game-rubble-name` | `$name` | the name of the rubble left of something destroyed |
| `game-guests-trapped` | `$name` | guests can't get out of a building |
| `game-animals-trapped` | `$name` | animals can't get out of a building |

### What staff are doing

| Name | Arguments | When the game shows it |
|---|---|---|
| `game-keeper-heading-to-exhibit` | `$habitat` | a keeper walks to an exhibit |
| `game-keeper-tranquilizing` | `$name` | a keeper or the helicopter is putting an escaped animal to sleep |
| `game-keeper-containing` | `$name` | a keeper is boxing up an escaped animal |
| `game-keeper-running-show` | `$species`, `$species-gender` | a keeper is running a show |
| `game-guide-heading-to-exhibit` | `$habitat` | a guide walks to an exhibit |

### Animal messages

These take `.long` for female animals. `game-drowning` and `game-drowned` can also be about guests and staff.

| Name | Arguments | When the game shows it |
|---|---|---|
| `game-animal-escaped` | `$name` | an animal has escaped |
| `game-animal-taken-away` | `$name` | an animal is removed for being badly treated |
| `game-animal-unhappy` | `$name` | an animal is unhappy |
| `game-animal-very-sick` | `$name` | an animal is badly sick |
| `game-animal-ill` | `$name` | an animal falls ill |
| `game-animal-infected` | `$name` | an animal catches an illness from another |
| `game-animal-no-food` | `$name` | an animal finds nothing to eat |
| `game-animal-dislikes-exhibit` | `$name` | an animal does not like its exhibit |
| `game-animal-birth` | `$name` | an animal has a baby |
| `game-animal-hatched` | `$name` | an egg hatches |
| `game-animal-died-of-age` | `$name` | an animal dies of old age |
| `game-drowning` | `$name` | someone is drowning |
| `game-drowned` | `$name` | someone has drowned |

### Guest thoughts

`$name` is the animal, building or exhibit the thought is about.

| Name | Arguments | When the game shows it |
|---|---|---|
| `game-thought-hungry` | - | hungry |
| `game-thought-no-food` | - | can't find food |
| `game-thought-thirsty` | - | thirsty |
| `game-thought-no-drink` | - | can't find a drink |
| `game-thought-needs-restroom` | - | needs a restroom |
| `game-thought-no-restroom` | - | can't find a restroom |
| `game-thought-tired` | - | tired |
| `game-thought-no-seat` | - | can't find a seat |
| `game-thought-holding-trash` | - | has trash to throw away |
| `game-thought-wants-souvenir` | - | wants a souvenir |
| `game-thought-no-gift-shop` | - | can't find a gift shop |
| `game-thought-prices-low` | `$name` | the prices of a building are low |
| `game-thought-prices-high` | `$name` | the prices of a building are high |
| `game-thought-place-crowded` | `$name` | a building is too full |
| `game-thought-lovely-area` | - | likes the surroundings |
| `game-thought-zoo-crowded` | - | the zoo is too full |
| `game-thought-bad-smell` | - | something smells |
| `game-thought-likes-grouping` | - | likes how the animals are grouped |
| `game-thought-view-blocked` | `$name` | can't see an animal past the crowd |
| `game-thought-many-sick-animals` | - | many animals in an exhibit are sick |
| `game-thought-animal-sick` | `$name` | an animal looks sick |
| `game-thought-animal-overjoyed` | `$name` | an animal is as happy as it gets |
| `game-thought-animal-happy` | `$name` | an animal is happy |
| `game-thought-animal-pleased` | `$name` | an animal is fairly content |
| `game-thought-animal-upset` | `$name` | an animal is somewhat unhappy |
| `game-thought-animal-angry` | `$name` | an animal is unhappy |
| `game-thought-animal-furious` | `$name` | an animal is as unhappy as it gets |
| `game-thought-egg` | `$name` | looking at an egg |
| `game-thought-show-awful` | - | a show was very bad |
| `game-thought-show-fair` | - | a show was all right |
| `game-thought-show-good` | - | a show was good |
| `game-thought-show-great` | - | a show was excellent |
| `game-thought-trick-puzzling` | - | a trick went wrong |
| `game-thought-trick-good` | - | a trick was good |
| `game-thought-trick-amazing` | - | a trick was excellent |
| `game-thought-animal-loose` | `$name` | an animal has escaped nearby |
| `game-thought-flee-exhibit` | - | must get out of an exhibit |
| `game-thought-attacked` | `$name` | was attacked by an animal |
| `game-thought-electrocuted` | `$name` | got a shock from a fence |
| `game-thought-drowning` | - | is drowning |
| `game-thought-in-water` | - | does not want to be in the water |
| `game-thought-feeling-ill` | - | feels sick |
| `game-thought-leaving-animals-loose` | - | leaves because animals are loose |
| `game-thought-leaving-unimpressed` | - | leaves, not very impressed |
| `game-thought-leaving-unhappy` | - | leaves, not liking the zoo |
| `game-thought-leaving-disgusted` | - | leaves, disliking the zoo a lot |
| `game-thought-seen-everything` | - | leaves, having seen it all |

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
