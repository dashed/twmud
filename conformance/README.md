# Conformance tests

These tests check the real programs, `tw` and the C++ server, against descriptions written
separately from them. They never load a real character: servers run on a copy of `lib/`
without `players.d` and `gods.d`, and every save is generated.

```sh
cargo test -p conformance                       # the default suite
cargo test -p conformance -- --ignored          # long runs, and one that builds an old server
EPHYRA_REPLAY=SEED:N cargo test -p conformance NAME      # repeat one property failure
CONFORMANCE_SEED=N cargo test -p conformance roundtrip   # repeat one round trip
CONFORMANCE_SEED=N cargo test -p conformance effects     # or of effects
EPHYRA_TESTS=100000 cargo test -p conformance saves      # more cases than the default

# Every command with long arguments, about 6 minutes; or only some commands
cargo test -p conformance -- --ignored --nocapture no_command_overflows
SWEEP_COMMANDS=group,buy cargo test -p conformance -- --ignored --nocapture no_command_overflows

# Games recorded and replayed for ten minutes
REPLAY_SECONDS=600 cargo test -p conformance -- --nocapture a_replay_repeats_the_game

# More generated rewinds: seeds 4 to 9, which add the SIGKILL crashes
TIMELINE_SEED=4 TIMELINE_RUNS=6 cargo test -p conformance timeline::rewinds

# What is proved of the Rust code, for every input (needs Kani: see the script)
conformance/prove.sh
# And for any number of entries, in Lean: see rules/proofs/README.md (gets 1.2 GB into DIR)
eval "$(conformance/lean-tools.sh DIR)" && conformance/prove-lean.sh rules && conformance/prove-lean.sh savefile
# Whether the logs of a run show all that evidence.tsv asks for ("What must have run", below)
cargo run -p conformance --bin evidence -- FOLDER...

# Another server, in the src/ directory that it was built in, against this checkout's own, in
# place of the one with the rules in Rust
COMPARE_CANDIDATE=/path/to/src/thievesworld cargo test -p conformance compare
CONFORMANCE_SEED=N cargo test -p conformance compare   # another history

# Bring inventory.tsv up to date after a change that is meant, and which commands the sweep runs
INVENTORY_UPDATE=1 cargo test -p conformance inventory::the_list
INVENTORY_UPDATE=1 cargo test -p conformance no_command_overflows_on_the_longest
# Bring programs.tsv up to date
INVENTORY_UPDATE=1 cargo test -p conformance program_list::the_list

# Many more walks than the default, with the sanitizers
cargo test -p conformance -- --ignored --nocapture nobody_who_is_gone_walks_on

# Two players type anything for ten minutes; then the shortest session for each problem
PLAY_SECONDS=600 cargo test -p conformance -- --ignored --nocapture play_finds_no_bug
PLAY_REPLAY=SEED:N cargo test -p conformance -- --ignored --nocapture play_finds_no_bug
```

The first run builds the server into `target/conformance/`: with and without the sanitizers,
and from each of these, in seconds, one with the rules in Rust (`tw::rules`, as `tw build
--rules` has it). Up to eight servers run at a time, each on its own two free ports between
6800 and 6899. The tests of recordings and of time travel run on macOS only, and Linux leaves
them out. The `calendar`, `character`, `commands`, `gone`, `places`, `position`, `pulse`, `session`,
`supervisor`, `telling`, `walk` and `world` tests need the `spock` command, version 0.18, on the
PATH, `walk` needs Node too, and `bodies`, `calendar`, `login`, `movement` and `pulse` need
`everystate`.

## What is checked

