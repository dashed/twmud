# Semguard for the C++ server

Many patches in `compat/` made one owner for what was done in a hundred places: only `install_save` puts a
new save in the place of the last one, only `extract_char` lets somebody leave the game. These rules name
whoever does such work beside its owner. They read what is built, `src/` with all patches, and not `src/`.

| Rule | What it is for |
|---|---|
| `saves-are-whole` | Only `install_save` puts a file in the place of another, and few functions take one away (0240). Entries in the player lists come from startup or an installed save (0420) |
| `one-way-out` | Whoever leaves the game, and whatever is thrown away, stays readable until the pulse is over: only the steps of `extract_char`, `extract_obj` and `die` end somebody |
| `leave-before-coming` | Whoever comes into a room, and whatever is given, was taken out of the last place, or is new |
| `where-before-leaving` | Where somebody goes to somebody is asked before they leave, as they may go to themselves (0344, 0349) |
| `fields-have-owners` | The links of lists, the counts, and fields that go together are written by their owner alone |
| `points-have-owners` | Hit points, mana, movement and gold keep their bounds, and nobody who is dying is lifted (0161, 0175, 0213, 0219) |
| `room-for-text` | No text, and no word of a line, goes behind a pointer without a word about the room there (0235, 0342), and no `%s` is read without a width |
| `words-have-room` | An array for what somebody types has room for a whole line (0020, 0028, 0261) |
| `nothing-stops-the-game` | No new `exit`, `abort` or `assert` |
| `one-way-to-a-connection` | Nothing is written into the middle of a message of GMCP (0063) |
| `visible-equipment` | The character display and the text commands share `as_worn`, `affect_summary` and `listed_affect`. GMCP cannot read the equipment array, walk the raw effects or look up a spell (0473, 0474). |
| `map-terrain` | The map and the terrain command use `terrain_name`. GMCP asks only when `room_number` gives the player a number (0471). The map and the weather command share `current_sky` and its seasonal rain test (0472). |
| `passwords-have-one-owner` | Only `hash_password` and `password_is` call `crypt` (0103, 0132) |

With only the patches up to 0019, `words-have-room` names 24 calls that wrote into a shorter array. Later
patches found them by hand.

## Use

```sh
conformance/guard-cpp.sh                    # check, on a patched copy that it makes: half a minute
conformance/guard-cpp.sh build/normal/stage # the same on the copy of the last `tw build`
conformance/guard-can-fail.sh --cpp         # each rule notices what is planted for it, and nothing else
conformance/guard-cpp.sh --baseline         # after places have gone from the list
```

They need g++ and Linux. CI runs both checks in the job "Server on Linux".

`baseline.json` has the 629 places still allowed. It only gets shorter, and the check fails until what is gone is
gone from the list too, so a patch that mends a place brings the shorter list with it. Not each place is a
fault: `leave-before-coming` also lists functions that are given something new, and `one-way-to-a-connection`
the `echo on` and `echo off` at the login, where nothing else can wait.

A new owner gets its line in a rule in the same commit as its patch, and so does what is planted for it.

## How it reads C++

In the files as they are, semguard works out no macro and no condition, and loses its way where an `#ifdef`
cuts through a function: of `comm.c` it reads nothing from line 117 to 1883. So `expand.mk` lets the compiler work
out the files that the server is built from, and `own.awk` puts each line back where it was. `GET_HIT(ch) -=
dam` is then `ch->points.hit -= dam`, on the same line, and a rule can ask for `hit`. `NAME.c` is read as
`src/NAME.c.cpp`, and a header as `src/NAME.h.hpp`; what is reported has the names of `src/`.

A rule asks for the shape of the text: `cpp:node`, `cpp:parent`, `cpp:text`. `lib/server.dl` makes calls,
writes and functions of that. One file is asked at a time.

## What it does not see

- **What a pointer does.** `int *hit = &ch->points.hit; *hit = 0;` is no write to `hit`; nor is `memcpy`, or
  one structure given to another. A call through a pointer or a table (`cmdtab.c`, `spelltab.c`) names nobody.
- **Types.** A field or function has only its name: `x->hit` is a hit point whatever `x` is. The rules leave
  out the events of spells, which have an `in_room` too.
- **Order.** `leave-before-coming` asks whether the same function takes the same thing out at all.
- **The room behind a field.** `strcpy(guild->name, ...)` is left alone, whether that is an array or a pointer.
- **What is not built**, such as `AFXmagic.c` and `mobile_ui.c`, and the other side of a condition: the
  Rust rules (`--rules rust`), and macOS.
- **11 lines** that it cannot read, each only by itself. In `trackchar.h`, `varfunc.h`, `whod.c`, `shop.c`,
  `recept.c`, `interpreter.c` and `act.wizard.c`: `semguard query 'cpp:node(_, "ERROR", Line, _, _)'`.
