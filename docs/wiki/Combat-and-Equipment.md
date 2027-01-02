# Combat and Equipment

[Home](Home.md) · [Getting Started](Getting-Started.md) · [Command Reference](Command-Reference.md) · [Classes and Races](Classes-and-Races.md) · [Spells and Skills](Spells-and-Skills.md) · [Web Client Manual](Web-Client-Manual.md) · [Glossary](Glossary.md)

This guide explains how TwilightMUD resolves melee and ranged combat, positions, hit rolls, damage mitigation, escape mechanics, death and corpse recovery, PvP duels, and all 19 equipment slots.

---

## Combat Loop and Timing

TwilightMUD runs on a deterministic pulse loop:

| Interval | Pulses | Real Time | What Happens |
| :--- | :---: | :---: | :--- |
| Server Pulse | 1 | 0.25 s | Input, player commands, output, GMCP updates, prompts |
| **Combat Round** (`PULSE_VIOLENCE`) | **12** | **3.0 s** | Every active fighter takes one melee turn; charging mobs advance |
| Drained Life / Poison | 11 | 2.75 s | Life-drain ticks |
| Game Hour | 300 | 75.0 s | HP/Mana/Move regeneration, hunger/thirst, zone resets |

### Turn Order and Engagement

- **LIFO Turn Order:** Each combat round resolves fighters in **last-in, first-out** order—the character who joined combat most recently strikes first. Anyone who starts fighting mid-round waits until the next round; anyone who stops fighting or dies mid-round loses their remaining turn.
- **Starting a Fight:** Typing `kill <target>` or `hit <target>` delivers an immediate opening swing and places you on a **14-pulse** (`1 round + 2 pulses`) command wait.
- **Automatic Unstealthing:** Starting a fight or dealing damage immediately strips `INVISIBLE`, `SNEAK`, `HIDE`, and disguises.
- **Peaceful Rooms:** You cannot initiate combat in rooms flagged `PEACEFUL` (unless immortals globally lift peace).
- **Crowding Limits:**
  - At most **25** attackers can engage a single target simultaneously, and you cannot attack a new foe while 25 attackers surround you.
  - A struck target only auto-retaliates if the attacker currently has **5 or fewer** opponents.
  - `assist <ally>` refuses if **6 or more** fighters are already crowding that engagement.
  - Special maneuvers impose tighter caps: `rescue`/`taunt` (max 3 on target), `backstab`/`circle`/`kick`/`disarm` (max 4), and `bash`/`trip`/`feint`/`fury`/`divert` (max 6).

---

## Positions and Hit-Point Thresholds

Every character occupies one of ten ordered positions. From `Stunned` downward, wounds dictate your state; from `Sleeping` upward, you (or combat) choose it.

| Order | Position | HP Threshold | Combat & Action Rules | Hourly Recovery Bonus |
| :---: | :--- | :--- | :--- | :--- |
| 0 | **Dead** | `<= -11` | Triggers death processing immediately. | None |
| 1 | **Mortally Wounded** | `-10` to `-6` | Helpless; **auto-hit** in combat; no natural recovery. | None |
| 2 | **Incapacitated** | `-5` to `-3` | Helpless; **auto-hit** in combat; no natural recovery. | None |
| 3 | **Stunned** | `-2` to `0` *(or paralyzed/stunned with `>= 1` HP)* | Helpless; **auto-hit** in combat; only `Dead`/`Stunned`-tier commands allowed. | Base only |
| 4 | **Sleeping** | `>= 1` | **Auto-hit** in combat; must `wake` before standing or moving. | **+50%** HP/Move, **+100%** Mana |
| 5 | **Resting** | `>= 1` | **Auto-hit** in combat; can look, speak, eat, drink, equip, and use info commands. | **+25%** HP/Move, **+50%** Mana |
| 6 | **Sitting** | `>= 1` | **Auto-hit** in combat; can cast spells, open/close doors, `examine`, and `appraise`. | **+12.5%** HP/Move, **+25%** Mana |
| 7 | **Fighting** | `>= 1` | Active combat stance; can use combat maneuvers, `flee`, `retreat`, `enter`. | **0** base HP/Move regen |
| 8 | **Standing** | `>= 1` | Normal upright state; required for walking, `run`, `backstab`, `mount`, shops, and inns. | Base HP/Move, +1/64 Mana |
| 9 | **Mounted** | `>= 1` | Riding a steed; must `dismount` to sit/rest/sleep. | Base (as standing) |

