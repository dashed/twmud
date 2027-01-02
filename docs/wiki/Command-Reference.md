# Command Reference

[Home](Home.md) · [Getting Started](Getting-Started.md) · [Combat and Equipment](Combat-and-Equipment.md) · [Spells and Skills](Spells-and-Skills.md) · [Web Client Manual](Web-Client-Manual.md) · [Glossary](Glossary.md)

This page documents how the TwilightMUD command interpreter parses player input, resolves abbreviations, targets items and characters, and dispatches every player-facing command.

---

## How the Command Interpreter Works

### Line Limits, Recall, and Inline Editing

- **Maximum line length:** **254 bytes** per command line. Excess bytes are truncated and the server warns you before executing the shortened line.
- **Repeat last command (`!`):** Typing `!` alone re-executes your previous command line.
- **Quick substitution (`^old^new`):** Replaces the **first** occurrence of `old` in your previous command with `new` and runs the result (truncated to 254 bytes). If `old` is not found or the second `^` is missing, the server replies `Invalid substitution.`

```text
> cast 'cure light' bob
> !                       # re-runs: cast 'cure light' bob
> ^bob^alice              # runs:    cast 'cure light' alice
```

### Single-Character Shorthands

Three symbols are recognized immediately without requiring a following space:

| Symbol | Equivalent Command | Example |
| :--- | :--- | :--- |
| `'` | `say` | `'Hello everyone!` |
| `:` | `emote` | `:waves cheerfully.` |
| `;` | `think` (Immortal channel) | `;Checking zone 30.` |

### Abbreviations and Command Table Order

The server registers **572** commands in a fixed canonical order (`276` mortal commands, `195` social emotes, `85` immortal/builder commands, and `16` mob/object/room program commands). Commands are **case-insensitive**, and any prefix matches the **first** command in the table that starts with those letters.

#### Protective Safety Stubs

Four destructive or high-impact commands sit behind intentional stubs so you cannot trigger them by accident:

| Full Command | Protected Prefixes | Why |
| :--- | :--- | :--- |
| `kill` | `k`, `ki` → `kiss`; `kil` → safety stub | Prevents accidental attacks. |
| `hit` | `hi` → safety stub | Prevents accidental attacks. |
| `quit` | `q`, `qu`, `qui` → safety stub | Prevents accidental logouts. |
| `shutdown` | `shutdow` → safety stub | Prevents accidental server shutdowns (Gods). |

#### Common Abbreviation Gotchas

Because earlier table entries (including socials and god commands) claim short prefixes first, a few everyday commands need extra letters:

| Command | Shortest Prefix | Earlier Command Claiming Shorter Prefixes |
| :--- | :--- | :--- |
| `flee` | `fle` | `f` → `force` (god command, appears unknown to mortals), `fl` → `flip` |
| `eat` | `eat` | `e`, `ea` → `east` |
| `put` | `put` | `p`, `pu` → `puke` |
| `sit` | `sit` | `s` → `south`, `si` → `sigh` |
| `wear` | `wea` | `w`, `we` → `west` (while `wi` → `wield`) |
| `grab` | `gra` | `g` → `get`, `gr` → `growl` |
| `group` | `grou` | `g` → `get`, `gr`, `gro` → `growl` |
| `drop` | `dro` | `d` → `down`, `dr` → `drink` |
| `save` | `sav` | `s` → `south`, `sa` → `say` |
| `score` | `sc` | `s` → `south` |
| `autoloot` / `autogold` / `autosplit` / `autoassist` | `autol` / `autog` / `autos` / `autoa` | `au` → `autoexit` |

### Command Execution Pipeline

When you submit a line, the server processes it in this exact order:

1. **Freeze check:** Frozen players cannot execute commands.
2. **Alias expansion:** For connected players, if the first word matches a personal alias, the alias expands (with any trailing arguments appended). Expanded lines do **not** trigger a second alias expansion.
3. **World programs:** Room, monster, and item programs in your vicinity hear the command first and may intercept it.
4. **Command lookup & AFK:** Any valid command clears your `AFK` status automatically (typing `afk` while away only brings you back).
5. **Permission & posture check:** The server checks level, immortal command group, paralysis, and minimum position. Paralyzed characters may only use commands permitted at `Stunned` or worse. Commands requiring a higher level or immortal group return the standard unknown-command reply.
6. **Special procedures:** Room, worn-item, carried-item, monster, and floor special procedures (banks, shops, inns, morgue, fountains, guildmasters) may handle the command.
7. **Stealth check:** If you are hidden (excluding chameleon camouflage), executing any command **except** the 47 quiet commands reveals you.