| Test | Claim | Where the expectation comes from |
|---|---|---|
| `telnet` | Text, replies and echo do not depend on how reads are split; no telnet command reaches the screen; typed input arrives unchanged | RFC 854 and 861, and the stream each test generates |
| `saves` | `tw check-saves` accepts every well-formed save, reports every truncation and every wrong length, count or offset, agrees with a second reader on damaged files, and mends a save cut off after its player section to the items and aliases before the cut | `src/save.rs` here, written from `write_player`, `putobject` and `putaliases` |
| `patch` | A compat patch gives exactly the new file or is refused: when a line that it shows was edited, when one of its files does not match, and when the patch itself is damaged | the edit that each test generates, and diffs made by `git` |
| `runtime` | Killed before any file operation, `tw` leaves nothing that the next start takes for whole game data. The right save wins from all 243 states that a character's files can be in, a save cut off at its end is mended unless `gods.d` has a readable copy, and no readable one is lost | the rules in `runner/src/runtime.rs` and at the top of `spec/save.spock` |
| `roundtrip` | Generated characters load in the server and come back the same after two logins; the server's own saves pass `tw check-saves` | the same codec, and the list of fields a login changes, below |
| `saved` | `game::save` reads 3,000 generated files, most of them damaged, as the other reader of the format does, or refuses them, and says in which field of the other reader the fault is; `tw` complains about none that it calls exact. Whatever does not come back when a file is written has a note, and what is written then is exact. The C++ server refuses the same of 400 files, and makes the same character of a damaged file and of the mended one | the server's own `LoadChar` and `SaveChar` (`drive/save.c`), and the codec in `src/save.rs` |
| `players` | Whoever logs in is in `World` what they are in the server, in every field, after the login and after a save, and what is written then and when they leave are the same bytes. So for two logins of 300 generated characters, most of them damaged, and for every entry of the tables: each of the 256 numbers of what an effect or an item can change, by three amounts; each race from -1 to 127, dexterity, place, pair of hands, and skill by class and level. Nothing is left behind in `World`, and the items count for the zones as before. One thing is not the same. When things together weigh more than a number can hold, which only a damaged save brings about, that is a wrong and often negative weight in the server, and the largest that there is in `World`. An item that is lost from a bag, an effect that lasts longer and items that are turned round are each noticed in the first save | the server's own `LoadChar`, `SaveChar` and `extract_char` (`drive/save.c`) |
| `players`, model | Things come, are worn, go into a bag, end and wear off, between logins, saves and deaths of the server, as spock chooses: 100 histories of 40 steps in each server, and as many in which the character goes from the one to the other at each login. After every step, what the character and the save have is what the model has: each where it is, the order of each list, what is about to end, and that everything counts once. A save with the spells in the other order is noticed | `spec/logins.spock`; the save is read by `src/save.rs`, whichever server wrote it |
| `players`, counts | How many there are of a kind, as the server believes, is how many there are: those in the world and those in the saves of players who are away. So after each step of eleven stories in both servers, each with one way in which the C++ server lost count before patch 0143, or with one that is right: a key that no save keeps comes again after a quit, and a sword that a save keeps does not. Then 100 histories of 40 steps in each server, as spock chooses. A server that forgets to count a save is noticed | `spec/counts.spock`; what is in the world is counted by walking through it, and what is in a save by `src/save.rs` |
| `keeping` | A new name for a player: their things, letters, corpse and place among the heroes go with them, the old name is free, a name that somebody has is refused, and so is one that the disk does not take. The server is killed before each file operation of it in turn: there is always one of them, with everything, who logs in and is saved under the right name. The name of a god in a file gives nobody what the god has. Whoever dies while the disk refuses their save has nothing, stays in the game until a save works, and what they had is there once: the things in the corpse, the gold in the bank. So it is in a death trap, also for a rider and their mount, and after a crash | the descriptions of patches 0178 and 0179, without which these fail |
| `save_faults` | After `unalias` the other aliases come back at the next login. A save with a text that is too long, an item in itself, at a place that there is not or with a number below 0 does no harm, and the item is carried. A file that is no save does not stop the start. An item that the world does not know keeps its number, and a key with a number above 32767 opens its door after each login. A character is who their file is named after, whatever name is in it, and the character of that name keeps their save. What there is once in the world and no save keeps is there again after somebody left with it | the descriptions of patches 0096 to 0099, 0117 and 0143, without which these fail |
| `save_trace` | Every file operation of the server is a step of `spec/save.spock`, also when a save fails, when the server is killed before any operation of a save, and when it crashes, for a mortal and for a god; so is what `tw` does with a crash save, and with a save that was cut off. The character is still there each time. The same recordings are held against `spec/install.spock`: a kill does no harm, and the first rename is refused where a loss of power must do none | `trace_fixed` and `trace_fixed_cut` in the spec, checked with `spock_trace` 0.18.0 |
| `install` | Wherever the Rust writer is killed, and `tw` after it, a character has a whole save: the last one of which somebody was told, or a newer one. So it is on a full disk, and when any operation fails once. The C++ server plays on from such a save, and Rust from its; what `tw` says fits what was left. A flush that is missing, that comes after the rename, and a save that is announced too early are refused at that operation | `trace_install` in `spec/install.spock`, checked with `spock_trace` 0.18.0; for the C++ server the list of fields that a login changes, below |
| `login` | Two players who log in, make, take over, keep and delete two characters in a random order only ever get where `spec/login/Login.tla` lets them: 15 walks of 60 steps | `Recording.cfg`, checked with `everystate conform` |
| `session` | Nobody crashes the server or gets stuck while they log in, write a text or are turned away by a god. `game::session` sends every client the same bytes as the server, line by line, through generated histories of up to three players and more: names, passwords, new characters, the menu, texts written and read page by page, lost links, taking over, deaths, renting, bans, a locked game, and a god who lets them in, tells them something, turns them out or loads them. The same connection controls each body, each character starts in the same room, and the saves have the same. The world is told the right things too: whether somebody has rested while they were away, and whether a body has lost its link or somebody has taken it over. The tables of races and classes are the same entry by entry. Of twelve kinds of hashes that a save can have, three open for the right password and none for a wrong one: that of the server, and what is left of one with at least 10 of its 13 letters. `crypt` itself reads only 8 letters of a password | the server's own objects, linked into `drive/session.c`, on the same connections with the same random numbers |
| `session`, model | Both servers do what `spec/session.spock` says of three connections and two characters, also when an old connection still sends a line or ends after somebody took over from it. One that finds the character by its name for a late line, or for a late end, is noticed at that step | the same driver, and `game::session` behind `session-driver` |
| `bodies` | Two connections of one player and the hours take a character only where `spec/body/Body.tla` lets them: losing the link, coming back, taking over, the void, renting, quitting, dying, a crash. `spec/body/late_end.jsonl` is the shortest way through a takeover with a late line and a late end of the old connection; both servers go it, and the chart refuses seven wrong versions of it at the wrong step | `Recording.cfg`, checked with `everystate conform` |
| `character` | What a player owns is there once, and a changed password stays changed, whatever two connections, another player and a god do meanwhile: logins, quits, deaths, crashes, gifts, an auction, resurrections, `chpwd`, `load player`. The server goes none of the ways to an old copy of the character that `spec/character.spock` knows, and does what the model says after each of 192 other steps | the model `driven`, checked with `spock_trace` and with `spock test`, which picks the steps |
| `replay` | From a step that spock rejects, the recorded pulse leads `tw replay --at` to a server that has done everything before that pulse and nothing after. A game of two players recorded with `tw serve --record`, with a god or not, a line that drops or not, and a crash or not, replays to the same end without doing anything else than the recording, leaves the same character files, and changes neither the game's folder nor the recording's copy of it. A recording with one byte changed, of what a player typed or of the clock, does not replay as the game; nor does a replay that puts a save aside, or one during which a file of the game's folder or of the recording's copy changes | the log of the same replay without `--at`; the wrong step is made on purpose (`FILEOPS_BREAK`); for a game, what the players received, the files that `tw serve` left and how it said the server ended, and what the server sent, which `interpose/sent.c` keeps |
| `timeline` | A real `tw serve --time-travel`, with one character playing, is rewound, undone, undone again, rewound twice, crashed (SIGKILL or SIGSEGV) and restarted, made to find the present stuck or the copy not waking, and stopped, in orders that a seed generates. Every time travel log that `tw` writes is a behavior of the model. Exactly one of the server's processes runs the game loop, and it is the one in the lock file. The save on the disk and the character in the game are from one moment, and after an undo from the moment it returns to. A log with a step taken out or changed is rejected, and libraries with a bug on purpose are caught at the step where the bug shows. `tw replay --watch` shows each of two connections exactly what its player received, with no typed password, and a recording made before it still replays | the model `recording` in `spec/timetravel_trace.slow`, checked with `spock_trace` 0.18.0; the bugs come from `TW_BREAK` in runner/native/timetravel.c; for watching, what the players received |
| `supervisor` | A real `tw serve` does what `spec/supervisor.spock` says after each of 240 steps: starts, crashes, hangs, reboots, stop signals, kills, a second `tw` on the same directory, too much memory | the model `driven`, checked with `spock test`, which also picks the steps; and `trace_design`, against what `tw` logs of itself |
| `game` | A mortal with a race that is not for players is as strong as a human; `@set race` refuses races the character cannot have; a gift to the orc lattimore changes him, not the giver; `create` makes rooms only inside the world, and at most 13,500; the avatar of Mallune takes her comb only with the mirror and the book, wherever they are among what the giver carries, and gives a mantle for the three, and with one missing the giver keeps everything; `;`, with or without a space after it, thinks to the gods, and no mortal can use or hear it; whoever is paralyzed by a spell or killed by a trap reads so; a corpse and an item that the world does not know are no key, and have a value at the pawnshop; a crash is saved without a second fault; a spell, a scroll and a staff are over for a monster that they have killed; a staff of creeping doom works, and a wand without a spell does nothing; what a druid of a high level brews can be drunk; nobody raises or samples a corpse that is nobody's, a monster with a number above 32767 can be raised, and a sample leaves a corpse a monster's; a hide and a ration are called after whom the corpse is of; whoever joins the probe of another psi can fail; nobody charges through an exit whose room does not exist, of which the shipped world has 50; whoever fails to grow gills reads so, and `canibalize` takes nothing but a number | the descriptions of patches 0053, 0054, 0055, 0057, 0058, 0066, 0075, 0079, 0112, 0134 to 0137, 0168, 0176, and 0190 to 0193, without which these fail (without 0066 the server crashes in three of the four cases) |
| `mail` | An item that `post` stores arrives as it was, with its texts, values, timer and properties, also one that the world does not know; the elf takes the price that she names; a file of letters that is cut off at any byte harms nobody and is not changed; what cannot be stored, also on a full disk, stays with the sender; what is too heavy waits, and is put on the floor | the description of patch 0133, without which these fail |
| `auction` | A price, an item and a bid that comes back reach the player in the shape that they have by then, or their save when they are at the menu. An auction ends when its seller or the last bidder loses the line, in whatever shape, or dies without one; the item goes back to the seller, and when it is the seller, the bid to the bidder. A nominee who is gone is off the list of the vote, and a vote without any ends without a winner. The server has the sanitizers, and touches no character that it has freed | what each player has in the save at the end; the sanitizers |
| `combat` | A monster that is shot at from another room comes for the last who did it, and nobody comes, or is come for, who has left the game. A player who kills another one takes only what the other wears and can let go of, and everything else is in the corpse once. Whoever dies with a hundred things that cannot be rented leaves them all on the ground, in their order. In 400 generated blows, shots and rounds somebody leaves the game at any point where another part of the server has its turn, and from then on nobody strikes them, hates them, looks for them or runs a program about them. A weapon that snaps is the one that struck, in either hand, and also where somebody thrusts, or strikes back at who failed to pinch or stun them. `consider` breaks none. A slatherer grows back from each number of hit points from -5 to 100, also from 0. A shield of vampires gets its owner up with the first hit point, and leaves them stunned with 0; one of mana or movement takes from nothing to all that somebody has, from whoever has -32,768 to 90. After a crash, the corpse of the player who died last comes back with all that was in it, or not at all if anything has left it. Players who type it on a whole server see the same, and the sanitizers find no use of memory that is not the server's own | the server's own `fight.c`, with draws that the test chooses |
| `calendar` | While the server runs, every hour of more than a year has the date, the moon and the sunlight that a server starting at that time works out: 30 days to a month, 12 months to a year, 28 stages of the moon whatever the month. `time` says that date with the month's name, and a player outdoors is told of each month once, as it begins. What begins as snow also ends as snow, whether the weather changes by itself or by a spell. Pirates leave without a crash when a god has purged their pier. A god who orders a disaster is told the hour in which it comes. On the real server, the programs of monsters for midnight run before the date changes and are given 24, one that waits for hour 0 never runs, and a restart in the first hour of a year keeps the date | the date worked out from the time alone, and the list of months in the test; the descriptions of patches 0071, 0081 to 0083 and 0090, without which these fail |
| `calendar`, Rust | `game::calendar` asks the same of the game as `weather.c`, in the same order: every random number with its bounds, every text for players and the log, every program with the hour that it is given, and what the game's clock shows at that moment. That holds for two servers that run for more than a year each, with every disaster and every ship of pirates; for a start in the first and the last second of every hour of a year, and at the turn of 2,000 more; past the last year that 16 bits can count; and for 1,000 histories in which gods, spells and restarts come between the hours, near the end of a day, a month or a year. Each disaster strikes by the same number of the thousand. So are the age of a character and the time played, from any birth to any time. Before the first hour of the calendar, Rust refuses to start. A game that puts the hour into 0 to 23 before it calls the programs is noticed, although every date that a player sees is right | the C++ server's own `weather.c`, `reset_time`, `mud_time_passed`, `age` and `real_time_passed` |
| `calendar`, models | Both clocks are where `spec/calendar.spock` says after each of 2,400 steps that spock picks, hours and restarts. The hours around the end of a day, a month and a year are what `spec/midnight/Midnight.tla` allows, and a program that is given 0, one that never runs, a month without a word, a 13th month and weather by the old month are each refused at the first wrong step. In Rust, the split of a number into hours, days, months, years and stages of the moon is proved for all that 64 bits can hold, and the sum of a date for each year of 16 bits; one wrong number is noticed | the model `real_lengths`, checked with `spock test`; Kani (`prove.sh`); `Recording.cfg`, checked with `everystate conform` |
| `pulse` | A timer that is taken back while another goes off does not go off, and all others do in their pulse, from the newest to the oldest. On the real server, a room carries a player into a death trap in the pulse in which their effects count down: the player is at the menu, the effects are gone, and the server, which has the sanitizers, touches nothing that it has freed. A spell that goes on keeps its label. One that ends in its own turn has no other turn, and its memory goes back once, after that. Whoever has left is freed when a pulse is over, in each pulse and not before. Nobody is looked up at the name server when they connect, to the game or to the who list, unless a god asks for names: the game would wait for it | the descriptions of patches 0091, 0092, 0118, 0144 and 0149, without which these fail |
| `pulse`, Rust | `game::pulse` asks for the same parts of a pulse as `game_loop`, in the same order, in each pulse of two hours, and has the same timers go off. That holds after each step of 400 histories, in which timers are asked for any pulse or time, also by a timer that goes off, taken back or without the one they were for; the clock is set forward and back; and players type, wait and stop reading. A client that reads nothing has no turn and is given up at the 120th pulse, and the other player has a turn in each. Two timers exchanged, one that was taken back, and one number drawn twice each show at the first event that is wrong, in games that end with the same hit points. A timer for something that is gone does not find what took its place in the world. On Linux, the loop, the calendar and both generators together are given nothing but the time of the start, and do and draw the same for twelve hours of the game, twice, over a midnight and the end of a year | `drive/pulse.c`, with the loop, the timers and the GMCP output of the real server; and `drive/calendar.c`, with `weather.c` and the numbers of the C library |
| `pulse`, clients | What a client is sent arrives whole and in order, in pieces of any size, or it is given up: after 120 pulses in a row, or with more than 1 MB that waits. Lines are carried out in order, and one that has no room comes back. Among a hundred players, one who never reads costs the others no turn in any pulse, and the game no more than what this one was told until it is given up: 120 KB, at 1,000 bytes in each pulse. A million bytes at once all wait for the client, where the C++ server loses most of them | what was told, typed and taken, added up in the test |
| `pulse`, models | The timers of both loops are where `spec/timers.spock` says after each of 3,600 steps that spock picks. Two hundred and sixty pulses with a client that stops and reads again are what `spec/pulse/Pulse.tla` allows; a turn for somebody who is behind, none for the other player, a fight before the prompt, and a client given up one pulse too soon or too late are each refused at that step. In Rust, no timer is due in the pulse in which it is asked for, or in an hour or later, for any number that 32 bits hold | `spec/timers_driven.slow`, checked with `spock test`; `Recording.cfg`, checked with `everystate conform`; Kani (`prove.sh`) |
| `random` (Linux) | Both generators in Rust give the numbers of the C library and of `xrand.c`: 200,000 from each of ten seeds, among them the first, the last and those around the turn to a negative number, and 500 from each of 3,000 more. `number`, `dice`, `number_range` and `percent` make the same of them for 1,500 generated histories, with bounds that are equal or the wrong way round, sums that do not fit 32 bits, and dice without sides. Every number that a whole server draws in the `compare` tests is the one that Rust has at that place | `drive/random.c`, with the server's objects and its C library; what `interpose/lockstep.c` saw |
| `places` | The `World` of `game` has everybody and everything where the server has them after each step of 250 generated histories: every list in its order, every pointer from both ends, what each container weighs and each character carries, whether each room is dark, whether a player is in its zone, what each item still gives, and in which position somebody is left who gets off a mount or loses it. People come, go, follow and ride; items are carried, worn, put into each other three deep and more, taken out, used up and dissolved. Light and darkness that somebody has or wears meet when people come in, and end each other. Whatever would put an item into itself or over another, or have somebody follow or ride themselves, is refused and changes nothing | the server's own functions (`drive/places.c`); what makes sense is said again in the test (`makes_sense`); the descriptions of patches 0104 to 0106, without which the tests of these fail |
| `places`, models | The same as `spec/places.spock` and `spec/company.spock` say after each of 32,000 steps that spock picks, half of them in the C++ server and half in Rust, one in five of them a step that cannot be done. A container that weighs what it no longer holds, and a list that begins with whoever came first, are noticed | the models `places`, `people`, `following` and `riding`, checked with `spock test`, and proved for any number of items and characters |
| `shapes` | A player in the shape of a wolf, and a god in a horse, in the whole C++ server. When a god purges or kills their own body, nobody is left of a player, and no shape. Nobody gets into a shape whose player has lost the link; a shifter without a link has one shape; a monster is purged without the god in it; whoever was charmed as a shape is free in their own body. Whoever dies as a wolf, or falls into a trap as one, leaves the same corpse, things and save as in their own body. Their save as a wolf, and the one that a crash makes, are byte for byte the one in their own body. A zone makes as many monsters as before after shapes, and after a shift in vain | the descriptions of patches 0194, 0217 and 0220 |
| `shapes`, model | Both servers do what `spec/bodies.spock` says of four bodies: spock picks 60 histories of 40 steps for the C++ server and 300 for Rust, one in four of the steps one that cannot be done. Players log in, take a shape, borrow a monster, come back, lose the link and come again, and are made to leave in four ways. A game in which whoever ends a shape only sends its player back is noticed | the model `bodies`, checked with `spock test`, and proved for any number of bodies |
| `find` | `game::find` finds whom and what the server's own functions find, in 1,500 generated lands with 20 names each: around the one who types it, in all the world, on them, at hand, in a bag, or where nobody looks. The rooms are light and dark; people are invisible, hidden, masked, blind, gods, or in somebody else's body; few names mean many. What is typed is read as the server reads it: `2.sword`, `all.bread`, `3*bread`, `me`, a dot at the end, numbers that do not fit, any bytes, and 126 words. No word at all finds nothing, and "the", "in", "on" and "at" are passed over. The one that `2.sword` finds has just one before it, wherever they are in the list | `find.c`, `isname`, `get_number`, `getall`, `getabunch` and `which_number_mobile` of the server (`drive/find.c`); Kani (`prove.sh`) |
| `movement` | Who walks where, everything that happens on the way in its order, every text that anybody reads, who has how many points left, and the map of each client: the same in `game` and in the server for 6,000 generated walks, 49 outcomes of which each come up in one of a hundred or more. Light and darkness meet on the way, and whoever wears a ring of one reads that it fades. The same for 1,000 in which a program moves or ends somebody as a group arrives, and nobody is greeted before all have come. Who sees whom, the room and what lies there, for every combination of what counts for it; and which rooms are mazes, in 1,500 generated groups of rooms and in the game's own world | the server's own functions (`drive/movement.c`); for the order of greetings, the description of patch 0107 |
| `doors` | Somebody opens, closes, locks, unlocks and breaks open doors and containers: who reads what, in its order, and what is open, closed and locked then, on both sides of the door, are the same in `game` and in the server. For every set of flags of a door and of a container, with the key carried, held, missing and without a keyhole; and for 4,000 generated scenes, with several doors and things of the same names, ways that lead nowhere or not back, people who do not see, and words that name nothing | the server's own functions (`drive/movement.c`) |
| `movement`, models | A group in both servers walks as `spec/group/Group.tla` allows, in 60 generated walks, in many of which a trap or a greeting moves or ends one of them. A greeting before all have come, a step without its price, a follower from another room, and one for whom a program runs after they have ended are each refused at the first wrong step. A walk that goes on after a trap is refused as well. In Rust, the rules that need only values are proved for every input: who may go through a door, what a step costs, and who sees whom | `spec/group/Group.tla`, checked for three people; `game/src/movement/proofs.rs` and `game/src/sight/proofs.rs` |
| `telling` | In 1,500 generated scenes of twelve things that are said or done, everybody reads the same bytes from `game::telling` as from the server's own `comm.c`, in the same order, and the programs of monsters and the log get the same. There are light and dark rooms; people who are invisible, hidden, masked, blind, asleep, writing, without a link or nowhere; gods, monsters and players in the shape of one, colors on and off, texts of a kilobyte, and players who type codes. Every byte behind a `$`, a `$C` and a `$c` means what it means there, for each kind of thing that it can be about, and every letter gets the server's "a" or "an". In all of these scenes a message for one reaches that one alone, and nobody reads the name of somebody whom they do not see | the server's own functions (`drive/telling.c`) |
| `telling`, magic | Continual light and continual darkness that meet in a room take each other away. Who loses which, for every one, two and three people with light, darkness, both or neither, as a flag, on a worn item or on a carried one; what each item gives after that; and the bytes that everybody reads of it, by a light that may just have gone out. In 1,500 more scenes people walk, are summoned, go by a god's `goto` or come in on a mount. That whoever forgets to tell it does not get through CI is an example in `World::enter` | the server's own `char_to_room`, `do_move`, `do_goto` and `RawSummon` (`drive/telling.c`) |
| `telling`, models | Who reads what is what `spec/telling.spock` says after each of 8,000 steps that spock picks, half of them in the C++ server and half in Rust. A message that somebody else in the room reads, too, is noticed. In Rust, reading a text sign by sign goes on and stays inside it, for all bytes (one that reads two at the end is noticed) | the model `three`, checked with `spock test`, and proved for any number of characters; Kani (`prove.sh`) |
| `following` | In 1,500 generated histories of up to seven characters, who type `follow`, `shadow`, `lose`, `group`, `order`, `tell`, `reply` and `gtell`, are charmed and leave, everybody reads the same in both servers, and follows, obeys, is grouped with and would answer the same ones after each step. No order out of 231, of the commands that reach somebody else, ends the C++ server or has a hound attack its master | `add_follower`, `stop_follower`, `do_order`, `tell_one` and the others, typed; and a running server with the sanitizers |
| `following`, model | Who follows, obeys and is in a group is what `spec/followers.spock` says after each of 8,000 steps that spock picks, half of them in the C++ server and half in Rust, one in four a step that cannot be done. A leader who follows somebody and leads on is noticed | the model `followers_named`, checked with `spock test`, and proved for any number of characters |
| `gold` | Whoever types `give 0 coins beggar` gives nothing and reads "Ok.", with three monsters of the first city that have a program for gifts of gold. One coin goes to them | the description of patch 0155, without which the server ends |
| `ends` | What somebody can type goes on where it ended the server: a "clone" that fails on an item on the floor, which is gone from there and from the number of its kind that the server counts; "remove 19", where nothing can be worn; the number of a guild that there is not; and a room with the longest text that a builder can write, which is read back whole. A longer one in the file is cut, and the builder is told. Lists show all that there is: a board with 70 messages, a log of a guild with 400 entries, and a room with 400 things | the descriptions of patches 0156, 0157, 0187, 0188, 0226 and 0227, without which each ends the server |
| `goes_round` | Of two who stand before a dragon each tries to run, also when the other one got away, and nobody next door does; an aura burns nobody in the room to which somebody fled from it on a horse | the description of patch 0206, without which these fail |
| `way-out` | In the whole game, whoever reads everything at once reads what others read page by page, with colors and without; a text of more than 32,768 letters arrives; whoever reads nothing loses the link when more than 1 MiB waits, and not before, keeps the character and can take it over again; and whoever reads 4,000 bytes in a pulse keeps the link | the server without patch 0211 |
| `telling`, texts from files | The texts of socials, poses and blows are, entry by entry, those that the server has after it has read `lib/actions`, `lib/poses` and `lib/messages`: the shipped files (188 socials, 18 poses, 45 blows) and 250 small ones, half of them damaged, where ours may also say where the damage is. Only these readers can make a text in which codes are read; anything else does not compile | `boot_social_messages`, `boot_pose_messages`, `load_messages` and `find_action` (`drive/telling.c`) |
| `socials` | All 195 social commands, `insult` and `pose` show everybody what the server shows them, each alone, to somebody, to somebody who sleeps, to oneself and to nobody who is here, and in 2,000 generated scenes of twelve of them, with people as in those of `telling` and the same random numbers. Eleven of them have no text in the file, and whoever types one is told so | `do_action`, `do_insult` and `do_pose` (`drive/telling.c`) |
| `items` | Every item that is in a room, on somebody or in another item is in the list of all items of the server once, nothing else is in it, and of each kind there are as many as the server counts. So it is with the shipped world as it starts, and after copies were made with `clone`, bought in a donation shop and used up, after a god made something, after a sample was taken of a corpse, and after monsters died and one of them lost a piece. In the source of the server, no other function writes to the list or to the count than those that are named | the description of patch 0158 |
| `looking` | `look` in all its forms, `examine`, `exits`, `inventory` and `equipment` show what the server shows, in 2,000 generated scenes of twelve of them: around, a room by name, to each side and, with `scry`, into the next room; at people, items, oneself and written descriptions; and into bags and bottles. There are light and dark rooms, and some of no known sector; who looks is a mortal, a god, a monster, a thief, a paladin, blind, asleep or on a mount; people ride, fight, hide, are invisible, in another shape, away, writing or several of one kind; more than fifty kinds of things lie there; and texts have codes, or many pages. Everybody else in the scene is compared, too: whoever is looked at reads it. In how many pieces a text is sent is not. What the class, the skills and the settings of a player mean for it is given by the test, as `game` has no players yet | `do_look`, `do_examine`, `do_exits`, `do_inventory` and `do_equipment` (`drive/telling.c`) |
| `looking`, repairs | What patches 0162 to 0167 and 0200 mend: who looks into the next room stays on their mount, nobody there or in their own room notices, and no light ends by it; marks, weapons in a heap, spaces; a room of no known sector and a bottle of no known liquid, also for a step, `drink`, `sip` and `pour`; and a page of a text that a god has changed since the first | the descriptions of the patches; for the last three AddressSanitizer |
| `looking`, elsewhere | In the whole game, `scry`, a mirror and `donate` change nothing: a light and a darkness that would end each other if they met are both there afterwards, the water of a river that nobody has come to stands still, and nobody there reads of somebody who appears | patch 0200 without each of its three uses: the light is gone, or the river flows |
| `asking` | `time`, `weather`, `terrain`, `levels`, `commands`, `allspells` and `allskills` answer as the server does, in 1,000 generated scenes of eight questions each: indoors and outdoors, on ground that nobody knows, as a mortal, a god, a monster and somebody in another form, at any time and in any weather. Besides, every line of each list, for a man, a woman and a god: the commands for each of the 256 levels, the experience, the throws and the titles of all 11 classes and 125 levels |
| `reading` | The news, the policy, the credits, `info`, the messages of the day and the story are the bytes that the server shows of the shipped files. `help` shows every text for every word of every topic, `helptopics` lists each of them, and all beginnings of up to three letters are asked for. `zonehelp` tells the same of every zone by its number and by its name, and lists the same for every level, with numbers that lead to the zone beside them. In 1,000 small files words are there twice, between quotes or in capital letters, lines are long, and a file breaks off or goes on behind its end. |
| `oneself` | `gold`, `affects`, `attribute`, `name` and `points` answer as the server does, in 2,000 generated scenes of eight questions: players of all kinds and gods, monsters, and gods in the shape of one, with rings that change them and with effects that last, on their birthday or not. Whoever stands beside them looks after each question and reads the same name. Each race is called the same, too. |
| `position` | `rules::position` puts a character in the position that `update_pos` in the patched server does, whether the server was built with the C++ rule, the Rust one or both: for all ten positions, paralysed or not, on a mount or not, at -12 to 2 hit points and at the two ends of an `int` (680 cases). A position above the ten, which three monsters have, stays as it is with 1 hit point or more in each of them. A number that no character has stops a server with the Rust rule, and one that asks both stops at a wrong rule or a wrong mount. The two rules do what `spec/position.spock` says after each of 4,000 steps, in which spock has a character hurt, healed, paralysed, mounted or put in a position. `update_pos` leaves the hit points, the paralysis and the mount as they are | `update_pos` itself; the model `rule`, checked with `spock test`; and a list of 17 cases, one or more for each part of the rule, that all must answer as the original game did |
| `life` | People come in any position that the files give a monster, are hurt, healed, stunned and killed, get things in their hands and into each slot, and leave, some of them are paralysed, and hours pass: after each step of 200 generated histories the `World` of `game` has the same people with the same hit points, those who are down in the same position, the same deaths and the same corpses, each with all that its owner had in the same order. A cure gives as many hit points for each of 16 wounds and 11 limits, from -666 to 6, and leaves nobody without one who had one. No line of the server's sources gives hit points to somebody in the game but in `heal`, `heal_fully` and the two of the hours, which `compile::lines` finds. `combat/played.rs` drinks a potion on a whole server with such a limit. Paralysis, a bash and a fall from a mount, each for people in seven positions with each of 16 wounds, leave whoever has hit points stunned or sitting, and whoever has none as they lay. In the arena the dead are up again with one hit point. Only the proof notices a rule by which an hour helps who lies incapacitated: `World::recover` refuses them before it asks the rule. Not compared: what is said, and gold | the server's own `damage`, `die`, `spell_cure_light`, `do_bash`, `Dismount`, `give_regens`, `make_corpse` and `extract_char`, in `drive/combat.c` |
| `life`, models | The same as `spec/life.spock` says after each of 9,000 steps at most that spock picks, 3,600 of them in the C++ server, with corpses and in the arena, and the others in Rust, one in five of them a step that nobody can do, such as to hurt the dead. Somebody who lives with 11 hit points too few is noticed | the models `corpses`, `arena` and `lives`, checked with `spock test`, and proved for any number of people and things |
| `experience` | In the `World` of `game`, people of any classes and levels learn, forget and die in 400 generated lives, and have as much experience after each as in the server. Each level from 1 to 254 has the same limit, which somebody comes up to and never over. In 400 generated kills by one to 18 people, the same ones get something, in the same order, and each has as much of it: alone, in a group, in one whose leader is elsewhere or a monster, or with company but no group. Gods learn nothing, a player in the shape of a monster does, and nobody gets anything for a dead player. One kill in twelve is by so large a group that before patch 0140 everybody lost all that they had; without the patch the test fails. What they read is known, too, but for the titles of levels: whoever kills reads how much they learn, alone, following, leading or in a group. Not compared: the change of alignment, and what a program does to somebody between two shares | the server's own `gain_exp`, `group_gain`, `DamageEpilog` and `die`, in `drive/combat.c`; Kani (`prove.sh`) |
| `fights` | In 400 generated fights of four people or more, the same ones fight the same ones in the server and in the `World` of `game`, in the same order and the same positions, and the same ones wait for their turn: people come, begin, stop, change rooms, ride and leave, before a round and between any two turns of it. Whoever has a turn strikes the same one, or nobody when that one is elsewhere. Who is to charge whom is the same, too. In Rust nobody fights or charges themselves, and nobody begins who lies there with their wounds. Not compared here: what a blow does, but for the struck who fight back, and how a charge ends | the server's own `perform_violence`, `set_fighting`, `stop_fighting` and `extract_char`, stopped after each turn (`drive/combat.c`) |
| `fights`, models | The same as `spec/fights.spock` says after each of 9,600 steps at most that spock picks, 2,400 of them in the C++ server and the others in Rust, there with people who lie dead in the middle of a round, and with charges; in 2,400 one step in three is one that cannot be done, such as to fight oneself or the dead. Somebody who fights on with one who is elsewhere is noticed. For any number of people and steps, Lean proves of the code in `rules/src/aims.rs` that nobody has two turns in a round, or one after they stopped or before the round in which they begin | the models `busy_fights`, `busy_fights_at_once`, `busy_charges` and `fights`, checked with `spock test`, and proved for any number of people; Lean (`prove-lean.sh`) |
| `commands` | `game::commands` does with a line what the server does. The table is the one in `inventory.tsv`, and every beginning of a name, with every byte after it that leads nowhere, selects the same command. Who may use a command is tried in every case, for each of the 55 kinds of commands, and the order of any two who can take a line for every place and answer. 12,000 generated lines, characters and surroundings, and 10,000 generated ways to send bytes, end the same: who is asked, with what, what everybody reads and what the logs keep. However the bytes are split into reads, the lines are the same. With real players: a room, a monster and a program take a line and its handler does not run, also behind an alias or when it is forced; what a player reads who may not; the longest line | the server's own functions (`drive/commands.c`), spec/commands.spock, and on the real server which handlers ran |
| `world` | `game` loads the world that the patched server loads: every field of every zone, reset command, room, kind of monster and item, shop and program of the shipped files, and of two monsters and two items of each kind made with the same random numbers. So it does for 60 generated worlds of one to three zones, with rooms on both sides of each boundary, numbers that name nothing or have too many bits, and bytes that are not UTF-8. A file that is damaged in one place gives an error with a file and a line that are there, or the world that the C++ server makes of it (150 cases); 18 damages that make that server use memory that is not its own, never end, or play with half a room are errors. The numbers in the shipped files that name nothing are counted. The server itself looks for the zone of a room inside its table, also when that is full and the room is behind the last zone, reads a text of a monster or an item that ends at a `~` with space behind it, heals no less than a spell promises, and has an entry for what is of no kind in front of its tables of monsters and items. The flags and kinds have the numbers of `structs.h`, and the words that `identify` and a god's `stat` have for them, also for each number and bit that has no word | the server's own loading code, in `drive/world.c`, and AddressSanitizer; for the words `sprintbit`, `sprinttype` and their tables, in `drive/names.c` |
| `world::live` | A handle finds the thing that it was made for as long as that is there, and nothing after that, also when a second monster of the same kind is in its place; so no old timer, follower, target or worn item reaches it. When the numbers for handles run out, nothing gets in any more. An item with a number that no file has keeps it. Any order of coming and going leaves the counts and the walk through the world right | `spec/handles.spock`, checked with `spock test`, which must also notice who looks at the place alone; and a plain list of all that ever came |
| `world::history` | Monsters, players and items come and go, also while somebody walks through all of them, breaks off, or walks within a walk (400 histories). `World` and the server come to the same ones in the same order, find the same one of each kind, and count as many of each; every walk ends, and who is gone is met no more. One thing differs and is written into the test: the server takes a player for the first kind of monster | the server's own lists, `make_mobile`, `make_object`, `extract_char`, `extract_obj`, `get_char_num` and `get_obj_num`, in `drive/world.c`, and AddressSanitizer |
| `zones`, properties | Each of the 229 properties that a new item can get, such as "of Frost": the random numbers are chosen so that every one is picked, just is and just is not, for every kind of item, for the levels 0 to 45, and with every number that it can give. A long name stays as it is, and so does an item that has no place left for it. Whoever asks for more numbers than a test has prepared ends with a message | `add_random_obj` in `drive/zones.c` |
| `zones` | A reset does the same in both servers: every command of the 150 shipped zones, 17,801 in all, as the server starts, when most is still there, and after half of it was taken away. So does each of 300 worlds that Ephyra makes up, with commands that name nothing, chances, limits, monsters that cannot wear what they get, players who come, go idle and are gods. After each step all monsters, items, doors, timers and the age of each zone are the same, and both generators of random numbers have been asked as often. Each limit from -3 to 5, with 0 to 6 of the item there, for every kind of item and on both sides of each level that counts, lets as many through. Each shipped zone that should come back does, also the one that lives for 999 hours; one that can be swept starts empty, comes with the first mortal, and is swept when they have gone. What monsters and items are heard doing meanwhile is the same, too; who hears it is compared for players, monsters and players in the shape of one, silenced or not, in every position that they can have, in the room and next door, where two doors count twice. Nobody can leave a reset halfway: what is left comes with the next timer (Rust alone) | the server's own `boot_db`, `zone_update`, `reset_zone`, `swap_zone`, `char_to_room`, `MakeNoise` and `event_process` in `drive/zones.c`, and the model `spec/zones.spock`, which drives both with `spock test` and must notice two mistakes |
| `recovery` | An hour does the same to everybody in both servers: groups of one to five players, monsters and players in the shape of one, in one to three rooms of any kind, with lights, corpses and bags, some with a leader in another zone, some wounded, poisoned, starved or with numbers from a damaged save. Nobody in the shape of a monster is hungry in them: how a shape takes over hunger is not in Rust yet. After each of three hours their hit points, mana, movement, position, hunger, thirst and drink are the same, every item is as old and every light has burned as long, who idles is the same, everybody has read the same, and both generators of random numbers have been asked as often. The amounts are also compared one by one, for every class, race, position and age. And each of the eleven classes comes back to the real server after 5, 13 and 20 years at an inn, up to level 125, with all that Rust says they can have | the server's own `give_regens`, `hit_gain`, `mana_gain`, `move_gain`, `gain_condition`, `update_char_objects` and `stop_follower` in `drive/recovery.c`. What `check_idling` does is not compared, only when it is called |
| `decay` | The same small lands, with up to six things that decay, which lie in a room, are carried, worn, or in each other, also in the morgue. After each of three hours, pulse by pulse, the same things are gone, what was in them is in the same place, and everybody has read the same | the server's own timers and `ObjFromCorpse`, in `drive/recovery.c`. That these are asked for when somebody dies or something breaks is not compared here |
| `decay`, saves | Somebody comes out of a file whose items have hours left, light burns down, and some things begin to perish. After each hour, for one to three days with a save and a login between them, both servers have the same of them, and every file has the same bytes. What still had hours left at a login loses them only on somebody, and is never gone | the server's own `LoadChar`, `give_regens`, `event_process` and `SaveChar`, in `drive/save.c` |
| `lightning` | The same small lands, with up to four storms one after the other: some do nothing, some only thunder, and most strike, for seeds that were looked for. Both strike the same people for as many hit points, kill the same, and everybody reads the same | the server's own `beware_lightning`, in `drive/recovery.c`. What `die` does is not compared here, only when it is called |
| `feelings` | Up to five monsters and players, some with the same name, for up to 25 steps in which somebody begins to hate or fear somebody, forgets them, dies, leaves, comes back or is paralysed. After each step of 1,000 such stories both servers have the same people on each list, in the same order, everybody hates and fears the same, in person and by sex, race, class, alignment and kind, and the gods have read the same. Eight short stories show what patch 0173 mended, one of them with AddressSanitizer | the server's own `AddHated`, `RemHated`, `DeleteHatreds`, `Hates`, the same for fears, `extract_char` and `magic_user`, in `drive/monsters.c` |
| `feelings`, models | Whom a monster remembers, whom it lets go of and whom it would attack or flee from is what `spec/grudges.spock` says after each of 16,000 steps that spock picks, half of them in the C++ server and half in Rust, and with steps that it must refuse. A Rust one that forgets everybody with one is noticed | the same program, with the end of the pulse after each step |
| `hunting` | A trail through up to twelve rooms, with doors, zones, ways that lead nowhere and rooms that kill, leads the same way in both servers, step by step, while the one at its end walks, doors open and close, and whoever follows it strays (1,000 of them). Up to three monsters hunt up to three players and monsters there for up to 30 steps: after each one everybody is in the same room, every hunt has the same trail and as many turns left, the same doors are open, the same ones have been struck, and everybody has read the same. Who counts as humanoid is asked for every race, in the body of a player, of a monster and in the shape of one | the server's own `path_to_char`, `path_to_room`, `path_dir`, `SetHunting`, `MobHunt` with `do_move` and `open_door`, `extract_char` and `IsHumanoid`, in `drive/monsters.c`. That a blow falls is compared, and not what it does |
| `hunting`, models | Where a hunter and its quarry are, the trail, the turns that are left and whether it strikes is what `spec/hunt.spock` says after each of 8,000 steps that spock picks, half of them in the C++ server and half in Rust, and with steps that it must refuse. A Rust one that takes two steps in a turn is noticed | the same program, with the end of the pulse after each step |
| `skills` | `game::skills` has the entries of the server's table of spells and skills, all 252 and each number in them. Every beginning of every name, also with a letter too many or too few, means the same one. For 3,000 generated people, some with classes and levels that do not go together, each skill is open to the same ones, goes well as often, and teaches the same with the same random numbers. Of the spells, only `inferno` can be cast by nobody: no class learns it, and no item of the shipped files has it | the server's own table and functions, in `drive/casting.c` |
| `casting` | `cast` and `sing` do the same in `game::spells` and in the server for 12,000 generated lines, casters and rooms: what everybody reads and in which order, which spell comes of it, at which level and on whom or what, the mana, who waits and how long, the pages of a book, what is learned, and how many random numbers it took. So do the words that people of other classes hear, for each spell. What the spell itself does is not in this | the server's own functions, in `drive/casting.c` |
| `casting`, model | What each end of a cast costs is as `spec/casting.spock` says, in 140 runs of up to 40 steps in each server. The server's `do_cast` is held in the middle while spock decides whether the concentration lasts and whether the book is lost. In Rust, for every spell, chance and end, nobody pays more than the price, or with a page and with mana, and a lost spell takes half of it at most | the models `mortal` and `god`, checked with `spock test`, and proved for any price; Kani |
| `spells` | The 30 spells that only hurt and the 69 that give, cure or end an effect do in `game::spells` what they do in the server, for 8,000 and 12,000 generated casters, rooms, sources (cast, scroll, potion, wand, staff) and people around: who is hurt, by how much and in which order, who dies, lies dying or flees in the middle, who is under what for how long and who pays for it, who begins a fight, what everybody reads, with colors and in the dark, what is left of the power, and how many random numbers it took. In one case of four the first blow leaves somebody dying. Somebody reads each text of each spell. What dispel magic, the song that does the same and the fog end has 8,000 cases more, with players and monsters who are under several things at once. The six spells that also do something to things have 6,000, and four songs 3,000, on each of the ten instruments, on what is none and on nothing. The three storms that bring cold, wind and poison have 4,000 cases more. Paralysis, sleep and five songs that ask how good somebody is have 12,000, with those who begin a fight for it, or are taken out of one. What the gods do to the undead and what a gust does have 8,000. The gust throws down whoever has hit points, and lifts nobody who is dying. Each of the 153 spells that can be cast comes out of a potion, a weapon, a staff and a scroll without ending the server, also where there is nothing that it could be for. How much of a blow somebody takes is the fight's, and here they take all of it; what the fight and a program say is not here either | the server's own functions, in `drive/spells.c`, with its `act` and `send_to_char` |
| `skills`, what they do | Meditate, adrenalize, levitate, vanish, illusion, tolerance, great sight, shield, hide, sneak and berserk do in `game::skills` what they do in the server, for 800 generated lines each, typed by a player who may be a god, in hiding, tired, blind, in the dark, on a mount or under the same skill already: whether their hiding is betrayed, who may use it, whom a name means, what everybody reads, what it gives and takes away, the mana and the movement, who waits, and the random numbers. Somebody reads each text of each skill three times or more. This is about players only: what comes of a skill that a monster uses is not compared, and `World` has no skills for monsters yet, though some monsters of the server have them. Whether a monster may use one, how it goes and what it costs is compared, with the skills that the test gives it (`whoever_uses_a_skill_is_asked_the_same`). The other skills that have a command are not here yet | the server's own `command_interpreter` and `skills.c`, in `drive/spells.c` |
| `skills`, against somebody | How likely somebody is to do something to somebody else, or alone, for 20,000 pairs, whatever abilities, armor and immunity count for it, and for how many rounds each of the five blows and spells that stun leaves somebody lying, for 20,000 more. The server is asked with each of its 100 numbers | `SkillChance` and `CalcStunDuration`, in `drive/casting.c` |
| `skills`, throws | Each saving throw of each class at each level is that of the server's table, and 30,000 generated people are saved from the same. For every level and die, and a bonus of up to 1,000 either way, a 1 saves nobody but a god, and more luck or help never makes it worse | `drive/casting.c`; Kani |
| `walk` | The map of the browser page shows as within reach just the rooms that it can walk to, walks there by the shortest safe way, types a recall only when nothing else leads there, and stops for a room marked as dangerous: 60 runs of 60 steps in five small worlds | the model `driven` of `spec/walk.spock`, checked with `spock test`, which must also notice a walker that does not stop |
| `compare` (Linux) | One history, in which two or three players walk, talk, fight, save and come back after a restart, is observed to be the same on two servers: every random number in its order with the function that drew it, every byte and GMCP message that each player gets in each pulse, every field of the saves after each step, and every file at each stop. A message that goes to another player, one more random number, one bit of a save that no screen shows, a save that cannot be read and a crash are each found at their own step, player and field. Somebody who connects to the port and is no player changes nothing. In the fight, a player who is stunned, dying or dead reads it as often as the others read it of them | the other server: the C++ rules against the ones in Rust |
| `compare`, wounds (Linux) | Three players, one on a horse and one paralysed, are stunned, incapacitated, mortally wounded and dead, get up again by a god or as time passes, and so do the three monsters in a position that does not exist; all of it again after a restart. It is the same on five servers: with the C++ rule, the Rust one, both of them and the sanitizers, and with a change from C++ to Rust or back at the restart, which then loads the saves of the other. The Rust rule gave each of its answers | the server with the C++ rule; for the positions, what a god sees; for who decided, what each rule counts, in every pulse |
| `effects` | After one, two or three logins, each timed effect in a save counts exactly once. When it wears off, is dispelled, or the character was away 24 hours, what it changed is as it was without it, and not after a little less than 24 hours. Race flags and worn items count as well, and a spell kept up with mana is not saved | a twin without the effects on the same server, read with a god's `stat` and in the next save |
| `effects`, menu | After `quit`, renting or checking in, 1 or 6 at the menu gives what 0, a new connection, a login and 1 give: each saved effect once with the time it had left, the same items, and in the next save the same; a spell kept up with mana has ended. An effect that came back wears off and leaves nothing behind. What keeps the effects reaches no other character: not the next login on a new connection, nor a character deleted at the menu and made again. When the save cannot be read any more, the player is told so and disconnected, and the file stays as it is. Nobody is healed for the time that they waited at the menu | the same character that leaves the menu and logs in again, on the same server |
| `effects`, deaths | After a death, by a god, in a fight or in a death trap, of a player whose line has dropped or who has another shape, the save that the death makes has no effects. So 1 or 6 at the menu gives none, nor does a new login, also after a restart, and the next save has none. When the save of a death cannot be written, the last one stays as it is, and 1 gives what is in it, as a new login does | a twin that never had effects or items |
| `effects`, resurrection | A resurrection of an old corpse gives back the level and the experience that the death took, and changes nothing else in the save: not the items, effects, aliases, gold, rent, inn or time played. That holds for an owner who plays, whose line has dropped, who is at the menu after a death, `quit`, rent or check-in, who has got to any step of a login, or who is not connected; and it still holds after the owner has gone on from there and left again. When the save cannot be written or read, nothing changes and nothing is paid. A god's `chpwd` changes only the password. The server does not save a character that lacks what its save has | the save before the spell |
| `effects`, flags | For every race with flags of its own, two effects and two worn items give the race's flag, another flag, or both; so do they for a resistance, an immunity and a susceptibility, which no race gives. As they end or come off, in every order, a bit stays while the race or anything left gives it, and goes with the last. An attack takes invisibility away, also from a character who wears a ring of invisibility, and it does not come back when another item comes off or when another effect ends. A save then puts every worn item on again, as it always did: all five sets are what the race, the effects and the worn items give, so the ring hides its wearer again. A monster that takes off a ring keeps the flag, the resistance, the immunity and the susceptibility that it has by nature and that the ring gave too, and loses the flag that only the ring gave | the race's flags (`reset_char`), the monster's record, the effects that `stat` still lists and the items still worn |
| `effects`, steps | Whatever changes the strength of a monster or a player, from 1 to 25, by up to 12 either way, leaves what was there before; who is neither male nor female stays so; poison from a drink or food and the sleep of a trap last their hours and no more, whatever was in memory before; a player in another shape who saves twice in every hour keeps each effect as it is, and pays for it; a new character has the flags of the race that a login gives; nothing is left of a charm that has ended, whichever spell it was. | the server's own functions, one step at a time (`drive/effects.c`): what they give before is what must be there after, and for a new character what a login gives |
| `effects`, numbers | Each of the 256 numbers of what an effect or item changes gives the same in `game::effects` as in the server, worn and cast, and nothing is left of it. So it is while effects and up to 12 items come and go in any order, with a strength from 3 to 25 that goes through the ten steps of 18 (150 histories). One thing differs, and is written into the test: the server can forget somebody's own guild | the server's own functions, in `drive/effects.c` |
| `effects`, tables | The flags of each race, the text at the end of each spell, what a piece of armor is worth at each place of the body, and each of the 224 flags that an item and a spell can give, whoever of the two goes first, and each of the 490 spells and 128 flags that dispel magic, an attack or a faerie fog ends or leaves, are the same in `game::effects` as in the server. One thing differs, and has a test that shows both: the server forgets that a skill had set a flag | the server's own tables and functions, in `drive/effects.c` |
| `effects`, abilities | Each ability counts at least 1, and at most what the race can have, or 25 for a god and a monster: for each race from -1 to 127, also those that no player can choose, with abilities as high and as low as they go, and for 1,000 characters with any race and any abilities. So does the row of what strength is good for, with its steps above 18 | `GET_STR` and its neighbours in the server's utils.h, in `drive/effects.c` |
| `effects`, mana and movement | What is left after each skill has taken its mana (numbers 1 to 489), after a gouge, which takes movement also from somebody who has less and stops at the least that there is, after a drain, and after an hour of rest, is the same in `World::pay_mana` and its neighbours. So is what whoever drains gets of it, also from somebody who has less than nothing: nothing then. How strong a drain is, how much comes back and the most that somebody can have are taken from the server. Nobody has more after they paid, for every number (Rust, Kani). No line of the server's sources takes either in another way than by `pay_mana` and `pay_move` | the server's own functions, in `drive/effects.c`; Kani |
| `effects`, histories | After each step of 400 histories, a character of `game` and one of the server have the same numbers, flags and skills, the same abilities as they count, the same effects in the same order with the pulse in which each counts down, have cost the same mana and have read the same. The steps are casts, joined effects, stuns, charms, items put on and taken off, pulses that pass, fights, faerie fog, dispel magic, flags set and cleared by hand, saves, saves in another shape and logins. Luck is any number, and the caster is only two levels above, so that a bonus can decide whether somebody comes round from a stun or shakes off a charm; which draws free somebody of a charm is taken from the server. What a new stun or charm costs and how long it lasts is taken from the server: that is for the spells | the server's own functions, in `drive/effects.c` |
| `effects`, another body | In 4,000 cases somebody goes into another body, is hurt there, fights and is fought or not, and comes back. After each of the two steps hit points, mana, movement, alignment, hunger, thirst, drunkenness and gold are those that the functions of the C++ server give, and so is who fights whom | `drive/effects.c` |
| `effects`, last words | An effect of each number from 1 to 489 wears off. The player reads a sentence for each of the 79 kinds that the game makes, and never the name of a spell or a plea to report it. For a number without a sentence they read nothing and the log gets a line, which is the same in both | the list of what makes effects in the server's source; the description of patch 0169, without which this fails |
| `effects`, models | The same as `spec/flags.spock` and `spec/effects.spock` say after each of 24,000 steps that spock picks, half of them in the C++ server and half in Rust, one in five of them a step that cannot be done. Four servers with a mistake are noticed: whoever goes takes the flag of the others along, something that ends brings back what an attack took away, a login counts an effect twice, and a timer of before a login ends an effect of now | the models |
| `passwords` | With the server option `-n` (`tw serve --no-passwords`), the name of a character that has a save leads to the menu without a password being asked for, and back into the game, also without one, when somebody plays the character (who is then cut off) or it is link-dead. The password in the save stays byte for byte as it was, after a save and after a clean stop, also when nobody knows it. A new character still chooses a password, which works without `-n`; a name that somebody is still making a character with is not handed over. With and without `-n`, a web request (its first line has a '/') is closed before a later line can open a character, also when that first line is longer than the server takes and is cut; a mistyped name is asked for again. The server refuses `-n` with `-b 0.0.0.0`. Without `-n`, the password is asked for, also to take over, and a wrong one is refused | the rules for patch 0060; without `-n`, what the server asked before it |
| `gmcp` | A client whose connection takes a part of what the server writes, or nothing for a while, still gets every GMCP message whole, with no other text inside one, and the last message names the room it is in. One that takes nothing for 120 pulses is dropped, not earlier; until then the server answers others as before, and the character can be taken up again | each message must be one that the server has, with sound JSON; the rooms are the world's; the sanitizers |
| `sweep` | No command overflows a buffer on a line of 254 characters, the longest that the server takes: one command for each function of the server, in four forms. A long run, ignored by default, tries every command at five lengths, in a room, in a shop, in a fight and as a god | AddressSanitizer, and a server that still answers |
| `inventory` | `inventory.tsv` lists every command, special procedure, program and zone reset of the server as it is, and what each prefix of a command selects; the sanitizer build and the one that `tw` makes for players have the same. An entry that goes, comes, changes or moves is named. The tests that the list gives as evidence exist, run by default on Linux, and make the handler of each command run that they are given for | the tables of a server that has booted, read by `interpose/inventory.cc` |
| `program_list` | `programs.tsv` lists what the shipped programs use of their two languages, with everything that the languages have, and the files, special procedures and entries that never run | the server's own tables and functions after it has loaded the shipped files (`drive/program_list.c`) |
| `gone` | The C++ server takes monsters, items and players out of the game while programs run in each other, some of them twice, and tries to put them back into rooms, fights, groups, inventories and effects. Each is freed once, none before the pulse is over, nobody stays for ever, whoever has left is in nothing, and the log says once for each that they would be: `spec/gone.spock` says so after each of 1,200 steps that spock picks. Two servers with a mistake are noticed | the server's own objects (`drive/gone.c`), with the sanitizers, driven by `spock test` |
| `gone`, a running server | In 32 scenes somebody leaves the game in the middle of what the server does with them, nearly always by a program: it greets them, does their command, fights, follows an order, lets a spell work on a room, or goes through all that they carry; as leader, rider, mount, opponent, and as the one who is snooped. No program of anybody else begins for them, and they come back with what they had. Whoever is there again can do all that they could: from the menu, also when they died, were raised from the dead meanwhile or took over with another connection, out of a shape, after a lost link, and when a god has loaded them. No memory is used wrongly, and nobody would do anything more with them | the server itself, with the sanitizers |
| `programs`, hit points | Whatever number a program gives somebody as their hit points, from -20 to more than 32 bits hold, they have from 1 to the most that they can have, and are up, whether they lay there with -10, -5, -2 or 0 or stood with some. The log names every other number and the program. `World::give_hit_points` takes a type that has no others (`rules::life::Living`) | the server's own objects (`drive/programs.c`), with the sanitizers |
| `programs` | A program that divides by 0, asks whether a text is empty, compares nobody with nobody, or shifts and adds past 64 bits does what is written here, and uses no memory wrongly | the server's own objects (`drive/programs.c`), with the sanitizers |
| `programs` | What the server complains of in a program of the older language, when it comes there, `game::program` has said when it read it, with file and line. Of the shipped ones it complains of nothing; the reader finds an `endif` too many and five spells by names that no spell has | the server's own objects (`drive/programs.c`): the shipped programs, one for each mistake, and generated damage |
| `assurance` | [ASSURANCE.md](../ASSURANCE.md) claims no level that `evidence.tsv` has nothing for, and no goal is called done before it is reached. |
| `evidence` | The program `evidence` names whatever `evidence.tsv` or `inventory.tsv` asks for and the logs do not show: a test that is gone, ignored or failed, a model that breaks another rule, a log that is malformed, breaks off or is about another commit. Each rule that a broken model of a spec breaks is one that another model of that spec keeps. The tests that need a Mac are still in the source | every line of the list, taken away or changed in turn; logs cut at every byte |
| `scratch` | A test that fails leaves its directory in the temporary directory to look at. The next run of the tests deletes those whose process has ended and in which nothing changed for four hours, and nothing else. | a process that has ended, this one, and other names |
| `play` (ignored) | Whatever two players type, one of them sometimes a god, the server does not crash, hang or upset the sanitizers, and saves both in full when it stops | the sanitizers, a new connection that is greeted, and `tw check-saves` |