> **Paralysis:** While `PARALYSIS` is active, regaining HP above 0 cannot lift you past `Stunned`, and any command requiring a posture above `Stunned` is refused.

> **Mounted Combat:** Every swing while mounted tests your `Ride` skill (`-5` penalty for the rider, `-10` when the mount attacks). Taking damage tests `Ride` again (`-damage / 2` when the rider is hit, `-damage` when the mount is hit). Failing throws you off into a `Sitting` position with a **2-round** delay. Tactical skills such as `bash`, `trip`, `kick`, `backstab`, `disarm`, `feint`, `fury`, and `gouge` cannot be used while mounted.

---

## Hit Resolution, Armor Class, and Avoidance

Before any damage is rolled, each melee blow passes through three gates:

### 1. Automatic Hits

If the defender is **paralyzed**, caught in a **Web**, or in a position **below `Fighting`** (`Sitting`, `Resting`, `Sleeping`, `Stunned`, `Incapacitated`, or `Mortally Wounded`), the blow hits automatically—skipping avoidance and Armor Class.

### 2. Active Avoidance (Checked in Order)

If the defender can defend themselves, three active defenses are checked before the hit roll:

1. **Illusion (`ILLUSION`):** Rolls `1..=(defender_level / 10)` against `1..=5`; a match strikes an illusion instead.
2. **Shield Block:** Requires an item in slot `[11] <worn as shield>` and the `Shield Block` skill. Rolls `1..=(defender_level / 20)` against `1..=5`.
3. **Dodge:** Available via the `Dodge` skill or the `DODGE` spell (the spell counts as 100% learned). Base avoidance is **40%**, scaled by:
   - `DEX / 18` when defender DEX `<= 18`
   - `learned / 100` (for the skill)
   - Level-gap factor `(10 - max(0, attacker_level - defender_level)) / 10` (if the attacker is more than 11 levels higher, base drops to 10%).

Avoiding a blow still initiates combat if either fighter was not yet engaged (within crowd limits).

### 3. The To-Hit Roll and Armor Class

If not avoided, the engine computes a percentage hit threshold (`chance_to_hit`, rolled as `1..=100 < chance`):

```text
levels    = (min(attacker_lvl, 125) - min(defender_lvl, 125)) * 80 / 100
skill     = attacker_hitroll / 5
quickness = attacker_DEX - defender_DEX
armor     = clamp(defender_AC / 10, -20, 20)
crowd     = 4 + defender_attackers

chance    = (60 + levels + skill + quickness + armor) * 5 / crowd
```

- **Lower AC is better:** `score` displays your Armor Class (with Dexterity bonus) on a scale from **`+20`** (naked) down to **`-100`** (heavily armored). Inside the hit formula, `AC / 10` is clamped to `[-20, +20]`.
- **Crowd penalty:** Because `crowd = 4 + defender_attackers`, piling many attackers onto a single target lowers everyone's individual accuracy.
- **Blindness:** Blind attackers have their `chance` **halved** unless their `Blind Fighting` skill succeeds (`1..=101 <= learned`).
- **Minimum hit chance:** Every blow always has at least a **2%** chance to connect (`chance.max(2)`).

---

## Attacks per Round, Dual Wield, and Ranged Combat

### Main-Hand Attacks per Round

