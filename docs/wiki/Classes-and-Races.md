# Classes and Races

[← Wiki Home](Home.md) · [Getting Started](Getting-Started.md) · [Spells and Skills](Spells-and-Skills.md) · [Combat and Equipment](Combat-and-Equipment.md) · [Guilds and Clans](Guilds-and-Clans.md) · [Command Reference](Command-Reference.md)

Thieves' World features **26 playable races** and **11 playable classes**, supporting pure single-class builds, creation-time multiclass combinations (up to three classes depending on race), and endgame **reincarnation (remort)** at mortal level 125. Every race imposes attribute roll qualifiers, stat modifiers, effective mortal stat caps, alignment bounds, and—for many races—innate magical or physiological traits.

---

## Character Creation Flow

When you create a new character (see [Getting Started](Getting-Started.md)), the server guides you through six steps in order:

1. **Attribute Rolling**: Six base attributes—**Strength (`STR`)**, **Intelligence (`INT`)**, **Wisdom (`WIS`)**, **Dexterity (`DEX`)**, **Constitution (`CON`)**, and **Charisma (`CHA`)**—are each rolled with `3d6` (range `3–18`).
2. **Race Selection**: You are offered every playable race whose base roll ranges your `3d6` rolls satisfy. Once you choose a race, its racial stat modifiers are applied. If your post-modifier Strength equals `18`, an exceptional strength percentile (`18/00` to `18/100`) is rolled; if Strength exceeds `18`, exceptional strength is automatically set to `100`.
3. **Sex, Size, and Age**: You choose **Male (`M`)** or **Female (`F`)**, and the server rolls your starting height, weight, and age from your race's tables.
4. **Class Selection**: You are shown every single-class or multiclass career allowed by your race whose minimum attribute requirements your modified stats meet. You may type **`r`** at this prompt to reroll your stats and return to race selection. (If your modified stats qualify for no career of your chosen race, the server automatically rerolls until a valid career exists.)
5. **Upbringing (Alignment)**: You select a starting alignment from the intersection of your race's and class(es)' allowed alignments (defaulting to Neutral if none overlap):
   - **Extremely Evil** (`-1000`), **Evil** (`-600`), **Neutral Evil** (`-350`), **Neutral** (`0`), **Neutral Good** (`+350`), **Good** (`+600`), **Extremely Good** (`+1000`).
6. **Starting Hometown**: From the login menu (option `6`), players can choose their home city based on level:
   - **Sanctuary** (any level) and **Shire** (any level)
   - **Mordilnia** (level 5+)
   - **New Thalos** (level 10+ shown; unlocked above level 5)
   - **The Gypsy Village** (level 20+ shown; unlocked above level 5)
   - Newcomers who begin in the Phoenix beginner area automatically have their home moved to the **Portal of Creation** (`#7`) once they advance past level 10.

---

## Playable Races

All **26 playable races** are listed below in the exact order presented at character creation. Effective mortal attributes are always clamped between `1` and the race's **Stat Cap** (`CutAbilities`), even when wearing stat-boosting gear or spells; gods and monsters cap at `25`.

### Master Race Table