`supervisor` replaces the game server with `src/bin/stand-in-server.rs`, which ends, hangs or
grows when told to, and runs the clock of `tw` ten times as fast (`interpose/clock.c`), so
that a 30 second deadline takes 3. The driver, `src/bin/supervisor-driver.rs`, reports only
what it sees from outside. With a `tw` whose lock does nothing, spock must stop at the step
where a second one starts beside the first.

In the same runs `tw` logs its own steps (`TW_EVENTS`), and spock checks each log against the
whole model, in which servers also end or hang by themselves. Two more runs are recorded for
what `spock test` cannot ask for: a stop signal during the pause between two servers, and a
second one for a server that hangs. Together the logs must show every step of `tw`; only
forgetting old crashes, which takes ten minutes, is not covered. The log of the `tw` without a
lock must be rejected where the second one starts, and so must two logs that were changed.

`tw` can also be killed while it starts a server. A test of its own kills it just before the
server's first instruction (`CLOCK_DIE_AT_START`): the log must have that server, and the next
`tw` must say how to stop it. This works because the new process writes its own pid, before it
becomes the server.

`calendar` builds `drive/calendar.c`, a program that links the objects of the server
(`compile::driver`) and lets game hours pass without the rest of the game, so that a year takes
about a second. It works out no date itself: it calls what the game loop calls and what a start
calls, and prints both. It includes the server's `weather.c` itself, with other names for what that
file calls, and so sees all that it asks of the rest of the game. `src/calendar.rs` has the same
small world around `game::calendar`. Both take their random numbers from one generator, where a test
can put the first ones, so that a disaster that comes once in a thousand days comes when it is
wanted. For the test on the real server, `PACE_TIME` sets the time at which the
server starts (`interpose/pace.c`).