> **Quiet commands that keep you hidden:** `affects`, `aggressive`, `alias`, `allspells`, `attribute`, `autoexit`, `brief`, `channels`, `color`, `commands`, `compact`, `consider`, `credits`, `deafen`, `display`, `echo`, `equipment`, `exits`, `flags`, `gold`, `gtell`, `help`, `helptopics`, `hide`, `info`, `inventory`, `leeches`, `levels`, `look`, `motd`, `news`, `notell`, `page`, `save`, `score`, `spells`, `summon`, `tell`, `time`, `title`, `unalias`, `weather`, `who`, `whozone`, `wimpy`, `wizlist`, `world`.

---

## Targeting Syntax

### Filler Words

Commands that parse word-by-word ignore seven English filler words: `in`, `from`, `with`, `the`, `on`, `at`, `to`.

```text
get sword from the backpack   ≡   get sword backpack
put coin in bag               ≡   put coin bag
```

*(Commands that read the entire rest of the line—such as `kill`, `consider`, `follow`, `drop`, or `drink`—do not strip filler words.)*

### Keyword Matching & Exact Names

- Targets match when **every** word you type matches a distinct keyword on the target (separated by spaces, hyphens, or commas), in any order and case-insensitively.
- Append a trailing dot (`.`) to require the target to have the **exact** number of keywords you typed (e.g., `look sword.` avoids matching `long sword`).
- Use `self` or `me` to target yourself.

### Ordinals, Counts, and Bulk Selectors

| Syntax | Meaning | Example |
| :--- | :--- | :--- |
| `<name>` | First matching visible target | `get sword`, `kill guard` |
| `<N>.<name>` | `N`th matching target (1-indexed) | `get 2.sword`, `look 3.orc` |
| `all` | Every visible item in that location | `get all`, `drop all`, `wear all`, `remove all` |
| `all.<name>` | Every matching item (lowercase `all.` required) | `get all.coin corpse`, `drop all.bread`, `give all.potion bob` |
| `<N>*<name>` | Up to `N` matching items, **capped at 9** | `drop 3*bread`, `get 2*scroll bag`, `give 5*ration alice` |
| `<slot>,<slot>` | Comma-separated equipment slot numbers (`remove` only) | `remove 1,2`, `remove 16,17` |

**Container & Donation Rules:**
- `get all all` and `get <item> all` are rejected (you can only loot one container at a time).
- `put all <bag>` is not supported; use `put all.<item> <bag>` or `put <N>*<item> <bag>`.
- Inside the Midgaard donation room (`#2625`), `get all` / `get all.<item>` is blocked (`Now now, that would be greedy!`)—take one item at a time.

---

## Personal Aliases

Connected players can store up to **20** personal command aliases (`alias` / `unalias`). Aliases are saved with your character and cannot be used by monsters.

| Command | Effect |
| :--- | :--- |
| `alias` | List all defined aliases and your slot count (`N/20`). |
| `alias <word> <command>` | Create or overwrite an alias. `<word>` cannot start with `!`. |
| `unalias <word>` | Remove an existing alias. |

- Any arguments you type after `<word>` are appended after a space: with `alias k kill`, typing `k goblin` runs `kill goblin`.
- The total expanded line (alias + space + arguments) must be under **200 bytes**.
- **Watch for shadowing:** Personal aliases are checked *before* the command table. Defining `alias gc get all corpse` overrides the `gc` prefix for `gcomm` (you would then type `gco` for guild chat).

---

## Movement, Exploration, and Posture