| Race | Required Base Rolls (`STR/INT/WIS/DEX/CON/CHA`) | Stat Modifiers (`STR/INT/WIS/DEX/CON/CHA`) | Mortal Stat Caps (`STR/DEX/CON/INT/WIS/CHA`) | Allowed Alignments | Innate Traits & Perks |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Human** | `3–18` all | `0 / 0 / 0 / 0 / 0 / 0` | `18 / 18 / 18 / 18 / 18 / 18` | Any | Only race with access to **Paladin**; pure classes only |
| **Elf** | `3–18 / 8–18 / 3–18 / 6–18 / 7–18 / 8–18` | `0 / 0 / 0 / +1 / -1 / 0` | `18 / 19 / 17 / 18 / 18 / 18` | Neutral to Ext. Good | **Sense Aura**, `+25` max movement |
| **Forest Elf** | `4–18 / 8–18 / 3–18 / 6–18 / 6–18 / 8–18` | `0 / 0 / 0 / +1 / -3 / +1` | `18 / 19 / 15 / 18 / 18 / 19` | Neutral to Ext. Good | **Sense Aura**; exclusive **Ranger/Cleric** |
| **Drow** | `3–18 / 8–18 / 6–18 / 6–18 / 4–18 / 8–18` | `0 / +1 / 0 / +2 / -2 / -1` | `18 / 20 / 16 / 19 / 18 / 17` | Ext. Evil to Neut. Evil | **Infravision** |
| **Half Elf** | `3–18 / 4–18 / 3–18 / 6–18 / 6–18 / 3–18` | `0 / 0 / 0 / 0 / 0 / 0` | `18 / 18 / 18 / 18 / 18 / 18` | Any | **Sense Aura**; broad dual/triple-class roster |
| **Dwarf** | `8–18 / 3–18 / 3–18 / 3–17 / 11–18 / 3–17` | `0 / 0 / 0 / 0 / +2 / -1` | `18 / 17 / 20 / 18 / 18 / 16` | Any | **Infravision**, `+3` HP/hr, `+8` move/hr, `-30` max move, `+5%` on Dwarf-modified spells (`earthquake`, `sense life`) |
| **Hobbit** | `7–18 / 6–18 / 3–17 / 7–18 / 10–18 / 3–18` | `-1 / 0 / 0 / +1 / 0 / 0` | `17 / 19 / 18 / 18 / 17 / 18` | Any | High base CON/DEX minimums |
| **Gnome** | `6–18 / 6–18 / 3–18 / 3–18 / 8–18 / 3–18` | `0 / +1 / -1 / 0 / 0 / 0` | `18 / 18 / 18 / 19 / 17 / 18` | Any | **Infravision**, `+5%` on Gnome-modified spells (`earthquake`) |
| **Doppleganger** | `3–18` all | `-1 / +1 / +1 / 0 / -1 / 0` | `17 / 18 / 17 / 19 / 19 / 18` | Any | **Exclusive Shapeshifter race** (cannot pick other classes) |
| **Hill Giant** | `11–18 / 3–17 / 3–17 / 4–18 / 3–18 / 3–16` | `+3 / -1 / -1 / -2 / 0 / 0` | `21 / 16 / 18 / 16 / 16 / 16` | Extremely Evil only | `21` STR cap, giant size/weight |
| **Half Orc** | `5–18 / 3–17 / 3–17 / 3–18 / 5–18 / 3–16` | `+1 / -1 / +1 / 0 / -1 / 0` | `19 / 18 / 17 / 16 / 18 / 16` | Any | Versatile martial/caster multiclassing |
| **Orc** | `5–18 / 3–17 / 3–17 / 3–18 / 5–18 / 3–16` | `+2 / 0 / 0 / 0 / -1 / -1` | `20 / 18 / 17 / 17 / 17 / 15` | Ext. Evil or Evil | `20` STR cap |
| **Pixie** | `6–18 / 3–18 / 3–18 / 3–18 / 4–18 / 3–18` | `-4 / +1 / 0 / +3 / -2 / -1` | `14 / 21 / 16 / 19 / 18 / 17` | Any | **Flying**, highest mortal DEX cap (`21`) |
| **Avian** | `3–17 / 6–18 / 6–18 / 8–18 / 3–18 / 3–17` | `-2 / +1 / +1 / +2 / -1 / 0` | `15 / 20 / 17 / 19 / 19 / 17` | Any | **Flying**; exclusive **Bard/Thief** |
| **Canis** | `5–18 / 3–17 / 3–17 / 6–18 / 4–18 / 3–18` | `+1 / -1 / -1 / +1 / 0 / 0` | `19 / 19 / 18 / 16 / 16 / 18` | Any | **Sense Life** |
| **Felis** | `3–17 / 5–18 / 5–18 / 7–18 / 3–18 / 3–17` | `-1 / +1 / +1 / -1 / 0 / 0` | `16 / 17 / 18 / 19 / 19 / 17` | Any | **Detect Invisible** |
| **Reptile** | `3–18 / 3–17 / 3–17 / 6–18 / 3–18 / 3–17` | `+1 / -1 / -1 / +2 / -1 / -1` | `19 / 20 / 17 / 16 / 16 / 16` | Ext. Evil to Neutral | **Regenerate** (2× hourly HP recovery) |
| **Goblin** | `3–16 / 5–18 / 5–18 / 9–18 / 3–18 / 3–17` | `-2 / +2 / +2 / +2 / -2 / -3` | `14 / 20 / 16 / 20 / 20 / 14` | Ext. Evil to Neutral | **Infravision**, highest mortal INT/WIS caps (`20/20`) |
| **Minotaur** | `9–18 / 3–17 / 3–17 / 3–17 / 5–18 / 3–17` | `+2 / -2 / -2 / +1 / +1 / -2` | `20 / 18 / 19 / 15 / 15 / 15` | Ext. Evil to Neutral | **Sense Life**, broadest triple-class selection |
| **Cyclops** | `9–18 / 3–17 / 3–17 / 3–17 / 5–18 / 3–17` | `+2 / -2 / -2 / -2 / +2 / -2` | `20 / 15 / 20 / 15 / 15 / 15` | Ext. Evil or Evil | **True Sight**, `20` STR & `20` CON caps |
| **Skexie** | `3–16 / 5–18 / 5–18 / 5–18 / 3–18 / 3–17` | `-2 / +1 / +1 / +2 / -1 / 0` | `14 / 20 / 17 / 19 / 19 / 17` | Any | **Flying** |
| **Stone Giant** | `9–18 / 3–17 / 3–17 / 3–16 / 6–18 / 3–18` | `+3 / -2 / -2 / -2 / +1 / 0` | `21 / 14 / 19 / 15 / 15 / 18` | Extremely Evil only | `21` STR cap, `19` CON cap |
| **Frost Giant** | `9–18 / 3–17 / 3–17 / 3–16 / 6–18 / 3–18` | `+3 / -2 / -2 / -2 / +1 / 0` | `21 / 14 / 19 / 15 / 15 / 18` | Extremely Evil only | **Coldshield** (innate), `21` STR cap |
| **Fire Giant** | `9–18 / 3–17 / 3–17 / 3–16 / 6–18 / 3–18` | `+3 / -2 / -2 / -2 / +1 / 0` | `21 / 14 / 19 / 15 / 15 / 18` | Extremely Evil only | **Fireshield** (innate), `21` STR cap |
| **Cloud Giant** | `9–18 / 3–17 / 3–17 / 3–16 / 6–18 / 3–18` | `+3 / -2 / -2 / -2 / +1 / 0` | `21 / 14 / 19 / 15 / 15 / 18` | Extremely Evil only | **Flying**, `21` STR cap |
| **Storm Giant** | `9–18 / 3–17 / 3–17 / 3–16 / 6–18 / 3–18` | `+3 / -2 / -2 / -2 / +1 / 0` | `21 / 14 / 19 / 15 / 15 / 18` | Extremely Evil only | **Energyshield** (innate), `21` STR cap |