`pulse` builds `drive/pulse.c` the same way, around `main.c` itself: what runs there is the server's
own `game_loop`, with its own timers. Each thing that the loop calls for the rest of the game is said
instead, and the test answers with what the game does then, such as asking for another timer. The
clock is the test's, and a client that does not read is a socket that is full.
`src/pulse/rust.rs` has the same small game around `game::pulse` and `game::client`.
`drive/random.c` asks the C library and the functions of the server for their numbers.

`saved` and `players` build `drive/save.c`, which logs a character in and saves them with the
objects of the server, without a game around it, and prints every field of the character and of
their items. It also says whether anything is left in memory that it did not print.
`src/players.rs` says the same of a player in `World`, in the same words.

`character` plays on the real server through `src/bin/character-driver.rs`, which reports the save,
what a god's `stat` shows, and what each connection was told last. It never works out what should
have happened. The ways to an old copy are the counterexamples of the models `original_*` and
`bug_*`, so a fault that is added to the model is tried on the server too. The model with the fault
must disagree with what the server did, or the test would not see that fault.

`combat` builds `drive/combat.c` the same way, around `fight.c`. A test makes a few people and
things, lets them strike, shoot or die, and reads each random number, each text and each call to
another part of the server in the order in which they came, and then all that is so. The head of the
driver lists what a round draws. `combat/played.rs` plays the same on a whole server.

