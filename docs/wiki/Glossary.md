# Thieves' World MUD Glossary (A–Z)

> **Wiki Navigation:** [Home](Home.md) · [Getting Started](Getting-Started.md) · [Web Client Manual](Web-Client-Manual.md) · [Command Reference](Command-Reference.md) · [Combat and Equipment](Combat-and-Equipment.md) · [Classes and Races](Classes-and-Races.md) · [Spells and Skills](Spells-and-Skills.md) · [Guilds and Clans](Guilds-and-Clans.md) · [World and Zones](World-and-Zones.md) · [Builder and Gods Manual](Builder-and-Gods-Manual.md)

An alphabetical reference to Thieves' World MUD terminology, classic Diku/SillyMUD jargon, game mechanics, and world lore. Every definition reflects the live game rules and help system.

**Jump to:** [A](#a) · [B](#b) · [C](#c) · [D](#d) · [E](#e) · [F](#f) · [G](#g) · [H](#h) · [I](#i) · [J](#j) · [K](#k) · [L](#l) · [M](#m) · [N](#n) · [O](#o) · [P](#p) · [Q](#q) · [R](#r) · [S](#s) · [T](#t) · [U](#u) · [V](#v) · [W](#w) · [X](#x) · [Y](#y) · [Z](#z)

---

## A

**AC (Armor Class)**
A numerical measure of how hard you are to hit in physical combat. **Lower is better**:
- `20`: A naked person.
- `0`: A well-armored adventurer (plate mail, shield, etc.).
- `-50`: An armored tank.
- `-100`: An impenetrable fortress.

Armor affects AC in two distinct ways:
- **AC-Apply**: Scales by body-slot multiplier (e.g., `3x` on body, `2x` on head, `1x` on arms, `0x` on wrists) and also contributes to how hard an item is to [scrap](#s).
- **AC-Affect (`ARMOR`)**: Modifies your AC directly regardless of wear slot (negative values improve AC; positive values worsen it).
See [Combat and Equipment](Combat-and-Equipment.md).

**Affect**
An active temporary buff, debuff, or status condition on a character—such as `SANCTUARY`, `BLIND`, `INVISIBLE`, `POISON`, `CURSE`, `FLYING`, `FIRESHIELD`, `HASTE`, `SLOW`, `WATER-BREATH`, or `TRUESIGHT`. Type `affects` to inspect what is currently active on your character. See [Spells and Skills](Spells-and-Skills.md).

**AFK (Away From Keyboard)**
A player flag (`AFK`) toggled to signal you are temporarily away. Characters who remain idle for several in-game hours are automatically marked away and moved to the [Void](#v) to protect them from wandering monsters.

**Alignment**
A numeric moral scale ranging from evil (negative) through neutral (`-350` to `+350`) to good (positive), shown in `score`. Equipment flags such as `ANTI-GOOD`, `ANTI-EVIL`, and `ANTI-NEUTRAL` prevent characters of the wrong alignment from wearing or wielding certain items (they will zap you and drop to the floor). Killing evil or good mobs shifts your alignment accordingly.

**Area Effect (Area FX)**
A spell or attack (such as *Acid Rain* or *Earthquake*) that strikes multiple targets in the room simultaneously. Depending on server policy (controlled by gods via `@set areafx`), area effects can be either safe for ungrouped players or deadly to anyone not grouped with the caster.

**Arena**
A room flagged `ARENA` (such as *The Battle Cage*, zone `#1360`), or a global server mode enabled by gods (`pkill arena`), where player-versus-player combat is permitted under controlled rules without normal player-killing penalties.

**Attributes (Stats)**
A character's six core statistics: **Strength (`STR`)**, **Intelligence (`INT`)**, **Wisdom (`WIS`)**, **Dexterity (`DEX`)**, **Constitution (`CON`)**, and **Charisma (`CHR`)**. They govern melee damage, carrying capacity, spell learning, practice gains, dodge/AC, hit points, and NPC interactions. See [Classes and Races](Classes-and-Races.md).

---

## B

**Bash**
A warrior (level 2) and knight (level 3) combat skill (`bash <victim>`, costs 10 move) that requires a **shield**. A successful bash knocks the target flat on their back, interrupting spellcasting and preventing special skills until they `stand`. See [Combat and Equipment](Combat-and-Equipment.md) and [Spells and Skills](Spells-and-Skills.md).

**Board**
An in-game bulletin board (item type `BOARD`) placed in hubs like Sanctuary, guildhalls, and immortal areas where players read and post persistent notices, trade offers, clan announcements, and policy updates.

**Builder**
An immortal staff member (typically holding the `builder`, `senior_builder`, or `head_builder` office and the `redit` command group) who constructs rooms, writes zone files, and authors scripts. See [Builder and Gods Manual](Builder-and-Gods-Manual.md).

---

## C

**Calendar**
Thieves' World's in-game clock: **75 real seconds = 1 game hour**, **24 hours = 1 day**, **30 days = 1 month**, **12 months = 1 year**, with a 7-day week (`Ilsday` through `Shiprisday`) and a 28-day lunar cycle. Check the current time with `time`. See [World and Zones](World-and-Zones.md#time-calendar-and-weather).

**Channel**
A global or scoped chat stream toggled via `channels`. Built-in channels include `shout`, `rumor`, `rprumor`, `holler` (zone-wide), `newbie`, `swear`, `trivia`, `quest`, `gcomm` (guild/clan), `auction`, `vote`, and immortal-only channels (`think` / `;`, `imp`, `log`). See [Command Reference](Command-Reference.md).

**Checkin**
An inn command (`checkin`) used at a reception desk to store your carried and worn equipment and log out. Unlike standard `rent`, `checkin` charges a higher upfront fee in exchange for waiving daily rent charges and extending protection against idle player purges. See also [Inn / Rent](#i).

**Clan**
A player-run organization (such as *Clan Nemesis*, *Clan Phoenix*, or *Clan of the Hawk*) with its own headquarters, chat channel (`gcomm`), roster, and optional clan PK participation. See [Guilds and Clans](Guilds-and-Clans.md).

**Consider**
A command (`consider <mob>`) that estimates how dangerous a monster is relative to your level and combat strength before you attack it.

**Corpse**
The remains left behind when a player or monster dies. A player's corpse holds all their equipped and carried gear until looted by its owner or reclaimed at **The Old Morgue** (room `#3031` in Sanctuary), where the Morgue Keeper can list (`list`) and sell (`buy`) your corpse back for a tenth of its morgue rent value plus 1 gold. Thieves' World is strictly **NO PLOOTING**—looting another player's corpse is forbidden by game policy.

**Credits**
The `credits` command displays the historical contributors and lineage of Thieves' World MUD: derived from **DikuMUD (Gamma 0.0)**, **CircleMUD 2.0**, and **SillyMUD**, set in the *Thieves' World* shared-universe fantasy setting created by Robert Asprin and Lynn Abbey (used by permission of trademark holder Lynn Abbey).

**Curse**
A cleric spell (level 14, `cast 'curse' <victim>`) that lowers the target's saving throws proportionally to the caster's level, or an item condition (`NODROP` / cursed) that prevents an item from being dropped or removed until cleansed with `remove curse`.

---

## D

**Damroll (`todam`)**
A bonus added directly to melee weapon damage on every successful physical hit. Often paired with [Hitroll](#h) (`HIT-N-DAM`) on high-end combat equipment. See [Combat and Equipment](Combat-and-Equipment.md).

**Death Trap (DT)**
A room flagged `DEATH`. Entering a death trap kills mortal characters instantly—always scout unfamiliar exits and watch for subtle warning cues in room descriptions. Gods can list all death traps with `show rooms death`.

**Disaster**
A rare world-wide weather catastrophe that can strike at specific hours of the day (or when triggered by an immortal with `@set disaster`): **Dark Cloud** (1 am, drains mana), **Volcano** (2 am, lava damage), **Earthquake** (11 am, debris damage), **Lightning Storm** (11 pm, HP/mana/move damage), and **Tornado** (midnight, drains movement and scatters outdoors players). Characters level 15 and below are divinely spared. See [World and Zones](World-and-Zones.md#world-disasters-and-pirate-raids).

**Duel / PK (Player Killing)**
Combat between two player characters. By server policy, **Thieves' World is a NO PKILLING and NO PLOOTING MUD** by default. Consensual PvP is only allowed when a god enables `pkill clan` (for clan members who voluntarily turn on their `pkill` flag) or `pkill arena`, or inside rooms flagged `ARENA`.

---

## E

**EQ (Equipment)**
All wearable, wieldable, or holdable gear—weapons, armor, shields, lights, rings, cloaks, and magical trinkets. Use `equipment` (`eq`) to see worn items and `inventory` (`inv`) to see carried items. Note that `save` preserves your character state and up to your first 50 items; hoarding EQ is prohibited by policy. See [Combat and Equipment](Combat-and-Equipment.md).

**Exp / XP (Experience Points)**
Points awarded for slaying monsters (and occasionally quests or fountain alms for low levels) that advance your character toward the next [level](#l). Reaching each new level is calibrated around defeating roughly 20 monsters of equivalent level. When grouped, XP is shared among group members present in the room at the killing blow.

---

## F

**Flee**
The combat escape command (`flee`). While fighting and standing, `flee` attempts to bolt through a random open exit at the cost of a small XP penalty. Set your automatic flee threshold with `wimpy <hp>`. See [Combat and Equipment](Combat-and-Equipment.md).

**Flag**
A bitfield property attached to rooms (`DARK`, `PEACEFUL`, `NO_MAGIC`, `NO_RECALL`, etc.), items (`GLOW`, `MAGIC`, `NODROP`, `RARE`, `TWO-HANDED`, etc.), mobiles (`SENTINEL`, `AGGRESSIVE`, `SCAVENGER`, etc.), or players (`BRIEF`, `AUTOLOOT`, `PKILLER`, etc.). See [Builder and Gods Manual](Builder-and-Gods-Manual.md#room-flags-and-door-flags).

---

## G

**Gain**
The command (`gain`) used at a [Guildmaster](#g) once you have accumulated enough XP to advance to the next level in your class.

**GMCP (Generic Mud Communication Protocol)**
Telnet option `201` (`IAC WILL GMCP`), an out-of-band JSON protocol supported natively by Thieves' World MUD to power live maps, vitals bars, appearance panels, and the browser client. The server pushes four structured panels—`Name`, `Room` (`Room.Info` with room vnum, zone, terrain, sky/weather, and exits), `Vitals`, and `Appearance`—and responds to `Core.Supports.Set` / `Core.Supports.Add`. See [Web Client Manual](Web-Client-Manual.md).

**God / Immortal**
An administrative or building staff character whose [trust](#t) level is `1` through `10` (above the mortal cap of level 125). Immortals hold formal offices (such as `newbie_helper`, `questor`, `builder`, `coder`, `head_builder`, `assistant_manager`, and `project_manager`) and modular command groups assigned via `wizset`. See [Builder and Gods Manual](Builder-and-Gods-Manual.md).

**Group**
A party of players who adventure together and share XP and group spells (like *Group Heal*, *Group Fly*, and *Group Recall*). To form a group, members `follow <leader>` and the leader runs `group <member>` (including `group <self>`). Group members communicate anywhere in the world with `gtell` (`gt`) or `tell group <msg>`.

**Guild / Guildmaster (GM)**
A class-specific training hall—guarded against outsiders—where players `gain` levels and `practice` spells and skills under a Guildmaster. Low-level guildmasters reside in Sanctuary and the [Newbie Academy](#n); higher-level characters must seek out advanced guildmasters across the world. (The term *guild* is also used colloquially alongside [Clan](#c) for player organizations.) See [Guilds and Clans](Guilds-and-Clans.md).

---

## H

**Hitroll (`tohit`)**
A bonus to your chance of landing physical attacks against an opponent's [AC](#a). Higher hitroll means fewer misses against high-level or heavily armored enemies. See [Combat and Equipment](Combat-and-Equipment.md).

**HP / Mana / Move**
A character's three primary resource pools, regenerated each game hour (every 75 real seconds) and faster while resting or sleeping:
- **HP (Hit Points)**: Health. Dropping below 0 incapacitates or mortally wounds you; reaching `-11` (or lethal damage) kills you.
- **Mana**: Magical energy spent to `cast` spells or maintain ongoing ward/shield spells.
- **Move (Movement Points)**: Stamina spent walking between rooms (cost varies by [sector](#s) type) and using physical skills like `bash`.

---

## I

**Idle**
Having entered no commands for an extended period. After enough idle game hours, non-god players are moved into the [Void](#v) (room `#0`) so monsters cannot attack them; reconnecting returns them to their previous room.

**Immortal**
See [God / Immortal](#g).

**Inn / Rent**
Safe lodging (such as **The Tower Inn and Reception** in Sanctuary, rooms `#3006–#3008`, or **The Dancing Daemon Inn** in New Thalos, room `#3600`) where players store their equipment safely when logging off. Type `offer` to ask the receptionist the daily storage rate, `rent` to pay daily rent and quit, or `checkin` to pay a flat fee with no ongoing daily rent.

---

## J

**Judge**
An immortal moderation command (`judge <player> [killer|nokiller|loser|noloser|thief|nothief|innocent]`) used to inspect or assign criminal/outlaw flags (`PKILLER`, `THIEF`, `LOSER`) on player characters. See [Builder and Gods Manual](Builder-and-Gods-Manual.md).

---

## K

**Key**
An item of type `KEY` whose [VNUM](#v) matches the key field on a locked door or container, allowing players to `unlock` and `lock` that exit or chest.

---

## L

**Level**
A character's progression rank in each of their classes. Thieves' World has **125 mortal levels** (`MAX_MORT = 125`). Higher levels unlock new spells, skills, guildmasters, equipment, and dangerous zones. Use `levels` to view class level requirements. See [Classes and Races](Classes-and-Races.md).

**Lifespan**
A zone's timer (in game hours) governing how often it waits before triggering a [repop/reset](#r) or being [swapped](#s) to sleep. Visible to immortals via `show zones`.

**Limbo**
System room `#1`, adjacent in numbering to the [Void](#v) (`#0`), Hell (`#2`), and Storage (`#3–#4`), inside Zone 0 (*System Area*).

**Linkless (Link-dead)**
A character whose player's network connection dropped (or was closed by timeout after 120 stuck pulses / 30 seconds) without quitting or renting cleanly. The character remains in the game world until they reconnect or idle into the [Void](#v). Linkless players do not block empty-zone resets.

---

## M

**Mana**
See [HP / Mana / Move](#h).

**Mob (Mobile)**
Any non-player character (NPC) in the world—ranging from friendly Sanctuary shopkeepers, guildmasters, and town criers to patrolling cityguards, dragons, and abyssal bosses. Thieves' World ships with **3,148** distinct mobile templates.

**Mobprog (Program / Script)**
An event-driven script attached to a **mob** (`mobprog`), **object** (`objprog`), **room** (`roomprog`), or **zone** (`zoneprog`) that makes the world react dynamically to players entering, speaking, giving items, fighting, wearing gear, or typing custom commands. Thieves' World supports both the newer C-like scripting language (`lib/progs/`) and legacy Diku/Merc-style mobprogs (`lib/mobprogs/`). See [Builder and Gods Manual](Builder-and-Gods-Manual.md#scripting-mobprogs-objprogs-roomprogs-and-zoneprogs).

**Morgue**
**The Old Morgue** in Sanctuary (room `#3031`), where players can `list` and `buy` back their own [corpse](#c) (along with all items inside it) if they died somewhere dangerous and cannot recover it manually.

**Move (Movement Points)**
See [HP / Mana / Move](#h).

**Multiplaying**
Playing more than one character simultaneously. Thieves' World policy permits multiplaying up to a **maximum of two characters online at a time**.

---

## N

**Newbie Academy (Sanctuary Academy)**
Zone `#250` (rooms `#1750–#1883`), located above Market Square in Sanctuary. Built for levels `1–10`, it teaches combat basics (`consider`, `loot`, `flee`), shopping, communication, and houses starter guildmasters for Mage, Warrior, Cleric, Thief, Psionist, Druid, and Ranger. Once a player exceeds level 10 and exits downward, their home automatically updates to Sanctuary's **Portal of Creation** (`#3001`). See [Getting Started](Getting-Started.md).

**Nohassle**
An immortal toggle (`nohassle`) that prevents aggressive monsters from attacking the god.

---

## O

**Obj (Object)**
Any item template or live item instance in the game—weapons, armor, containers, food, lights, scrolls, potions, keys, boats, spellbooks, or bulletin boards. Thieves' World contains **2,965** object templates across 26 item types.

**Objprog**
A script attached to a specific object VNUM (loaded from `lib/progs/objprog.ini`) that fires on triggers such as `wear_prog`, `remove_prog`, `get_prog`, `drop_prog`, `fight_prog`, or `rand_prog`.

---

## P

**Page**
A player-to-immortal messaging command (`page any <message>` or `page <god> <message>`) used to request assistance from staff even when a god is busy or temporarily away. Immortals manage pages with `page list`, `page answer`, and `page all`.

**Pirate Raid**
A recurring dynamic world event at Sanctuary's **End of Pier** (room `#3144`). Around 4 am in-game (randomly, or triggered by a god with `@set pirate 1|2|3`), an Easy, Medium, or Hard pirate ship docks east of the pier (rooms `#525–#530`), releasing raiding pirates while the Town Crier, Mayor, and Bank Teller shout for Sanctuary's defenders until the ship departs at 9 pm. See [World and Zones](World-and-Zones.md#world-disasters-and-pirate-raids).

**PK / Pkill (Player Killing)**
See [Duel / PK](#d).

**Practice**
Using accumulated practice sessions at a [Guildmaster](#g) (`practice <skill/spell>`) to raise your proficiency percentage in spells and skills. Away from a guildmaster, typing `practice <class>` lists that class's skill/spell tree. See [Spells and Skills](Spells-and-Skills.md).

**Pulse**
The fundamental heartbeat of the game loop: **4 pulses per real second** (250 ms each). Key periodic intervals include:
- **10 pulses (2.5 s)**: Monster activity, random item/room programs.
- **11 pulses (2.75 s)**: Drained-life tick.
- **12 pulses (3.0 s)**: One combat round (`PULSE_VIOLENCE`).
- **25 pulses (6.25 s)**: Outdoor storm lightning checks.
- **80 pulses (20 s)**: Auction and vote updates.
- **300 pulses (75 s)**: One full in-game hour (calendar advance, HP/Mana/Move regeneration, zone aging).

**Pure Class**
A single-class character (as opposed to a multi-class character). Certain spells (such as *Group Heal*) and equipment flagged `PURE-CLASS` are exclusive to pure-class characters, and several offensive spells deal upgraded dice when cast by a pure class. See [Classes and Races](Classes-and-Races.md).

---

## Q

**Quest**
Either a built-in scripted adventure/puzzle within a zone (such as *Dojo Quest*, *The Realm Quest*, *Final Fantasy Quest / Narshe*, or *Githezai Castle*) or a live staff-run event announced on the `quest` channel (`qcontrol`) and hosted in areas like the *Questing Area* (rooms `#49900–#49999`).

---

## R

**Ranke (Ranken Empire)**
The great empire and main continent in *Thieves' World* lore, whose notorious southern frontier port city is **Sanctuary**. Other continents and major landmasses in the MUD include **Sherranpip** (reached by ship from Sanctuary's pier), **Frigidonia** (frozen northern lands of Snowmist and Frost Giants), and **Graecia** (across the Greek Ocean). See [World and Zones](World-and-Zones.md).

**Recall**
Returning instantaneously to your home sanctuary/temple (typically via the *Word of Recall* spell, a recall scroll, or *Group Recall*). Rooms flagged `NO_RECALL` block recalling out.

**Reincarnate (Remort)**
An immortal-assisted rebirth (`reincarnate`) that resets a high-level character into a new life/class progression.

**Rent**
See [Inn / Rent](#i).

**Repop / Reset**
The periodic restoration of a [zone](#z) when its age exceeds its [lifespan](#l): killed mobs respawn up to their world limits, items reappear in rooms/containers/inventories, and doors close or lock according to the zone's reset script (`M`, `C`, `O`, `P`, `G`, `E`, `D`, `X`, `R`, `L`, `H`, `F`). Reset modes are `0` (never), `1` (reset only if empty of active players), and `2` (always reset).

**Room Flag**
A bitfield property of a room that changes gameplay rules inside it—such as `DARK` (requires light), `DEATH` (instant death), `PEACEFUL` (no combat), `NO_MAGIC`, `NO_MOB`, `NO_RECALL`, `NO_SNEAK`, `NOSTEAL`, `SILENCE`, `TEMPLE`, `TUNNEL` (limited capacity), `INDOORS`, or `ARENA`. See [Builder and Gods Manual](Builder-and-Gods-Manual.md#room-flags-and-door-flags).

**Roomprog**
A script attached to a specific room VNUM (loaded from `lib/progs/roomprog.ini`) that intercepts commands (`command_prog`), greetings, or random ticks inside that room.

---

## S

**Sanctuary**
Has **two** major meanings in Thieves' World MUD:
1. **The City of Sanctuary**: The iconic central hub city of the game and the *Thieves' World* books—home to Fountain Square (`#3005`), Portal of Creation (`#3001`), Old Market Square (`#3014`), The Tower Inn (`#3008`), The Old Morgue (`#3031`), the Vulgar Unicorn Tavern (`#3150`), the Pier (`#3142–#3144`), the Zoo (`#3057–#3086`), and the lower guildhalls. See [World and Zones](World-and-Zones.md#sanctuary-the-hub-city).
2. **The Sanctuary Spell (`SANCTUARY`)**: A powerful defensive affect that halves incoming damage, represented by a bright white aura around the recipient. See [Spells and Skills](Spells-and-Skills.md).

**Save**
The command (`save`) that writes your character's current stats, experience, gold, and up to your first 50 items to disk. Characters are also automatically saved during scheduled reboots and when renting at an inn.

**Saving Throw**
A resistance check (`SAVING_PARA`, `SAVING_ROD`, `SAVING_PETRI`, `SAVING_BREATH`, `SAVING_SPELL`) that determines whether you avoid or halve the effect of hostile spells, dragon breath, or curses.

**Scrap**
Permanent destruction of an item during combat—especially from acid spells (*Acid Blast*, *Acid Rain*, *Acidshield*), fire, or brittle gear (`BRITTLE`). Higher [AC-Apply](#a) and the `HARDENED` flag help protect equipment from scrapping.

**Sector (Terrain)**
The terrain classification (`0`–`11`) of a room that controls movement point cost, spell eligibility (e.g., *Call Lightning*, *Water Breath*, *Fly*), and map display:
`Inside (0, 1 mv)`, `City (1, 2 mv)`, `Field (2, 2 mv)`, `Forest (3, 3 mv)`, `Hills (4, 4 mv)`, `Mountains (5, 6 mv)`, `Water Swim (6, 8 mv)`, `Water NoSwim / River (7, 10 mv)`, `Air (8, 2 mv)`, `Underwater (9, 20 mv)`, `Desert (10, 4 mv)`, `Sky (11, 2 mv)`. See [World and Zones](World-and-Zones.md#sectors-and-terrain-movement).

**Shapeshift (Shifter)**
Both the **Shifter** player class (`Shifter`) and the ability to transform into alternate creature forms (polymorph/shape). In another shape, your body changes while your player identity stays linked; typing `return` (or being forced to return on reboot) restores your original form. See [Classes and Races](Classes-and-Races.md).

**Skill**
A non-magical learned ability—such as `bash`, `backstab`, `kick`, `sneak`, `hide`, `track`, `pick`, `steal`, `circle`, `blind fighting`, or `archery`—trained with `practice` at a guildmaster. See [Spells and Skills](Spells-and-Skills.md).

**Snoop**
An immortal moderation command (`snoop <player>`) that mirrors everything a connected player types and sees (prefixed with `% `) to the snooping god. Requires the `snoop` group and sufficient trust; snooping yourself stops snooping. Trust-10 implementors are notified if snooped. See [Builder and Gods Manual](Builder-and-Gods-Manual.md).

**Social (Action / Feeling)**
An emote command with no combat effect (such as `bow`, `laugh`, `shrug`, `nod`, `dance`, `bonk`, `rofl`, `violin`) loaded from `lib/actions`. Type `socials` or `help actions` for the full list.

**Spell**
A magical effect invoked with `cast '<spell>' [target]` using [Mana](#h) (or from scrolls, potions, wands, staves, and spellbooks). See [Spells and Skills](Spells-and-Skills.md).

**Stats**
See [Attributes](#a). (Also an immortal command `stats` that reports server/world statistics.)

**Swap / Swapped Zone**
A memory/activity optimization where zones configured as swappable (`reset_mode < 4` in `tinyworld.zon`) are "swept" to sleep when empty of mortal players—clearing out their spawned mobs and floor items—and automatically wake and repopulate the instant a mortal enters or looks in.

---

## T

**Tank**
The front-line group member (typically a high-HP, low-[AC](#a) Warrior, Knight, or Monk) who absorbs a monster's melee attacks while spellcasters and thieves deal damage or heal from safety.

**Tell**
A private one-to-one message (`tell <player> <message>`) heard only by the recipient anywhere in the world (unless they have `notell` set). Use `gtell` (`gt`) for private [group](#g) chat.

**Tick**
In player usage, **one in-game hour** (75 real seconds / 300 [pulses](#p)), when HP/Mana/Move regenerate, spell durations count down by 1 hour, weather updates, and the game clock advances. Internally, the server also uses *Tick* to count individual 250 ms pulses since startup.

**Title**
The custom tagline displayed after your name in `who` and room descriptions, changeable by players with `title` or by immortals with `string char <name> title`.

**Trust**
An immortal's numeric authority tier from `1` (`GRUNT`) through `9` (`IMPLEMENTOR`) up to `10` (`MOST_TRUST`, Project/Assistant Manager). Trust determines hierarchy checks (who can `snoop`, `transfer`, `purge`, `freeze`, or `wizset` whom), independently of level. Mortal characters have trust `0`. See [Builder and Gods Manual](Builder-and-Gods-Manual.md#immortal-hierarchy-trust-offices-and-command-groups).

---

## U

**Unlock / Lock**
Commands to toggle locked doors and containers when holding the matching [key](#k) (or when a Thief uses `pick` on non-`PICKPROOF` locks).

---

## V

**VNUM (Virtual Number)**
The unique numeric ID assigned to every room (`0`–`49999`), mobile template, and object template in the world files (`lib/tinyworld.wld`, `.mob`, `.obj`). For example, room `#3005` is *Fountain Square* in Sanctuary, and room `#3150` is the *Vulgar Unicorn Tavern*. Builders use VNUMs with `goto`, `load`, `edit`, `rsave`, and `instazone`.

**Void**
System room `#0` (*Void*), where idle players are safely shelved until they type a command or reconnect, and where displaced characters or items are sent if a room is purged (`purge room`).

**Vulgar Unicorn**
Sanctuary's infamous dockside tavern (Zone `#490`, rooms `#3150–#3157`, including *One Thumb's Office* and *A Secret Stairway*), lifted directly from the *Thieves' World* anthology series.

---

## W

**Weather**
A barometric simulation (`pressure` 960–1040, `change` -8 to +12) driving four sky states—`Cloudless`, `Cloudy`, `Raining` (or `Snowing` in winter months), and `Lightning` (or `Blizzard` in winter). Outdoor storms can call down natural lightning strikes every 25 pulses, and spells like *Call Lightning* or *Control Weather* interact with it. Check conditions with `weather`. See [World and Zones](World-and-Zones.md#time-calendar-and-weather).

**Who / Whozone**
Commands for seeing online players: `who` lists visible connected players across the MUD; `whozone` lists players currently in your same zone (and their room VNUMs for immortals).

**Wimpy**
An auto-flee safety threshold (`wimpy <hp>`). When your HP drops below your wimpy setting during combat, your character automatically attempts to `flee`.

**Wiznet / God Logs**
Real-time server log broadcasts delivered to immortals on the `log` channel, filtered per-god via `setlog` across six subjects: `mprog`, `player`, `immort`, `error`, `quilan`, and `connect`. See [Builder and Gods Manual](Builder-and-Gods-Manual.md#logging-channels-and-player-pages).

---

## X

**XP**
See [Exp / XP](#e).

---

## Y

**Yggdrasil**
The ancient World Tree (Zone `#2080`, rooms `#32082–#32323`, levels 40–50) located in the forests west of Sanctuary, famed as a nexus connecting distant planes and realms.

---

## Z

**Zone**
A contiguous range of room VNUMs sharing a name, [lifespan](#l), reset mode, and reset table in `lib/tinyworld.zon`. Thieves' World contains **150 zones** spanning **11,323 rooms**.

**Zonehelp**
The in-game world atlas command (`zonehelp`), backed by `lib/tinyworld.hlp`:
- `zonehelp` — terse list of all documented areas.
- `zonehelp L<level>` — areas appropriate for `<level>` (e.g., `zonehelp L30`).
- `zonehelp <number|name>` — detailed lore, recommended levels, and travel directions (e.g., `zonehelp xanth`).

See [World and Zones](World-and-Zones.md) for the complete atlas.