> **World Races Note:** Internally, the world defines **60 race IDs** (`0–59`). The remaining 34 races—such as Dragon, Undead, Elemental, Planar, Golem, Mindflayer, Gargoyle, Treant, Troll, Ogre, Bugbear, Gnoll, Kobold, Quickling, Underworld, Heaven, Demi, and Sherrinpip—belong to monsters and polymorph/shift forms rather than character creation. Certain spells and skills also check racial groups (for example, `IsAnimal` matches Reptile, Marine, and Herbivore).

### Allowed Classes & Multiclass Combinations by Race

| Race | Single Classes | Dual / Triple Classes |
| :--- | :--- | :--- |
| **Human** | Warrior, Paladin, Ranger, Mage, Cleric, Druid, Thief, Bard, Psionist, Monk | *(None at creation — pure classes only)* |
| **Elf** | Warrior, Ranger, Mage, Cleric, Thief, Psionist, Monk | Warrior/Mage, Warrior/Thief, Mage/Thief, Warrior/Thief/Mage |
| **Forest Elf** | Warrior, Ranger, Mage, Cleric, Thief, Psionist, Monk | Ranger/Cleric, Warrior/Mage, Warrior/Thief, Mage/Thief, Warrior/Thief/Mage |
| **Drow** | Warrior, Mage, Cleric, Thief, Psionist | Warrior/Mage, Mage/Thief, Warrior/Thief/Mage |
| **Half Elf** | Warrior, Ranger, Mage, Cleric, Druid, Thief, Bard, Psionist, Monk | Warrior/Cleric, Warrior/Thief, Warrior/Mage, Cleric/Mage, Thief/Mage, Warrior/Mage/Cleric, Warrior/Mage/Thief |
| **Dwarf** | Warrior, Cleric, Thief | Warrior/Thief, Warrior/Cleric |
| **Hobbit** | Warrior, Cleric, Thief | Warrior/Thief |
| **Gnome / Goblin** | Warrior, Cleric, Thief | Warrior/Cleric, Warrior/Thief, Cleric/Thief |
| **Doppleganger** | **Shapeshifter** *(only)* | *(None)* |
| **Half Orc** | Warrior, Mage, Cleric, Thief, Bard, Psionist, Monk | Thief/Cleric, Thief/Mage, Warrior/Thief, Warrior/Mage, Warrior/Cleric |
| **Orc** | Warrior, Mage, Cleric, Thief, Psionist | Cleric/Thief, Warrior/Thief, Warrior/Mage |
| **Pixie** | Cleric, Druid, Mage, Thief | Cleric/Thief, Thief/Mage, Cleric/Mage |
| **Avian** | Cleric, Druid, Mage, Bard, Thief, Ranger, Psionist | Cleric/Mage, Bard/Thief |
| **Canis** | Warrior, Ranger, Thief, Monk, Bard | Warrior/Thief |
| **Felis** | Cleric, Druid, Mage, Bard, Psionist, Monk | Cleric/Mage |
| **Reptile** | Warrior, Ranger, Thief, Druid | Warrior/Thief |
| **Minotaur** | Warrior, Cleric, Thief, Mage | Warrior/Cleric, Warrior/Thief, Cleric/Thief, Warrior/Mage, Mage/Thief, Cleric/Mage, Warrior/Thief/Mage, Warrior/Mage/Cleric, Mage/Cleric/Thief |
| **Skexie** | Mage, Cleric, Thief, Ranger, Druid | Cleric/Thief, Mage/Thief, Cleric/Mage |
| **Cyclops & All 5 Giants** | Warrior, Mage, Cleric, Thief | *(None)* |