`position` builds `drive/position.c` the same way. It has one character, does to it what each line
that it reads says, calls `update_pos`, and answers with what it finds in the character. The Rust
rule has no tests of its own in `rules/`: all of them are here, beside the C++ that it must agree
with. The same program with the objects of a server that has the Rust rule checks how the two are
joined.

`compare` is what the port is measured with: `src/compare.rs` runs a history on two builds and
compares, and `src/lockstep.rs` with `interpose/lockstep.c` runs a server one pulse at a time. The
server stops before it looks at its connections, the clients type, and the server goes on when all
that they sent has arrived. After the pulse it says how much it wrote to each client, and the
clients read until they have that much. So machine load moves nothing from one pulse to another.
Others may connect to the port too, such as a test process that looks for a free one: the library
hangs up on them before the server sees them. `../spec/lockstep.spock` is a model of all this, and
`compare` checks recordings of the real harness and server against it. A whole history is written
down on both sides before anything is compared. An observation that one side lacks is reported as
incomplete evidence, never as equal and never as a difference.

This is all that the server takes from outside, and what becomes of it here:

| From outside | Here |
|---|---|
| time (`time`, `gettimeofday`) | starts at a fixed moment and grows by a quarter of a second with each pulse; time zone UTC |
| `random`, `rand` | start from the seed; each number is noted with the function that drew it |
| the generator in `xrand.c`, for drunk steps and new items | starts from the time; a hash of its state after each pulse |
| when a pulse begins, which connections can be read and written | the lockstep |
| who connects | the players, one in a pulse; the library sends others away |
| what players type | the history |
| order of files in `players.d` | the same on both sides, as the same files are made in the same order on one file system |
| port, process id, addresses in memory | reach only the server's log, which is not compared |