- **Players:** Start with **1** base attack, plus **+1** attack for each of the 11 `Melee` skills (`Melee1`–`Melee11`) that succeeds on a `1..=101 < learned` roll. Class training ceilings differ (see [Classes and Races](Classes-and-Races.md) and [Spells and Skills](Spells-and-Skills.md)):
  - **Warrior:** up to 10 melee skills
  - **Bard, Paladin (Knight), Ranger, Thief:** up to 8
  - **Monk:** up to 7
  - **Cleric, Druid, Psionicist, Shifter:** up to 5
  - **Mage:** 1 attack
- **Shifter `Limb`:** Adds up to 3 extra bonus-attack checks (unlocking at Shifter levels 0, 50, and 100).
- **Haste:** Adds `clamp(own_attacks / 2, 1, 2)` extra attacks.
- **Slow:** Halves total attacks, rounding up `(total + 1) / 2` (always at least 1 if you had positive attacks).
- **Monsters & Shapes:** Monsters use their template attack count and ignore `Haste`/`Slow`. Polymorphed players use their shape's base attacks but still benefit from `Haste`/`Slow` and bonus attacks.

### Dual Wield (`OffHand`)

Warriors and Thieves with the `Dual Wield` skill can swing with their off-hand (`Slot::Held`) after main-hand strikes:

- **Requirements:** `Dual Wield` skill `> 0`, **no shield** equipped, and slot `[17] <held>` must contain either a weapon (weighing at most **half** your max wield weight) or be empty (allowing occasional off-hand punches at half trigger chance). Two-handed weapons in `[16]` block using `[17]` completely.
- **Off-hand attack cap:**
  - **Pure (single-class):** `main_attacks / 2`
  - **Multiclass:** `1` (if `main_attacks <= 2`) or `2` (if `main_attacks > 2`)
- **Trigger chance:** `clamp((DEX - 12) * 3 + dual_wield_learned, 0, 95)`. Halved when `main_attacks` is `1` or `3`, and halved again if the off-hand is empty.

### Ranged Combat (`notch`, `fire`, `throw`)

- **Loading (`notch <missile>`):** Wield a projectile weapon (`FireWeapon`) and notch a matching-caliber missile into slot `[18] <loaded>`. Requires `STR + (STR% / 3) >= bow_pull` and incurs a **1-round** delay.
- **Firing (`fire <target> [dir]`):** Launches the loaded missile across open rooms up to the weapon's range (cannot fire into the same room or into a `PEACEFUL` room).
- **Throwing (`throw <item> <target> [dir]`):** Hurls a carried `THROW`-flagged item into an adjacent room.
- **Ranged Resolution:** Uses a 1d20 THAC0 roll incorporating class combat progression, strength aim, `2 × hitroll`, a `+2 × rooms` distance penalty, and a `+5` penalty against sitting/prone targets. Damage rolls `(missile_dice)d(attacker_level)`. Firing/throwing does not lock the shooter into melee, but struck monsters immediately develop hatred and **charge** toward you next round if you are in line of sight!

---

## Damage Pipeline, Elements, Wards, and Criticals

### Base Damage Roll

- **Weapon or Bare Hands:** Rolls `NdS` from your wielded weapon (or bare-handed dice if unarmed), adds your Strength damage bonus and gear `damroll`. If a weapon has `0` damage sides, it deals `1` base damage and **snaps into scraps** on impact.
- **Berserk:** Adds `+level%` damage to melee rolls (`points * level / 100`).
- **Backstab / Circle:** Multiplies the rolled weapon dice (not flat STR/damroll bonuses) by your Thief-level multiplier—scaling from **1×** (levels 0–9) up to **22×** (levels 122–125). Requires a piercing/stabbing weapon against a non-`HUGE`, unmounted target.

### Damage Modifiers (Exact Application Order)

Every blow, skill, or spell passes through these stages in order:

1. **Universal Wards (`Sanctuary` and `Tolerance`):** Applied sequentially; both stack.
   - Against blows/spells: each ward reduces damage to **2/3** for players and **1/2** for monsters (both active = `4/9` for players, `1/4` for monsters).
   - Against elemental shields: each ward halves damage (minimum 1).
   - Against traps: `Sanctuary` halves trap damage even for players.
2. **Stamina & Desperation (`Feels`):**
   - **Exhausted** (movement `< 15%` of max): outgoing damage reduced to **2/3**.
   - **Desperate** (HP `<= 100` *and* `< 15%` of max): outgoing damage boosted to **3/2** (`LOW HIT POINTS!! You fight HARDER!`).
3. **Underwater Modifiers:** Inside `Underwater` rooms:
   - **Fire** and **Acid** deal **1/2** damage.
   - **Cold** and **Electricity** deal **2×** damage.
4. **Immunities, Resistances, and Susceptibilities:** Checked across 10 harm types (`Fire`, `Cold`, `Electricity`, `Energy`, `Blunt`, `Pierce`, `Slash`, `Acid`, `Poison`, `Drain`):
   - **Immune:** `1/20` (5%) damage
   - **Resistant:** `1/2` (50%) damage
   - **Susceptible:** `2×` (200%) damage
   - *(Priority if multiple flags are set: Immune > Resistant > Susceptible.)*
5. **Magical Weapon Skin (`IMM_NONMAG`, `IMM_PLUS1`–`IMM_PLUS4`):**
   - **Spells and skills** bypass skin completely.
   - **Monster/shape attacks** bypass skin if `level > 3 × tier + 1` (else `0` damage).
   - **Player weapons** bypass skin if the weapon's own `hitroll` bonus exceeds the tier (`+1` beats `NONMAG`, `+2` beats `PLUS1`, …, `+5` beats `PLUS4`). An under-enchanted weapon deals `1/20` damage; bare hands deal `0`.
6. **Critical and Severe Hits:** Non-ranged hits (excluding `Pulse`) roll `1..=60`:
   - Roll **`50`:** **Critical Hit** (`1.5×` damage).
   - Roll **`55`:** **Severe Wound** (`2×` damage).
7. **Elemental Shields:** Nine offensive shields (`Fire`, `Electric`, `Cold`, `Poison`, `Energy`, `Acid`, `Vampire`, `Mana`, `Move`) trigger on the **attacker's** hits—each rolls a **1-in-5** chance per blow, adding `(attacker_level)d3` (or `d1` for Move shield) modified by target wards, immunities, and water. `Vampire` heals the attacker for half the damage dealt, `Mana`/`Move` drain and replenish those pools, and `Poison` has a 1-in-10 chance to poison the victim.
8. **Despair:** An attacker affected by `DESPAIR` deals **1/2** final damage.
9. **Weapon Spell Procs:** A positive weapon hit (`Strike != Hit`) on a surviving target has a **2-in-10 (20%)** chance to fire any spells embedded on the weapon.

### Sizing Up Foes and Reading Combat Output

- Use **`consider <mob>`** before attacking to compare level difference, remaining HP, 10-swing average damage, and whether the monster has special procedures.
- Melee messages scale through **50+ descriptive tiers**—from *tickle* (1–2), *nick* (3–5), and *barely scratch* (6–7), up through *massacre* (100–199), *pulverize* (200–299), *annihilate* (300–399), *obliterate* (400–499), *stagger* (500–599), *brutally maul* (600–699), *demolish* (700–799), *pulpify* (800–899), *liquefy* (900–999), and all the way to rainbow *DESTROY* at `2200+` HP.

---

## Escaping Combat: Flee, Retreat, and Wimpy

### `flee`

- Rolls a **2-in-9** base panic failure chance (`PANIC! You couldn't escape!`), then tests up to **3** random directions in combat (**6** outside combat) for an open, non-`DEATH` exit.
- **Blockers:** Impossible while `BERSERK`, `PARALYSIS`-affected, or held by `bind`. If caught in a `Web`, fleeing triggers a `Paralysis` saving throw—failing locks you in place for **10 rounds**.
- **If knocked down** (below `Fighting`), `flee` scrambles you back to your feet with a **4-round** delay instead of leaving the room.
- **XP Penalty:** Players above **level 3** lose experience when fleeing from weaker enemies (fleeing from an equal or stronger foe costs 0 XP).