---

## The 11 Playable Classes

Each class has a single-letter shortcut used with `practice <letter>` and god commands (note **`k`** for Paladin/Knight, **`s`** for Psionicist, **`h`** for Shapeshifter, and **`o`** for Monk).

### Class Comparison Table

| Class | Code | Minimum Stats | Alignment | Base HP/Lvl (`usual`) | Mana/Lvl | Max Melee Skill | THAC0 Rate (Lvl 1–69) | Magic / Songs |
| :--- | :---: | :--- | :--- | :---: | :---: | :---: | :--- | :--- |
| **Mage** | `m` | INT 9 | Any | `16` | `+10` | `melee1` | `35 - (L-1)/5` | 57 spells |
| **Cleric** | `c` | WIS 9 | Any | `19` | `+8` | `melee5` | `35 - (L-1)/4` | 50 spells |
| **Warrior** | `w` | STR 9, CON 9 | Any | `23` | `0` | `melee10` | `max(1, 35 - (L-1))` | None |
| **Thief** | `t` | INT 9, DEX 9 | Any | `18` | `0` | `melee8` | `35` (1–3), `34 - (L-1)/3` | None |
| **Paladin** | `k` | STR 9, WIS 9, CON 9, CHA 9 | Extremely Good (`+1000`) | `25` | `+5` | `melee8` | `max(1, 35 - (L-1))` | 15 spells + Auras |
| **Druid** | `d` | INT 9, WIS 9 | Any | `18` | `+6` | `melee5` | `35 - (L-1)/4` | 36 spells + Brew |
| **Psionicist** | `s` | INT 9, WIS 9, CON 9 | Any | `19` | `+8` | `melee5` | `35 - (L-1)/5` | 5 spells + 23 psi skills |
| **Ranger** | `r` | STR 9, WIS 9, DEX 9 | Any | `22` | `+4` | `melee8` | `35 - (L-1)/2` (≤40), `max(1, 34 - (L-1)/2)` | 11 spells |
| **Shifter** | `h` | WIS 9, DEX 9 | Any | `18` | `+6` | `melee5` | `35` (1–3), `34 - (L-1)/3` | 3 spells + 14 shift skills |
| **Monk** | `o` | STR 9, WIS 9, DEX 9, CON 9 | Any | `26` | `+7` | `melee7` | `max(1, 35 - (L-1))` | 17 spells + Charge/Fury |
| **Bard** | `b` | WIS 9, DEX 9, CHA 9 | Any | `19` | `+7` | `melee8` | `max(1, 35 - (L-1))` | 15 songs (`sing`) |