So nothing that is compared needs to be made equal first, not even the times in saves. A
difference that is wanted goes into a list of `Reviewed` findings, each with the exact text of the
finding: the history, seed, step, pulse, player and field, the old value and the new. It explains
nothing else, and fails when it is no longer found. The list is empty so far.

Two servers that play the same could be the same server. So each rule counts its calls:
`cpp_position_calls` in `src/fight.c`, which a server without the C++ rule does not have, and
`RULES_POSITION_ANSWERS` in `rules/bridge/`, which comes only with the Rust one. The library reads
them in the server's memory after each pulse. The reference must have the first alone, the
candidate the second alone, and both the same number of calls in every pulse. The addresses in the
two programs differ: each is asked for its own (`nm`), and who drew a random number is compared by
the function's name and not by where it is. The rule itself draws none.

After a difference both worlds stay, each with its `record`: which commit, program, world, seed and
input it is about, and then every observation on a line. `diff` shows everything after the first
difference.

`gmcp` loads `interpose/slow.c` into the server, which cuts short its writes to one client, by
chance or in the middle of a message. A socket whose reader is slow does the same, but only
after the system's own buffers are full, which no test can time.

`sweep` runs the game's clock as fast as the machine allows (`interpose/pace.c`). It stops
trying a command in one form at its first failure, so run it again after each fix. It leaves
out `quit` and `shutdown`, and tries `cocoon` and `melt` only once in each form. Mortals have a
name of 16 letters or of one, because some commands add the name to the argument.

