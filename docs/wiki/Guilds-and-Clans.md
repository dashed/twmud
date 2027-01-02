# Guilds and Clans

[← Wiki Home](Home.md) · [Classes and Races](Classes-and-Races.md) · [Spells and Skills](Spells-and-Skills.md) · [Combat and Equipment](Combat-and-Equipment.md) · [World and Zones](World-and-Zones.md) · [Builder and Gods Manual](Builder-and-Gods-Manual.md)

In Thieves' World, the word **"guild"** refers to two completely different systems:

1. **Class Guilds** — The 11 class-specific training halls scattered across Sanctuary, Mordilnia, and the outer world where you `gain` levels and `practice` spells and skills.
2. **Player Guilds (Clans)** — Player-run factions (historically called guilds and clans interchangeably) with treasuries, guild banks, private chat (`gcomm`), roster tags (`who -c`), clan keeps, forging/restringing/altar services, and **Clan PK**.

---

## Part 1: Class Guilds (Training Halls, Guildmasters & Guards)

Every playable class has dedicated guildmasters who handle level advancement (`gain`) and skill/spell training (`practice` / `practice <skill>`). See [Classes and Races](Classes-and-Races.md#practicing--buying-practices) for full XP and practice formulas.

### How Guildmasters & Guild Guards Work

- **Class-Gated Entrances**: Most class guild halls are guarded by a guild blocker who refuses entry to any mortal who does not possess that class (immortals pass freely). Each blocker fights using that class's combat procedure (Bard guards fight as Warriors).
- **Training Level Caps**: A guildmaster teaches skills and raises levels up to **their own level** in that class—with one key exception: any guildmaster at **exactly level 50** can train mortals all the way to the mortal cap (**level 125**, internal cap `200`).
- **Buying Extra Practices**: Regardless of class, mortals holding **30 or fewer** practice sessions can visit the **Statue of Rick** in Fountain Square (`list` / `buy practices`) to trade **1,000,000 XP** for `+1` practice session.

### Class Guild Hall Directory

The table below lists the guarded class guild entrances wired in the world (see [World and Zones](World-and-Zones.md) for city maps):

| Class | Sanctuary / Starter Halls | Mordilnia Halls | Outer-World / High-Level Halls |
| :--- | :--- | :--- | :--- |
| **Mage** | `#3017` (North) — Entrance to Mage's Guild | `#18266` (West) — Entryway to Guild of Magicians | `#1686` (Down) — Entrance to the Mage's Guild |
| **Cleric** | `#3004` (North) — Entrance to Cleric's Guild | `#18276` (East) — The Cleric's Guild | `#7921` (Up) — Entrance to the Cleric's Guild |
| **Warrior** | `#3021` (North) — Entrance Hall to Warrior's Guild | `#18256` (South) — Entryway to Guild of Warriors | `#5254` (South) — Entrance to the Warrior's Guild |
| **Thief** | `#3027` (East) — Entrance Hall to Guild of Thieves | `#18272` (North) — Entryway to Guild of Thieves | `#5073` (Down) — Entrance to the Thieves' Guild |
| **Paladin** | `#2617` (Up) — Entrance to Paladin's Guild | `#18189` (Up) — Entrance to Paladin's Guild | `#25124` (Down) — Entrance to the Paladin's Guild |
| **Ranger** | `#2619` (North) — Entrance to Ranger's Guild | `#18191` (South) — Entrance to Ranger's Guild | `#6158` (Down) — Entrance to the Ranger's Guild |
| **Druid** | `#2621` (Up) — Entrance to Druid's Guild | `#18193` (South) — Entrance to Druid's Guild | `#16768` (Down) — Entrance to the Druid's Guild |
| **Psionicist** | `#2623` (Up) — Entrance to Psionist's Guild | `#18195` (Down) — Entrance to Psionist's Guild | `#29651` (Down) — Entrance to the Psionist's Guild |
| **Bard** | `#2650` (East) — Hall of the Bards | *(Train in Sanctuary)* | *(Train in Sanctuary)* |
| **Shifter** | *(Shifter guildmasters `#29800–29802`)* | — | — |
| **Monk** | *(Monk guildmasters `#180–182`, `#8049`)* | — | — |

---

## Part 2: Player Guilds (Clans)

> **Important Server Status Note:** The complete player-guild subsystem (`guild`, the Guild Bank, `gcomm`, `who -c`, Clan PK, and `guilds.dat` / `guilds.log` persistence) is fully implemented and preserved in Thieves' World. However, **matching the original C++ server (which never called `bootguilds`), player guilds are switched off by default (`HAS_GUILDS = false`)**. While switched off, all guild slots appear closed and `guild list` shows `0 of 25`, though any existing guild papers saved on legacy characters are preserved intact. A server administrator can enable guilds at boot via `open_guilds`, which loads the shipped `lib/guilds.dat` roster (`#1 IMMORTAL`, `#2 CONCLAVE`, `#3 RENSHAI`, `#4 LEGION`, `#5 SHADOW`).
>
> Note that the **Clan Keep facilities** in [Part 3](#part-3-clan-keep-facilities)—the Forger, Restring Shops, and Alignment Altars—work in-world for anyone standing in their rooms regardless of guild membership.

### Guild Slots, Structure & Roles

- **Capacity**: Up to **25** player guilds (`#1` through `#25`).
- **Naming Limits**: Guild names are stored in UPPERCASE up to **8 characters**; guild descriptions hold up to **30 characters**.
- **Treasuries**: Every guild holds both a **Gold** balance (persisted in `guilds.dat` and able to carry debt if charged by a god) and a pooled **Experience** balance.
- **Membership Roles**:
  - **Member** (`Role::Member`): Uses guild chat (`gcomm`), appears under guild roster (`who -c`), may deposit gold/XP at the Guild Bank, and may opt into Clan PK (`pkill on`).
  - **Assistant** (`Role::Assistant`): May withdraw gold from the Guild Bank and view the guild transaction log (`guild last`).
  - **Guildmaster** (`Role::Master`): May set descriptions, initiate new members (level 50+, `5,000,000` gold treasury cost), promote members to Assistant, demote Assistants, withdraw guild gold, and view the transaction log.

### Complete `guild` Command Reference

Subcommand prefixes match in table order (note the exact spelling **`premote`** for promotions!):

| Subcommand | Who Can Use | Syntax | Behavior |
| :--- | :--- | :--- | :--- |
| `guild help` | Everyone | `guild help` | Lists commands available to your rank |
| `guild list` | Everyone | `guild list` | Lists active guilds (gods also see `[ACTIVE]` / `[*DELETED*]`) |
| `guild last` | Assistant, Master, God | `guild last [count]` | Shows recent Guild Bank transactions (default `1`; gods see all guilds) |
| `guild description` | Master, God | `guild desc <slot#> <text>` | Sets an active guild's description (max 30 chars) |
| `guild initiate` | Master, God | `guild initiate <player> [slot#]` | Recruits `<player>` into the guild. Costs the guild treasury **5,000,000 gold**. Mortals can only initiate players **level 50+**; gods bypass both the level floor and treasury minimum |
| `guild premote` | Master, God | `guild premote <player> [slot#]` | Promotes a guild member to **Assistant** |
| `guild demote` | Master, God | `guild demote <player>` | Demotes an officer back to regular **Member** |
| `guild add` | God | `guild add <name>` | Founds a new guild in the first free slot (`1–25`, max 8 chars) |
| `guild delete` | God | `guild delete <slot#>` | Marks an active guild deleted (members' saved papers remain if reopened before shutdown; closed guilds are omitted on next file write) |
| `guild undelete` | God | `guild undelete <slot#>` | Restores a deleted guild during the same session |
| `guild gm` | God | `guild gm <player> <slot#>` | Appoints a player as **Guildmaster** of `<slot#>` |
| `guild ungm` | God | `guild ungm <player>` | Removes a Guildmaster from the guild entirely |
| `guild balance` | God | `guild balance <name>` | Displays a guild's current gold and experience reserves |
| `guild charge` | God | `guild charge <exp\|gold> <name> <amt>` | Deducts (or grants, with a negative amount) guild gold or XP |

### The Guild Bank

Located at **Room `#2637` (Guild Bank)** (next to the Bank of Sanctuary `#2638`), the Guild Bank handles guild gold and experience accounts using atomic two-file commits (both the player save and `guilds.dat` must succeed or the transfer rolls back cleanly):

- `deposit gold <amount> [guild_name]` — Deposits gold from your hand into your own guild (or any named active guild).
- `deposit exp <amount> [guild_name]` — Transfers experience points from your character into your own guild (or any named active guild).
- `withdraw <amount>` — **Guildmasters and Assistants only.** Withdraws gold from your guild's bank into your hand (warns if carrying over `2,000,000` gold).
- `balance` — Displays your guild's collected Gold and Experience (gods may append a `<slot#>` to inspect any guild).
- Every deposit and withdrawal is recorded to `guilds.log` and inspectable via **`guild last [count]`**.

### Guild Chat, Roster & Message Boards

- **Guild Channel (`gcomm <message>`)**: Private communication heard only by online members of the same open guild.
- **Online Guildmates (`who -c`)**: Filters the `who` list to show only members of your guild (or unguilded players if you belong to none). Active guild names are also displayed alongside players in `who`.
- **Guild Message Boards**: Individual bulletin boards carry a guild-number restriction in their object values. *(Technical note: boards check the legacy `numbers.guild` attribute field rather than `GuildPapers`, whereas `guild`, `gcomm`, `who`, and `pkill` all use `GuildPapers`.)*

---

## Part 3: Clan Keep Facilities

Several powerful item and character services live in clan-themed rooms across the world. Unlike `guild` commands, the **Forger**, **Alignment Altars**, and **Restring Shops** serve any character standing in the room (member or not).

### The Clan Forger (`forge`)

Found at **Room `#9`**, the Clan Forger fuses **two weapons** from your inventory into a single stronger custom weapon.

- **Syntax**: `list` or `forge <weapon1> <weapon2>`
- **Requirements**:
  - Both items must be distinct weapons in your inventory.
  - Both must share the **exact same damage edge**:
    - **Blunt** → creates `<YourName>'s deadly Mace`
    - **Pierce** → creates `<YourName>'s demonic Dagger`
    - **Slash** or **Ranged** → creates `<YourName>'s forged Katana`
  - Neither weapon may be flagged **`PURE_CLASS`**, **`RARE`**, or be an unkept/godly item.
- **Gold Cost**: `weapon1.cost + weapon2.cost + 100,000` coins (if either weapon has a negative cost, flat `100,000` coins).
- **Resulting Weapon Stats**:
  - **Damage**: Guaranteed to exceed the maximum damage of either input weapon. If either input weapon is **level 90+**, your character level and Charisma further increase forge luck and dice scaling!
  - **Affects & Procs**: Merges effects from both weapons (preventing duplicate area-effect weapon procs), drops one random effect from the combined pool, fills up to the item's effect slots (with a 1% chance per slot to lose an effect), and combines both weapons' item flags plus the **`RARE`** flag (preventing re-forging).
  - **Fixed Metadata**: Level = `max(level1, level2)`, weight `5`, encumbrance `33`, rent `999`, cost `100,000`.
- **Jewel Magic Infusion**: If an **Ivory Broach** (`#2221`) or **Sparkling Jewel** (`#18241`) is lying on the floor of the forge room when you forge, it is consumed to imbue the new weapon with an extra random magical property!

### Clan Alignment Altars (`bow`)

Located at **Room `#10620` (The Phantom Altar to the Gods)** and **Room `#10657` (Good Will)**:
- **Syntax**: `list`, `bow good`, or `bow evil`.
- **Effect**: Shifts your alignment by **`+350`** or **`-350`** (up to the `±1000` limits).
- **Cost**: **`2,000,000` gold** per prayer—or only **`500,000` gold** for **Paladins**!

### Clan Restring Shops (`restring`)

Located at **Sanctuary Clothing Design Shop (`#3195`)**, **Renshai Restring Shop (`#10421`)**, **Room `#10517`**, **Phantom's Shop of Restringing (`#10621`)**, and **The Bank of Celestial (`#10656`)**:
- **Syntax**: `list` or `restring <equipped_item> <name|short|long> <new_text>`
- **Cost**: **`5,000,000` gold** per field changed (item must currently be **equipped**).
- **Length Limits**: `name` (keywords): `30` chars · `short` (inventory/action name): `60` chars · `long` (floor description): `256` chars. Longer strings are automatically truncated.
- **Anti-Forgery Punishment**: Attempting to restring an item's `name` or `short` description to include both **`token`** and either **`quest`** or **`trivia`** triggers immediate divine wrath—announcing your crime world-wide and **stripping 100% of your gold in hand, gold in bank, and current experience**!

### Clan Donation / Copy Shops (`donate` / `buy`)

Located at **Renshai Donation (`#10422`)** and **Phantom's Donation Shop (`#10622`)**, backed by keep storage rooms (`#10423` for guild `#2`, `#10321` for guild `#4`, `#10623` for guild `#12`; other guilds map to `#0`):
- **`donate <item>`**: Donates a carried item into your clan's keep storage (must not be cursed, must have cost `≥ 1` and rent `≥ 1`; forbidden items `#22006` and `#22051` are rejected).
- **`list`**: Displays all donated items in your clan's keep with cost `> 1`.
- **`buy <item>`**: Pays the item's gold cost to receive an exact **copy** with its values and affects intact, leaving the original in the keep for other members. Copies are marked **`Rent::NONE`** (they do not save across logout).

---

## Part 4: Clan PK, Arena PK & Player-vs-Player (`pkill`)

Player-versus-player combat is governed by the server's duel rules (`pkill` command and room flags). Pets and charmed followers inherit their player leader's PK restrictions.

### PK Modes

| Mode | God Command | Who May Attack Whom (Outside Arena Rooms) |
| :--- | :--- | :--- |
| **Off** | `pkill none` | No PvP outside `ARENA`-flagged rooms |
| **Clan PK** *(Default)* | `pkill clan` | Players in **different** open guilds who have both enabled `pkill on` |
| **Arena PK** | `pkill arena` | Any two mortals within `100` levels (except `ctf_team` teammates); victims do not lose gear or XP |

*Inside any **`ARENA`**-flagged room, players may fight freely without permanent death penalties.*

### Exact Clan PK Rules

Under **Clan PK** (`Duels::Guilds`), an attack between two mortal players outside an arena is permitted **only** when every condition holds:
1. Both players are **level 5 or higher**.
2. Their levels are within **10 levels** of each other (`|level_A - level_B| <= 10`).
3. The attacker does **not** carry the `PKILLER` outlaw flag (outlaws cannot initiate new attacks until they die and are absolved).
4. Both players belong to **open player guilds**, and those guilds are **different** (no intra-guild PK).
5. Both players have opted into PK with **`pkill on`**.

### `pkill` Commands & Scoring

- **`pkill on`**: Permanently sets your PK flag on (requires membership in an open guild; if you leave your guild, the flag clears automatically). **Only a Greater God+ can turn your PK flag back off (`pkill off <player>`).**
- **`pkill stat`**: Shows your PK score, times killed, and whether your PK flag is `ON` or `OFF`.
- **PK Points**: A valid player kill awards `max(1, (victim_level - killer_level) / 5 + 1)` points to the killer and increments the victim's death counter. Any PK death automatically sends the victim's corpse to the **Morgue** (`#3032`) regardless of level.
- **God PK Controls**: Greater Gods (`TRUST_GRGOD`, level 7+) can toggle `pkill clan|arena|none` and `pkill off <player>`; any god can protect individual items from looting with `pkill noloot <item> <on|off|stat>`.

---

## See Also

- [Classes and Races](Classes-and-Races.md) — Class guild progression, leveling, and practice rules
- [Spells and Skills](Spells-and-Skills.md) — Training spells and skills at class guildmasters
- [Combat and Equipment](Combat-and-Equipment.md) — Weapon edges, item flags (`RARE`, `PURE_CLASS`), and PvP combat
- [World and Zones](World-and-Zones.md) — Finding Sanctuary, Mordilnia, and clan keep rooms
- [Builder and Gods Manual](Builder-and-Gods-Manual.md) — Enabling guilds (`guilds.dat`/`guilds.log`) and god administration
