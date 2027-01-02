# Builder and Gods Manual

> **Wiki Navigation:** [Home](Home.md) · [Getting Started](Getting-Started.md) · [Web Client Manual](Web-Client-Manual.md) · [Command Reference](Command-Reference.md) · [Combat and Equipment](Combat-and-Equipment.md) · [Classes and Races](Classes-and-Races.md) · [Spells and Skills](Spells-and-Skills.md) · [Guilds and Clans](Guilds-and-Clans.md) · [Glossary](Glossary.md) · [World and Zones](World-and-Zones.md)

This manual is the authoritative reference for Thieves' World MUD immortals, administrators, world builders, and scripters. Every trust level, office, command group, building workflow, and scripting API documented below matches the live server implementation.

---

## Immortal Hierarchy: Trust, Offices, and Command Groups

Thieves' World separates immortal authority into three orthogonal layers:
1. **Trust (`0`–`10`)**: Numeric rank governing hierarchy checks (who may affect, snoop, transfer, purge, or promote whom) and access to privileged rooms (`IMMORT_RM`, `GOD_RM`). Mortals have trust `0` (levels `1–125`).
2. **Offices (Positions)**: Named staff titles stored as a bitfield on the character, each defining a default trust level and default set of command groups.
3. **Command Groups (32 bits)**: Fine-grained permissions toggled individually or by office via `wizset`. Most immortal commands require the god to be in their **own body** (not shapeshifted or `switch`ed into a monster).

### Trust Tiers
| Trust | Constant Name | Notable Gates |
| --- | --- | --- |
| `0` | Mortal | No god trust; blocked from `IMMORT_RM`. |
| `1` | `GRUNT` | Minimum immortal trust; reads `nolog` / god-only announcements. |
| `2` | `CREATOR` | `goto <vnum>` auto-creates missing rooms (`0–49999`). |
| `3` | `SAINT` | May `purge` players of lower trust. |
| `4` | `DEMIGOD` | May `show zones` and room-wide `purge`. |
| `5` | `LESSER_GOD` | May `show objects` and `show rooms`. |
| `6` | `GOD` | May run `auth all <yes|no|ask>`. |
| `7` | `GREAT_GOD` | May toggle server-wide `pkill` modes (`clan`, `arena`, `none`). |
| `8` | `LORD` | May enter `GOD_RM`, run `advance`, `load file`, `string char <pc> short`, and `rload` from subfolders. |
| `9` | `IMPLEMENTOR` | May run `wizset`, `string char <pc> name`, `purge room`, and `page all`. |
| `10` | `MOST_TRUST` | Highest trust (`project_manager` / `assistant_manager`); sees trust in `stat`, is notified when snooped, and `fiddle`d items retain rentability. |

### Staff Offices (`wizset init <name> <position>`)
| Office | Default Trust | Default Command Groups |
| --- | --- | --- |
| `noposition` | 0 | *(none)* |
| `damned` | 1 | `general` |
| `newbie_helper` | 1 | `general`, `slay`, `show`, `reimb`, `transfer`, `purge` |
| `ambassador` | 2 | `general`, `slay` |
| `webmaster` | 3 | Same as `newbie_helper` |
| `questor` | 4 | `helper` + `redit`, `poof`, `switch`, `string`, `load`, `restore`, `judge` |
| `builder` | 5 | `questor` + `echo`, `freeze`, `force`, `noshout`, `player` |
| `senior_builder` | 6 | `builder` + `shutdown` |
| `coder` | 7 | `builder` + `pload` |
| `senior_coder` | 8 | `coder` + `advance`, `set`, `oload` |
| `head_builder` | 9 | `senior_coder` + `ban`, `stealth`, `absolve`, `system` |
| `head_questor` | 9 | `head_builder` + `snoop` *(also retains rentability on `fiddle`d items)* |
| `assistant_manager` | 10 | **All 32 groups** |
| `project_manager` | 10 | **All 32 groups** |

### Managing Permissions: `wizset` and `wizcomm`
- `wizset <group> <player>` — toggles one of the 32 command groups (`wizset`, `general`, `redit`, `restore`, `snoop`, `noshout`, `poof`, `force`, `chpwd`, `set`, `slay`, `load`, `pload`, `oload`, `transfer`, `purge`, `shutdown`, `string`, `switch`, `system`, `freeze`, `absolve`, `stealth`, `show`, `player`, `ban`, `stat`, `advance`, `judge`, `echo`, `high`, `reimb`).
- `wizset commands` — lists all 32 toggleable groups.
- `wizset all <player>` / `wizset off <player>` — grants or revokes all command groups.
- `wizset init <player> <position>` — assigns the office's default trust and command groups, restores, and saves the character.
- `wizset position <player> <position>` — toggles an office title bit without overwriting existing command groups.
- `wizcomm <player>` — displays a character's offices, every god command they have, and their active group bits.