`play` makes up sessions of up to 400 lines: commands with too few, too many and too long
arguments, spells, numbers at the limits, and text with control and formatting characters.
It leaves out `shutdown`. The server's random numbers start from the session's seed, but
fights and the time of day can still make a session go another way, so a problem may need
more than one replay. The server runs in a sandbox that only lets it write in its own
directory, because `rsave` hands a god's words to a shell. It goes on after a memory error,
so one session can show several; the first one in its log is the one to trust.

`save_trace` loads `interpose/fileops.c` into the real server with `DYLD_INSERT_LIBRARIES`. It
logs each operation with the state of the character's five files, and can kill the server
before the Nth, or send it another signal. The test only gives operations the spec's names; spock decides whether their
order is allowed. It must reject a recording without the operation that completes a save, a
login that finds less than there was, a crash save that replaces the last save, and a `tw`
that keeps no copy of the save it replaces. An ignored test builds a second server without the
patch that mended the order of a save: there the character is lost, and spock rejects the
recording at the rename that loses it. A match shows that these runs fit the spec. It does
not show that every run would. The crashes are a signal from outside, to a server whose memory
is sound, so no recording has a crash save that is damaged. `NOT_SHOWN` lists the steps of the
spec that no recording takes, and why.

To look at a rejected step of a game recorded with `tw serve --record`, replay it with
`TW_REPLAY_INSERT` set to that library, find the step's `pulse` in the log, and add
`--at PULSE --debug`. `replay.rs` goes the same way.

`effects` makes up a race, a character and up to four worn items, and gives the character to
several players on one server: the twin, without effects; the twin without its items; and one
each with effects that last, effects that wear off within two game hours, effects of which
dispel magic ends some, and effects saved 24 hours ago or ten minutes less. Some effects change
what the server sets again at each read of a save (armor, hit and damage bonuses, saving
throws, bare hand dice, flags and immunities, `reset_char` in `db.player.c`); others change
what it does not (abilities, hit, mana and move points, age, size and skills). A server that
loses effects at a login fails on the first kind, as the server did before patch 0059, and one
that applies them again after the second read fails on the second. `stat` must show the twin's
values plus each listed effect, applied as `affect_modify` in `handler.c` does. A save takes the effects off before it writes
(`write_player`), so the next save must equal the twin's. Without its items, the character's
flags must be its race's alone, and the items must add what they apply and their armor.
Dispel magic clears sanctuary, fireshield, haste and some shields whatever gave them, so those
are left out of what it must leave. The effects avoid flags that stop a player or that the
next command ends. Things that give the same flag are left to the flags test, though a worn
item may share one with an effect of the character that is dispelled. Each run makes three cases.

The menu test takes copies of one character with effects and items. Three quit, and three rent
and three check in with a receptionist that the god loads into the quiet room; of each three,
one chooses 1 at once, one 6 and the first town, and one leaves with 0 and logs in again. The
time left is compared in the saves, before and after: a game hour may pass in between, the same
for each effect.

In the death test eleven die: killed by the god after they quit and came back with 1, in a death
trap that the test puts next to the arena, or in a fight with a monster there; one after its line
dropped, one as the pool that `melt` makes of it, and one while a directory stands where its save
is written first. Each has effects that dispel magic ends and some that it leaves, because a kill
dispels magic. The test reads the save that the death made before it chooses anything at the
menu: coming back with 1 or 6 saves again, and by then the effects are gone in any case.

In the resurrection test each owner dies, comes back with a save that still has the death to undo,
and goes to one of those places. A priest in the room where the corpses of players go then casts
the spell. The death is written into the save, because only one in a fight leaves a record, which
one of the owners does have. Nothing in the game asks to save a character that is not whole, so
`drive/unplayed.c` does, with the server's own objects.

The steps build `drive/effects.c`, a program that links the server's objects (`compile::driver`).
It has one character, another one who casts on them, and nothing else of the game, and does one
thing for each line that it reads: put on an item, cast, end an effect, let pulses pass, attack,
save. After each it prints every number and flag that an effect can change, the list of the effects
with the pulse in which each counts down, and what the player read. `random()` always gives the
number that the test has set, so that luck is what the test wants.