*At level 70+, every class's base THAC0 drops to `0`. See [Combat and Equipment](Combat-and-Equipment.md) for full hit-roll, armor class, and melee attack count mechanics.*

### Saving Throw Progression by Class

Every character has five saving throws (**Paralysis**, **Rod**, **Petrification**, **Breath**, **Spell**). Each starts at `18` and improves by `1` (lower is better) every `N` levels according to the table below:

| Class | Paralysis | Rod | Petrification | Breath | Spell |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Mage** | 11 | 8 | 9 | 31 | 10 |
| **Cleric** | 8 | 12 | 9 | 31 | 9 |
| **Warrior** | 8 | 12 | 9 | 31 | 9 |
| **Thief** | 31 | 8 | 11 | 11 | 8 |
| **Paladin** | 8 | 8 | 17 | 10 | 12 |
| **Druid** | 8 | 12 | 11 | 8 | 17 |
| **Psionicist** | 9 | 10 | 8 | 17 | 11 |
| **Ranger** | 8 | 10 | 17 | 8 | 12 |
| **Shifter** | 8 | 13 | 8 | 9 | 17 |
| **Monk** | 9 | 9 | 17 | 12 | 8 |
| **Bard** | 8 | 10 | 10 | 10 | 17 |

*Multiclass characters always use the **best** (lowest) saving throw among all their classes.*

### Class Profiles