---

## World Building Workflow (`redit` Group)

Online building lets you create rooms in memory (`0` to `49999`), edit descriptions, flags, exits, rivers, teleporters, and tunnels, spawn and arrange mobs/objects, and export both `.wld` room files and `.zon` reset scripts to disk.

### 1. Creating Rooms: `create` and `goto`
- `create <start> <end>` — allocates a contiguous range of blank rooms (room numbers `0–49999`, up to `13,500` rooms per call). Existing rooms in the range are untouched.
- `goto <vnum>` — teleports to `<vnum>`. If `<vnum>` does not exist and your trust is at least `CREATOR` (`2`), `goto` creates it on the spot.
- `purge room <start> [end]` *(trust `IMPLEMENTOR`)* — deletes rooms in the range (never `#0` Void), moving any occupants and floor items to the Void.

### 2. Editing Rooms: `edit`
Syntax: `edit [min max] <field> <arguments>`
If `min max` is omitted, `edit` modifies the room you are currently standing in. *(Note: when a range is supplied, only `fs` applies across every room in the range; other fields create any missing rooms in the range and edit your current room.)*

| Field | Syntax | Description |
| --- | --- | --- |
| `name` | `edit name <title>` | Sets the room's title line. |
| `description` | `edit description` | Opens the multiline editor for the room's long description (terminate with `@` on its own line). |
| `fs` | `edit fs <sector> <flags\|words>` | Sets the room's [sector](World-and-Zones.md#sectors-and-terrain-movement) (`0–11`) and room flags (numeric bitmask, `none`, or space-separated flag names prefixed with `+`/`-`, plus `current` to keep existing flags). |
| `exit` | `edit exit <dir> <to_room> [doorflags] [key_vnum]` | Creates or updates an exit (`n`, `e`, `s`, `w`, `u`, `d`). Passing `-1` or an invalid room removes an existing exit. |
| `exdsc` | `edit exdsc <dir>` | Opens the editor for the look description of an existing exit. |
| `extra` | `edit extra <keywords>` | Adds or edits an extra look-at description (`look <keyword>`). |
| `river` | `edit river <dir> <speed>` | Sets current flow direction (`n/e/s/w/u/d`) and speed (in ticks) for `Water NoSwim` (`7`) river rooms. |
| `teleport` | `edit tele <time> <to_room> <flags> [count]` | Configures a room teleporter (`1` = LOOK, `2` = COUNT [requires `count`], `4` = RANDOM, `8` = SPIN). Set `time = 0` when using `COUNT`. |
| `tunnel` | `edit tunnel <mob_limit>` | Sets `TUNNEL` flag and caps how many characters may occupy the room (`0–255`). |

#### Room Flags and Door Flags
- **Room Flags** (bit positions `0–18`):
  `DARK (1)`, `DEATH (2)`, `NO_MOB (4)`, `INDOORS (8)`, `PEACEFUL (16)`, `NOSTEAL (32)`, `NO_TRAVEL_OUT (64)`, `NO_MAGIC (128)`, `TUNNEL (256)`, `NO_TRAVEL_IN (512)`, `SILENCE (1024)`, `NO_PUSH (2048)`, `IMMORT_RM (4096)`, `GOD_RM (8192)`, `NO_RECALL (16384)`, `ARENA (32768)`, `NO_SNEAK (65536)`, `TEMPLE (131072)`, `BRUJAH_RM (262144)`.
- **Door Flags** (bit positions `0–5`):
  `IS-DOOR (1)`, `CLOSED (2)`, `LOCKED (4)`, `SECRET (8)`, `RSLOCKED (16)`, `PICKPROOF (32)`. *(When saving rooms with `rsave`, the `CLOSED` bit is stripped because door closure is governed by zone reset `D` commands.)*

