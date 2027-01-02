# Getting Started

This guide walks you from your first connection through creating a character, gearing up in Sanctuary, learning essential survival commands, and safely logging out.

> **Navigation:** [Home](Home.md) · **Getting Started** · [Web Client Manual](Web-Client-Manual.md) · [Command Reference](Command-Reference.md) · [Classes and Races](Classes-and-Races.md) · [Combat and Equipment](Combat-and-Equipment.md) · [World and Zones](World-and-Zones.md)

---

## Ways to Connect

You can play Thieves' World in three ways:

### 1. In a Web Browser (Recommended)

If you are connecting to a hosted server, open its HTTPS URL and sign in through the host's login page.

If you are running the game locally, launch the browser client in a second terminal:

```sh
cargo run -- web
```

`tw web` prints a local address containing a one-time access key in the URL fragment, such as `http://127.0.0.1:6002/#k=...`. Open that exact URL in your browser. You get full ANSI colors, live Hit/Mana/Move bars, an interactive auto-mapping atlas, click-to-walk, a 3D room diorama, and a 3D character sheet. See the [Web Client Manual](Web-Client-Manual.md) for every feature and shortcut.

### 2. Built-In Terminal Client

To play from a terminal on the same machine as the server:

```sh
cargo run -- connect
```

Options:
- `--host HOST` — host address (default: `127.0.0.1`)
- `--port N` — game port (default: `6000`)

Press `Ctrl-C` or `Ctrl-D` at any time to close the client.

### 3. Any Telnet or MUD Client

Point any telnet client or dedicated MUD client (such as Mudlet, TinTin++, or MUSHclient) at:

- **Host:** `127.0.0.1` (or your server's hostname)
- **Port:** `6000` (default)

The game also serves its `who` listing on `port + 1` (default `6001`) and speaks **GMCP** (`Char 1` and `Room 1`) so GMCP-aware clients can display vitals, room info, terrain, sky/weather, and character appearance.

---

## Running a Local Server

If you are hosting your own game from the repository, you need Rust 1.89+ (and a C++ compiler + `make` for C++ builds):

```sh
# Terminal 1: build (on first run), prepare run/lib, and start the game on 127.0.0.1:6000
cargo run -- serve

# Terminal 2: open the browser client on 127.0.0.1:6002 (or use `cargo run -- connect`)
cargo run -- web
```

Key local server behavior:
- `tw serve` copies `lib/` to `run/lib` only on the first run, so later repository updates never overwrite your characters.
- Press `Ctrl-C` once in the server terminal to stop cleanly: every connected character is saved before exit. (A second `Ctrl-C` kills the server immediately and can lose unsaved play.)
- Useful `serve` flags include `--port N`, `--bind 0.0.0.0`, `--dir DIR`, `--max-memory SIZE` (default `256M`), `--rules rust|cpp|both`, and `--no-passwords` (local-only; lets you log into historical saves without knowing their original passwords).
- To grant yourself Immortal powers or reset a character's password while the server is stopped, use `cargo run -- make-god NAME` or `cargo run -- set-password NAME`. See the [Builder and Gods Manual](Builder-and-Gods-Manual.md) for full details.

---

## Creating Your First Character

When you connect, the server displays the greeting banner and asks:

```text
By what name do you wish to be known?
```

### Step 1: Name and Password

1. Type a new character name and press Enter.
2. Confirm with `y` (`Yes`) when asked if you meant that name.
3. Choose a **password** of **1 to 10 characters** and retype it to confirm.
   - Passwords are not echoed on screen (and are never stored in browser command history).
   - Standard `crypt` hashing evaluates the **first 8 characters**.
   - A password cannot be `!` alone or start with `^`, as those trigger command-history repeat/substitution.

### Step 2: Ability Rolls and Race

The server rolls six ability scores (`3d6` each) for **Strength (`STR`)**, **Intelligence (`INT`)**, **Wisdom (`WIS`)**, **Dexterity (`DEX`)**, **Constitution (`CON`)**, and **Charisma (`CHA`)**, and displays all races you qualify for out of the **26 playable races** (such as Human, Elf, Forest Elf, Drow, Half Elf, Dwarf, Hobbit, Gnome, and more).

Enter the number of your chosen race. Racial modifiers are immediately applied to your scores (and if your `STR` is `18` or higher, an exceptional strength percentile is rolled). See [Classes and Races](Classes-and-Races.md) for race stats and class availability.

### Step 3: Sex

Type `M` for Male or `F` for Female. Your character's starting weight, height, and age are rolled according to your race and sex.

### Step 4: Class (or Multiclass) — and Rerolling

The game displays your current attributes and every single-class or multiclass combination (up to **3 classes** from the 11 classes: Mage, Cleric, Warrior, Thief, Paladin, Druid, Psionist, Ranger, Shifter, Monk, and Bard) allowed for your race and scores:

- Enter the **number** of the class or multiclass you want.
- Not happy with your rolls or available classes? Type **`R`** to reroll a fresh set of attributes and return to the race selection step.

### Step 5: Behavior (Alignment)

Choose how your character behaved growing up from the options allowed for your race and class, ranging from **Extremely Evil** (`-1000`) through **Neutral** (`0`) to **Extremely Good** (`+1000`). Some races and classes restrict alignment (for example, Paladins must be Extremely Good, and Drow are evil-aligned).

After hitting Enter, new characters on a default server are admitted immediately without needing immortal approval. (If an administrator has enabled manual newcomer authorization, pressing Enter pages online immortals up to four times.)

---

## The Main Menu

After reading the Message of the Day (`PRESS RETURN`), you arrive at the main menu:

```text
Welcome to Thieves World.
0] Exit from Thieves World.
1] Enter the game at Sanctuary.
2] Enter description.
3] Read the background story.
4] Change password.
5] Delete this character.
6] Enter the game at another location.
```

- **`1`** enters the game at Sanctuary (or at the inn where you last rented).
- **`2`** opens the description editor (up to 240 bytes; put `@` on a line to finish) so others see a custom description when they `look` at you.
- **`6`** lets a new or auto-saved character choose an alternate starting city:
  1. **Sanctuary** (any level)
  2. **Shire** (any level)
  3. **Mordilnia** (above level 5)
  4. **New Thalos** (enterable above level 5; listed above level 10)
  5. **The Gypsy Village** (enterable above level 5; listed above level 20)

For your first session, pick **`1`** to start in Sanctuary.

---

## Your First Minutes in Sanctuary

A brand-new character advances to **level 1** in each chosen class, starts with **15,000–25,000 gold coins**, and awakens in **The Phoenix** in Sanctuary carrying six starter items:

- `A dwarven mining helmet` (worn on head, provides light)
- `a shield` (worn as shield)
- `a bag` (container for carrying extra loot)
- `a cup` (drink container)
- Two loaves of bread (`a load of bread`)

### Recommended First Commands

Run these right after entering the world:

```text
look                  # See the room description, people, objects, and exits
inventory             # Check your starting gear (shortcut: i)
wear helmet           # Equip your dwarven mining helmet
wear shield           # Equip your starter shield
equipment             # View all 19 numbered equipment slots [0]-[18] (shortcut: eq)
score                 # Check HP, mana, moves, gold, XP, and alignment (shortcut: sc)
```

### Helpful Display and Quality-of-Life Toggles

Configure your interface early so exploring and fighting feel comfortable:

| Command | Effect |
|---|---|
| `color` | Toggles ANSI color (enabled automatically for new characters in GMCP clients like `tw web`; run `color` if your character was created without it). |
| `autoexit` | Automatically displays visible exits whenever you enter a room. |
| `autogold` | Automatically loots gold coins from mobs you kill. |
| `autoloot` | Automatically loots items from corpses you kill. |
| `autosplit` | Automatically splits looted gold with your group members. |
| `brief` | Shortens room descriptions when walking quickly (`look` still shows the full text). |
| `compact` | Removes extra blank lines between prompts. |
| `display` | Toggles the status prompt showing your Hits, Mana, and Moves. |
| `wimpy` / `wimpy <hp>` | Automatically tries to `flee` when your HP drops low (default `wimpy` triggers after losing 80% of your HP; `wimpy <hp>` sets an exact HP threshold). |
| `alias <short> <cmd>` | Creates up to **20** command shortcuts (for example, `alias gc get all corpse`). Type `alias` to list them and `unalias <short>` to remove one. |

For the full list of commands, see [Command Reference](Command-Reference.md), or type `help`, `help <keyword>`, `helptopics`, or `commands` in-game.

---

## Essential Survival Basics

### Movement and Exploring

- Move with `n`, `s`, `e`, `w`, `u`, `d` (or `north`, `south`, `east`, `west`, `up`, `down`), and use `run` for multi-step directions.
- Open closed doors with `open <door> [direction]` (and `close`, `lock`, `unlock`).
- Check adjacent rooms with `scan` or `farlook`, and check whether you are indoors or outdoors and what sector you stand on with `terrain`.
- If you are in the browser client, the map builds automatically as you explore and supports click-to-walk (see [Web Client Manual](Web-Client-Manual.md#auto-walking-notes-and-danger-marks)).

### Communication and Asking for Help

- `say <msg>` (or `'<msg>`) speaks to everyone in the current room.
- `tell <player> <msg>` sends a private message anywhere in the world.
- `newbie <msg>` broadcasts on the beginner help channel (for example: `newbie Hello, I'm new here, where is the warrior guild?`).
- Type `channels` to see all channels (`newbie`, `rumor`, `rprumor`, `shout`, `swear`, `trivia`) and whether you are listening; type a channel's name by itself to toggle it on or off.

### Combat, Resting, and Staying Alive

1. **Always size up monsters first:** Type `consider <mob>` (shortcut `con <mob>`) before attacking. It compares your level, hit points, and average damage against the target and warns if the mob has special attacks (such as spellcasting or breath weapons).
2. **Start fights intentionally:** Type `kill <mob>` (or `hit <mob>`). Use `assist <player>` when fighting in a group.
3. **Escape bad fights:** Type `flee` to run, and keep `wimpy` configured as a safety net.
4. **Recover between fights:** Type `rest` or `sleep` to regenerate HP, mana, and moves faster, then `wake` and `stand` when ready. **Avoid sleeping in open streets**—aggressive creatures like fidos and wombats can attack sleeping characters.
5. **Group up safely:** To form a group, followers type `follow <leader>`, and the leader types `group <leader>` and `group <member>` for each teammate.

See [Combat and Equipment](Combat-and-Equipment.md) for detailed combat mechanics, equipment slots, armor class, and item wear/repair.

### What Happens When You Die

- When you die, you lose experience points and your equipment stays in your corpse where you fell.
- **Morgue recovery:** The Sanctuary Morgue (just south of the cleric guild entrance) can retrieve your corpse for a small fee, and any coins found on it are automatically deposited into your bank account.
- **Resurrection:** A high-level cleric's `resurrection` spell can undo the penalties of death.
- **Important:** Corpses are **non-rentable**. Immediately retrieve all gear from your corpse—never store equipment inside a corpse or try to rent with one.

### Gaining Levels and Practicing

- Earning experience alone does not raise your level. Once you have enough XP for your next level, travel to your class guildmaster and type **`gain`** (or `gain <class abbrev>` at low-level guildmasters if multiclassed).
- Experience stops 1 point short of a second level until you `gain`.
- While with your guildmaster, type **`practice`** (`prac`) to view your available skills and spells, and **`practice <skill or spell>`** to spend practice sessions improving them. Outside your guild, `prac <class name>` lets you view that class's skill list.
- There are **125 mortal levels**; see [Guilds and Clans](Guilds-and-Clans.md) and [Spells and Skills](Spells-and-Skills.md).

### Shops, Banks, and Recall

- **Shops:** Use `list`, `buy <item>`, `sell <item>`, `value <item>`, and `appraise <item>`. Do not try to murder shopkeepers—they are extraordinarily tough.
- **Banks:** You can carry at most **2,000,000 coins** on your person. Deposit extra gold at any town bank (`deposit <amount>`, `withdraw <amount>`, `balance`). Your balance is shared across banks.
- **Recall:** Recall scrolls (sold in Sanctuary) or the `word of recall` / `succor` spells transport you back to your rent/home location.

---

## Saving, Quitting, and Renting at Inns

Understanding how Thieves' World saves characters protects your hard-earned equipment:

### `save`

Type `save` periodically while playing to write your character stats, gold, aliases, and carried/worn equipment (up to **50 counted items**) to disk.

### `quit`

Type `quit` to save your character and carried/worn equipment cleanly and return to the main menu, where typing **`0`** disconnects cleanly.

- You **cannot** `quit` while fighting or while selling/bidding in an active auction.
- Do **not** `quit` while stunned, incapacitated, or mortally wounded—doing so kills your character immediately.

### Renting at an Inn (`offer`, `rent`, `checkin`)

Inns—such as the **Tower Inn and Reception** in Sanctuary—let you log out cleanly and resume right inside that inn's reception desk on your next visit:

- **`offer`**: The receptionist lists your items, flags any `(limited item)` or non-rentable items (such as corpses), and quotes rent costs.
- **`rent`**: Stores up to **50 counted items** and logs you out to the reception. Consumables (`food`, `drink containers`, `potions`, `scrolls`) do not count toward the 50-item limit. Standard inn rent rates are currently `0%` for normal and limited items (morgue holding uses 30%/60%).
- **`checkin`**: Puts your character into long-term storage with no recurring daily rent charges and extra protection from inactivity purges.

> **Avoid dropping link repeatedly:** Closing your client without quitting or renting leaves your character in the world briefly and triggers **auto-rent**. Auto-renting **3 times in a row** without properly renting at an inn can cause you to lose items. Always `quit` or `rent`/`checkin` before closing your session!

---

## Community Rules Summary

- **No PKill or PLoot** outside official arena events.
- **Maximum of 2 characters** online simultaneously.
- **No spamming**, harassment, or hoarding of rare limited items.
- **Profanity** belongs strictly on the `swear` channel.
- **Respect admins**—do not ask immortals for gear, levels, or alignment changes.

---

## Next Steps

- Playing in a browser? Dive into the [Web Client Manual](Web-Client-Manual.md) to master the map, 3D views, and auto-walker.
- Want to compare every race and class before rolling? Read [Classes and Races](Classes-and-Races.md).
- Ready to learn spells, combat, and exploration? Continue to [Command Reference](Command-Reference.md), [Combat and Equipment](Combat-and-Equipment.md), [Spells and Skills](Spells-and-Skills.md), [Guilds and Clans](Guilds-and-Clans.md), and [World and Zones](World-and-Zones.md).
- Need a quick term lookup? Check the [Glossary](Glossary.md).