- **Mage (`m`)**: The premier arcane spellcaster with the largest spellbook (57 spells) and highest mana growth (`+10`/level). Mages command elemental direct damage (`fireball`, `flamestrike`, `electrocute`), room-wide nukes (`ice storm`, `chain electrocution`, `acid rain`, `lava storm`), all five elemental wards, multiple reactive shields (`fireshield`, `elecshield`, `coldshield`, `vampshield`), summoning (`monsum`, `conjure elemental`), `polymorph self` (66 monster forms), `astral walk`, and `enchant weapon`. Fragile in melee (`melee1` max, base HP `16`).
- **Cleric (`c`)**: Master of healing, divine protection, and anti-undead magic (50 spells, `+8` mana/level). Clerics provide `heal`, pure-class `group heal`, `empathic heal`, `resurrection`, `sanctuary`, `mana` transfer, `word of recall` / `group recall`, `heroes feast`, and potent offensive divine spells (`rupture`, `implode`, `disintegrate`, `poison gas`). Solid durability (`melee5`, base HP `19`).
- **Warrior (`w`)**: Unmatched melee specialist with no magic, the only class reaching `melee10` (up to 11 base swings per round before haste or dual wield), and fast THAC0 scaling. Warriors master `kick`, `bash`, `rescue`, `berserk`, `disarm`, `dual wield`, `sblock`, `spunch`, `doorbash`, `throw`, `blind fighting`, and `flail`.
- **Thief (`t`)**: Agile stealth and precision fighter (`melee8`, no magic) built around `backstab`, `circle`, `hide`, `sneak`, `steal`, `pick lock`, `palm`, `feint`, `trip`, `gouge`, `divert`, `quick draw`, `search`, `dual wield`, and the pure-class `balance` skill. Pure thieves also gain enhanced item `identify`/`appraise` insight.
- **Paladin (`k`)**: Holy warrior requiring Extremely Good alignment (`+1000`) and high base HP (`25`). Combines warrior-grade THAC0 (`melee8`, `bash`, `kick`, `hrescue`, `sblock`, `spunch`, `doorbash`) with divine spells (`cure`, `true sight`, `regenerate`, `group recall`, `energyshield`, `moveshield`), `layhands`, `warcry`, `potionblessing`, and the signature **Paladin Aura** system (8 toggleable pulsing auras). Paladins also receive a 75% discount at Clan Alignment Altars (`500,000` gold instead of `2,000,000`).
- **Druid (`d`)**: Nature caster and potion brewer (36 spells, `+6` mana/level, `melee5`) wielding weather and earth magic (`wind storm`, `geyser`, `earthquake`, `call lightning`, `creeping doom`), `tree` form, `nature walk`, cooperative `enforest` rites, `tan`, and **`brew`** (28 druidic potions including dragon breaths and shields). **Wilderness Bonus:** In outdoor wilderness sectors (Field, Forest, Hills, Mountain—and Desert for HP), Druids recover **25% of their maximum HP, mana, and movement** per game hour!
- **Psionicist (`s`)**: Mentalist with 5 spells and 31 skills (`+8` mana/level, `melee5`), including telekinesis (`constrict`, `thought throw`, `blast`, `brainstorm`), travel (`lesser gate`, `greater gate`, `scry`), utility (`vanish`, `levitate`, `spell shield`, `canibalize`, `drain mana`, pure-class `great sight`), cooperative `probe`, and the devastating 3-wave `pulse`. **Meditation Bonus:** Resting/sitting with `meditate` active in wilderness sectors grants bonus HP, mana, and movement recovery.
- **Ranger (`r`)**: Wilderness skirmisher (`melee8`, base HP `22`, `+4` mana/level) pairing combat skills (`thrust`, `archery`, `feint`, `stun`, `disarm`, `sblock`, `track`, `ration`, `tan`, `befriend`) with nature spells (`camouflage`, `petrify`, `web`, `harden weapon`, `acidshield`, `poisonshield`). **Wilderness Bonus:** Rangers gain **+12.5% (`+1/8`)** extra HP, mana, and movement recovery in wilderness sectors.
- **Shapeshifter (`h`)**: Exclusive to **Dopplegangers** (`+6` mana/level, `melee5`). Masters of biological transformation who absorb monster corpses and samples (`shift`, `sample`), morph into liquid pools or cocoons (`melt`, `cocoon`), form weapons and armor from their own flesh (`form`, `plate`, `wings`, `gills`, `chameleon skin`, `limb`), grapple foes (`bind`, `contract`), and detonate with `explode`. See [Spells and Skills](Spells-and-Skills.md#shapeshifter-arts).
- **Monk (`o`)**: Disciplined martial artist with the **highest base HP gain (`26`)**, fast warrior-tier THAC0 (`melee7`), `+7` mana/level, healing and elemental magic (17 spells including pure-class `group heal`, `stone skin`, `moveshield`, `poisonshield`), and martial arts (`mkick`, `charge elements`, `gattack`, `taunt`, `pinch`, pure-class `fury`, `berserk`, `hide`, `sneak`). Monks also share the Psionicist wilderness `meditate` recovery bonus, and Monk-only abilities are hidden from mortal `allspells`/`allskills` listings.
- **Bard (`b`)**: Musical fighter-enchanter (`melee8`, fast THAC0, `+7` mana/level) who **sings** (`sing '<song>'`) while holding a musical instrument instead of casting standard spells. Bards buff allies (`inspire`, `haste`, `blur`, `fly`), disable foes (`lullabye`, `terror`, `despair`, `slow`, `silence`, `friends`, `suggestion`), unravel room magic (`unweave`), and eventually sing elemental shields (`coldshield`, `fireshield`, `poisonshield`).

---

## Pure-Class, Multiclassing & Reincarnation (Remort)

### Pure-Class Advantages

Single-class (`pure`) characters receive distinct mechanical benefits over multiclass characters:
- **Full Experience Rate**: `100%` XP gain (vs. `75%` for dual-class and `65%` for triple-class).
- **Full Hit Point & Practice Growth**: No division across class count.
- **Pure-Class Exclusive Abilities** (marked `PURE_CLASS`):
  - **Psionicist (Lvl 12)**: `great sight`
  - **Thief (Lvl 17)**: `balance`
  - **Monk (Lvl 44)**: `fury`
  - **Cleric (Lvl 69) / Monk (Lvl 80)**: `group heal`
- **Pure-Class Equipment**: Gear flagged `PURE_CLASS` can only be worn by a pure member of that specific class.
- **Combat & Spell Scaling**: Pure casters deal higher damage/healing dice on several spells, pure Dual Wielders gain improved off-hand chances, and certain skills auto-succeed on `KnownOrPure` checks.

### Multiclass Rules

Multiclass characters advance each of their classes **independently** at each class's respective guildmaster:
- **Experience Modifier**:
  - 1 class: `100%` XP gained (max `999,999,999` per gain)
  - 2 classes: `75%` (`× 3/4`) XP gained
  - 3+ classes: `65%` (`× 13/20`) XP gained
  - *Exception:* Beginners whose highest level is below `5` receive **2× XP** before class scaling; XP earned from **healing** is never reduced for multiclassing!
- **Hit Point Gain**: Under the current HP rule (`hpsystem = 1`), HP gained per level is `2 * CON_bonus + class_usual + random(0..=32) - 16`, then for `count > 1` classes reduced to `more / count + count - 1` (minimum `1`).
- **Practice Gain**: Wisdom practice gains are divided by `count` (minimum `1` per level, vs. minimum `2` for pure classes, until you hold `110+` stored practices; hard cap `120`).
- **Priority Orders**:
  - **Best Magic Class** (determines cast level and whether you `cast` vs `sing`): `Mage > Cleric > Druid > Psionicist > Bard > Shifter > Paladin > Ranger > Monk > Thief > Warrior`.
  - **Best Fighting Class** (determines THAC0): `Warrior > Paladin > Monk > Cleric > Ranger > Bard > Thief > Mage > Shifter > Psionicist > Druid`.
  - **Max Mana Class** (first owned class sets mana/level): `Mage (10) > Cleric (8) > Psionicist (8) > Bard (7) > Druid (6) > Paladin (5) > Ranger (4) > Shifter (6) > Monk (7)`.
  - **Saving Throws**: Always uses the single best saving throw across all of your classes.

### Reincarnation (Remort)

A **pure-class** mortal who reaches **level 125** can be reincarnated (remorted) into a dual-class character by a Lord-level or higher immortal (`reincarnate <player> <new_class>`):
- Adds the chosen second class (must not already be owned).
- Resets both classes to **level 1**, experience to **0**, and practices to **0**.
- Unequips all worn gear into inventory.
- Reduces base `STR`, `INT`, `WIS`, `DEX`, and `CON` by **half** (exceptional strength to `1`; **Charisma is unchanged**), reduces max HP to **1/10**, and reduces bonus mana and current mana to **1/5**.

---

## Levels, Experience, Practices & Vital Formulas

### Leveling & Experience Table

Mortal characters can advance up to **level 125** (`HIGHEST_MORTAL`) in each of their classes by visiting an appropriate class guildmaster and typing **`gain`**.

- **Experience Cap**: You can never store more experience than `for_next(lowest_level) + for_next(lowest_level + 1) - 1`. Excess XP beyond this cap is wasted until you `gain` a level.
- **Solo Kill Cap**: Killing a monster alone (not in a group) awards at most **250,000 XP** per kill.
- **Idle XP**: Characters idling away from action trickle `+1,200` XP per game hour.
- **Death Penalty (Levels 2–125, outside Arenas)**:
  - Dying costs **experience only** (no levels are lost). If you had more XP than needed for the next level of your highest class, your XP drops to `for_next(highest) - 1`; otherwise it drops to `0`. Level 1 characters and immortals lose no XP.
  - Up to level 125, gold carried in hand is moved to your bank on death. Up to level 90 (or on any PK or lightning death), a demon carries your corpse to the **Morgue** (`#3032`).
  - A Cleric casting **`resurrection`** on your corpse restores the exact XP lost on that death.

#### Selected Experience Milestones (`for_next`)

| Current Level → Next | XP Required | Current Level → Next | XP Required |
| :--- | ---: | :--- | ---: |
| 1 → 2 | 10 | 50 → 51 | 11,980,000 |
| 2 → 3 | 800 | 60 → 61 | 20,906,660 |
| 5 → 6 | 12,500 | 75 → 76 | 46,106,660 |
| 10 → 11 | 100,000 | 90 → 91 | 92,506,660 |
| 20 → 21 | 800,000 | 100 → 101 | 139,569,069 |
| 30 → 31 | 2,700,000 | 110 → 111 | 202,469,069 |
| 40 → 41 | 6,400,000 | 124 → 125 | 321,869,069 |

### Practicing & Buying Practices

Visit your class guildmaster (see [Guilds and Clans](Guilds-and-Clans.md#part-1-class-guilds-training-halls-guildmasters--guards)) and type **`practice`** to list available skills/spells or **`practice <name>`** to spend 1 practice session. Anywhere in the world, type **`practice <class_letter>`** (e.g., `practice m`) to review your progress.

- **Practices per Level (by Wisdom)**: WIS 0–4: `0`; WIS 5–12: `1`; WIS 13–16: `2`; WIS 17: `3`; WIS 18–21: `4`; WIS 22–25: `5` (pure classes get at least `2` per level when holding fewer than `110` practices; multiclass get at least `1`; hard cap `120`).
- **Proficiency Gain per Lesson (by Intelligence)**:
  - INT 1–9: `4%–12%` · INT 10–11: `14%–16%` · INT 12–13: `20%` · INT 14–15: `25%` · INT 16–17: `32%` · INT 18: `49%` · INT 19: `52%` · INT 20: `55%` · INT 21–25: `60%–80%`.
- **Mastery Caps**: Guildmasters teach skills up to **`90%`** and spells/songs up to **`95%`**.
- **Buying Extra Practices**: At the **Statue of Rick** in Fountain Square, type `list` or `buy practices` to trade **1,000,000 XP** for **+1 practice session** whenever you currently hold **30 or fewer** practices.

### Vital Maximums & Regeneration

- **Max Hit Points**: Accumulated level gains + equipment/effect modifiers + age curve bonus (`+2` under 15, scaling up to `+17` at age 30, tapering to `+3` past 100).
- **Constitution HP Bonus per Level (`BY_CONSTITUTION`)**: CON 0–6: `-7` to `-1`; CON 7–14: `0`; CON 15: `+1`; CON 16–17: `+2`; CON 18–19: `+3`; CON 20: `+4`; CON 21–25: `+5` (multiplied by `2` under the modern HP rule).
- **Max Mana**: `100 + (level × class_mana_rate) + gear/effects`.
- **Max Movement**: `100 + age + sum(all_class_levels) + race_mod + gear/effects` (`+25` for Elves, `-30` for Dwarves).
- **Hourly Recovery**: Sleeping, resting, and sitting accelerate HP, mana, and movement recovery; fighting halts base HP/move regen; hunger, thirst, or poison reduces gains to `1/4`. Offline rest while logged out recovers at **2×** the in-game sleeping rate.

---

## See Also

- [Spells and Skills](Spells-and-Skills.md) — Complete spell, song, skill, aura, and shapeshifting reference
- [Combat and Equipment](Combat-and-Equipment.md) — Attack counts, THAC0, armor class, dual wield, and gear restrictions
- [Guilds and Clans](Guilds-and-Clans.md) — Class guild halls, guildmasters, player guilds, and clan keeps
- [Getting Started](Getting-Started.md) — First steps, login menu, and newcomer survival
- [Glossary](Glossary.md) — Core MUD terminology and Thieves' World concepts