### `retreat <direction>`

- A Warrior/Monk skill that withdraws in a **chosen** open direction with **no experience loss**.
- Succeeding moves you out of combat with a **3-round** delay; failing leaves you engaged with a **1-round** delay. Blocked by `BERSERK`, `Web`, and grappling.

### `wimpy [hp]`

- Automatically triggers `flee` whenever your HP drops to or below your threshold:
  - `wimpy 0` (default mode): auto-flees below **20% of max HP**.
  - `wimpy <N>`: auto-flees at `<= N` HP.
  - `wimpy` (no argument) or a negative number: toggles wimpy off/on.

---

## Life Protection, Death, Corpses, and the Morgue

### Life Protection

If a non-poison blow would reduce you below 1 HP while you wear an item granting `LIFE_PROT`, that item **shatters in a blinding flash**, negates the killing blow, and instantly recalls you to your home room (or the Portal).

### What Happens on Death

| Death Context | XP / Level Penalty | Gear & Corpse | Where You Go |
| :--- | :--- | :--- | :--- |
| **Standard Death** (levels 2–125) | If you had enough XP to level, XP drops to `1` below the next level; otherwise XP resets to `0`. Title resets. | All worn/carried items go into your corpse (decays in **144 game hours**). Carried gold goes to your bank (up to level 125). | Disconnected to login menu (revived at 1 HP on re-entry). |
| **Level 1 or Immortal** | None. | Same corpse rules for mortals. | Standard re-entry. |
| **Arena or Free-for-All PvP** | **None.** | **Keep all gear** (no corpse). Blind/Paralyze/Poison cleared. | Revived immediately at the Portal (`#3001`) with 1 HP. |
| **Death Trap (`ROOM_DEATH`)** | No XP loss. | **No corpse:** all gear drops directly onto the trap room floor. Mount/rider also die. | Disconnected to menu with prior HP intact. |
| **Chaos Night** | Standard death, except HP/Mana/Move are restored to full on re-entry. | Standard corpse rules. | Standard re-entry. |

- **Resurrection:** A cleric's `resurrect` spell can restore the XP and level lost from your **most recent** death (once per death).
- **The Midgaard Morgue (`#3031`):** If you are **level 90 or below** (or killed in non-arena PvP), a demon ferries your corpse to the Morgue holding room (`#3032`). Visit the Morgue (south of the Cleric guild), `list`, and `buy <yourname>` to reclaim it for `1/10` of its morgue rent value + 1 gold. Only the corpse's owner can buy it back.
- **Crash Protection:** The server keeps a crash-safe disk copy of the **last player corpse** so a crash does not wipe it; the backup is automatically removed as soon as any item is looted from the corpse to prevent item duplication.
- **Warning — Never Rent With a Corpse:** Corpses are **non-rentable**. Always empty your corpse (`get all corpse`) before renting at an inn, or everything left inside will be lost.
- **Monster Corpses & Heads:** Monster corpses decay in **5 game hours**; severed heads (a 1-in-14 death-cry chance) decay in **10 game hours**.

---

## Player-vs-Player (PvP / `pkill`) Rules

Global PvP is governed by one of three modes set by Great Gods (`pkill none`, `pkill clan`, `pkill arena`):

| Mode | Where PvP Applies | Requirements & Rules |
| :--- | :--- | :--- |
| **Off** (`none`) | `ARENA` rooms only | Outside arenas, players cannot attack players. |
| **Clan PvP** (`clan`, default) | Everywhere non-peaceful | Both players must be **level 5+**, in **different guilds/clans**, both opted in with `pkill on`, within **10 levels** of each other, and the attacker must not be an outlaw (`PKILLER`). |
| **Arena PvP** (`arena`) | Everywhere non-peaceful | Free-for-all up to a **100-level** spread (minimum level 5). Victims keep gear and revive at the Portal like an arena. Teammates sharing a `ctf_team` cannot harm each other in melee. |