The flags test does the opposite of `effects`: it gives one bit from several places. Its
effects last one and three game hours, so that they end between the items that the player takes
off, in an order drawn for each character; `stat` tells which effects are still listed, and the
flags it shows must be those of the race and of what is left. The invisible character attacks a
monster that lasts, in the arena next to the quiet room, and the god ends the fight by purging
it. A kill would save the killer, and every save, in `write_player`, takes the worn items off
and puts them on again, which gives the ring's flag back; so the save comes last.

`replay` records sessions of `play` of up to 12 lines with `tw serve --record`, whose pulses
take a quarter of a second, and replays them with `tw replay`. A replay writes to nobody, so
what it sends cannot be compared. Instead a recording keeps, for each pulse, a fingerprint of
what the game sent to whom and of how many random numbers it drew, and a replay stops where its
own differs. `interpose/sent.c`, loaded into the recorded server, keeps what the server sends on
each connection and works out the same fingerprints from the calls themselves: what it keeps
must be what the players received, and its fingerprints must be those in the recording. To load
it, `tw serve` runs with `--no-confine` in a sandbox of the test's own, which lets it write only
in its directory. The crash comes from `interpose/crash.c`, loaded into the recorded server and
into its replay. When the test asks, a few pulses after the players typed their lines, it raises
SIGSEGV at the start of the next pulse, which the game handles as a crash of its own: it saves
its players and aborts. It keeps the number of that pulse, and crashes the replay there too. So
a crash does not depend on a bug in the game, which a patch may fix. `tw serve` is then stopped
while it waits to start the server again, so the files are as the crash left them. The last
pulse, where the server stops or crashes, does not end in a sleep, so `sent.c` has no
fingerprint for it: what is sent there is compared with what the players received, and `tw`
checks the replay against the fingerprint that the game's own end (exit or abort) adds to the
recording. A changed byte of what a player said, or of the clock (a second, which shows in a
god's `stat`), must be reported; a byte that changes nothing the game shows could not be. In one
game of each run the second player's line drops: a recording says which write to a player
failed, and its replay must fail the same one. What programs started by the server print is not
recorded: here they are a shell and `cp`, which copies a god's save and prints nothing.

`login` reads where a player is from the prompt on the screen, and leaves it to the spec
where they should be. Together the walks must take every step of the spec and reach all 12
places. They leave out `UseMasterPassword`, which the patched server does not have, and
`FreeBodyLeaves`, which needs somebody to kill them. Three wrong recordings must be rejected.

The server reads one line from each player in a pulse, four times a second. `login`,
`roundtrip`, `save_trace`, `effects` and `passwords` shorten the pulses, so game time runs
faster there too.

A login may change only these fields:

| Field | Why |
|---|---|
| `logon` | the time of the save |
| `played` | grows by exactly the time since the last save |
| `armor` | worked out from dexterity at each login, so the stored value is never used |

The byte after the 20 tongues is not a tongue. The original wrote whatever was next in memory,
and the server now writes 0.

The order of carried items turns round at each login, because loading puts each item in front
of the others. Two logins restore it.

Three things keep a check from passing without having looked:

- A recording leaves out what it does not know, and spock then takes any value for it. So
  `save_trace` and `compare` say which fields of the state their recordings must tell.
- A generated case may never get to the outcome that a property is about. `reaches`, in
  `tests/suite/main.rs`, fails when one of the outcomes comes up so seldom that the inputs cannot
  give it in 1% of the cases, or never. `tests/suite/chance.rs` says how seldom that is. A test
  with a few hundred cases runs more of them while an outcome is missing, up to 1,000.
  An outcome counts once for each case, and one that no list has fails.
- `save_trace` and `login` change one true observation, and every later look at the same thing,
  to the same wrong value. The recording then agrees with itself, and the checker must still name
  the first wrong step.

A test marked `#[ignore]` names a bug that is not fixed yet. Remove the mark with the fix.

## What must have run

A test that is deleted, renamed, ignored or left out of the build does not fail, nor does a model
that is gone, and `cargo test` is content with 0 tests. So [evidence.tsv](evidence.tsv) lists what
must have run, and the job Evidence compares it with the logs of the other jobs of the same run.

| Column | What it says |
|---|---|
| `capability` | What it is evidence for. |
| `kind` | `model`: a model checker went through every state of a small model, or proved it for any size, which says nothing of the programs. `proof`: Kani or Lean showed something of the Rust code itself, for every input. `refused`: an example that goes around the owner of something does not compile, for the reason that it names. `trace`: steps of the real programs, recorded or asked for, were compared with a model. `live`: a test of the real programs with expectations of its own. `tool`: the version of a model checker. |
| `source`, `name` | What has it, and its name there: a test program, as cargo names it (`suite` is this one); a spec and its model; `login`, `midnight`, `pulse` or `group` and a configuration; `kani`, with the crate and its harness; `lean`, with the theorem; `prove-lean.sh`, with what it has to notice; `page.test.mjs`; `doc-tests of` a crate, with the thing that is documented and the how manieth example of it this is. |
| `outcome` | `ok`; `proved`; `refuted` for a wrong rule that a proof has to notice; or the rule that a broken model breaks, as the spec writes it. |
| `on` | `linux`, `macos`, or `any` for both. What needs the other system is named in the report as not shown. |

The tests that `inventory.tsv` gives as evidence must have run as well, and need no line here.

**A new test of `suite` needs a line,** here or in `inventory.tsv`, or `every_test_is_asked_for`
fails. A model, a proof or an example needs one when losing it should not go unnoticed: the report
names those that nothing asks for. When you delete or rename something that is listed, or a model
comes to break another rule, change its line in the same commit: the job names it. The tests inside
`tw` (in `runner/src/`) are not listed: they change with the code beside them. Neither are the long
runs, which are ignored by default.

The logs are a folder with a file `commit`, from `git describe` as in the job, and one file for
each command: `*.txt` from `cargo test` with `2>&1` and from `doc-tests.sh`, `*.jsonl` from `spock check --json`, `*.tap`
from `node --test --test-reporter=tap`, and `*.tsv` with lines of source, name and outcome, such as
those of `spec/check-charts.sh`, `prove.sh` and `prove-lean.sh`. Anything else in it is an error, and so are logs of two commits.

## The inventory

[inventory.tsv](inventory.tsv) is everything that the server answers to or does by itself, and how
far the tests cover each. It is what a port of the server is measured against. One row is one
entry, and its kind and name say which: 11 indices belong to two commands each, and the handler
`do_action` to 195.

| Column | What it says |
|---|---|
| `kind`, `name` | Commands are in the order of the game's table, which decides what a short word selects. |
| `index` | The number that a handler gets. Some look at it, and so do special procedures. |
| `handler` | The function of the server. |
| `posture`, `level`, `privilege` | The least that a character needs. A privilege is a group of commands that `wizset` gives. |
| `from` | The shortest beginning that selects the command; so does every longer one. `kiss` has `k` and `kill` has `kill`, so `ki` is kiss. Every prefix of a name follows from this column, and `conformance::inventory::prefixes` gives them. |
| `where` | The monsters, items, rooms or zones that have it, by number, or the file in `src/` with the patches applied. |
| `coverage` | `unobserved`; `characterized`, when a test compares what it does with what is expected; `compared`, when a test compares the C++ server with another; `rust`, when the Rust server does it; `changed` or `retired` on purpose, with a note that says why. |
| `evidence` | The tests that show it. They show what they do, not every way to use the command. |
| `note` | Patches and known faults that concern it. |

`sweep` as evidence says only that the handler ran on a line of nonsense and overflowed nothing,
so the row stays `unobserved`. A command that is refused, or taken by a program or a special
procedure before its handler, does not count as run: `interpose/inventory.cc` notes the handlers
that players reach, and each test named as evidence for a command calls `shows_commands`, which
fails if the handler did not run there.

The build says which rows of these kinds there are: `command`, `script word` (a word that a
program takes before the game looks for a command), and those that end in `special`, `program` or
`reset`. A monster whose file does not say that it has a special procedure loses it when the first
of its kind is made, so all kinds are made before the table is read.

The rows of the other kinds are written by hand, from the source: `input` (what happens to a
typed line, in order), `menu`, `loop` (what the game does by itself), `timer`, `save`, `client`
and `operator`. For those the test checks that the function is in the server and the text in the
file, and that the tests given as evidence exist, but it cannot see that a row is missing, nor
that the test shows what the row says.

The tables do not name the handler of a program or a reset, so that is written by hand too. A new
kind of either gets a `?`, and the test fails until somebody fills it in.

The list is of the Linux build, and is not checked on macOS.

## The inventory of programs

[programs.tsv](programs.tsv) says what the shipped programs of monsters, items, rooms and zones use,
and what there is that nobody uses, never runs or does not exist. `new` is the language in
`lib/progs`, `old` the one in `lib/mobprogs`. `drive/program_list.c` has the server load the shipped
files and tells what it then has; nothing in it is written by hand.

| Kind | Its rows |
|---|---|
| `... trigger`, `... function`, `... block`, `... check`, `... operator`, `... assignment`, `... variable` | All that the server has, used or not, and what the programs use although it does not have it. The server has no table of checks, variables and operators, so it was asked about each: every check that the source names, every character after a `$`, and every one, two or three marks. |
| `... command` | The word that a line begins with, and the command that it selects. A word that selects none does nothing. A line that begins with `>` or `/` is a mistake in a file. |
| `number` | The rooms, items and monsters that a program names by a number of its own. It may give the number to a variable first. One that it works out is not here. |
| `new constant` | What a `#define` gave a name, with its value, and how many such names nobody uses. An operator in such a value counts too. |
| `file` | The files of programs, with who has them. Nobody has those that are `never loaded`. |
| `special` | The entries of `spec_assign.c` that have no effect: another entry or a shop comes after them, or the monster has no flag for a procedure in its file. Those that have one are in `inventory.tsv`. |
| `procedure` | Functions with the parameters of a special procedure that no monster, item or room has. If other code calls it, `where` says which. |

`uses` counts how often it is written, and a text that several owners have counts once. For a
`file` it is the number of owners.

Three places switch something off before it is compiled, so no row shows it: `spec_assign.c` has
`replicant` for monster 31015 under `#if 0`, `judge` for monster 29903 under `#if NEWPKILL`, and the
houses of rooms 71, 76, 78 and 80 in comments.