### 3. Saving and Loading Rooms: `rsave` and `rload`
- `rsave <start> <end> [filename]` — writes all rooms in `[start..=end]` in standard `.wld` format into `lib/world/<filename>` (defaults to your character name; `/` is forbidden). Validates all text lengths and tilde terminators before writing.
- `rload <start> <end> [filename]` — reads rooms in `[start..=end]` from `lib/world/<filename>` and hot-replaces them in the live world (`+` for newly created rooms, `-` for replaced rooms). Only `LORD` (`8+`) may read from subdirectories.
- `load room <vnum> [end] [filename]` — alternative entry point that also accepts a single room number.

### 4. Generating & Managing Zones: `instazone`, `zreset`, `swapzone`, `zexit`
- `instazone <start_room> <end_room> [name]` — inspects every mob (with its worn/carried gear), floor object (including nested container contents), and flagged door across `[start_room..=end_room]`, and writes a ready-to-use `<name>.zon` reset command file (defaults to your name; no `/` allowed).
- `zreset [zone_idx | -1]` — immediately executes a zone's reset table. Omitting the argument resets your current zone; `-1` resets **every** zone in order.
- `swapzone <zone_idx>` *(group `high`)* — manually sweeps an empty, swappable zone to sleep.
- `zexit <zone_idx>` *(group `general`)* — lists every exit leading out of `<zone_idx>` into another zone (`From | To | Zone Connected To`).

#### Zone File Format (`lib/tinyworld.zon`)
Each zone begins with `#<label>`, `<name>~`, and `<top_room> <lifespan> <reset_mode_raw>`:
- `reset_mode_raw < 4` means the zone **can swap** (sleep when empty and wake on mortal entry); `reset_mode_raw >= 4` sets `ZO_CANT_SWAP` (`+4`) and subtracts 4 to yield the reset mode:
  - `0`: **never** auto-reset
  - `1`: **ifempty** (reset only when no connected players are in the zone)
  - `2`: **always** reset when lifespan expires
- **Zone Reset Commands** (`<Letter> <if_flag> <arg1> <arg2> [arg3]`, terminated by `S`; comments start with `*`):
  - `M <if> <mob_vnum> <max_existing> <room_vnum>` — load mobile into room.
  - `C <if> <mob_vnum> <max_existing> <extra_act_flags>` — load charmed follower for the last `M` leader.
  - `O <if> <obj_vnum> <max_existing> <room_vnum>` — place object in room.
  - `P <if> <obj_vnum> <max_existing> <container_vnum>` — put object inside newest container of `<container_vnum>`.
  - `G <if> <obj_vnum> <max_existing>` — give object to last loaded mob.
  - `E <if> <obj_vnum> <max_existing> <wear_slot>` — equip object on last loaded mob.
  - `D <if> <room_vnum> <dir> <state>` — set door state (`0` = open, `1` = closed, `2` = closed & locked).
  - `X <if> <obj_vnum> <room_vnum>` — remove object from room.
  - `R <if> <percent>` — succeed with `<percent>%` chance (used with subsequent `if_flag > 0` commands).
  - `L <if> <obj_vnum> <limit>` — record item limit.
  - `H <if> <type> <value>` / `F <if> <type> <value>` — teach last loaded mob a hatred or fear.

---

## Core Immortal Commands Reference

### Inspection & World Queries
- `stat <room | mob | player | obj>` (`stat` group) — prints the full internal stat sheet of your current room, any character/mob in the world, or any item. Trust `10` also sees target trust levels.
- `show zones` (`show` group, trust `>= 4`) — table of all 150 zones with lifespan, age, room range, reset mode, and swap state.
- `show mobiles <zone#|name>` (`show` group) — lists mob VNUMs, rnums, live counts, limits, and names.
- `show objects <zone#|name>` (`show` group, trust `>= 5`) — lists object VNUMs, rnums, live counts, limits, and names.
- `show rooms <zone#|death|nomagic>` (`show` group, trust `>= 5`) — lists rooms in a zone (collapsing blank rooms) or all `DEATH` / `NO_MAGIC` rooms world-wide.
- `users`, `stats`, `find`, `whozone`, `viewfile`, `listwiz`, `events` — inspect active connections, server counters, entity locations, staff roster, and pending timers.

