# Thieves' World MUD Wiki

Welcome to the player and staff manual for **Thieves' World MUD**, a classic fantasy multiplayer text game (MUD) set in the city of **Sanctuary** and across the realms of the Rankan Empire and beyond.

Derived from the classic DikuMUD / SillyMUD / CircleMUD lineage and inspired by the *Thieves' World* shared-world fantasy anthology created by Robert Asprin and Lynn Abbey, this revival preserves the original game world while bringing it up to date with:

- A verified standalone **Rust game server** alongside the reproducible patched **C++ reference server**
- The **`tw` launcher** for building, supervising, backing up, and connecting to a local or hosted realm
- A modern **browser client (`tw web`)** with full ANSI colors, live vitals, an interactive auto-mapping atlas with four map styles, a 3D miniature room and character viewer, click-to-walk navigation, and seamless same-tab reload recovery

---

## Where to Start

- **Brand new to Thieves' World?** Begin with [Getting Started](Getting-Started.md) to connect, create your first character, equip your starter gear, and survive your first minutes in Sanctuary.
- **Playing in a web browser?** Read the [Web Client Manual](Web-Client-Manual.md) for the interactive map, `Plain`/`Illustrated`/`Relief`/`Tabletop` styles, 3D room and character sheet, click-to-walk, animation controls, and reload recovery.
- **Looking up a specific command or mechanic?** Jump directly to the topic guides in the directory below.
- **Hosting a server or stepping into an Immortal role?** See [Getting Started](Getting-Started.md#running-a-local-server) and the [Builder and Gods Manual](Builder-and-Gods-Manual.md).

---

## Wiki Directory

### Player Essentials

| Page | What You Will Find |
|---|---|
| [Getting Started](Getting-Started.md) | Connecting via browser, `tw connect`, or telnet; running a local server; character creation; first steps in Sanctuary; saving, quitting, and renting at inns. |
| [Web Client Manual](Web-Client-Manual.md) | Complete guide to `tw web`: layout, vitals, auto-mapper, four map styles, terrain and weather, auto-walking, 3D room diorama, 3D character sheet, animation toggles, and SSE reload recovery. |
| [Command Reference](Command-Reference.md) | Organized reference of movement, object, communication, information, utility, and character commands, plus aliases and channel usage. |

### Characters, Magic, and Combat

| Page | What You Will Find |
|---|---|
| [Classes and Races](Classes-and-Races.md) | All 26 playable races, 11 classes, multiclassing rules (up to 3 classes), attribute prerequisites, racial modifiers, and alignment restrictions. |
| [Spells and Skills](Spells-and-Skills.md) | Practicing and gaining levels at guildmasters, casting spells, mana and skill progression, and key utility and combat abilities. |
| [Combat and Equipment](Combat-and-Equipment.md) | Fighting, `consider`, `wimpy` and `flee`, groups, the 19 numbered equipment slots (`[0]`–`[18]`), limited gear, condition/repair, death, and morgue corpse recovery. |
| [Guilds and Clans](Guilds-and-Clans.md) | Guildmasters, leveling up (`gain`), training (`practice`), player clans, clan channels, and clan banks. |

### World and Reference

| Page | What You Will Find |
|---|---|
| [World and Zones](World-and-Zones.md) | Sanctuary, starting cities (`Shire`, `Mordilnia`, `New Thalos`, `The Gypsy Village`), inns, banks, shops, transport such as the Sanctuary Coach, terrain types, and exploration zones. |
| [Glossary](Glossary.md) | Plain-language definitions of MUD terminology, game stats, abbreviations, and Thieves' World-specific terms. |

### Staff and Administration

| Page | What You Will Find |
|---|---|
| [Builder and Gods Manual](Builder-and-Gods-Manual.md) | Becoming a god (`tw make-god`), immortal commands (`wizhelp`, `wizset`, `chpwd`, `shutdown`), player authorization, world building, and server administration. |

---

## Thieves' World at a Glance

- **26 playable races** and **11 classes** (`Mage`, `Cleric`, `Warrior`, `Thief`, `Paladin`, `Druid`, `Psionist`, `Ranger`, `Shifter`, `Monk`, and `Bard`), with multiclassing up to 3 classes depending on race and ability rolls.
- **125 mortal levels**, gained by earning experience and visiting your guildmaster to `gain` and `practice`.
- **19 numbered equipment slots** (`[0]` Light through `[18]` Loaded), shops, banks (up to 2,000,000 coins carried on hand), inns, and a Sanctuary Morgue that can retrieve your corpse.
- **Built-in in-game help**: type `help`, `help <keyword>`, `helptopics`, or `commands` at any time, or ask on the `newbie` channel (`newbie <your question>`).
- **Flexible play**: play in any modern browser via `tw web` (port `6002` by default) or connect with `tw connect` or any telnet/MUD client on port `6000` (with the `who` service on port `6001` and GMCP support enabled).

---

## Realm Rules and Etiquette

Thieves' World has long operated as a cooperative, community-focused realm. The in-game policy establishes a few core expectations:

1. **No Player Killing (PKill) or Player Looting (PLoot):** Intentionally killing other players or looting their corpses is prohibited (outside explicit arena events).
2. **Multiplaying Limit:** Up to **two characters** online at the same time per player.
3. **No Spamming or Harassment:** Flooding channels or harassing players or staff leads to `noshout`, freeze, or ban penalties.
4. **Channel Etiquette:** Keep profanity on the `swear` channel (which players can toggle off by typing `swear`). Use `newbie` for beginner questions, `rumor` for out-of-character chat, and `rprumor` for in-character talk.
5. **Respect Staff and Avoid Hoarding:** Do not pester immortals for equipment, experience, or alignment changes, and do not hoard rare limited gear.

---

*Continue to [Getting Started](Getting-Started.md) to create your first character, or explore the [Web Client Manual](Web-Client-Manual.md) if you are playing in a browser.*