- **Opting In (`pkill on`):** Requires guild/clan membership (see [Guilds and Clans](Guilds-and-Clans.md)). Once enabled, **only a Great God+ can turn it off** (`pkill off <player>`), though leaving your clan automatically clears it.
- **Pkill Points & Looting:** In Clan PvP, killing an eligible rival awards `max(1, (victim_level - killer_level) / 5 + 1)` pkill points (`pkill stat`) and automatically transfers up to **2 random worn items** from the victim to the killer (skipping cursed `NODROP` items and god-protected `noloot` items).
- **Outlaws (`PKILLER`):** Killing a player illegally flags you as `PKILLER` (blocking further PvP and causing bank tellers to refuse service and potentially summon bounty hunters) until cleared by death or god `absolve`.
- **Pets & Shapes:** Charmed pets and polymorphed shapes are bound by their controlling player's PvP rules.

---

## Equipment Slots and Restrictions

TwilightMUD has **19 numbered equipment slots** (`[0]` through `[18]`). You can inspect them with `equipment` and remove specific slots by number with `remove 1,2` or `remove 16,17`.

| Slot # | `equipment` Label | `wear` Location | Web Client Label | Notes |
| :---: | :--- | :--- | :--- | :--- |
| `0` | `<used as light>` | `light` | Light | Uses 1 hand; lights dark rooms; `hold`/`grab` finds lights even in darkness. |
| `1` | `<worn on finger>` | `finger` | Right finger | First ring slot. |
| `2` | `<worn on finger>` | `finger` | Left finger | Second ring slot. |
| `3` | `<worn around neck>` | `neck` | Neck `[3]` | First neck/amulet slot. |
| `4` | `<worn around neck>` | `neck` | Neck `[4]` | Second neck/pendant slot. |
| `5` | `<worn on body>` | `body` | Body | Chest armor, robes, tunics. |
| `6` | `<worn on head>` | `head` | Head | Helms, hats, crowns. |
| `7` | `<worn on legs>` | `legs` | Legs | Greaves, leggings, pants. |
| `8` | `<worn on feet>` | `feet` | Feet | Boots, shoes, sandals. |
| `9` | `<worn on hands>` | `hands` | Hands | Gloves, gauntlets. |
| `10` | `<worn on arms>` | `arms` | Arms | Sleeves, bracers, vambraces. |
| `11` | `<worn as shield>` | `shield` | Shield | Uses 1 hand; enables `Shield Block` and `spunch`; blocks `Dual Wield`. |
| `12` | `<worn about body>` | `about` | About body | Cloaks, capes, mantles. |
| `13` | `<worn about waist>` | `waist` | Waist | Belts, sashes, girdles. |
| `14` | `<worn on wrist>` | `wrist` | Right wrist | First wrist/bracelet slot. |
| `15` | `<worn on wrist>` | `wrist` | Left wrist | Second wrist/bracelet slot. |
| `16` | `<wielded>` | `wield` | Wielded | Uses 1 hand (or **2** if `TWO_HANDED`); Monks cannot wield weapons. |
| `17` | `<held>` | `hold` | Held | Uses 1 hand; holds wands, orbs, staves, or an off-hand weapon. |
| `18` | `<loaded>` | *(use `notch`)* | Loaded | Projectile currently notched in a wielded `FireWeapon`. |

### Hand Budget, Weight, and Class/Alignment Rules

