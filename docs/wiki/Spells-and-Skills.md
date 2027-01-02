# Spells and Skills

[← Wiki Home](Home.md) · [Classes and Races](Classes-and-Races.md) · [Combat and Equipment](Combat-and-Equipment.md) · [Guilds and Clans](Guilds-and-Clans.md) · [Command Reference](Command-Reference.md)

Thieves' World contains **252 spells, songs, and skills**—spanning traditional arcane and divine magic, bardic music, psionic disciplines, druidic brewing, shapeshifter transformations, paladin auras, monk elemental charging, and multi-caster cooperative rites.

---

## How Magic, Songs & Skills Work

### Casting Spells & Singing Songs

- **Syntax**:
  - Spells: `cast '<spell name>' [target]` (single quotes around the spell name are mandatory; unambiguous prefixes match the lowest-numbered spell).
  - Bard Songs: `sing '<song name>' [target]` (requires holding one of the world's **10 musical instruments** in your held slot).
- **Casting Restrictions**:
  - **Best Magic Class**: Only classes that know magic can `cast` (`Mage`, `Cleric`, `Druid`, `Psionicist`, `Shifter`, `Paladin`, `Ranger`, `Monk`); only **Bards** can `sing`. Warriors and Thieves cannot cast or sing.
  - **Free Hand**: Casting any spell other than `word of recall` (or reading from a held spellbook) requires at least one free hand—you cannot both wield a weapon and hold an item simultaneously.
  - **Form & Speech**: You must be in a humanoid form, not charmed, and neither personally silenced nor in a `SILENCE` room.
  - **Position**: Non-combat spells require `Standing`; combat spells can be cast while `Fighting`.
  - **Peaceful & No-Magic Rooms**: Violent spells/skills are blocked in `PEACEFUL` rooms; spells cast in `NO_MAGIC` rooms fizzle away after spending mana (gods bypass both).
  - **Mana & Concentration**:
    - Casting rolls `1d101 <= chance`. On failure, a spell costs **half its mana** and still triggers a learning check.
    - **Bard Songs** verify you have enough mana before singing, but actually **cost 0 mana** on both success and failure!
  - **Spell Words**: Onlookers with the exact same class set hear the spell's real name; everyone else hears garbled arcane syllables. Everyone hears the real name of a Bard's song.
  - **Wait Lag**: Most spells impose `12` pulses of wait lag (`24` pulses for major AoE spells, `30` for `enforest`/`inferno`, `3` for `dispel magic`).

### Spellbooks, Potions, Scrolls, Wands & Staves

- **Spellbooks**: Holding an inscribed spellbook lets you `cast` any spell written on its pages **without knowing the spell, without spending mana, and without concentration failure**. Each cast consumes 1 charge from that page until it goes blank (pages with `1,000+` charges are permanent).
- **Potions (`quaff <potion>`)**: Casts up to three embedded spells onto the drinker and imposes 1 round of wait lag. If you quaff while **fighting**, the game rolls `1d20` against `DEX` (or `DEX - 4` if carried instead of held)—failing shatters the potion!
- **Scrolls (`recite <scroll> [target]`)** and **Wands/Staves (`use <item> [target]`)**: Trigger embedded spells at the item's recorded spell level.

### Inspecting Your Abilities & Mana Leeches

- `practice <class_letter>` — Lists all skills and spells/songs for that class up to your level, with star ratings.
- `spells` / `songs` — Lists your learned spells (casters) or songs (Bards) with mana costs and star ratings.
- `allspells` / `allskills` — Lists every spell or skill in the game with class level requirements (note: **Monk-exclusive** abilities are hidden from mortals in these listings).
- `leeches` — Displays every active ongoing mana-drain effect you are sustaining, its target, hourly mana upkeep, and total mana leech.

### Proficiency Stars, Success Chance & Learning by Use

Proficiency is tracked as a percentage (`0–90%` for skills, `0–95%` for spells; equipment or gods can push effective values above `100%` into a second colored star bar):

| Proficiency | Stars Shown | Proficiency | Stars Shown |
| :--- | :--- | :--- | :--- |
| `0%` | `[        ]` | `56–70%` | `[*****   ]` |
| `1–10%` | `[*       ]` | `71–80%` | `[******  ]` |
| `11–20%` | `[**      ]` | `81–90%` | `[******* ]` |
| `21–40%` | `[***     ]` | `91–100%` | `[********]` |
| `41–55%` | `[****    ]` | `> 100%` | `[********]` + second reversed-color bar (`116%`–`231%+`) |

- **Success Chance Formula**: `min(99, learned% + sum(ability_mods) + 5 × (alignment_or_sex_mods + race_mods))`.
  - Ability modifiers (`1–25`): `-15` at 1, `0` at 9–12, `+1` at 13, `+4` at 14, `+6` at 15, `+8` at 16, `+12` at 17, `+14` at 18, `+16` at 19, `+18` at 20, `+20` at 21–25.
  - Alignment (`GOOD` requires `> +350`, `EVIL` requires `< -350`) and `FEMALE` modifiers add `+5%` when matched and `-5%` when not. `DWARF` and `GNOME` modifiers add `+5%` without penalizing other races.
- **Learning Through Practice & Use**:
  - Using a known spell/skill gives a `learning / 1000` chance per cast to improve by `+1%` to `+6%` (scaled by `INT`), up to `90%` (skills) or `95%` (spells).
  - Failing certain skills triggers a separate "learn from mistakes" check (`1d101 > known / 2`) for `+2%`, capped at `90%`.

### Saving Throws

Spells that allow a saving throw test one of five categories—**Paralysis**, **Rod**, **Petrification**, **Breath**, or **Spell**—against `1d20`. A target saves if `(item_save_mods - spell_bonus + best_class_save).max(1) < 1d20`. Because the threshold is floored at `1`, mortals always have at least a **5% chance to fail** a save; immortals always save.

---

## Complete Spell & Song Reference

Abilities marked with **`*`** are **Pure-Class Only** (`PURE_CLASS`). Class codes: **Ma** = Mage, **Cl** = Cleric, **Wa** = Warrior, **Th** = Thief, **Pa** = Paladin, **Dr** = Druid, **Ps** = Psionicist, **Ra** = Ranger, **Sh** = Shapeshifter, **Mo** = Monk, **Ba** = Bard.

### Offensive Direct-Damage Spells

| Spell | Mana | Pos | Classes & Levels | Description |
| :--- | :---: | :--- | :--- | :--- |
| `chill touch` | 15 | Fighting | Ma 1, Mo 14 | Cold touch damage; weakens target's strength |
| `thorn` | 15 | Fighting | Dr 1 | Piercing nature attack |
| `shocking grasp` | 15 | Fighting | Ma 2 | Electrical melee-range shock |
| `sunray` | 15 | Fighting | Dr 4 | Blinding burst of sunlight |
| `gust` | 15 | Fighting | Mo 5 | Concussive blast of wind |
| `harmful touch` | 15 | Fighting | Cl 5 | Divine negative-energy strike |
| `frost cloud` | 15 | Fighting | Ma 9 | Freezing blast (leaves Monk `charge` residue) |
| `burning hands` | 15 | Fighting | Mo 8, Ma 10 | Searing flame attack |
| `vine` | 15 | Fighting | Dr 10 | Lashing thorny vines |
| `acid blast` | 15 | Fighting | Ma 11 | Corrosive bolt (leaves Monk `charge` residue) |
| `electrocute` | 15 | Fighting | Ma 13 | High-voltage bolt (leaves Monk `charge` residue) |
| `energy drain` | 15 | Fighting | Ma 15 | Drains target life/energy (evil-aligned) |
| `wither` | 20 | Fighting | Cl 15 | Necrotic damage and enfeeblement |
| `fire wind` | 15 | Fighting | Ma 20 | Scorching blast of flame |
| `electric fire` | 15 | Fighting | Ma 21 | Combined lightning and fire blast |
| `rupture` | 30 | Fighting | Cl 25 | Severe internal divine damage |
| `flamestrike` | 15 | Fighting | Ma 30 | Pillar of fire (leaves Monk `charge` residue) |
| `implode` | 40 | Fighting | Cl 35 | Massive crushing divine implosion |
| `call lightning` | 15 | Fighting | Dr 40 | Calls storm lightning (leaves Monk `charge` residue) |
| `fireball` | 15 | Fighting | Ma 40 | Heavy fire detonation (leaves Monk `charge` residue) |
| `disintegrate` | 50 | Fighting | Cl 45 | Extreme destructive divine beam |
| `vampyric touch` | 15 | Fighting | Ma 45 | Deals damage and drains health to caster |

### Area-of-Effect (Room) Spells

> **Warning:** Area spells strike hostile targets in the room (and when `set areafx` is enabled by gods, strike all ungrouped players too). All carry `24` pulses of wait lag.

| Spell | Mana | Pos | Classes & Levels | Element / Effect |
| :--- | :---: | :--- | :--- | :--- |
| `wind storm` | 15 | Fighting | Dr 10 | Gale-force room damage |
| `ice storm` | 30 | Fighting | Ma 19 | Cold room damage (high learning rate: `200/1000`) |
| `geyser` | 25 | Fighting | Dr 20 | Scalding water eruption |
| `earthquake` | 30 | Fighting | Dr 30 | Tremors hitting grounded targets (+5% Dwarf/Gnome) |
| `chain electrocution` | 45 | Fighting | Ma 31 | Arcing electrical room damage |
| `acid rain` | 30 | Fighting | Ma 41 | Corrosive acid deluge |
| `creeping doom` | 40 | Fighting | Dr 50 | Swarming insect devastation |
| `lava storm` | 30 | Fighting | Ma 50 | Molten fire storm |
| `poison gas` | 30 | Fighting | Cl 50 | Toxic room cloud |

### Reactive Shields & Elemental Wards

**Shields** (`SELF_ONLY`, `20` mana, Standing) surround the caster in a reactive barrier that damages attackers or absorbs hits. **Wards** (`10` mana, Standing) grant elemental resistance to self or an ally.

| Shield | Classes & Levels | Ward | Classes & Levels |
| :--- | :--- | :--- | :--- |
| `fireshield` | Ma 35, Ba 95 | `energy ward` | Ma 11 |
| `coldshield` | Dr 58, Ba 75, Ma 87 | `cold ward` | Ma 19 |
| `elecshield` | Ma 63, Cl 93 | `electric ward` | Ma 31 |
| `poisonshield` | Cl 63, Dr 91, Ra 105, Ba 108, Mo 115 | `acid ward` | Ma 41 |
| `acidshield` | Ra 90, Dr 109 | `fire ward` | Ma 50 |
| `manashield` | Ps 92 | | |
| `energyshield` | Pa 93 | | |
| `moveshield` | Mo 100, Pa 110 | | |
| `vampshield` | Ps 106, Ma 107 | | |

### Healing, Curing & Restoration Spells

| Spell | Mana | Pos | Classes & Levels | Description |
| :--- | :---: | :--- | :--- | :--- |
| `cure light` | 5 | Fighting | Cl 1, Mo 5, Pa 10 | Minor HP healing |
| `cure blind` | 10 | Standing | Cl 4 | Removes blindness |
| `remove poison` | 10 | Standing | Cl 9, Pa 19, Mo 22 | Neutralizes poison on person or food/drink |
| `cure serious` | 13 | Fighting | Cl 10, Mo 17, Pa 20 | Moderate HP healing |
| `remove curse` | 10 | Standing | Cl 14, Pa 47 | Removes curse from person or item |
| `remove paralysis` | 10 | Fighting | Cl 16, Pa 22 | Frees a paralyzed ally |
| `refresh` | 10 | Standing | Cl 19 | Restores movement points |
| `cure critic` | 25 | Fighting | Cl 20, Pa 25, Mo 27 | Heavy HP healing |
| `mana` | 75 | Fighting | Cl 20, Dr 30 | Transfers mana to another character |
| `resurrection` | 30 | Standing | Cl 21 | Restores a dead player's lost death XP via their corpse |
| `regenerate` | 5 | Standing | Cl 25, Pa 32 | Doubles hourly HP regeneration |
| `heal` | 50 | Fighting | Cl 30, Mo 37 | Major HP heal and cures blindness |
| `heroes feast` | 40 | Standing | Cl 39 | Feeds and refreshes the entire room |
| `empathic heal` | 50 | Standing | Cl 40 | Transfers caster's own vitality to heal another |
| `ray of purification` | 10 | Standing | Cl 50 | Cleanses afflictions/curses |
| `group cure light` | 30 | Standing | Cl 46 | Heals all grouped allies in the room |
| `group heal`* | 75 | Standing | Cl 69*, Mo 80* | **Pure-Class Only:** Major heal for the whole group |

### Buffs, Detection, Crafting & Utility Spells

| Spell | Mana | Pos | Classes & Levels | Description |
| :--- | :---: | :--- | :--- | :--- |
| `infravision` | 3 | Standing | Ma 1, Dr 1, Ra 1, Sh 1 | See warm creatures in darkness |
| `sense aura` | 3 | Standing | Cl 1, Ps 3, Pa 18 | Detect good/evil/magical auras |
| `armor` | 2 | Standing | Cl 2, Pa 4 | Improves armor class |
| `shield` | 3 | Standing | Ma 3 | Arcane armor barrier |
| `goodberry` | 5 | Standing | Dr 5 | Creates nourishing berries |
| `create light` | 5 | Standing | Ba 4, Ma 6, Cl 6 | Creates a light source |
| `detect invisibility` | 3 | Standing | Ma 6, Sh 6 | See invisible creatures/items |
| `invisibility` | 3 | Standing | Ma 6 | Turns person or item invisible |
| `moonbeam` | 5 | Standing | Dr 6 | Illuminates area with moonlight |
| `create water` | 5 | Standing | Mo 4, Cl 7 | Fills a drink container with water |
| `fly` | 3 | Standing | Ma 7, Ba 10 | Enables flight over air/water |
| `windwalk` | 10 | Standing | Dr 7 | Self flight/wind form |
| `create food` | 5 | Standing | Mo 3, Cl 8 | Conjures food |
| `detect poison` | 10 | Standing | Mo 7, Cl 9 | Checks person or item for poison |
| `sense life` | 3 | Standing | Cl 12 | Detects hidden living creatures (+5% Dwarf) |
| `bless` | 2 | Standing | Cl 13, Pa 14 | Combat accuracy and saving throw bonus |
| `camouflage` | 10 | Fighting | Dr 15, Ra 18 | Blends self into wilderness |
| `enchant weapon` | 100 | Standing | Ma 16 | Permanently adds hit/damage bonuses to a weapon |
| `minor track` | 2 | Standing | Ma 17, Dr 18, Mo 42 | Grants basic tracking ability |
| `minor creation` | 20 | Standing | Ma 18 | Conjures a minor utility item |
| `strength` | 2 | Standing | Cl 18 | Temporarily boosts Strength |
| `continual light` / `dark` | 100 | Standing | Ma 20 | Permanently lights or darkens an item |
| `stone fist` | 10 | Standing | Ma 20, Mo 32, Dr 35, Sh 35 | Hardens fists for unarmed combat damage |
| `knock` | 10 | Standing | Ma 22 | Magically unlocks a door |
| `waterbreath` | 3 | Standing | Ma 23, Dr 23 | Breathe underwater |
| `true sight` | 10 | Standing | Cl 24, Dr 24, Pa 27 | Pierces invisibility, hidden, and illusions |
| `control weather` | 20 | Standing | Dr 25 | Shifts weather better or worse |
| `stone skin` | 10 | Standing | Ma 25, Mo 52 | Heavy physical armor protection |
| `petrify` | 10 | Standing | Dr 26, Ra 31 | Hardens caster's skin |
| `clone` | 20 | Standing | Ma 35 | Duplicates an eligible item |
| `locate object` | 20 | Standing | Cl 36 | Locates instances of a named item in the world |
| `major track` | 4 | Standing | Ma 37, Dr 38 | Grants superior tracking ability |
| `knowledge` | 40 | Standing | Ma 38 | Arcane lore/identification |
| `harden weapon` | 100 | Standing | Ra 40 | Reinforces a weapon |
| `sanctuary` | 30 | Standing | Cl 41 | Halves incoming combat damage |
| `identify` | 20 | Standing | *(Scrolls/Potions/Gods)* | Reveals full item stats, affects, and flags |

### Debuffs, Control & Necromancy Spells

| Spell | Mana | Pos | Classes & Levels | Description |
| :--- | :---: | :--- | :--- | :--- |
| `calm` | 15 | Fighting | Dr 1, Ra 3 | Pacifies an angry or fighting creature |
| `fear` | 15 | Fighting | Ps 2, Ma 5 | Forces target to flee in panic |
| `blindness` | 10 | Fighting | Cl 4 | Blinds target, penalizing hit/AC |
| `sleep` | 15 | Fighting | Ma 4, Ps 4 | Puts target to sleep |
| `animate dead` | 10 | Standing | Cl 11 | Raises a corpse as an undead follower |
| `turn` | 15 | Fighting | Cl 11 | Turns/damages undead creatures |
| `web` | 15 | Fighting | Dr 11, Ra 16 | Entangles target in sticky webs |
| `curse` | 10 | Fighting | Cl 14 | Curses target or makes item non-droppable |
| `faerie fire` | 10 | Fighting | Dr 14, Ra 19 | Outlines target, worsening its AC |
| `faerie fog` | 30 | Standing | Dr 16, Ra 21 | Reveals all invisible/hidden targets in room |
| `paralyze` | 15 | Fighting | Cl 16 | Completely immobilizes target |
| `weakness` | 15 | Fighting | Cl 18 | Reduces target's Strength |
| `dispel magic` | 20 | Fighting | Ma 26 | Strips magical affects (3-pulse fast cast!) |
| `possession` | 40 | Standing | Cl 31 | Possesses an eligible body/corpse |
| `poison` | 15 | Fighting | Cl 40 | Poisons a victim or item |
| `charm` | 15 | Standing | *(Items/Gods)* | Charms a creature into following |

### Movement, Summoning & Transformation Spells

| Spell | Mana | Pos | Classes & Levels | Description |
| :--- | :---: | :--- | :--- | :--- |
| `ansum` | 25 | Fighting | Dr 5 | Animal summoning (scales with level) |
| `monsum` | 20 | Fighting | Ma 5 | Monster summoning (scales with level) |
| `polymorph self` | 30 | Standing | Ma 8 | Transforms into one of **66 monster forms** (Lvl 1 `giant-rat` up to Lvl 100 `leviathan`, Lvl 225 `avatar`) |
| `tree` | 30 | Standing | Dr 8 | Transforms Druid into a durable Tree form |
| `mount` | 25 | Standing | Dr 9, Ra 14 | Summons a rideable mount |
| `conjure elemental` | 20 | Standing | Ma 12, Dr 24 | Summons an elemental ally |
| `teleport` | 15 | Fighting | Ma 14 | Randomly teleports self or enemy |
| `golem` | 30 | Standing | Dr 17 | Constructs a golem follower |
| `word of recall` | 20 | Standing | Cl 17, Pa 34 | Recalls to home room (no free hand required) |
| `astral walk` | 100 | Standing | Ma 28 | Teleports caster across the world to a target |
| `nature walk` | 100 | Standing | Dr 28 | Travels through nature to a target |
| `succor` | 20 | Standing | Cl 29 | Creates a magical recall stone |
| `summon` | 20 | Standing | Ma 60 | Pulls a target across the world to the caster |

### Group Spells

All group spells target every grouped ally in your room: `group waterbreath` (Dr 37, Ma 49 — 50 mana), `group cure light` (Cl 46 — 30 mana), `group armor` (Cl 47 — 50 mana), `group fly` (Ma 47 — 50 mana), `group detect invisible` (Ma 48 — 50 mana), `group invisible` (Ma 48 — 50 mana), `group sight` (Cl 48 — 50 mana), `group recall` (Cl 49, Pa 55 — 50 mana), `group astral` (Ma 50 — 50 mana), and `group heal`* (Cl 69*, Mo 80* — 75 mana, pure-class only).

### Bard Songs (`sing`)

Bards require a held musical instrument and sing the following songs (mana column is the **minimum mana required**; songs do not deduct mana):

| Song | Min Mana | Pos | Bard Level | Effect |
| :--- | :---: | :--- | :---: | :--- |
| `create light` | 5 | Standing | 4 | Conjures light |
| `blur` | 5 | Standing | 7 | Blurs target to improve defense |
| `fly` | 3 | Standing | 10 | Grants flight |
| `lullabye` | 15 | Standing | 12 | Puts target to sleep |
| `friends` | 15 | Standing | 18 | Charms target (+5% Female) |
| `inspire` | 15 | Fighting | 25 | Bolsters ally combat prowess |
| `terror` | 15 | Standing | 30 | Instills magical fear |
| `despair` | 15 | Fighting | 33 | Lowers enemy morale/combat stats |
| `slow` | 15 | Fighting | 38 | Reduces enemy attacks per round |
| `suggestion` | 5 | Standing | 40 | Compels a target (`done` skill command) |
| `silence` | 15 | Standing | 45 | Silences target, preventing casting |
| `haste` | 25 | Fighting | 52 | Grants extra attacks per round |
| `coldshield` | 20 | Standing | 75 | Self cold shield |
| `unweave` | 50 | Standing | 90 | Room-wide magical unraveling |
| `fireshield` | 20 | Standing | 95 | Self fire shield |
| `poisonshield` | 20 | Standing | 108 | Self poison shield |

### Dragon Breaths (`breathe`)

Dragons (and mortals under a dragon-breath potion or effect, such as high-level Druid brews) can `breathe <type>` for room-wide elemental damage:
- **`poisongas`** (`10` mana) · **`frost`** (`20` mana) · **`lightning`** (`30` mana) · **`acid`** (`40` mana) · **`fire`** (`50` mana).
If you lack enough mana for the breath you named, a weaker breath automatically substitutes; below `10` mana you only cough.

---

## Complete Skills Reference

### Martial & Combat Skills

| Skill | Mana | Classes & Levels | Role & Mechanics |
| :--- | :---: | :--- | :--- |
| `melee1`–`melee10` | 0 | **Wa** 11/22/34/45/63/76/89/102/115/125 · **Th/Ra** 15/30/45/66/82/100/116/125 · **Pa** 15/30/45/65/82/100/116/125 · **Ba** 16/31/46/66/82/100/116/125 · **Mo** 15/30/45/60/75/90/125 · **Cl/Ps** 25/50/75/100/125 · **Dr** 25/40/75/100/125 · **Sh** 23/45/75/100/125 · **Ma** 25 (`melee1` only) | Passive extra attacks per combat round (`1d101 < learned%` rolled per tier) |
| `kick` | 0 | Wa 1, Pa 2, Mo 2, Ba 6 | Unarmed melee strike |
| `thrust` | 0 | Ra 1 | Quick piercing lunge |
| `bash` | 0 | Wa 2, Pa 3 | Knocks opponent down and stuns briefly |
| `retreat` | 0 | Wa 3, Mo 20 | Controlled directional disengagement from combat |
| `dodge` | 0 | Wa 4, Th 7, Pa 8, Ra 8, Mo 12, Sh 35 | Passive chance to evade incoming blows |
| `push` | 0 | Wa 5, Pa 7, Mo 10 | Shoves a target into an adjacent room |
| `berserk` | 10 | Wa 6, Mo 50 | Enters combat frenzy for bonus offense |
| `doorbash` | 0 | Wa 8, Pa 12 | Smashes through locked doors (`NOTEACH` — learns by doing) |
| `rescue` | 0 | Wa 8 | Steps in to take aggro from a threatened ally |
| `hrescue` | 0 | Pa 9 | Heroic rescue; Paladin protective intervention |
| `archery` | 0 | Ra 10 | Ranged bow combat (`shoot`) |
| `disarm` | 0 | Wa 10, Pa 11, Th 15, Ra 15 | Strips an opponent's wielded weapon |
| `dual wield` | 0 | Wa 10, Th 15 | Passive off-hand weapon attacks (requires empty shield slot; pure-class bonus) |
| `throw` | 0 | Th 9, Mo 35, Wa 50 | Hurls weapons or items at foes |
| `sblock` | 5 | Wa 40, Pa 50, Ra 50 | Active shield-block defensive stance |
| `spunch` | 5 | Wa 40, Pa 50 | Shield bash strike scaling with STR, DEX, and AC |
| `stun` | 0 | Ra 40 | Stuns an enemy in combat |
| `blind fighting` | 0 | Wa 75, Th 75, Pa 80, Ra 80, Ba 85 | Reduces combat penalties when fighting blind |
| `flail` | 0 | Wa 75 | Wild room-wide sweeping melee attack |

### Stealth, Larceny & General Skills

| Skill | Mana | Classes & Levels | Role & Mechanics |
| :--- | :---: | :--- | :--- |
| `appraise` | 10 | **All 11 classes** at Lvl 1 | Inspects item value, type, and class restrictions |
| `ride` | 0 | Dr 7, Ra 12, Wa/Th/Pa 17, Ma/Cl/Ps/Sh 22 | Controls mounts (`mount`/`dismount`) |
| `track` | 0 | Ra 5, Ba 7 | Locates direction to a creature (`track <name>`) |
| `hide` | 0 | Th 1, Mo 40 | Conceals yourself in the current room |
| `steal` | 0 | Th 2 | Pickpockets gold or inventory items |
| `pick lock` | 10 | Th 3 | Unlocks locked doors and containers |
| `backstab` | 0 | Th 5 | High-multiplier stealth opener from behind |
| `trip` | 0 | Th 9, Ba 19, Mo 25 | Trips an opponent to the ground |
| `feint` | 0 | Th 10, Ra 25 | Deceptive combat strike |
| `palm` | 0 | Th 10 | Discreetly pockets an item on the floor |
| `sneak` | 0 | Th 12, Mo 70 | Moves silently between rooms |
| `balance`* | 5 | Th 17* | **Pure-Class Only:** Passive acrobatic stability |
| `quick draw` | 0 | Th 18 | Rapidly draws a weapon |
| `search` | 10 | Th 22 | Searches room for hidden doors, items, or traps |
| `circle` | 0 | Th 26 | Circles around an engaged foe for a mid-combat backstab |
| `gouge` | 0 | Th 70 | Blinds an opponent temporarily |
| `divert` | 0 | Th 73 | Redirects aggro or distracts a target |

### Psionicist Disciplines

| Skill | Mana | Psionicist Level | Mechanics |
| :--- | :---: | :---: | :--- |
| `constrict` | 10 | 1 | Telekinetic crushing attack |
| `vanish` | 5 | 1 | Mental invisibility/concealment |
| `hypnosis` | 25 | 5 | Charms a creature mentally |
| `levitate` | 5 | 6 | Floats self or ally above ground |
| `scry` | 20 | 7 | Peers remotely into another creature's room |
| `lesser gate` | 100 | 8 | Opens a short-range/mortal psionic gate |
| `meditate` | 0 | 9 | Enhances wilderness HP/mana/move recovery while resting/sitting |
| `thought throw` | 15 | 10 | Telekinetic projectile assault |
| `great sight`* | 10 | 12* | **Pure-Class Only:** Superior magical vision |
| `phantasmal killer` | 25 | 13 | Conjures a deadly phantasmal apparition |
| `illusionary shroud` | 5 | 15 | Conceals self in protective illusions |
| `probe` | 30 | 15 | Cooperative 2+ Psionicist monster inspection (see [Cooperative Rites](#cooperative-rites--traps)) |
| `canibalize` | 0 | 17 | Converts `X` HP into `1.5 × X` mana (must leave ≥ 5 HP; failed roll still costs HP; 2-round lag) |
| `spell shield` | 50 | 18 | Mental barrier resisting hostile spells |
| `combustion` | 20 | 20 | Ignites a target with pyrokinesis |
| `adrenalize` | 5 | 22 | Surges physical strength/combat adrenaline |
| `drain mana` | 0 | 23 | Siphons mana from a foe (triggers combat) |
| `greater gate` | 120 | 28 | Opens a long-distance psionic portal |
| `blast` | 25 | 30 | Heavy direct psychic blast |
| `brainstorm` | 50 | 40 | Room-wide psychic AoE assault |
| `tolerance` | 5 | 55 | Psychic resistance to damage/elements |
| `ego` | 5 | 60 | Crushes an enemy's mental resolve |
| `pulse` | 120 | 75 | Unleashes **3 delayed waves of energy** in the cast room (3s: `level`d10, +2s: guaranteed `level`d5 shockwave, +5s: `level`d20 eruption; audible zone-wide; 4-round lag) |
| `awe` | 5 | 80 | Overwhelms an enemy with psychic awe |

### Druid & Ranger Wilderness Crafts

- **`befriend`** (Dr 2, Ra 10, `15` mana): Charms natural/animal creatures.
- **`ration`** (Ra 2, `10` mana): Carves edible rations from a monster corpse.
- **`tan`** (Ra 5, Dr 21, `15` mana): Crafts wearable leather/hide equipment from a monster corpse.
- **`brew`** (Dr 12, `15` mana): Turns specific world reagents into **28 distinct druidic potions** (reagent is consumed even on failure):
  - **Lvl 1**: `healing`, `sight`, `bless`, `protection`, `invisibility`, `fly`, `waterbreath`
  - **Lvl 10–12**: `mana` (3× Mana spell), `sanctuary`
  - **Lvl 20**: `fireshield`, `hero` (`heroes feast`), `gprotect`, `gsight`, `gfly`, `ginvisibility`, `gwaterbreath`
  - **Lvl 30–50**: `coldshield` (30), `elecshield` (40), `energyshield` (45), `poisonshield` (50)
  - **Lvl 60–80**: `manashield` (60), `moveshield` (70), `vampshield` (80)
  - **Lvl 85–120 (Dragon Breaths)**: `poisongasbreath` (85), `frostbreath` (95), `lightningbreath` (105), `acidbreath` (115), `firebreath` (120)

---

## Special Class Systems

### Shapeshifter Arts

Shapeshifters (exclusively **Dopplegangers**) manipulate their own flesh and absorb fallen creatures. Most body modifications sustain via ongoing **hourly mana leech** (`5` mana/hr each) and can be toggled off by re-typing the command.

- **Body Transformations**:
  - `melt` (Lvl 1, `10` mana): Dissolves into a formless liquid pool (**drops all worn/carried gear and gold to the floor!**).
  - `cocoon` (Lvl 15, `0` mana): Withdraws into an opaque regenerative cocoon (keeps gear).
  - `shift <corpse|sample>` (Lvl 8, `20` mana): Absorbs a monster corpse or dried sample (monster level must be ≤ your level) to assume that creature's body, race, attack count, and special procedures (toggle mob specials with `spec`; type `return` to revert). You retain your own HP, mana, movement, and age. Humanoid shapes reset natural unarmed stats so you fight with equipment.
  - `sample <corpse>` (Lvl 30, `100` mana): Cuts a portable wafer sample from a corpse for later shifting (up to `2` samples below level 40, `3` at 40–49, `4` at 50+; corpses with `3+` uses are too depleted to `shift` directly).
- **Self-Modifications**:
  - `form <hammers|blades|lances|claws>` (Lvl 3, `5` mana + `5`/hr): Reshapes hands into natural weapons (scaling with `max(1, level/10)` for dice and hit/dam; removes items on fingers, hands, wrists, shield, wielded, held, and loaded slots).
  - `plate` (Lvl 5, `5` mana + `5`/hr): Forms defensive dermal plating (`-25 × max(1, level/10)` AC; removes body, legs, and arms armor).
  - `chameleon skin` (Lvl 10, `5` mana + `5`/hr): Melds into scenery (`HIDE`).
  - `wings` (Lvl 25, `5` mana + `5`/hr): Sprouts wings (`FLYING`).
  - `gills` (Lvl 30, `5` mana + `5`/hr): Forms neck gills (`WATERBREATH`).
  - `limb` (Lvl 35, `30` mana + `5`/hr; **2 extra arms** at Lvl 50 for `60` mana): Grows extra arms that grant bonus combat attack rolls at levels `0`, `50`, and `100`.
- **Combat Arts**:
  - `bind` (Lvl 20, `5` mana) & `contract` (Lvl 25, `5` mana): Grapples and crushes an opponent in combat; captives thrash each round trying to break free.
  - `explode` (Lvl 65, `20` mana): Room-wide violent burst.

### Paladin Auras & Holy Skills

Starting at level 20, Paladins unlock **`aura <type>`** (type `aura` alone to view status; only **one** aura may be active at a time for mortals). An aura activates immediately, fires its first beat after `20` pulses, and drains its actual upkeep cost on activation and every **third** beat thereafter. Offensive ("burning") auras automatically extinguish if you run out of mana, enter a `PEACEFUL` room, or change zones.

| Aura | Min Level | Listed Mana | Actual Upkeep (Start & Every 3rd Beat) | Interval | Effect |
| :--- | :---: | :---: | :---: | :---: | :--- |
| `fire` | 20 | 10 | 5 | 20 pulses | Room damage: `(level d 3) / 2` |
| `ice` | 30 | 15 | 10 | 24 pulses | Room damage: `(level d 4) / 2` |
| `acid` | 40 | 20 | 15 | 28 pulses | Room damage: `(level d 5) / 2` |
| `decompose` | 50 | 25 | 5 | 20 pulses | Breaks down monster corpses/heads/trash in room; heals `level / 5` HP per item |
| `protection` | 60 | 30 | 10 | 20 pulses | Breaks down dead matter in room; heals `level / 5` HP per item |
| `lightning` | 70 | 35 | 20 | 28 pulses | Room damage: `(level d 7) / 2` |
| `reflection` | 80 | 40 | 15 | 20 pulses | Breaks down dead matter in room; heals `level / 5` HP per item |
| `nova` | 100 | 45 | 25 | 28 pulses | Room damage: `(level d 10) / 2` |

Other signature Paladin faith skills require alignment **≥ +350**: **`warcry`** (Lvl 5, `5` mana — holy shout scaling with caster goodness vs. target evil, may `paralyze`), **`potionblessing`** (Lvl 30 — blesses a non-evil target/group, costs mana by level), and **`layhands`** (Lvl 40, `35` mana — heals non-evil injured targets, 3× stronger on Good targets ≥ +350).

### Monk Arts & Elemental Charging

- **`charge elements`** (Lvl 31, `5` mana/game-hour upkeep): Toggle with `charge on`, `charge off`, or inspect stored charges with `charge rep`. While active, you automatically absorb 5-second residual elemental energy from six spells cast in your room—either aimed **directly at you** (**2× release power**, highlighted red in `charge rep`) or cast by **grouped allies** (**1× release power**):
  - `flamestrike` (d13) · `electrocute` (d13) · `frost cloud` (d16) · `acid blast` (d16) · `fireball` (d19) · `call lightning` (d21) *(you must meet the spell's Mage/Druid level requirement to absorb it)*.
  - Maximum stored charges: `floor(10 × level / 125)` (up to **10** charges at level 125).
- **`mkick`** (Lvl 20, `5` mana): Monk martial kick that discharges stored elemental charges oldest-first for `strength × (floor(level × 3/4) d sides)` bonus damage!
- **`gattack`** (Lvl 10, `5` mana): Type `gattack` with no target to ready an ambush, then have a Monk lead `gattack <target>` to launch simultaneous ambush strikes from all readied groupmates in the room (damage scales with average level and `3 × participants` die sides).
- **`taunt`** (Lvl 18), **`pinch`** (Lvl 56), and **`fury`**\* (Lvl 44, **Pure-Class Only**): Additional Monk control and offense techniques.

### Cooperative Rites & Traps

- **`enforest`** (Druid Lvl 32, `20` mana, `30`-pulse wait): When **two or more Druids** cast `enforest` in the same room (immortals may solo-cast), every room they enter temporarily converts into an **outdoor Forest** for `(5 + (avg_level - 32) / 2) × 40` pulses (`50` seconds at level 32)—enabling wilderness Druid/Ranger regen and outdoor spells indoors!
- **`probe`** (Psionicist Lvl 15, `30` mana): One Psionicist starts `probe <monster>` and waits for a second Psionicist in the room to `probe` and complete the mind-link. Information scales with each Psionicist's level:
  - `< 20`: Relative HP comparison · `20–49`: Current HP · `30+`: Wimpy status + all 6 attributes · `40+`: Alignment, gold, XP · `50+`: Current/Max HP + full carried inventory · `75+`: Active affects · `100+`: All 5 saving throws · `115+`: Immunities, resistances, and susceptibilities.
- **`inferno`** (Unassigned ritual): A four-stage cooperative ritual (`Mage → Cleric → Druid → Psionicist`) preserved from the classic server; each stage broadcasts its dramatic incantation, though the original authors never completed a final detonation effect.
- **Traps (`trap <sleep|fire|poison>`)**: Sets a timed room trap (`poison` 8s, `sleep` 10s, `fire` 12s). World rooms and items can also hold armed traps triggered on movement or pickup (evaded via level and DEX reaction checks; saving vs. Petrification halves trap damage).

---

## See Also

- [Classes and Races](Classes-and-Races.md) — Class level progressions, stat caps, and multiclassing
- [Combat and Equipment](Combat-and-Equipment.md) — Damage types, shields, melee rounds, and magical gear
- [Guilds and Clans](Guilds-and-Clans.md) — Where to find your class guildmasters and practice
- [Command Reference](Command-Reference.md) — Full command syntax for casting, singing, and skills