See [World and Zones](World-and-Zones.md) for terrain movement costs and zone travel, and [Combat and Equipment](Combat-and-Equipment.md#positions-and-hit-point-thresholds) for how posture affects regeneration and combat vulnerability.

| Command | Shortest | Syntax | Min Position | Description |
| :--- | :--- | :--- | :--- | :--- |
| `north` / `east` / `south` / `west` / `up` / `down` | `n` / `e` / `s` / `w` / `u` / `d` | `<dir>` | Standing | Move one room in the given direction. |
| `run` | `run` | `run <dir>` | Standing | Sprint repeatedly in `<dir>` until blocked or movement drops to `<= 20`. Costs +1 extra movement per step; followers stay behind. |
| `enter` | `en` | `enter [keyword]` | Fighting | Pass through a named door/exit, or enter the first open indoor exit from outdoors. |
| `leave` | `le` | `leave` | Standing | Exit indoors via the first open outdoor exit. |
| `exits` | `ex` | `exits` | Resting | List obvious open exits and destination room names. |
| `look` | `l` | `look [room \| <dir> \| at <target> \| in <container>]` | Resting | Inspect the room (use `look room` to force full descriptions in `brief` mode), a direction, a character/item, or inside a container. |
| `examine` | `exa` | `examine <target>` | Sitting | Look closely at an item or person; automatically peeks inside containers and drink vessels. |
| `scan` | `sca` | `scan [dir]` | Standing | Spot visible characters up to 6 rooms away in one direction (1-pulse wait) or all directions (3-pulse wait). |
| `farlook` | `farl` | `farlook <name>` | Standing | Locate a specific named target in line of sight across adjacent rooms. |
| `search` | `sea` | `search [dir]` | Standing | Skill-based search for hidden exits or secrets. |
| `where` | `whe` | `where [name]` | Dead | List visible players in your current zone (mortals, lvl 1+). |
| `terrain` | `ter` | `terrain` | Resting | Show the sector/terrain type of your current room. |
| `open` / `close` | `op` / `cl` | `open\|close <door\|container> [dir]` | Sitting | Open or close a door (updates both sides) or container. |
| `lock` / `unlock` | `loc` / `un` | `lock\|unlock <door\|container> [dir]` | Sitting | Lock or unlock a closed door or container using the matching key. |
| `pick` | `pi` | `pick <door\|container> [dir]` | Standing | Attempt to pick a lock (Thief/lockpicking skill, lvl 1+). |
| `doorbash` | `doo` | `doorbash <dir>` | Standing | Smash open a closed door (lvl 1+). |
| `stand` | `st` | `stand` | Resting | Stand up (ends meditation if active; dismount first if riding). |
| `sit` | `sit` | `sit` | Resting | Sit down (slightly faster recovery than standing; required at casino tables). |
| `rest` | `r` | `rest` | Resting | Rest to boost HP, mana, and movement regeneration. |
| `sleep` | `sl` | `sleep` | Sleeping | Fall asleep for maximum natural recovery; blocks most actions until you `wake`. |
| `wake` | `wa` | `wake [target]` | Sleeping | Wake up into a sitting position, or wake another sleeping character in the room. |
| `mount` / `ride` | `mou` / `rid` | `mount\|ride <steed>` | Standing | Mount a standing `STEED` creature (subject to mount ego and `Ride` skill checks, lvl 1+). |
| `dismount` | `dism` | `dismount` | Mounted | Dismount from your steed onto your feet (lvl 1+). |
| `track` / `hunt` | `trac` / `hun` | `track\|hunt <target>` | Standing | Follow tracks or hunt a target across rooms (see [Spells and Skills](Spells-and-Skills.md)). |

---

## Character Status and Information

| Command | Shortest | Syntax | Min Position | Description |
| :--- | :--- | :--- | :--- | :--- |
| `score` | `sc` | `score` | Dead | Show level/classes, HP/Mana/Move, AC (`-100` to `20`), bare-handed dice, hitroll/damroll, XP needed, gold, posture, hunger/thirst, and wimpy status. |
| `attribute` | `att` | `attribute` | Dead | Detailed character sheet (lvl 1+). Progressively reveals alignment (`> 2`), max carry weight (`> 8`), saving throws (`> 14`), STR/INT/WIS/DEX/CON/CHA (`> 17`), and immunities/resistances/susceptibilities (`> 19`). |
| `affects` | `aff` | `affects` | Dead | Show active condition flags and affecting spells/skills. |
| `gold` | `gol` | `gold` | Sleeping | Display gold carried in hand and stored in the bank. |
| `inventory` | `i` | `inventory` | Dead | List all items currently carried. |
| `equipment` | `eq` | `equipment` | Sleeping | List all 19 numbered equipment slots (`[0]`–`[18]`) and what is worn in each. |
| `flags` | `fla` | `flags` | Dead | List your currently enabled player toggle flags. |
| `points` | `poi` | `points` | Dead | Check your current hero points (lvl 1+). |
| `levels` | `lev` | `levels [class]` | Dead | View level titles and experience thresholds. |
| `spells` / `songs` | `spe` / `son` | `spells` / `songs` | Sleeping | List spells or bardic songs you have learned (lvl 1+). |
| `allspells` / `allskills` | `allspe` / `allsk` | `allspells` / `allskills` | Dead | List all spells or skills in the game. |
| `leeches` | `lee` | `leeches` | Sleeping | Show ongoing mana drains from sustained spells/charms (lvl 1+). |
| `who` / `whozone` | `wh` / `whoz` | `who [-g] [name]` / `whozone` | Dead | List online players (`who -g` filters to your guild; `whozone` lists players in your zone). |
| `herolist` / `wizlist` | `her` / `wizl` | `herolist` / `wizlist` | Dead | Display the hall of heroes or the immortal roster. |
| `laston` | `las` | `laston <player>` | Dead | Check when a player was last online (lvl 1+). |
| `time` / `weather` | `ti` / `weat` | `time` / `weather` | Dead / Resting | Show in-game date/hour and current sky/weather conditions. |
| `world` | `wor` | `world` | Dead | Display server/world statistics. |
| `help` / `helptopics` | `h` / `helpt` | `help [topic]` / `helptopics` | Dead | Read in-game help files or list available topics (`helptopics` lvl 1+). |
| `commands` | `comm` | `commands` | Sleeping | Display the raw list of registered command verbs. |
| `zonehelp` | `zon` | `zonehelp [zone]` | Dead | Browse zone directory and level guides (lvl 1+). |
| `news` / `motd` / `info` / `credits` / `policy` / `twstory` | `new` / `mot` / `inf` / `cre` / `pol` / `tws` | `<command>` | Dead / Sleeping | Read server news, message of the day, info, credits, rules/policy, or Twilight lore. |
| `name` / `title` | `nam` / `tit` | `name [shown]` / `title <text>` | Dead | Customize your shown name (max 20 chars for mortals; use `~N` to place your real name) or your `who` title (max 79 chars, lvl 1+). |
| `calculate` | `cal` | `calculate <expr>` | Dead | Built-in arithmetic calculator. |

---

## Items, Equipment, and Economy

See [Combat and Equipment](Combat-and-Equipment.md#equipment-slots-and-restrictions) for full slot rules, weight caps, alignment zapping, and item durability.

| Command | Shortest | Syntax | Min Position | Description |
| :--- | :--- | :--- | :--- | :--- |
| `get` / `take` | `g` / `tak` | `get <item> [container]` | Resting | Pick up items from the floor or take them from an open container/corpse. |
| `drop` | `dro` | `drop <item \| N coins>` | Resting | Drop carried items or gold coins onto the floor (blocked by `NODROP` curses). |
| `put` | `put` | `put <item> <container>` | Resting | Place carried item(s) into an open container with enough capacity. |
| `give` | `giv` | `give <item \| N coins> <target>` | Resting | Hand items or gold to another character in the room. Items of level `>= 41` cannot be given to recipients more than 10 levels below the item's level. |
| `junk` | `j` | `junk <item>` | Resting | Permanently destroy a non-cursed carried item (lvl 1+). |
| `donate` | `don` | `donate <item>` | Standing | Send a carried item (cost `>= 1`, non-cursed) to the Midgaard donation room (`#2625`) weapon, armor, or misc chest. |
| `wear` | `wea` | `wear <item [part] \| all>` | Resting | Equip an item (optionally specifying a body part: `light`, `finger`, `neck`, `body`, `head`, `legs`, `feet`, `hands`, `arms`, `shield`, `about`, `waist`, `wrist`, `wield`, `hold`) or `wear all`. |
| `wield` | `wi` | `wield <weapon>` | Resting | Wield a weapon in slot `[16]`. |
| `hold` / `grab` | `ho` / `gra` | `hold\|grab <item>` | Resting | Equip a light (works even in darkness), held item, or off-hand weapon in slot `[17]` (`hold` lvl 1+). |
| `remove` | `rem` | `remove <item \| slots \| all>` | Resting | Unequip by item name, comma-separated slot numbers (e.g., `remove 5,6`), or `all`. Removing a bow also unloads its missile. |
| `notch` | `not` | `notch <missile>` | Resting | Load a matching missile into a wielded projectile weapon (slot `[18]`, 1-round wait). |
| `quickdraw` | `quic` | `quickdraw <weapon>` | Fighting | Swap your wielded weapon mid-combat via the `QuickDraw` skill (lvl 1+). |
| `compare` | `compar` | `compare <item1> [item2]` | Resting | Compare two carried armor pieces (by AC value) or weapons (by dice sum). |
| `appraise` | `app` | `appraise <item>` | Sitting | Estimate an item's properties and value (skill). |
| `eat` / `drink` / `sip` / `taste` | `eat` / `dr` / `sip` / `tas` | `<cmd> <item>` | Resting | Consume food or drink (`sip` and `taste` sample small amounts; `drink` also works at fountains). |
| `pour` / `fill` | `pou` / `fil` | `pour <from> <to\|out>` / `fill <container>` | Standing / Sitting | Transfer liquid between containers or refill at a fountain. |
| `quaff` / `recite` / `use` | `qua` / `rec` / `us` | `quaff <potion>` / `recite <scroll> [target]` / `use <wand\|staff> [target]` | Resting / Standing / Sitting | Activate magical potions, scrolls, wands, or staves (`use` lvl 1+). |
| `buy` / `sell` / `value` / `list` | `bu` / `sel` / `val` / `lis` | `<cmd> [item]` | Standing | Trade with shopkeepers—or `list` / `buy <yourname>` at the Midgaard Morgue (`#3031`) to reclaim your corpse. |
| `deposit` / `withdraw` / `balance` | `dep` / `wit` / `bal` | `deposit\|withdraw <amount>` / `balance` | Resting | Bank gold at a teller (lvl 1+; bank cap is `level × 1,800,000` gold; `PKILLER` outlaws are refused). |
| `auction` | `auc` | `auction [item [min] \| bid <gold> \| listen \| deaf \| help]` | Dead | Inspect the active global auction, offer an item, place a bid, or toggle auction announcements (lvl 1+). |
| `rent` / `offer` / `checkin` | `ren` / `off` / `checki` | `<cmd>` | Standing | Save and log out with your gear at an inn receptionist (`offer` quotes rent; `checkin` uses long-term storage; lvl 1+). |
| `check` / `post` / `receive` | `che` / `pos` / `rece` | `check` / `post <player> [item]` / `receive` | Standing | Check for, send, or collect in-game mail and item parcels at a postmaster. |
| `read` / `write` | `rea` / `wr` | `read <note\|msg#>` / `write <paper> <pen>` | Resting / Standing | Read notes/message boards or compose a note (max 1,000 bytes, end with `@`; `write` lvl 1+). |
| `restring` | `restr` | `restring ...` | Standing | Customize item descriptions at restring services. |
| `pull` | `pul` | `pull <lever/object>` | Standing | Interact with special room mechanisms (lvl 1+). |
| `bet` / `stay` / `peek` | `bet` / `sta` / `pee` | Casino commands | Sitting | Play table games in the casino (Note: `hit` also draws a card while seated at a casino table). |

---

## Combat, Tactics, and PvP

For complete mechanics, damage formulas, and duel laws, see [Combat and Equipment](Combat-and-Equipment.md). For class prerequisites and mana/movement costs of individual maneuvers, see [Spells and Skills](Spells-and-Skills.md).

| Command | Shortest | Syntax | Min Position | Description |
| :--- | :--- | :--- | :--- | :--- |
| `kill` / `hit` | `kill` / `hit` | `kill\|hit <target>` | Fighting / Sitting | Begin melee combat with a target (14-pulse command delay). Both work identically for mortals; gods with Lesser God+ trust instantly slay with `kill`. |
| `consider` | `con` | `consider <mob>` | Resting | Compare your level, current HP, and 10-blow average damage against a monster, and check if it has special powers. |
| `assist` | `ass` | `assist <ally>` | Fighting | Join combat against whoever `<ally>` is fighting (requires `< 6` attackers on the ally). |
| `flee` | `fle` | `flee` | Fighting | Panic-escape in a random open, non-death direction (lvl 1+; may fail or cost XP above level 3). |
| `retreat` | `retr` | `retreat <dir>` | Fighting | Skill-based controlled escape in a chosen direction with **no XP loss** (3-round wait on success). |
| `wimpy` | `wim` | `wimpy [hp]` | Dead | Auto-flee when HP drops to `<= hp`. `wimpy 0` uses default mode (`< 20%` max HP); bare `wimpy` or negative number toggles off/on. |
| `pkill` | `pk` | `pkill [on \| stat \| help]` | Sleeping | View your PvP score/status or permanently opt into Clan PvP (`pkill on`; requires clan membership). |
| `rescue` / `hrescue` | `resc` / `hre` | `rescue <ally>` / `hrescue` | Fighting | Pull attackers off an ally (`rescue`, lvl 1+) or heroically take the front of the whole battle (`hrescue`). |
| `taunt` / `divert` | `tau` / `div` | `taunt <ally>` / `divert <mob>` | Fighting | Pull a foe off an ally using mana (`taunt`, lvl 1+) or redirect your attacker onto another monster (`divert`, lvl 1+). |
| `guard` | `gua` | `guard [on\|off]` | Standing | Toggle protective guarding stance (lvl 1+). |
| `gattack` | `gat` | `gattack [target]` | Fighting | Ready yourself (`gattack`) or lead all readied groupmates in a synchronized ambush (`gattack <target>`). |
| `backstab` / `circle` | `ba` / `ci` | `backstab\|circle <target>` | Standing / Fighting | High-multiplier piercing opener (`backstab`, lvl 1+) or mid-fight flanking stab (`circle`). |
| `bash` / `trip` | `bas` / `tri` | `bash\|trip <target>` | Fighting | Knock a non-huge, unmounted opponent down and stun them (`bash` lvl 1+). |
| `kick` / `mkick` | `kic` / `mki` | `kick\|mkick <target>` | Fighting | Martial kick (`kick`, lvl 1+) or Monk charged kick (`mkick`). |
| `disarm` / `feint` | `di` / `fe` | `disarm\|feint <target>` | Fighting | Knock a foe's weapon free (`disarm`, lvl 1+) or reduce their attacks/apply wait (`feint`). |
| `gouge` / `spunch` | `gou` / `spu` | `gouge\|spunch <target>` | Fighting | Blind a foe with a piercing weapon (`gouge`, lvl 1+) or strike with your equipped shield (`spunch`, lvl 1+). |
| `stun` / `pinch` | `stu` / `pin` | `stun\|pinch <target>` | Fighting | Attempt to stun a foe (unarmed for `pinch`); failure provokes an immediate counter-hit. |
| `berserk` / `fury` | `ber` / `fur` | `berserk` / `fury <target>` | Fighting | Enter rage for `+level%` damage (`berserk`, lvl 1+; prevents fleeing) or double attacks at heavy movement cost (`fury`). |
| `flail` / `thrust` / `explode` | `flai` / `thu` / `exp` | Combat class maneuvers | Fighting | Area weapon whirl (`flail`, lvl 1+), piercing strike (`thrust`), or explosive attack (`explode`, lvl 1+). |
| `bind` / `contract` | `bi` / `cont` | `bind <target>` / `contract` | Fighting | Grapple an opponent (`bind`, type again to release) and crush a bound target (`contract`). |
| `fire` / `throw` | `fir` / `thr` | `fire <target> [dir]` / `throw <item> <target> [dir]` | Standing | Launch a notched missile across open rooms or hurl a throwable item into an adjacent room. |
| `cast` / `sing` | `cas` / `sin` | `cast '<spell>' [target]` / `sing '<song>' [target]` | Sitting / Resting | Cast spells or perform bardic songs (lvl 1+; see [Spells and Skills](Spells-and-Skills.md)). |

---

## Grouping and Followers

| Command | Shortest | Syntax | Min Position | Description |
| :--- | :--- | :--- | :--- | :--- |
| `follow` | `fol` | `follow <player \| self>` | Resting | Follow another player (max 50 followers per leader; 10 in room `#500`). `follow self` stops following. |
| `shadow` | `sha` | `shadow <player>` | Resting | Follow a player quietly without announcing it to the room or target. |
| `lose` | `los` | `lose <name \| all>` | Standing | Dismiss one follower or all followers. |
| `group` | `grou` | `group [follower]` | Resting | View your group's HP/Mana/Move roster, or (as group head) add/remove a follower (lvl 1+). |
| `gtell` | `gt` | `gtell <message>` | Resting | Speak privately to all members of your group. |
| `split` | `spl` | `split <coins>` | Resting | Divide `<coins>` evenly among all group members in your room (lvl 1+; automated by `autosplit`). |
| `order` | `ord` | `order <name \| followers> <command>` | Resting | Issue a command to charmed followers or pets (lvl 1+). |
| `report` | `rep` | `report [note]` | Resting | Announce your current/max HP, Mana, and Move to the room (with an optional appended note). |

---

## Communication and Channels

All channel commands toggle listening **off** when typed with no arguments, turn listening **back on** when you speak on them, and list listeners when given `who` (e.g., `rumor who`).

| Command | Shortest | Syntax | Min Position | Notes |
| :--- | :--- | :--- | :--- | :--- |
| `say` (`'`) | `sa` / `'` | `say <msg>` | Resting | Speak to everyone in your current room. |
| `rpsay` | `rps` | `rpsay <msg>` | Resting | Speak in-character `(IC)` to the current room. |
| `emote` (`:`) | `em` / `:` | `emote <action>` | Resting | Perform a custom room action prefixed by your name (lvl 1+). |
| `whisper` / `ask` | `whi` / `as` | `whisper\|ask <target> <msg>` | Resting | Speak privately to one character in the same room (others see that you spoke, not what you said). |
| `tell` / `reply` | `t` / `repl` | `tell <player> <msg>` / `reply <msg>` | Resting | Send a private message across the world, or reply to the last player who told you. |
| `channels` | `chan` | `channels` | Dead | View which communication channels you currently hear or block (lvl 1+). |
| `shout` | `sh` | `shout <msg>` | Resting | Global shout (lvl 2+, costs **10 mana**, blocked by silence/deafen). |
| `holler` | `hol` | `holler <msg>` | Resting | Zone-wide shout (lvl 1+, costs **10 mana**). |
| `rumor` / `rprumor` | `rum` / `rpr` | `rumor\|rprumor <msg>` | Resting | Global out-of-character or in-character `(IC)` rumor channel (lvl 1+). |
| `gcomm` | `gc` | `gcomm <msg>` | Resting | Guild/clan channel (see [Guilds and Clans](Guilds-and-Clans.md)). |
| `newbie` | `newb` | `newbie <msg>` | Resting | Global help channel for new and returning players (lvl 1+). |
| `trivia` | `tri` | `trivia <msg>` | Resting | Global trivia channel (lvl 1+). |
| `quest` | `que` | `quest <msg>` | Resting | Quest channel when gods enable quests (lvl 1+, **10 mana**). |
| `swear` | `swe` | `swear <msg>` | Resting | Unfiltered channel (lvl 1+, **10 mana**). |
| `brujah` | `bru` | `brujah <msg>` | Sleeping | Brujah mindlink channel (lvl 1+). |
| `deafen` | `dea` | `deafen` | Sleeping | Toggle deafness to noisy shouts/announcements (lvl 1+). |
| `afk` | `af` | `afk` | Sleeping | Mark yourself Away From Keyboard; clears automatically on your next command. |
| `echo` | `ec` | `echo` | Sleeping | Toggle whether your own `say`/`emote`/`whisper` messages echo back to you (lvl 1+). |
| `insult` / `highfive` / `tag` | `ins` / `hig` / `tag` | Social / minigame commands | Resting / Dead | Targeted insult, cross-mud high-five, or world Tag (`tag` lvl 1+; you cannot rent while `IT`). |
| Socials (195 verbs) | *varies* | `<social> [target]` | *varies* | Built-in emotes like `smile`, `bow`, `nod`, `laugh`, `dance`, `wave`, `hug`, `cheer`, `shrug`, `sigh`, `rofl`, etc. |

---

## Player Toggles and Display Settings

Run `flags` to see your active toggles. Each command below switches its flag on or off:

| Command | Shortest | Min Level | Effect When Enabled |
| :--- | :--- | :---: | :--- |
| `brief` | `br` | 0 | Suppress long room descriptions when walking (use `look room` to read them). |
| `compact` | `comp` | 0 | Remove blank separator lines between outputs. |
| `display` | `displ` | 0 | Always show HP, Mana, and Move in your prompt (instead of only when low). |
| `color` | `col` | 0 | Enable ANSI color output. |
| `more` | `mor` | 0 | Toggle continuous (unpaged) vs. paged long output. |
| `autoexit` | `au` | 0 | Automatically display visible exits beneath every room description. |
| `autoloot` | `autol` | 1 | Automatically loot all items from monsters you kill. |
| `autogold` | `autog` | 1 | Automatically loot gold coins from monsters you kill. |
| `autosplit` | `autos` | 1 | Automatically split looted gold with grouped teammates in the room. |
| `autoassist` | `autoa` | 1 | Automatically assist your group leader when they enter combat. |
| `aggressive` | `agg` | 0 | Strike aggressive monsters first upon encountering them. |
| `notell` | `note` | 0 | Block incoming private `tell` messages. |
| `summon` | `sum` | 0 | Block being summoned by other players' spells. |

Additional display/utility commands: `cls` (clear screen), `page` (set pagination length, lvl 1+), `noise` (toggle terminal bell).

---

## Character Progression, Session, and Feedback

| Command | Shortest | Syntax | Min Position | Description |
| :--- | :--- | :--- | :--- | :--- |
| `save` | `sav` | `save` | Sleeping | Save your character state (note: renting at an inn is still required to leave the game with equipment). |
| `quit` | `quit` | `quit` | Dead | Exit the game immediately (drops equipment unless you `rent` at an inn—see [Getting Started](Getting-Started.md)). |
| `gain` | `gai` | `gain` | Dead | Advance a level at your guildmaster once you have enough XP (lvl 1+). |
| `practice` / `practise` | `pr` | `practice [skill/spell]` | Resting | View your skill/spell proficiencies or train at a guildmaster (lvl 1+). |
| `guild` | `gui` | `guild ...` | Sitting | Manage guild/clan membership and commands (lvl 1+; see [Guilds and Clans](Guilds-and-Clans.md)). |
| `temple` | `tem` | `temple` | Resting | Return/temple utility command. |
| `vote` | `vo` | `vote ...` | Dead | Participate in active player elections/polls (lvl 1+). |
| `return` | `retu` | `return` | Standing | Return from a polymorphed/switched body to your own. |
| `vis` | `vis` | `vis` | Resting | Drop invisibility voluntarily (lvl 1+). |
| `bug` / `idea` / `typo` | `bug` / `id` / `ty` | `bug\|idea\|typo <text>` | Dead | Log a bug report, suggestion, or typo for the immortals. |

---

## Immortal and Builder Commands

Commands gated by immortal `wizset` groups (85 commands such as `goto`, `at`, `stat`, `load`, `purge`, `restore`, `transfer`, `edit`, `@set`, `wizhelp`, `wizset`, `shutdown`, and `pkill clan|arena|none|off|noloot`) as well as the 16 scripting commands (`mpstat`, `mpjunk`, `mpkill`, `mpload`, `mppurge`, `mpgoto`, `mpat`, `mptransfer`, `mpforce`, `mpsend`, `mpset`, `mptrack`, `mpotrack`, `mpquestup`, `opstat`, `rpstat`) are documented in the [Builder and Gods Manual](Builder-and-Gods-Manual.md).