- **Hand Budget:** Every humanoid has **4** base hand-slots covering `Light`, `Shield`, `Wielded`, and `Held` (Shifters using `Limb` gain `+1` or `+2` extra hands). A `TWO_HANDED` weapon counts as 2 hands, cannot be placed in `Held`, and forbids holding anything in `Held` alongside it.
- **Weight Limit (`heaviest_weapon`):** Your Strength limits the heaviest item you can wield, hold, or use as a light/shield (`1`–`25` lbs; `18/xx` exceptional strength allows `19`–`23` lbs). An **off-hand weapon** in `[17]` may weigh at most **half** your max wield weight.
- **Level Restriction:** Mortals must have `level >= item.level` to pick up or equip an item.
- **Class Restriction:** Items with `ANTI_<CLASS>` flags bar those classes. Items also flagged `PURE_CLASS` invert the rule—only a **single-class** character of that exact class may use them. Shifters under `Form` or `Plate` cannot equip items over formed weapon/armor slots.
- **Alignment Zapping:** Equipping an item incompatible with your alignment zaps you and drops the item immediately to the floor (only immortals in their own body are spared).
- **Cursed (`NODROP`) Gear:** Cannot be removed, dropped, given, junked, donated, or looted on PvP death until uncursed (`Remove Curse`).
- **Quickdraw (`quickdraw <weapon>`):** Swaps your wielded weapon mid-fight. Success chance is `min(DEX, 20) × QuickDraw_skill / 20`; failing unequips your old weapon and adds a **2-round** delay.

---

## Equipment Durability, Damage, and Scraps

Items can suffer wear during combat (`DamageStuff`):

- **Physical Blows:** Every melee hit dealing more than the strike-type threshold has a **25%** chance to test one random worn slot from `[3]` through `[17]`:
  - `Crush` `> 5` · `Pound` / `Smash` / `Smite` `> 10` · `Bite` `> 15` · `Hit` / `Claw` `> 20` · `Slash` `> 30`
  - `Pierce`, `Stab`, `Cleave`, `Whip`, `Sting`, and `Impale` never cause blow-wear.
- **Elemental Area Wear:** `Fire`, `Lightning`, and `Acid` spells, dragon breaths, and auras have a **25%** chance per hit to test **every** item you wear or carry.
- **Item Saving Throws:** Items roll `1d20` (improved by the item's own saving-throw bonuses) against material thresholds.
  - **`HARDEN`** items always save.
  - **`BRITTLE`** items always fail—and worn brittle items also shatter whenever you land a melee hit!
- **What Breaks vs. What Survives:**
  - **Armor and Weapons** are never destroyed by standard combat wear (they only print a wear message like *burned/electrified/crushed/corroded*—except `BRITTLE` items or 0-sided weapons that snap on impact).
  - **Other items** (scrolls, potions, containers, wands, lights, clothing) that fail their save **shatter into scraps** (decaying after 15 game hours). If a container breaks, its contents are tested against the same element and any survivors spill onto the floor.
  - **Protections:** Gear never takes combat wear inside `ARENA` rooms or during Free-for-All PvP, and `SpellBook` items are immune.

---

## Equipment and Effects in the Web Client

When playing in the browser client (see [Web Client Manual](Web-Client-Manual.md)), the server streams your current worn gear and active conditions/spells:

- All **19 equipment slots** map directly onto the Character panel and miniature figure (repeated Neck slots are labeled `Neck [3]` and `Neck [4]` to match `remove`, and unseen/unidentified worn slots are masked without leaking item identity).
- Active spells, skills, and condition flags are grouped into **12 visual effect families** rendered on your miniature and map cue:
  - **Blind** · **Venom** *(poison, acid)* · **Hex** *(curse, despair, paralysis, fear, slow, sleep, vampire shield)* · **Fire** · **Frost** · **Speed** *(haste, berserk, rage, lightning/electric)* · **Halo** *(sanctuary, life protection, continual light, bless)* · **Wings** *(fly, wings)* · **Ward** *(armor, shield, stone skin, spell/energy/mana/move shields)* · **Veil** *(invisible, illusion, blur)* · **Growth** *(regeneration, meditate)* · **Spark** *(other active spells/skills)*.