### Spawning, Editing & Removing Entities
- `load mobile <vnum|name>` (`load` group) — summons a mob into your room.
- `load object [full | random <prop>] <vnum|name>` (`load` group; `full`, `random`, and special quest/board VNUMs require `oload`) — loads an item.
- `load player <name>` (`pload` group) — loads an offline player from their save file into your room (without a network link).
- `load file <name>` (`load` group, trust `>= 8`) — hot-reloads game data files without rebooting: `actions`/`socials`, `motd`, `imotd`, `help`, `helptable`, `credits`, `info`, `message`, `news`, `policy`, `poses`, `twstory`, `mobprog2`, `objprog2`, `roomprog2`, `zoneprog2`, or `smobprog2 <vnum> <file>`.
- `duplicate` (`redit` group) — clones an existing monster in the room.
- `make <words>` (`general` group) — conjures a non-rentable cosmetic prop item (`createobj`).
- `fiddle <obj> [list] <field> [value]` (`redit` group) — inspects or alters live numeric fields (`wear`, `type`, `restrictions`, `val1–val4`, `weight`, `value`, `rent`, `af1type/am–af5type/am`, `level`) on a carried item. Unless done by trust `10` or a `head_questor`, fiddled items are automatically set non-rentable (`Rent::NONE`).
- `inscribe <spellbook> <spell>` (`high` group) — writes a god-tier (2,000-use) spell page into a spellbook.
- `string ('obj'|'char') <name> <field> [<text>]` (`string` group) — edits `name`, `short`, `long`, `description`, `title` (players only), or `delete-description` (objects only). Renaming a player (`name`) requires trust `IMPLEMENTOR` (`9+`) and renames their save files; editing a player's `short` requires `LORD` (`8+`).
- `purge` / `chomp` (`purge` group) — with no arguments (trust `>= 4`), wipes all mobs and floor items from the room; with a target, destroys that item, mob, or shapeshifted form, or saves and disconnects a player (trust `>= 3` and higher than target).

### Modifying Characters & Global Rules: `@set` (`set` Group)
Syntax: `@set <field> <value>` (for global server settings) or `@set <field> <target> <value>` (for characters/mobs). Type `@set help` to see all fields.

