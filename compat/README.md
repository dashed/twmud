# Compatibility patches

`tw` applies the `*.patch` files here to a copy of `src/`, in filename order,
before each build; see "Adding a compatibility patch" in the top-level README.
Each patch's header says what was wrong and what changes. Other files here,
such as this one, are not applied.

## Known and left alone

These are known and are not patched, on purpose. Lines are in `src/` as
committed; with the patches applied some of them move by a few lines.

- **Format strings that do not match their arguments.** They print a wrong
  number in a log or error message, and none reads more arguments than it is
  given:
  - `mobprog2.c:4621`: `"Mob % - Error..."`, where `% - E` reads the vnum as a
    double;
  - `mobprog2.c:284, 380, 475, 1967, 3348, 5094, 5105, 5110, 5116, 5768`: `%d`,
    `%i` and `%ld` given a value of another width;
  - `db.random.c:481`: `%d` given a value of another width;
  - `skills.c:7268`: `%i` given the experience, a `long long`;
  - `skills.c:6803`: an extra argument with no conversion for it;
  - and the ones the compiler reports in the build log: `act.info.c:2588`
    and `act.obj1.c:1067-1068` (an extra argument), `db.player.c:1834`,
    `fight.c:1710` and `utility.c:320` (`%d` given a `long`), and
    `main.c:112` (`%ld` given an `rlim_t`).

  The loggers `mlog`, `cprintf` and `dlog` are not declared printf-like, so
  the compiler does not check their formats; the lines above were found by
  compiling with `__attribute__((format(printf, ...)))` added to them.
- **`stat` on a missile weapon loses its header.** For `ITEM_FIREWEAPON`,
  `act.wizard.c:2567` writes with `sprintf(buf, ...)` where every other item
  type appends, so a god's `stat` of a bow shows only its four values, without
  the name, flags and the rest. `identify` is not affected.
- **`do_dir`** (`act.wizard.c:715-740`) runs `ls` with `popen` on a hard-coded
  directory of the old host and appends the output to a 2,400-byte buffer with
  `strcat`. No command reaches it: its entry in `cmdtab.c:539` is commented
  out.
- **`GCMD_WIZSET`** (`structs.h:942`) is `(1 << 31)`, a negative `int`. In the
  64-bit `cmdset` it sets bits 31 to 63, and `HAS_GCMD` tests the same
  sign-extended value. Saves keep 32 bits, which still hold bit 31, and no
  command uses bits 32 to 63, so nothing behaves differently.
- **`chpwd` lowercases the new password** (`act.wizard.c:892`): `one_argument`
  lowercases its word, so `chpwd <name> Secret` sets `secret`, and the player
  has to type it in lowercase.
- **Brainstorm shifts a negative number** (`englogic.c:607`):
  `(10 - GET_AC(vict) / 10) << 1` shifts a negative number for an armor
  class of 110 or more. The compiler gives the doubled value the code
  expects, and UBSan reports it.
- **`sstring.c:182`** shifts a negative hash left. The hash still works,
  and UBSan reports it in every session.
- **`canibalize` with a huge number overflows an `int`**: `hit_points * 3`
  at `skills.c:2688` for more than 715,827,882 points, and `hit_points + 5`
  at `skills.c:2690` within 5 of the largest `int`. The hit point and mana
  checks that follow refuse every such number, so nothing changes in the
  game.
- **The world loader looks a zone up in the wrong order** (`db.world.c:146`):
  it reads a zone's top before checking that the zone exists, so a room above
  the last zone would read one entry past the zone table at boot. The shipped
  world has no such room. Patch 0058 fixes the same check in `create`.
- **Saved spells lose their effect at login, waiting for the owner's
  decision.** A login reads the save twice, and every read calls
  `reset_char` (`db.player.c:1373`). The second read (`interpreter.c:1738`
  or `1741`) comes after the first has applied the saved spells, and resets
  armor (`db.player.c:239-242`), the affect bits (`db.player.c:164`)
  and the saving throws, while the spells stay listed. When one of them wears
  off, its removal is applied to the reset value: an armor spell saved at
  armor 200 leaves 212.