- **Global Server Settings**:
  - `chaos <0|1>` — toggles Chaos mode.
  - `pkill <mode>` — sets global PvP duel policy.
  - `fountlev <level>` / `fountgold <coins>` — sets Fountain Square newbie alms caps.
  - `group <1|2>` — `1` disables group level restrictions ("Trains are GO!"), `2` enforces restrictions.
  - `areafx <1|2>` — `1` makes Area FX safe for ungrouped players, `2` makes Area FX deadly.
  - `disaster <1–5>` — queues an immediate [world disaster](World-and-Zones.md#world-disasters-and-pirate-raids) (`1` Earthquake, `2` Volcano, `3` Lightning Storm, `4` Tornado, `5` Dark Cloud).
  - `pirate <1–3>` — queues a [Sanctuary pirate raid](World-and-Zones.md#world-disasters-and-pirate-raids) (`1` Hard, `2` Easy, `3` Medium).
  - `casino <gold>` — sets the Casino bank balance.
- **Character / Mob Fields**:
  - Stats & resources: `str`, `stradd`, `int`, `wis`, `dex`, `con`, `chr`, `hitpts`, `mhitpts`, `mana`, `move`, `maxmove`, `tohit`, `todam`, `armorclass`, `bhdice`, `bhsize`, `gold`, `bank`, `practice`, `experience`, `level`, `class`, `race`, `sex`, `age`, `alignment`, `home`, `thirst`, `hunger`, `drunk`.
  - Guilds & flags: `guild`, `glevel`, `gnumber`, `gflags`, `trust`, `seeinvis`, `peaceful`, `nowiz` (hides god from wizlist), `deny`, `brujah`, `summon`, `showdam`, `notrack`, `delete`, `timer`.

### Movement, Intervention & Moderation
- **Navigation**: `goto <vnum|name|home>`, `home`, `at <vnum|name> <cmd>`, `poofin` / `poofout` / `mask`, `invisible`, `stealth`, `nohassle`, `switch <mob>` (possess a mob; `return` to exit).
- **Moving Players**: `transfer <player|all>` (summon to your room), `teleport <player> <room>`, `scatter` (randomly scatter targets), `force <player|all> <cmd>`.
- **Player Aid**: `restore <player>`, `advance <player> <class_letter> <level>` (trust `>= 8`), `reimb`, `reincarnate`, `absolve`, `exp`, `reroll`.
- **Discipline & Access**:
  - `snoop [player]` (`snoop` group) — mirrors a player's I/O (`% ` prefix); `snoop <self>` stops.
  - `judge <player> [killer|nokiller|loser|noloser|thief|nothief|innocent]` (`judge` group).
  - `noshout <player>`, `freeze <player>`, `deny <player>` (toggles `DENY` and disconnects), `slay <target>`, `csocket`, `chpwd`.
  - `ban [all|select|new <site>]` / `unban <site>` (`ban` group) — manages persistent site bans.
  - `wizlock` — toggles god-only login lock.
  - `auth <name> <yes|no|msg>` / `auth list` / `auth all <yes|no|ask>` (trust `>= 6`) — approves or denies new character creations when authorization is enabled.

### Logging, Channels, and Player Pages
- **God Channels**:
  - `think <msg>` or `; <msg>` (`general`) — general immortal chat.
  - `imp <msg>` (`snoop`) — senior/implementor chat.
  - `system <msg>` (`system`) — broadcasts a red system banner to every connected player (including those editing boards).
  - `imotd` — reads the Immortal Message of the Day.
- **Real-Time Logs (`setlog`)**: Immortals with `general` and the `log` channel enabled receive live `[...]` log entries filtered by `setlog`:
  - `setlog <mprog|player|immort|error|quilan|connect>` — toggles an individual log stream.
  - `setlog all` — enables all 6 streams (and turns the `log` channel on).
  - `setlog none` / `setlog show` — clears or inspects active log filters.
  - `logall <player>` — logs all commands typed by a specific player.
- **Player Pages (`page`)**: Players send `page any <msg>` or `page <god> <msg>`. Staff view pending requests with `page list`, dismiss handled ones with `page answer [from]`, and Implementors (`9+`) can inspect the full queue with `page all`.

### Shutdown and Timed Reboots (`shutdown` Group)
- `shutdown` — stops the server immediately (does not auto-restart).
- `shutdown reboot` — immediately stops the server with restart intent.
- `shutdown timed <minutes>` — schedules a graceful auto-reboot with periodic announcements (at 10, 5, and 1 minute remaining). At zero, the server wakes and stands all players, returns shapeshifted bodies, saves every character, runs a farewell social, and restarts cleanly.
- `shutdown timed` — checks remaining time on an active countdown.
- `shutdown cancel` — cancels a scheduled reboot and announces cancellation to all players.

---

## Scripting: Mobprogs, Objprogs, Roomprogs, and Zoneprogs

Thieves' World supports **two** scripting engines that share a unified safety budget:
- **Maximum nested program/function calls**: `40` (`MOST_PROGRAMS`)
- **Maximum syntactic/execution nesting depth**: `100` (`MOST_LEVELS`)
- **Maximum execution steps per top-level trigger**: `100,000` (`MOST_STEPS`)

### 1. New Scripting Language (`lib/progs/`, "Mobprog2")
Used for **monsters** (`lib/progs/mobprog.ini`), **objects** (`lib/progs/objprog.ini`), **rooms** (`lib/progs/roomprog.ini`), and **zones** (`lib/progs/zoneprog.ini`). Scripts support `#include` directives (e.g., `#include ../include/string`), `#define` constants, local variables (`%var = ...`), helper functions, `if`/`else`, `return`, and bracketed `[ ... ]` MUD command blocks.

#### Triggers (`>trigger_name(args) { ... }`)
| Trigger | Fires When | Typical Owner |
| --- | --- | --- |
| `rand_prog(pct, ...)` | Random chance every 10 pulses | Mob, Obj, Room |
| `greet_prog(pct, ...)` | A visible actor enters the room | Mob, Room |
| `all_greet_prog(pct, ...)` | Any actor (even invisible) enters | Mob, Room |
| `entry_prog(pct, ...)` | The mob itself moves into a new room | Mob |
| `speech_prog(<words>, ...)` | Someone speaks matching text | Mob, Room |
| `command_prog(<cmd>, ...)` | A player types a matching command (return `1` to consume, `0` to pass through) | Mob, Obj, Room |
| `give_prog(<obj>, ...)` | An item is given to the mob | Mob |
| `fight_prog(pct, ...)` | Each combat round while fighting | Mob, Obj |
| `death_prog(...)` / `kill_prog(pct, ...)` | On death or upon slaying a foe | Mob |
| `wear_prog(pct, ...)` / `remove_prog(pct, ...)` | Item is worn/wielded or removed | Obj |
| `get_prog(pct, ...)` / `drop_prog(pct, ...)` | Item is picked up or dropped | Obj |
| `weather_prog(<hour\|word>, ...)` | At an hour (`1–24`, or `all`, `morning` [8], `noon` [12], `night` [20], `midnight` [24]) | Mob |
| `arena_prog(...)` / `track_prog(...)` | Arena events or when someone tracks a target | Zone, Room, Mob |

#### Example New-Style Room Script (`lib/progs/roomprogs/newbie/exitroom.prg`)
```c
#include ../include/string

>command_prog(down, ch=$n) {
  %curhome = GetFlags(ch, "Home")
  %level = GetFlags(ch, "Level")

  if((curhome == 1800) && (level > 10)) {
    SetFlags(ch, "Home", 3001)
    %st1 = "$CYYou are now powerful enough to leave the academy."
    %st2 = "Good luck on your journeys!$CN"
    SendToChar(st1 + LF() + st2 + LF(), ch)
  }

  return 0
}
```

#### Built-in Functions & Block Constructs
- **Queries & Lookups**: `GetChar`, `GetCharInRoom`, `GetObj`, `GetObjEquip`, `HasObj`, `GetInRoom`, `GetZone`, `GetCarriedBy`, `GetEquippedBy`, `GetInsideOf`, `GetOnChar`, `GetName`, `GetUName`, `GetShort`, `GetLong`, `GetDesc`, `GetNum`, `GetClan`, `GetTime`, `GetFlags`, `GetVar`, `IsNpc`, `IsImmortal`, `IsPeaceful`, `IsFighting`, `IsFollowing`, `IsTracking`, `IsNumber`, `VarType`.
- **Mutations & Actions**: `SetFlags`, `SetVar`, `SetName`, `SetShort`, `SetLong`, `SetDesc`, `SetWaitState`, `SetHuntChar`, `SetHuntObj`, `SetHuntRoom`, `StopFighting`, `StopTracking`, `LoadObjOnChar`, `SendCharToRoom`, `SendToChar`, `SendToRoom`, `SendToRoomExcept`, `SendToRoomExceptTwo`, `Log`.
- **Math, Random & Strings**: `Dice`, `Number`, `Rand`, `Str`, `Val`, `Num`, `StrLen`, `Left`, `Mid`, `Right`, `InStr`, `ToUpper`, `ToLower`, `StringName`, plus pronoun helpers `HmHr`, `HsHr`, `HsSh`.
- **Block Constructs**: `While`, `DoAt(place)`, `DoWith(char)`, `ForEachMobInRoom`, `ForEachMobInZone`, `ForEachMobInGroup`, `ForEachMobInDir`, `MakeString`.

#### Live Reloading New Scripts
Trust `LORD` (`8+`) can reload new-style scripts on a running server without a reboot (when no script is actively mid-execution):
- `load file mobprog2` / `objprog2` / `roomprog2` / `zoneprog2`
- `load file smobprog2 <mob_vnum> <script_path>` — reloads a single monster's script.

### 2. Legacy Mobprogs (`lib/mobprogs/`, Monsters Only)
Many classic Sanctuary and world mobs (such as `cityguard.prg`) still run the older command-list language registered in `lib/mobprogs/mobprog.ini`:
- **Triggers**: `act_prog`, `speech_prog`, `rand_prog`, `fight_prog`, `death_prog`, `health_prog`, `entry_prog`, `greet_prog`, `all_greet_prog`, `give_prog`, `bribe_prog`, `spell_prog` (by spell ID or offensive/area/healing category), and `weather_prog`.
- **Control Flow**: `if <check>`, `or <check>`, `else`, `endif`, `break` — supporting checks like `rand(N)`, `ispc($n)`, `isnpc($n)`, `isgood($n)`, `isevil($n)`, `isneutral($n)`, `isfight($n)`, `isimmort($n)`, `ischarmed($n)`, `isfollowing($n,$i)`, `isinroom(name)`, `hasobj($n,obj)`, `level($n)`, `number($n)`, and `mvar($n,key)`.
- **Substitutions**: `$i` (self), `$n` (actor), `$t` (target), `$r` (random PC in room), `$o`/`$p` (items), uppercase variants for full/short descriptions, and pronoun codes.
- **Special `mp*` Commands** (usable by mobs in both languages):
  `mpat`, `mpforce`, `mpgoto`, `mpjunk`, `mpkill`, `mpload`, `mppurge`, `mpsend`, `mpset` (`state`, `qnum`, `var`, `fighting`), `mptrack` / `mpotrack`, and `mptransfer`.
