# What is guaranteed, and how well that is shown

A game that people play for years must not lose what they have. This file lists what has to hold,
who sees to it, how well it is shown today, and how well it shall be.

The [live game](README.md) still runs on the C++ server. **No guarantee of it is proved**: what is
said of it rests on tests, so it stops at L3. The proofs are of the [Rust server](game/README.md),
and players have them once that one runs. Of some single functions Kani proves that both servers give
the same: see [below](#how-l5-is-reached).

## Levels

| Level | What it means | What counts as evidence, in [evidence.tsv](conformance/evidence.tsv) |
|---|---|---|
| L1 | It is written down exactly | a model or a theorem that states it |
| L2 | The model of it is right | `model`: spock or everystate, for a small size or proved for any |
| L3 | The program did as the model says, or as the other server, in all that was tried | `trace`, `live` |
| L4 | Wrong code does not compile, or there is one way only | `refused`: an example of the way around it, which the compiler refuses for the reason that is meant |
| L5 | The program's own code is proved, for every input | `proof`: Kani, or Lean on the translated code |
| L6 | The code is proved to do no more than the model allows, step by step | `proof` of a refinement: Lean, with the model written there once more |

A level is for one guarantee on one server. A higher one does not include the lower ones: a proof
about code that the game does not call is worth nothing. So L5 here needs L3 and L4 too, and L6 all of them.

## The list

"Now" is what `main` has; `-` is nothing yet, and "part" means that only some of the ways are shown,
and the text below says which. The Rust server is not whole yet, so what is said of it holds for its
parts. `capability` is the name in `evidence.tsv`.

| | Guarantee | Owner in Rust | capability | C++ now | Rust now | Rust goal | Order |
|---|---|---|---|---|---|---|---|
| A1 | A character that is saved comes back as they were | `savefile`, `game::save` | `saves` | L3 | L5 part | L5 | 2 |
| A2 | A save is never lost or half written, when the process is killed (both servers) and when the power is lost (Rust and `tw` only) | `rules::install` | `saves` | L3 part | L5 part | L5 | 5 |
| A3 | Each item is in one place, never doubled, never nowhere | `World`, `Things` | `places` | L3 | L5 part | L5 | 3 |
| A4 | A handle finds what it was made for, or nothing | `Arena` | `world` | - | L5 | L5 | done |
| A5 | Gold only moves; it is made and destroyed for a named reason | `World`, `rules::gold` | `gold` | L3 part | L5 part | L5 | 3 |
| A6 | Wounds decide who lies and who dies, and nobody dies twice | `Life` in `World` | `life` | L3 part | L4 part | L5 | 3 |
| A7 | Experience and levels are neither lost nor doubled | `rules::progress`, `Life` in `World` | `experience` | L3 part | L5 part | L5 | 3 |
| A8 | A character is played by one player, who gave the password | `game::session` | `login` | L3 | L5 | L5 | done |
| A9 | What a player types is text, and never a code | `game::telling` | `telling` | L3 part | L4 part | L5 | 4 |
| A10 | Nothing that a client or a file sends stops the game | each reader | `client` | L3 part | - | L5 | 4 |
| A11 | Reading a save ends and never panics, whatever is in the file | `savefile` | `saves` | L3 | L5 | L5 | done |
| A12 | A player is in one body, and what is theirs is in one place | `World`, `Bodies` | `bodies` | L3 | L4 | L4 | done |
| A13 | Who is gone cannot be used by a program | `moment`, `game::program` | `programs` | L3 | L4 part | L4 | 4 |
| B1 | A timer goes off once, and not for who is gone | `rules::timers` | `pulse` | L3 | L6 | L6 | done |
| B2 | What effects and items give ends with them | `rules::effects` | `effects` | L3 part | L5 part | L5 | 6 |
| B3 | Only the owner's browser, or who signed in, gets to `tw web` | `runner::web` | `client` | - | L3 | L5 | 6 |
| B4 | The date follows from the time alone, so that a restart at any pulse keeps it, as long as the server keeps its pace | `calendar` | `calendar` | L3 | L5 | L5 | done |
| B5 | A random number is within its bounds, and each one can come, of up to 2^24 where the second generator draws | `random` | `random` | L3 | L5 | L5 | done |
| B6 | Who may use a command | `commands::actor` | `commands` | L3 | L5 | L5 | done |
| B7 | A reset never brings more of a monster or an item than the limit in the zone's file allows, never comes twice for one timer or while somebody plays there who should be left alone, and no zone is forgotten | `Zones` | `zones` | L3 | L4 part | L5 | 6 |
| B8 | A zone brings what the world lacks: each thing counts once, there or in a save | `World` | `counts` | L3 | L4 part | L4 | 6 |
| B9 | The skill check gives one draw and charges the stated price | `skills::using` | `spells` | - | L5 part | L5 | 6 |
| B10 | A monster remembers whom it hates and fears until it forgives them, a player also while they are away, and forgets nobody else with them | `World` | `feelings` | L3 | L4 | L4 | done |
| B11 | Whoever is under a charm obeys whom they follow, and nobody else; a group is the same for each who is in it; and both end with the leader | `World`, `game::following` | `followers` | L3 | L3 | L4 | 6 |
| B12 | A monster hunts nobody who has left the game, and every hunt ends, after as many turns as it has patience for, unless a program gives it more | `Hunt` in `World` | `hunting` | L3 | L4 part | L4 | 6 |
| B13 | A monster has one turn in thirty pulses, whoever comes or goes in between, and whoever dies in their turn does nothing more | `game::monsters` | `turns` | L3 | L3 | L3 | done |
| B14 | Whoever listens to a channel hears what is said there, if it can reach them, and nobody else does; each channel is blocked by itself | `game::channels` | `channels` | L3 | L5 part | L5 | 6 |
| B15 | Who may attack a player is one rule for every part that asks, and nobody takes a refusal for a yes | `World` | `duels` | L3 | L4 | L4 | done |
| B16 | A number that a god sets is one that the game can hold and reckon with, and what is no number sets nothing | `game::gods` | `gods` | L3 | L4 part | L4 | 6 |
| B17 | What somebody writes on a board is one message when it ends, however it ends; whoever has the pen can finish or loses it at last; and no message is lost with the file | `game::session`, `game::boards` | `boards` | L3 | L4 part | L4 | 6 |
| B18 | Whatever goes from one player to another, by hand or in a letter, is in a file all the time: never nowhere, and twice only after a kill. Letters are for their player and for nobody who comes to have the name | `game::mail`, `player::saving` | `letters` | L3 | L4 part | L4 | 6 |
| B19 | What a monster does with its spells and skills is of use when it does it, the best of its set, and paid for once, and each of its turns ends | `monsters::abilities` | `abilities` | L3 | L3 | L5 | 6 |
| B20 | After a crash, the corpse of the player who died last lies there with all that was in it, or not at all if anything of it is somewhere else | `game::last_corpse`, `World` | `corpses` | L3 | L4 part | L4 | 6 |
| C1 | Fights, spells, scripts and messages are those of the old game | each part | `compare` | L3 part | - | L3 | with each part |
| C2 | One server to a directory, and time travel keeps one | `runner` | `supervisor` | L3 | L3 | L3 | done |

What stays at L3 on purpose, also inside a guarantee whose goal is L5: what depends on the disk, the
network or `crypt`, which no proof of our code reaches; and the hundreds of spells, texts and scripts, where "as in the old game" is the
guarantee, and only a comparison with the old game can show that.

For time travel on macOS, `a_stop_belongs_to_the_pulse_that_recorded_it` compares the
game's signal deliveries with a replay that receives only the recorded inputs. A stop
already pending at the end of a pulse belongs to that pulse. One arriving after the
sample waits for the next, even when a different signal was pending. This tests the
real recording library with the server's mask and sleep sequence. The operating system
can coalesce repeated instances of the same signal.

## What holds for the code as a whole

Some rules are about who calls whom, so no type, proof or test of one part can say them.
[semguard](https://github.com/leostera/semguard) reads the names in the whole program and checks them in
seconds (`conformance/guard.sh`, one file for each rule in `.semguard/rules`); a planted mistake for
each, in `.semguard/planted`, shows that it is noticed (`guard-can-fail.sh`).

| Rule | What it is for |
|---|---|
| `game-is-quiet` | `game`, `rules` and `savefile` touch no file, clock, network, process or thread. So the game answers the same when it is asked the same, which the proofs and the comparisons with the C++ server take for granted |
| `one-clock` | Only `server::host::machine` reads the clock: a pulse has one time |
| `one-who-visit` | Only `Server::start` opens the startup check. Only that check holds the permit to accept a WHO visitor or close the listener |
| `ready-names` | The name worker owns the resolver call. The ordinary queue and reply paths may poll but do not use a blocking send, receive or join (A10) |
| `files-in-one-place` | Only `server::files` and `machine::install` touch files, so no save goes around the steps that A2 proves |
| `one-collection` | Receiving letters reserves one name and opens one receipt save. Prepared gifts and posts go through the two-file owner. Only the installer of a player save may ask for its one-use writer. Only the transfer writer may confirm a paired save. Only the server’s file owner may start a transfer involving a corpse. Only the launcher resolves an interrupted delivery on startup. A replay checks unconfirmed player saves at the end of their turn, before a rewind can replace the live files |
| `one-name-change` | A change of player name goes through the auction payment sweep and the file reservation. Only the launcher settles an interrupted transfer on startup |
| `gone-for-good` | Only `machine::install` removes or renames a file in the server. Removal reports a failure at the unlink or the folder flush. A board can also keep its last file with a link (B20) |
| `initial-counts` | Only the list reader may open an entry as spelled on disk or submit a save to the initial item counts. The optional second pass uses the ordinary player filename. |
| `one-equipment-list` | Only a save known to be in place can request the readable equipment list. The file adapter checks the report before replacing its contents. Kani checks the hand labels, column width and closing order for two enclosing bags |
| `files-that-grow` | Only `Files::append` writes behind what a file has. `game::notes::Line`, `game::player::readings::Entry` and `game::actions::Line` show their line only if it fits after what is there. Only reports on reads start anew on a scan of all players. The Rust server also limits each action file to 256 MiB. A line that would put the file over the limit stays out. The server reports this once until a write succeeds |
| `builder-files` | Instazone and Rsave alone send records to their writers. Only the two installation protocols may finish a staged file. The rule checks who calls each step. The proof checks their order |
| `whole-saves-in-tw` | `tw`, which mends a save that was cut off, gives a god their powers and sets a password, puts only a `Whole` save in the place of a character's file (A1). A backup is a copy of any file, damaged or not, and no server reads it |
| `nothing-stops-the-game` | No `unwrap`, `expect`, `panic!`, `assert!` or `unreachable!` in what runs (A10), except in a constant, where the compiler stops, or with an explicit reviewed justification. `.semguard/baseline.json` is empty |
| `one-last-word` | Only `fight::killed` starts the shared view of a monster's last words and gives the final number to the death. Only posture commands move the speaker during a program. They use the same reported position as Score and Look. A spell checks the position its target shows. Only the two death programs pass a death into a greeting or spell reply. Room acts and program triggers ask who is awake during that speech. |
| `one-way-for-lines` | Only `server::acting` carries out a line, of a player or of a program. There commands are counted, so a program that starts itself ends |
| `proved-is-used` | What ships calls each public function of `rules`: what is proved is what runs, and no comparison is about something that the game does not do |
| `proof-reaches-its-cases` | Each proof with Kani has a `kani::cover!`, itself or in what it calls. `conformance/prove.sh` then makes sure that each case was reached, so that no proof is about nothing |
| `taking-an-item` | Within `carrying` and `skills::palming`, only `carrying::take` transfers an item into inventory. Dropping, packing and donating move it out |
| `selected-kind` | Load keeps the entry chosen by name. A search by number may find a different monster or item in the same file |
| `world-through-its-owner` | Who may ask `World` to move, make, charm, group, set to fight or to hunt somebody, or to take them out of the world, which only `game::leaving` does: only the part that does the other half of it, which is what others read and what has to wake or end with it (B7, B11, B12, B15) |
| `bonds-through-company` | Only `game::world::live::character::company` may bind `CHARM`/`GROUP` flags or install a charming effect via `binds` or `begin_charm` (B11) |
| `written-once` | No function and no constant of the server is there twice, and none does by hand what `rules` does. What is mended or proved in one place holds everywhere. `.semguard/baseline.json` is empty |
| `world-below-its-parts` | What `World` is made of, and what only looks at it (`sight`, `find`, `telling`), names no part of the game above it. So a part can be replaced or taken out, and what is shown of the state holds whichever parts there are |
| `same-every-time` | Chance has one stream, which the start of the server makes (B5); no order comes from a `HashMap` or `HashSet`; `game`, `rules` and `savefile` keep nothing beside the `World`. Without this no story could be played twice, or by both servers |
| `commands-through-interpret` | Whatever somebody types, orders or writes in a script comes to its command through `interpret`, which asks who may use it (B6) and has the programs hear it |
| `room-programs` | Both script lookup and the start of each function call `room_with_script`. A rebuilt room can have the same number without owning the old script (A13) |
| `one-program-table` | Only startup installs the programs. A live reload changes the installed scripts and the builder listings together between turns |
| `index-programs` | Neither language looks up an attached program by the bare number read from a character or item. A repeated number can identify a different entry (A13) |
| `assigned-procedures` | Items reach their procedure through `assigned_item`. The monster lookup checks `numbered_monster` and the kind. A gift reaches a teacher through the same lookup. Only the comparison driver can choose a turn from the list independently of the actor. Two file entries with one number can have different procedures (B13) |
| `monster-turns` | Idle and fighting monsters reach their procedure through the same call. Only the monster routines can choose an ability table, and the server acts as that monster when it uses one (B13, B19) |
| `arguments-in-one-place` | Whatever somebody typed behind a command is read by `game::commands`, which has one function for each way in which the C++ server does it. `stories::names_are_read_the_same` and `stories::gods_read_names_the_same` vary names in the command stories with extra words, nobody, oneself, a second match and a number beyond a signed 32-bit integer |
| `magic-through-its-caster` | A spell goes off only through `game::spells`, which asks first who may cast it, what it costs, and whether something with magic in it has a charge left (B9): `use_magic` for what somebody types, `spells::caster` for a monster |
| `skills-through-their-table` | `skills::feats` admits a player or monster before a skill asks for a target (B9). Only Doorbash, Shift, Retreat and Suggestion can ask separately |
| `fights-by-the-table` | Who fights whom after a spell or a skill is said in `fight::aims`, which only the steps of `spells::gives` reach. `set_fighting` has no other caller there but `turns_on`, which asks first whether somebody fights already. Only `skills::auras` asks `feels_aura`. Only `live::fights` takes the full list of attackers directly. A blow, spell or skill uses `attacker_count` |
| `home-in-one-place` | `World::home_of` alone says where a player or monster is at home and who has no home. The bare number, which is 0 for those, is for their save (A1) |
| `whole-client-messages` | Only `server::server::writes` writes to a line that has a client. A full house replies as part of refusing entry. A blocked notice does not delay a rewind. The same writer completes the current message ahead of notices. Kani checks cuts of two Telnet offers across repeated switches and the boundary between a room update and a death notice. |
| `connection-of-a-body` | In the server only `Play::connection` finds the connection of whoever acts in a body. A player may have two bodies, and by the wrong one nobody is found, without a word: so nobody in a shape waited after what they did |
| `corpses-in-one-place` | `ItemTraits` alone says whether a thing is a corpse or a carcass, and whose. It was written twice, and one of the two forgot to ask for a container. A chest whose key has a number looks the same |
| `entry-of-a-load` | Only Load Player can ask for a reset before the new player's belongings count. |
| `news-through-channels` | Who may speak to all who play without asking `channels::who_hears` (B14): the weather, thunder and the welcome of a newcomer, which are on no channel |
| `weather-in-its-hour` | Only the change of hour opens or closes the gangway, lands the crew and applies a disaster before weather programs. Lightning between hours has its own clock |
| `one-behind-each-handle` | Flags character and item constructors outside their owners and calls to `std::mem::swap` in the files with the tables (A4, B1, B2) |
| `rooms-at-startup` | Only startup assigns compiled room commands. During play both the command and `stat` look for the room by its handle (A4) |
| `return-from-at` | The `at` and `mpat` commands cannot call `come_into` directly. Both ask `movement::visit` to carry out the command and return whoever stayed there (B7) |
| `typed-is-not-ours` | Nothing that runs leaks memory, which would turn a typed text into one of our source (A9) |
| `visible-equipment` | The passive display cannot read worn items or raw effects directly. The equipment command and the panel share the visibility and shapeshifter checks. Live tests cover a hidden item that affects its wearer in both sets of flags. |
| `map-styles` | Only the style catalogue selects the ground, projection and pieces. Its painters have no dependency on the atlas, the walker or the page. A test exercises the same navigation and warnings in every registered style. |
| `browser-transport` | Only `stream.js` can start a browser request. It serializes commands by attachment and discards uncertain input when the stream is interrupted. |
| `animation-frames` | Only `motion.js` schedules canvas frames or starts Web Animations on the map. A Spock driver exercises hide, pause, redraw, replacement and cancellation, including callbacks arriving after their owner has left. |
| `map-gestures` | Only the shared gesture handler may take or release a pointer on the map or the miniatures. Releasing a drag, pinch or cancelled press must never walk. |
| `live-visit` | The page asks the current visit to accept observations, present a room or start a walk. Its controls can stop a walk and steer a camera. Everystate checks the loss of authority on death, darkness and identity changes, and progress of a pending frame. |
| `visual-effects` | The browser decodes an outfit once for both miniatures and the map. Only the decoder may combine raw conditions and named effects. Spock tests overlapping sources, incomplete reports and replacements against the browser functions. |
| `visible-effects` | The command and the character panel read a fresh `rules::effects::Listing` for one body. Only `NamedEffect::of` chooses the name and kind of each entry. |
| `outdoor-weather` | Weather reports, terrain, the map, announcements, spells, disasters and lightning ask `World::outdoors` about the character’s current room. The map and the commands share `Sector::terrain` and `Report::condition` for the ground and the seasonal weather. Someone with no room hears indoor announcements. Lightning also checks the sector. |
| `one-list-of-what-waits` | Only the list in the world asks the `Heart` for a timer (B1): whoever lets something begin cannot forget it, and what is due together comes in the order of the C++ server |
| `spock-in-one-place` | Only `conformance::spock` starts spock, and believes no report that does not fit how spock and the drivers ended, the walks that were done, and where a planted mistake has to show |
| `spock-drives-what-is-linked` | A driver that spock starts links no program of `drive/`, and gets the one that its test has linked. Spock starts one for each `test` of a spec, and two tests took twice as long for it |
| `count-new-properties` | A roll for a random property in the running game goes through a function that updates the total shown by `world`. The rule sees the call, while the comparison with C++ checks the amount. |
| `properties-leave-a-line` | Only `reaches` of the suite asks Ephyra whether a property holds: it leaves a line of how many cases ran, and the job Evidence refuses a replay, too few of them, and a property without a line |
| `gold-for-a-reason` | Who may make gold or destroy it, and why (A5): whoever pays or is paid by the world outside, or says what somebody brings into the game |
| `levels-in-one-place` | Only `Life` begins a `Progress`, with what a save or a record says of somebody. From then on only its steps change their experience and their levels (A7), and nobody puts a new one in its place. A level for nothing is for whoever begins to play |
| `tests-that-run` | A `#[test]` stands only where something runs it, in `runner` or in `conformance/tests`: the other crates have `test = false`, and `cargo test` passes over what stands there without a word |
| `refused-for-a-reason` | Each example that must not compile names the error that it is refused with, or a typo would pass for a way that is closed |
| `asked-in-one-place` | Only `conformance::asked` reads the variables with which somebody asks something of the tests. There each says whether the tests show less with it, and `log-tests.sh` begins nothing with such a one, so no log that counts comes of a run that took a short cut |

The [C++ rules](.semguard/cpp/README.md) apply after all the patches in `compat/`.
`conformance/guard-cpp.sh` checks that the server goes through the owners the patches
introduce, such as `install_save` for a save.

Two tests do the same for what semguard cannot read, Lean and the specs:
`assurance::whatever_is_in_rules_has_a_proof` wants a proof that names each public function of `rules`, or a
reason in `conformance/unproved.tsv`, and `evidence::a_spec_drives_both_servers_or_says_why_not` wants the
old and the new server behind each spec.

This is no proof: semguard sees names as they are written. An index out of range, a number that overflows and a
loop that does not end stop a server as well, and these rules do not see them.

## How L5 is reached

**What Lean proves is in two small crates** (`rules/` and `savefile/`). They have the fields that a rule
protects, and these are private, so the compiler refuses every way around it. `game` calls them and has
no second copy. `game` itself is not translated: how it uses them is read and tested, and the text of
each guarantee says what that leaves. The two are plain Rust, so that the tools can read them: no closures,
no iterator chains, no unsafe code. Whatever is convenient but needs no proof stays in `game`.

**Few abstractions, each proved once and used many times.** They take away a whole class of faults:

| Abstraction | What can no longer be written | Used for |
|---|---|---|
| `Table`: entries in the order of their keys, each key once, in one list | an index that disagrees with what it is an index of | under the next two, and timers |
| `Arena` and `Id`: a handle has a number that is given once | using what is gone, or what took its place | rooms, characters, items |
| `Within`: each member is with one holder or none, and both ends agree | lists that disagree, a thing in two places, circles | under the next one, and people in rooms, followers, riders, and who fights whom |
| `Things`: a thing comes with its place, and goes with it and with all that is in it | a thing that is nowhere, a place of a thing that is gone, two things in a slot | items |
| `Purse`: gold leaves one and arrives at another in one call | gold taken and not given, given and not taken, below 0, round the end of the number | trade, bank, auctions, mail, rent, loot |
| `Progress`: experience and levels change only by a named step, and what is given to somebody else can come back once | experience that is lost or doubled, a level that changes by the way | whoever learns, dies, is robbed, waits, gives to a guild, or pays for a level |
| `Lesson`: only the rule that says whether somebody can have one makes it, and whoever has it pays with a practice | a skill learned for nothing, or a practice taken for nothing | guild masters |
| `Life`: wounds, position and death change together, and a death gives one `Death` | standing with 0 hit points, a second corpse, experience lost twice | fights, traps, poison, weather, gods |
| `Here`: somebody who is in the game, until something is done that can make somebody leave | going on with who was there before | programs; next fights and skills |
| `Writable`: only a save that was read without loss, or that somebody accepts, can be written back | writing over a damaged character | every save |
| Worked out, not stored | what stays behind when its cause is gone | weight, light, armor, flags |

**Two proof tools, by size.** [Kani](https://github.com/model-checking/kani) tries every value of a
few numbers. What has no largest size, such as any number of items or a text of any length, is proved
in [Lean](https://lean-lang.org): [Aeneas](https://github.com/AeneasVerif/aeneas) translates the
crate to Lean on each run of CI, so the proof is of the code that is there and not of a copy.
The pinned official Lean 4.36.0 independently compiles every positive proof from source, replays it
through the official `leanchecker`, and exports the digest-bound clean outputs for isolated
mutation checks with the same compiler. [slean](https://github.com/vjeux/slean) checks the clean
build in parallel. Setup checks the pinned Mathlib files again on every run. Only the root
`.sum` written after verification is excluded. The `mathlib-contents` check repeats
setup validation on a small fixture and requires a changed file to fail despite the receipt.

**Spock keeps the design and the sequences**: who does what in which order, with every step that can
come between. The theorem in Lean and the rule in Spock have the same name, so that one can be read
beside the other. `spock test` drives both servers with the same steps.

**The same as the old game, for every input.** Where a rule reckons with integers, flags and small
tables, [`conformance/equal.sh`](conformance/equal/README.md) proves with Kani that the function of the
patched C++ server and the rule in Rust give the same. The C++ text is cut out of the patched source
each time, and g++ has to make the same machine code of it as in the server. Then no comparison of
generated cases is needed.

"Every input" has its ends, and they are here for each pair. Mostly the sum of the server does not fit its
number there, and C++ does not say what comes out. The code beside each bound gives its reason. A test sees
that no pair is missing here.

| Pair | What it is about | For which inputs it is proved | What is left, and where it is |
|---|---|---|---|
| `ability` | how much each of the 252 spells and skills is worth to a monster and when the judge asks to teach it disarm | one alone or two, 0 to 127 attackers each, hit points from −1,000,000,000 to 1,000,000,000 and maxima from 1 to 1,000,000,000, abilities cut as for a monster | the actual limits, room, lessons, effects and numbers of the two are compared in `abilities::a_monster_does_what_it_does_in_the_server`. Where stun or pinch depends on a power of e, all 511 level differences are compared with the C++ judges |
| `afar` | whether something that is thrown or fired hits | up to 1,000 rooms away | what a race makes of abilities: `effects::abilities`; what comes of a hit: `blows::afar` |
| `affect` | whether a spell is active and how a joined effect combines duration and modifier | up to 2 existing effects, any spell and apply slot, any `i16` duration, modifiers up to 2^60 either way, both averaging flags | longer lists and side-effecting flag updates are compared in `effects::histories::every_step_does_the_same` |
| `alignment` | where somebody stands after a kill | up to 2,000,000,000 either way | nobody gets beyond 1,000 by playing |
| `areas` | room ranges for a file, door commands and saved bits, length of a zone comment and the result or error of checking a teleport count | every pair of signed room numbers, all 16 bits of an exit, all comment lengths for a prefix of at most 66 bytes and all signed inputs to a clock, also with a missing count | reading the numbers, preparing the comment, setting a room and the order, text and durability of whole files in `stories::commands_of_gods_do_the_same`, `ends::a_room_is_read_back_with_the_longest_text_that_can_be_written` and `rules::install::proofs::a_replacement_waits_for_the_previous_file_to_be_safe` |
| `armor` | what a piece is worth where it is worn | worth up to a third of an `int`, either way | - |
| `attacks` | how many blows somebody has in a turn | their own and those that things give, up to 10,000 each, either way | - |
| `bids` | which bids count, and which prices somebody may ask | all | that they have so much gold, which is asked behind it there, and in `bid` here |
| `blackjack` | card values, who draws, busts or wins, prizes and bank changes | 2 to 12 cards of any rank, stakes from 100 to 10,000, a positive bank at the deal and as low as −250,000 afterwards, totals of 3 to 31 after a hit, 2 to 21 for a player who stays and 2 to 26 for the dealer | seating, the actual draws, messages and how much gold fits in a purse in `stories::the_same_hands_and_gold_at_blackjack` |
| `builders` | create a room range, list rooms with exits, choose zones to reset and decide whether a sweep is possible and which rooms it clears | every signed range and sweep condition including whether the void exists, up to four rooms in the exit loop, one to five zones in reset order, after reading the numbers | the whole range in `game::gods::building::proofs::neighbouring_zones_share_no_room_and_leave_no_gap` and `game::gods::building::proofs::only_a_minus_one_asks_for_every_zone`. Reading the request, room contents, connections, permissions and the effects in `stories::commands_of_gods_do_the_same` and `zones::resets::both_servers_follow_the_model_of_zones` |
| `change` | what an effect or an item changes | up to 12 steps of strength, 32,768 years, 2^45 of all else | that no more than 128 steps count is read |
| `contest` | how something against somebody goes, for how long it stuns | all | the limits of a race are in the abilities that it is given: `players::each_table_is_that_of_the_cpp_server` |
| `damage` | what protection leaves of damage | up to a quarter of an `int`, of one kind of the first 31 | - |
| `duels` | who may attack whom | all signed team numbers and all other inputs, if only a player is ever in the body of another | `duels::who_may_attack_whom_is_as_in_the_server` checks who the `World` finds and the values of text, character, item and room teams |
| `experience` | what somebody keeps of what they learn or forget | up to 2^40 before, up to half an `int` more, any loss but the lowest `int` | what they read is compared |
| `flee` | what running away costs | any levels of both | whether they get away is compared |
| `hits` | how likely a blow hits | any given count from 0 to 127, whoever can defend themselves and does not dodge | `blows::tables::everybody_dodges_as_often_as_in_the_server`. A separate Kani proof checks the count after each start or stop, even in a larger crowd. `fights::people_fight_as_in_the_server` compares a Heroic Rescue with 127, 128 and 129 enemies, then one leaving, then one left when the rescuer changes body. A god reads the program log after each step. A second proof checks the last two opponents and a separate fight, including a stop repeated and a death |
| `left` | what is left of a blow when it gets to somebody | up to an eighth of an `int`; effects of up to a fifteenth on what they can have; nobody in a shape | the draws, what saves a life, falling off a mount: `blows::whole` |
| `lesson` | whom a guild master teaches a skill, and how well they know it then | all, if they know no more than 255 percent before | how the skill is found by its name, and what they read: `stories::pupils_learn_the_same` |
| `level` | who rises by a guild master, and what is left of their experience | all, in each class | what comes with a level, and what they read: the same story |
| `loading` | whether an item stays and whether a zone asks for a monster | known indices, room and leader available, all signed counts and limits, each item type byte, all long levels, both starts, all percent rolls | counting, placement and the rest of the reset in `players::both_do_what_the_model_of_counts_says`, `players::nothing_that_comes_or_goes_is_miscounted`, `zones::every_limit_is_as_in_the_original` and `zones::resets::every_shipped_zone_is_reset_as_in_the_original` |
| `mistake` | what a mistake teaches, and whether a number is drawn and between which limits | every percentage from 0 to 255 and every draw from 1 to 101, with the limit of 90 used by both callers | the skill and the messages, as in `doorbash::a_door_gives_way_as_in_the_server` |
| `position` | what hit points make of a position | any hit points, any position from 0 on | - |
| `recovery` | how much comes back in an hour, and how much one can have | hit points up to 18 below the end of an `int`; mana at an age of up to 4,096 years of the game, either way | which room, age and skill it is: `recovery::an_hour_does_the_same_to_everybody` |
| `rested` | what comes back in the time away | any time; up to 3 points an hour, and the product alone for any number | that both together hold for more than 3 is read |
| `rooms` | teleport and current requested on arrival, order and due pulses | free timers, any body kind, sector, speed, time, count, mask and pulse of the hour | prior timers, renewals, rides, failed destinations and room removal in `spec/room_timers.spock` and `pulse::both_timers_follow_the_model`. A cleared teleport in `stories::whoever_waits_goes_to_the_same_void`. The cargo and death trap in `stories::deaths_are_the_same` |
| `saving` | who escapes a spell | all | - |
| `scraps` | what breaks when somebody is hurt | one try, for any thing | up to 76 tries: see below |
| `shops` | the running total for the final bill | every nonnegative signed price and prior total. Rust also caps the wide sum of any two unsigned amounts | the prices, transfers and stock, including a keeper buying three lamps from the same purse, in `telling::shops::a_shop_trades_as_the_servers_does` |
| `sight` | who sees whom, a thing, a room | all, if no monster and no shape has the trust of a god | that the `World` says the same of its people: `movement::everybody_sees_whom_they_see_in_the_server` |
| `skill` | how well somebody can do something | two changes, up to a quarter of a `long` each | that more are added one by one is read |
| `solo` | what a solo killer receives from a monster's experience before `gain_exp` | every nonnegative `i64` monster experience; negative values clamp to 0 in Rust | group shares are compared in `experience::a_group_shares_as_in_the_server` |
| `stabs` | what comes of a stab from behind, and whether they turn around | all | who escapes a skill: `feats::as_many_are_safe_as_in_the_server` |
| `strength` | steps of strength, and what it lets a monster wield | up to 12 steps, from every strength | that more only repeat the step is read; a loop around them: `effects::armed` |
| `suggestion` | which commands a bard can suggest | command numbers 1 through 9,999, excluding the padding and end marker | `suggesting::the_same_commands_can_be_suggested` checks the number and result for every name in the command table |
| `worth` | what a monster is worth to whoever kills it | any monster below level 10; at any level, one that has nothing but attacks | the two together above level 9, where the factor is a fraction: each shipped monster at one level, some at every level, `world::the_shipped_world_is_as_in_the_original` |

**One loop is compared and not proved**: how often armor and a weapon are tried when they are harmed, up to
76 times (`DamagedByAttack` in scrap.c, `harms` in `game::scraps`). One try is proved for any thing
(`equal::scraps::a_thing_withstands_as_much`), and the suite compares the rest on real items
(`scraps::what_breaks_is_what_breaks_in_the_server`). Kani did not end in ten minutes on a machine of
GitHub, in any of these forms, so nobody needs to try them again:

- 0 to 76 tries that end badly and then one that ends well, one number after the other, for a plain thing;
- any thing, two tries with any number, and any number of bad ones after them;
- the same in two halves: any thing with two open tries, and a plain one with any number of bad ones.

Lean would see our side of it alone.

### What makes it count

1. CI translates and proves the code of the same commit. A proof that did not run is no evidence.
2. No `sorry`, no `native_decide`, and no axiom but those that are listed: CI prints them.
3. Each file of claims has a wrong version of the code, at least one, of which Lean proves that a claim is
   false. Not each theorem has its own. A proof with Kani says which cases it has reached.
4. Each way around an owner has an example in its documentation that does not compile, and that names
   the error. `conformance/doc-tests.sh` runs them, and makes sure that the error is looked at.
5. The proved function is the one that runs: `proved-is-used` sees that what ships uses its module. That a
   mistake planted in `rules/` fails a test is shown for `rules::position` alone.
6. A test reads the table above (`conformance/tests/suite/assurance.rs`). It fails if a level has no
   such evidence, or a guarantee no text.

### Listing effects for the player

`affects` and `Char.Appearance` use the same cursor. CI requires the Lean proof
`rules::effects::one_line_per_run` and its negative control
`rules::effects::repeating_a_line_is_noticed`. These check how the game lists effects.
B2 below concerns what happens when effects end.

The cursor starts with zero as the previous number. Each read terminates and either
advances to the next distinct run or reaches the end, leaving the effects intact.
Comparing every change to zero would list armor twice for two adjacent changes.
Lean refutes that version. Spock checks the cursor against each body in the histories
generated by `spec/effects.spock`.

The game tables supply each name and kind. The live GMCP comparison checks both
servers when meditation ends between two runs of armor and when only a prefix of
a long list fits in the frame.

### What carries levels 5 and 6

A capability has proofs of many things, so whoever claims one of them says here which are about it: what is
proved, which wrong rule is refuted, and what the compiler refuses.

| | Proved | Refuted | Refused |
|---|---|---|---|
| A1 | `savefile::write::comes_back_as_it_was`, `savefile::write::has_a_file`, `savefile::read::exact_is_the_same_file`, `savefile::read::gives_a_whole_save`, `savefile::made_whole`, `rules::things::what_is_met_is_listed`, `game::player::item::proofs::no_number_is_cut` | `savefile::write::a_part_that_is_forgotten_is_noticed`, `savefile::write::a_length_that_is_forgotten_is_noticed`, `savefile::a_zero_in_a_text_is_noticed`, `rules::things::what_is_said_to_be_in_the_next_is_noticed`, `game::player::item::proofs::a_number_that_is_cut_is_noticed` | `text::Bounded - compile fail #1`, `record::Skills - compile fail #1`, `record::Alias - compile fail #1`, `record::Aliases - compile fail #1`, `items::Items - compile fail #1`, `save::writable::Writable - compile fail #1`, `save::writable::Writable - compile fail #2` |
| A2 | `rules::install::there_is_always_a_whole_save`, `rules::install::installed_is_true`, `rules::install::failed_says_how_far`, `rules::install::the_rest_is_finished`, `rules::install::what_is_read_stays`, `rules::install::proofs::a_whole_save_is_there_whenever_it_stops`, `rules::recovery::proofs::a_readable_save_becomes_name`, `rules::recovery::proofs::who_was_deleted_stays_deleted`, `rules::recovery::proofs::no_readable_save_is_thrown_away`, `rules::name::proofs::a_bad_spelling_gets_no_file`, `rules::name::proofs::every_good_name_is_lowercase`, `rules::name::proofs::the_letters_and_their_folder`, `game::player::renaming::proofs::neither_name_can_be_used_while_in_doubt`, `game::player::renaming::proofs::the_reader_gets_only_one_receipt`, `game::player::renaming::proofs::only_the_winning_receipt_reports_a_change`, `game::player::renaming::proofs::a_delivery_keeps_both_names_until_it_settles`, `game::player::renaming::proofs::a_letter_only_reserves_the_senders_save`, `rules::rename::proofs::only_a_complete_name_can_be_used`, `rules::rename::proofs::a_different_move_cannot_be_finished`, `rules::rename::proofs::the_letters_follow_the_only_name`, `rules::rename::proofs::the_first_cut_can_always_be_resumed`, `rules::rename::proofs::two_cuts_and_a_quiet_boot` | `rules::install::a_name_before_the_bytes_is_noticed`, `rules::install::whoever_tells_before_the_folder_is_flushed_is_noticed`, `rules::recovery::a_cut_save_that_is_taken_is_noticed`, `rules::install::proofs::a_swap_before_the_flush_is_noticed`, `rules::install::proofs::whoever_tells_before_the_folder_is_flushed_is_noticed`, `rules::recovery::proofs::a_crash_save_that_is_always_used_is_noticed` | `install::Installed - compile fail #1`, `save::install::Installed - compile fail #1` |
| A3 | `rules::things::each_is_in_one_place`, `rules::things::what_it_is_in_is_there`, `rules::things::one_in_a_slot`, `rules::things::what_is_added_is_first`, `rules::things::what_is_put_is_first`, `rules::things::what_is_in_it_goes_too`, `rules::things::all_are_handed_over`, `rules::within::both_ends_agree`, `rules::within::nothing_is_in_itself`, `rules::within::one_thing_moves`, `rules::within::what_is_taken_is_nowhere`, `rules::within::clear_takes_all`, `game::world::live::within::proofs::every_holder_is_read_as_it_was` | `rules::things::who_forgets_what_is_inside_is_noticed`, `rules::things::two_in_a_slot_are_noticed`, `rules::within::who_stays_with_the_old_holder_is_noticed`, `rules::within::whoever_goes_into_themselves_is_noticed`, `game::world::live::within::proofs::two_places_with_one_number_are_noticed` | `things::Things - compile fail #1`, `within::Within - compile fail #1`, `world::live::World::add_item - compile fail #1`, `world::live::World::add_item - compile fail #2`, `world::live::World::add_item - compile fail #3`, `world::live::item::Item - compile fail #1`, `world::live::item::Item - compile fail #2`, `world::live::item::Item - compile fail #3` |
| A4 | `rules::handles::what_is_there_is_found`, `rules::handles::nothing_else_is_reached`, `rules::handles::what_is_gone_stays_gone`, `rules::handles::handles_are_in_order`, `rules::handles::only_what_is_meant_goes` | `rules::handles::a_number_that_is_given_again_is_noticed` | `handles::Birth - compile fail #1`, `handles::Handles - compile fail #1`, `world::live::arena::Id - compile fail #1`, `world::known::Known - compile fail #1`, `world::live::character::Character - compile fail #2`, `world::live::character::Character - compile fail #4` |
| A11 | `savefile::read::always_answers`, `savefile::proofs::nothing_is_read_beyond_the_end` | `savefile::read::a_length_that_is_believed_is_noticed`, `savefile::read::a_text_that_goes_on_for_ever_is_noticed`, `savefile::proofs::a_sum_that_goes_round_is_no_place` | nothing is kept that somebody could write: it reads a file and answers |
| A5 | `rules::gold::every_step_is_done`, `rules::gold::a_payment_moves_or_nothing`, `rules::gold::nobody_has_less_than_nothing`, `rules::gold::the_sum_is_nothing`, `rules::gold::a_new_purse_is_empty`, `rules::gold::only_an_empty_purse_goes`, `rules::gold::purses_are_counted` | `rules::gold::a_purse_too_small_is_noticed`, `rules::gold::whoever_pays_themselves_is_noticed` | `world::live::money - compile fail #1`, `gold::Gold - compile fail #1`, `gold::Gold - compile fail #2` |
| A7 | `rules::progress::proofs::whoever_learns_or_loses_keeps_their_levels`, `rules::progress::proofs::a_robber_gives_nothing`, `rules::progress::proofs::what_was_given_can_come_back`, `rules::progress::proofs::a_death_costs_once`, `rules::progress::proofs::a_level_is_one_of_one_class`, `rules::progress::proofs::a_level_costs_its_experience`, `rules::progress::proofs::experience_comes_home_and_no_level_does`, `game::world::live::character::reward::proofs::nobody_loses_by_a_kill` | `rules::progress::proofs::a_death_that_costs_twice_is_noticed`, `rules::progress::proofs::a_level_for_nothing_is_noticed`, `game::world::live::character::reward::proofs::a_share_that_goes_round_is_noticed` | `progress - compile fail #1`, `progress::Given - compile fail #1`, `progress::Given - compile fail #2` |
| A8 | `game::session::player::proofs::an_arrival_stays_whose_it_is`, `rules::session::session_invariants`, `rules::session::ownership::one_controller`, `rules::session::ownership::takes_over`, `rules::session::ownership::arrival_once`, `rules::session::ownership::admission::grants`, `rules::session::ownership::admission::controls_entry`, `rules::session::ownership::admission::returns_to_play`, `rules::session::ownership::admission::takes_only_its_own_grant`, `rules::session::ownership::seats::one_live_seat`, `rules::session::ownership::seats::reclaims_seat`, `rules::session::ownership::seats::every_session`, `rules::session::ownership::seats::session_control` | `rules::session::empty_hash_matching_is_noticed`, `rules::session::leaving_old_controller_is_noticed`, `rules::session::ownership::keeping_the_old_controller_is_noticed`, `rules::session::ownership::attaching_before_release_is_noticed`, `rules::session::ownership::disconnecting_the_wrong_seat_is_noticed`, `rules::session::ownership::failing_to_release_on_takeover_is_noticed`, `rules::session::ownership::spending_twice_is_noticed`, `rules::session::ownership::admission::accepting_another_account_is_noticed`, `rules::session::ownership::admission::accepting_another_connection_is_noticed`, `rules::session::ownership::admission::another_arrival_while_playing_is_noticed`, `rules::session::ownership::admission::admitting_without_approval_is_noticed`, `rules::session::ownership::admission::losing_the_menu_grant_is_noticed`, `rules::session::ownership::seats::leaving_the_seat_adrift_is_noticed`, `rules::session::ownership::seats::loading_an_adrift_body_twice_is_noticed`, `rules::session::ownership::seats::missing_the_waiting_body_is_noticed`, `rules::session::ownership::seats::leaving_the_old_controller_on_disconnect_is_noticed`, `rules::session::ownership::seats::leaving_the_old_controller_on_discard_is_noticed` | `session::ownership::admission::Grant - compile fail #1`, `session::ownership::admission::Grant - compile fail #2`, `session::player::Seat - compile fail #1`, `session::player::Seat - compile fail #2`, `session::player::Arrival - compile fail #1`, `session::player::Arrival - compile fail #2`, `session::player::NewName - compile fail #1`, `session::Sessions - compile fail #1`, `world::live::character::login::Login - compile fail #1`, `world::live::character::login::Login - compile fail #2` |
| B1 | `rules::timers::every_step_is_done`, `rules::timers::the_book_is_kept`, `rules::timers::each_goes_off_once`, `rules::timers::each_timer_is_new`, `rules::timers::none_goes_off_that_was_taken_back`, `rules::timers::none_is_early_or_for_the_gone`, `rules::timers::none_is_late`, `rules::timers::the_newest_goes_first`, `rules::timers::anybody_may_ask`, `rules::timers::each_step_is_one_of_the_model`, `rules::timers::a_pulse_ends`, `rules::timers::what_is_due_goes_off_in_the_end` | `rules::timers::the_oldest_first_is_noticed`, `rules::timers::a_timer_that_is_given_again_is_noticed`, `rules::timers::one_look_only_is_noticed`, `rules::timers::one_look_only_is_not_in_the_model`, `rules::timers::one_look_only_forgets` | `timers::Timer - compile fail #1`, `timers::Timers - compile fail #1`, `world::live::begun::Lasting - compile fail #1`, `world::live::begun::Lasting - compile fail #2` |
| B2 | `rules::effects::the_flag_has_a_cause`, `rules::effects::whoever_goes_takes_only_their_own`, `rules::effects::end_takes_one`, `rules::effects::what_has_ended_does_nothing`, `rules::effects::each_effect_counts_once`, `rules::effects::every_step_keeps_the_order`, `rules::effects::no_order_matters`, `rules::effects::ending_leaves_nothing`, `rules::effects::begin_and_end_leave_nothing`, `rules::effects::proofs::it_ends_after_its_hours`, `rules::effects::proofs::a_save_keeps_signed_words_and_omits_upkeep`, `rules::effects::only_effects_without_upkeep_are_written_in_order`, `game::session::menu::proofs::only_a_remaining_hour_waits_at_the_menu` | `rules::effects::whoever_takes_it_along_is_noticed`, `rules::effects::whoever_brings_it_back_is_noticed`, `rules::effects::proofs::an_hour_too_few_is_noticed`, `rules::effects::proofs::an_unsigned_word_in_a_save_is_noticed`, `rules::effects::reversing_the_effects_in_a_save_is_noticed` | `effects::Effects - compile fail #1`, `effects::Effects - compile fail #2`, `world::live::character::causes::Causes - compile fail #1`, `world::live::character::causes::Causes - compile fail #2` |
| B4 | `game::calendar::proofs::a_date_adds_up`, `game::calendar::proofs::dates_begin_with_the_epoch`, `game::calendar::proofs::an_hour_later_is_the_next_date`, `game::calendar::proofs::the_moon_has_28_stages`, `game::pulse::proofs::the_first_hour_ends_with_the_date` | `game::calendar::proofs::one_wrong_number_is_noticed`, `game::pulse::proofs::a_whole_hour_from_the_start_is_noticed` | `calendar::Date - compile fail #1` |
| B5 | `game::random::generators::proofs::a_number_is_between_its_bounds`, `game::random::generators::proofs::every_number_can_come`, `game::random::generators::proofs::the_second_generator_draws_24_bits`, `game::random::generators::proofs::the_second_generator_finds_each_number` | `game::random::generators::proofs::one_too_many_is_noticed`, `game::random::generators::proofs::a_number_that_never_comes_is_noticed` | nothing is kept that somebody could write: a number is drawn and used |
| B6 | `game::commands::actor::proofs::who_may_use_a_command` | `game::commands::actor::proofs::one_wrong_level_is_noticed` | nothing is kept that somebody could write: it is asked for each command |
| B9 | `game::skills::using::proofs::whoever_may_use_a_skill_can_pay_for_it`, `game::skills::using::proofs::a_skill_is_drawn_and_paid_once`, `game::skills::using::proofs::a_missile_flies_before_the_wait`, `game::skills::using::proofs::a_spoiled_brew_costs_half_before_and_all_after`, `game::skills::using::proofs::a_skill_that_draws_first_is_paid_once` | `game::skills::using::proofs::a_skill_that_is_paid_twice_is_noticed` | `skills::using - compile fail #1`, `skills::using - compile fail #2`, `skills::using - compile fail #3`, `skills::using - compile fail #4` |
| B14 | `game::channels::hearing::proofs::it_is_heard_by_those_for_whom_it_is`, `game::channels::blocked::proofs::a_channel_is_blocked_by_itself`, `game::channels::log::proofs::it_is_read_as_in_the_server`, `game::channels::entry::proofs::a_switch_is_for_one_subject` | `game::channels::hearing::proofs::a_blocked_channel_that_is_heard_is_noticed`, `game::channels::blocked::proofs::a_block_that_takes_another_with_it_is_noticed` | nothing is kept of who hears whom: it is asked for each word that is said. A line for the log without which gods may read it: `channels::entry::Entry - compile fail #1`. A line for its file from anywhere else: `channels::entry::LogLine - compile fail #1` |

### Who goes through it

For each L5 and L6 claim, this table shows how the game reaches the code in the proof.
A private type can rule out a way around it at compile time. A semguard rule can flag a new caller
for review. `proved-is-used` also looks for callers of public functions in `rules`.

| | What makes the game go through it |
|---|---|
| A1 | Clippy restricts the readers and writer of `savefile` to `game::save` and `tw::saves`. A `Writable` or `Whole` holds the bytes for a file. `whole-saves-in-tw` checks who installs them in `tw` |
| A2 | `files-in-one-place` restricts file access to `server::files` and `machine::install`. A player needs an `Installed` to leave unless deleted for good. A reader checks that the save is current. For a change of name, Spock checks repeated interruptions. Kani proves on an artificial disk that an interrupted change leaves a state ready for recovery, that every further interruption preserves this, and that a quiet retry settles the name and mail. It also checks two interrupted attempts followed by a quiet boot. Kani also checks the accepted letters and their folder, the two names held while a change is in doubt and the single receipt when collecting mail. A token stands for the pending save in the proof of when a receipt updates the world. Kani checks whose save is reserved during a hand delivery or a post. The comparison uses the file adapter and launcher on artificial saves and mail, checks their bytes after restart and follows a seller through a change of name. The model assumes the operating system keeps its promises about links and flushes |
| A3 | The world's `AllItems` holds items and places together in the private tables of `rules::things::Things` |
| A4 | `Arena` and `AllItems` give each new arrival a typed handle. `one-behind-each-handle` checks constructors and swaps where those tables are kept |
| A5 | Transfers go through `rules::gold::Gold::pay`. `gold-for-a-reason` lists where gold can enter or leave. The caller must check how much a mortal can carry and bank |
| A7 | The fields of `Progress` are private. `levels-in-one-place` limits who can start a new one |
| A8 | `Sessions` holds the private `Seats` owner in `session/player.rs`. Login, reconnect, loading, renaming, playing, losing a link and returning to the menu all use its table. `Login::new` spends each new arrival. `one-seat` guards the boundary |
| A11 | The readers of saves have the same limits as in A1 |
| B1 | `rules::timers` owns the timers. `one-list-of-what-waits` checks that the heart schedules them through `Heart::hears` |
| B2 | `World` changes the effects through `rules::effects`. Clippy restricts calls to `Effects::of_save`. `read-the-save` bars the server from skipping the saved effects at the menu. It also checks who may put the effects of a temporary copy in a save and bars direct writes from the menu change and resurrection. Kani checks the next hour and the end of one or two saved effects. The two servers compare the list and the wear-off message, entry and quitting |
| B4 | The number of a `Date` is private. `one-clock` limits clock readings to `server::host::machine` |
| B5 | `same-every-time` checks that the server starts the one stream of random numbers |
| B6 | `commands-through-interpret` checks the entry to commands. A reader checks whose authority a script or order uses |
| B9 | Only `skills::using` gives an `Able` and a draw consumes it. `skills-through-their-table` limits who asks. `magic-through-its-caster` covers the separate spell path, checked by comparison |
| B14 | `news-through-channels` limits who sends to everyone. `channels::who_hears` decides who hears a channel. Only a log entry supplies a `LogLine` to keep |

### What is trusted

The Rust compiler; Charon and Aeneas, and what they say of Rust's own library, `BTreeMap` above all;
Kani with its solver, and that it reads C as g++ does; z3; the kernel of official Lean 4.36.0; and
that each theorem says what we mean, which a person has to read. The proofs know nothing of memory or
the stack running out, the disk, the network or the clock.

What four functions of Rust's library do is written by hand, and compared with Rust for small cases:
`Vec::remove` in `rules/proofs/Rules/FunsExternal.lean`, and `Vec::default`, `Option::default` and
`Option::clone` in `savefile/proofs/Savefile/FunsExternal.lean`. The theorems about a table that takes
something in are about one with fewer than `usize::MAX` entries.

`slean` is not trusted on its own for positive proofs: pinned official Lean 4.36.0 (verified by
SHA-256 content digest over `bin/lean`, `bin/leanchecker`, and `lib/lean/*.so`, using its own
`LEAN_SYSROOT`) independently compiles and checks every positive proof in `rules` and `savefile` from
source and replays it through official `leanchecker`. Isolated `slean` mutation shards reuse that
clean official Lean 4.36.0 build only after verifying the artifact's binding to workflow run ID,
commit SHA, crate, source inputs, toolchain digests, and per-file output digests.

## Each guarantee

### A1 A character that is saved comes back as they were

- **Ways around it:** none known: the crate `savefile` has the format, and its reader and writer go
  through the file by one description, for the server and for `tw`. Clippy refuses both of them outside
  of `game::save` and `tw::saves`: that is a lint and not the compiler, so somebody can get round it, but
  only with an `allow` that one sees. `tw` puts nothing in the place of a character's file but a `Whole`:
  a file that `savefile` has read as one save and nothing else, or one that it has written. In
  `game::save` only a `Writable` has bytes for a file: a save that was read exactly, or whose
  losses somebody accepted, with the notes in hand, or that `game::player` made of somebody in the
  world. `player::enter` takes the save away, so nobody has an old one while they play, and the name
  of the file stays with the player, whatever is written into the name that others see. What the
  compiler does not stop: a new character is made with `World::enter_player`, and so could be a
  second one of somebody who has a save. Who may come in is for the sessions.
  Whose save it is, the file says, and not the name inside. `player::enter` is told both, so a
  caller has to use `Writable::out_of` first; if it does not, whoever has another name inside is
  refused with `AnotherName`, and does not come in as somebody else. This way ends when the arrival
  alone says who comes (#16).
- **Shown, the file (L5):** Lean proves on the code of `savefile`, for every save and every file:
  - What is written of a save is read as that same save, field by field, and there is nothing to say
    of the file.
  - There is a file for every save with at most 1,000 items and 1,000 effects, however long its texts
    are. A save that would have more than 16 MiB has none, and `write` says so.
  - If there is nothing to say of a file, then writing its save gives that file again, byte for byte.
    So whoever has an exact `Reading` loses nothing by writing over the file.
  - What can be in a save keeps the rules that this needs, whoever makes it. The types of `savefile`
    own that, and nothing outside can go round them: what is read keeps them, and so does each
    function that makes a text, the skills, an alias or an item.
- **Shown, the items on their way into a save (L5):** Lean proves on the code of `Things::listed`, for any
  number of items and bags, however deep in each other: whatever somebody has is on the list once,
  nothing else is, and with each stands the bag that it is in, which comes before it. Only an item whose
  rent is less than 0 is not kept, and nobody looks into it, as in the C++ server. `World::to_keep` is this
  list, for the save, for the price of an inn and for what falls to the floor there, and `World::kept_in` is
  the same for the copy of a corpse. `player::pack` writes them down one by one. If it cannot, there is no new
  file, and the last one stays. In the save of somebody in another shape the pack goes in reverse
  order, between what the waiting body wears and what it carries. Kani checks this in `handed_on`
  for three things across the two bodies, and checks the new bag index for any displacement of
  a group with its contents. `players::bodies` and the paired message story check actual saves.
- **Shown, the numbers of an item (L5):** Kani proves for every number that an item in a file can have that
  it is the same after it was in the game. Only a light that burns gets the place of a light. This is about an
  item of a kind that no file of the world has any more; of a kind that is known, a container for drinks has
  the weight of its kind.
- **File comparisons (L3)** include three checks of the format.
  `saves::generated_saves_are_exact` checks that `tw` accepts the generated bytes
  and that the fixture reads back what it wrote. `saved::a_character_is_read_exactly`
  compares every field read by `game::save::read` with the generated character and
  checks the bytes written back. It can catch two fields swapped in the shared
  description even if the bytes survive a round trip.
  `saved::the_cpp_server_reads_what_we_write` compares what C++ reads before and
  after Rust rewrites an accepted file, then checks that Rust reproduces the C++
  save byte for byte. Restoring a live character and its inventory remains open.
- **Shown, the rest (L3):** generated saves go through both servers, into the game and back, and what
  one writes the other writes too. `spec/logins.spock` is proved for any number of items and spells,
  and spock has both servers do its steps, also one after the other.
- **Assumed:** what A11 assumes; and that the list of the functions that make a part of a save
  (`MadeWhole` in `savefile/proofs/Claims/Save.lean`) has all of them: somebody wrote it by hand.
  `Skills::from_iter` is not in it, as it is not translated; it goes through `Skills::new`.
- **Missing:** the way into the game (`player::enter`): it takes the items one after the other, and has a
  table of those that came, for what is in them. That each comes where it is put is proved (A3); that this
  table is asked for the right one is not. And the numbers of the player. One theorem over the whole
  `World` is not planned: most of `game` would have to be translated for it, and it would mostly say again
  that fields are copied. The compiler already refuses a save or a player that lacks one, and generated
  logins find two that are swapped.
- **Change:** none in `game::save`. The way back from the game gives a `Writable`.
- **How:** Lean for the file and for the list of the items; Kani for their numbers; `spec/logins.spock` drives
  both servers through logins.
- **Must fail:** a part that is read and then forgotten; a long text whose length is not written; a
  text with a 0 in it. A field with another width cannot be told by the theorem, as the reader and the
  writer go through one description and would both have it: the comparison with the C++ server's own
  reader and writer refuses that.
- **Done when:** the theorem is proved in CI, and no other function makes the bytes of a save.

### A2 A save is never lost or half written

There are two promises. After a **kill** of the process the system goes on, and what a file operation
has done is done. After a **loss of power** only what was flushed is sure. Rust, `tw` and the C++ server
keep both, by the same steps, with one exception in C++: a save because of experience is not flushed.
[spec/README.md](spec/README.md) lists everybody who writes a character's file.

It is L5 for Rust, whose code Lean reads. For the C++ server, which players play on until then, it is
shown by tests against the model (L3, and L4 for the model): nobody has proved its code.

What is left open in C++ are the saves of experience. A kill of the process takes nothing of them. On a
file system that does not write the bytes before the rename, a loss of power right after a fight can
leave NAME empty, and the save before it is gone: `tw` finds no NAME.tmp then. ext4 writes them first,
unless it is told not to (`noauto_da_alloc`), and then NAME is the old save or the new one. Nothing here
tests that. The next save for any other reason ends it (`experience_ends_with_a_save` in the spec). On a
Mac no flush of the C++ server reaches the disk itself.

A flush can take a tenth of a second, and the game must not stand still for it. A pulse is 250 ms, and
it can have many saves: a kill saves everybody in the group, so 20 players and one kill are 20, and ten
kills by one spell would be 200. With a flush, 20 in a row took 14 ms on a machine of GitHub's and 114 ms on
one with much else to do, and at worst 33 and 690 ms; 200 took 140 and 1,140 ms, and at worst 180 and
1,790 ms. So a thread will write the saves when the Rust parts become one server (#23), and the loop keeps
a list of who is due: several gains of one player are one save. The thread gets a whole `Writable`, never a
player who goes on changing, and may promise this and no more:

- Its answer comes after `install` has ended, with an `Installed` or a `NotInstalled` that has the
  save in it. Until then nobody is told that they are saved, and nobody leaves the world.
- The saves of one character are installed in the order in which they were given. One that waits may
  be dropped for a newer one of the same character, which answers for both.
- It may be killed at any moment: then a save without an answer is there, or the one before it is.
- A stop of the server waits for every answer.

- **Ways around it:** in C++, whoever opens a file in `players.d`. In Rust, whoever writes there without
  `rules::install`: no type stops that, only the rule `files-in-one-place`. `Installed` is made there
  alone, so nobody can say that a save is in place who has not put it there. Nobody leaves the game
  without theirs: `World::extract_saved`, and `World::let_go` for the dead, take it, and refuse that of another
  player. Whoever is deleted for good leaves with the `Deleted` that `player::away::delete` alone gives, once
  their files are gone. `World::extract_unsaved`, which `game::leaving` asks for that, and `World::bury` are the
  ways without either, and the rule `world-through-its-owner` refuses whoever else calls them in what serves.
  What no type refuses is an `Installed` that somebody kept while the player played on.
- **Shown, the order of steps (L5):** `install` is five operations on a `Disk`. Lean proves on the code
  of `install` and `recovery::plan`, for any number of saves, kills, losses of power and starts of
  `tw`, in any order, whatever each operation does and whatever the program hears of it:
  - NAME has all its bytes. It is the last save of which somebody was told, or a later one.
  - `Installed` means that NAME is the new save and that a loss of power changes nothing of it.
  - `Failed` says how far it came.
  - `tw` finds that NAME is readable, or puts the whole NAME.tmp of a new character in place. While it
    does, NAME.tmp stays as it was.

  Kani shows the same of each single step, and which copy is taken when there are more of them.
  `spec/install.spock` checks any number of saves. The Lean proof
  `rules::install::each_step_is_one_of_the_model` compares the two ends of each whole attempt,
  kill, power loss or cleanup. It preserves the file count, live and acknowledged generations,
  possible live names after power loss, and sets of whole and flushed files. It allows any path
  between those projections. It omits temporary names, stages and the order of calls. In particular
  its folder flush has no stage guard. `a_name_before_the_bytes_is_not_in_the_model` still catches
  publication of an unflushed file.

  `rules::install::order::each_step_is_one_of_the_model` checks the ordered calls of translated
  `install` against the stage guards of the Rust configuration of that model. Recording preserves
  both the reply and the entire modeled disk. Each call checks its input, answer and the visible
  NAME and NAME.tmp. A server starts playing at Rest. The launcher starts at Found with no NAME
  and a whole NAME.tmp matching the input. Create can clear a leftover first. A failed create
  may leave the state unchanged, only clear, or open then give up. The check covers failure at
  every call, including an error after a completed rename, and a kill before any call. In that
  last case the disk supplies an internal error to stop execution. Nobody hears an answer.
  A folder flush requires Swapped even on failure. `rules::install::order::successful_save` and
  `flushing_before_swap_is_not_in_the_model` compare the same save with six successful disk
  operations available. The faulty Rust adds a folder flush before the rename and keeps the
  final flush. Both report success with identical visible and durable bytes. The fourth call
  violates the guard.

  This is a hand translation of the stage and name rules. It hides calls inside a disk method
  and the launcher's private NAME.mended. The durability proof handles power loss separately.
  The order proof assumes exclusive access and stops at the `Disk` interface. It does not prove
  the operating system, the C++ writer, or which repair the launcher chooses.
- **Assumed:** what a disk does, as `rules/proofs/Claims/Install.lean` writes it down: what was flushed
  stays, and a folder whose flush has failed is flushed by the next one. Nobody deletes a character
  there, and there is no NAME.bak and no crash save.
- **Progress in the models (L2).** In `spec/saving`, `EventuallyChecked` and
  `FreshCanFinish` assume the caller eventually prepares and attempts the save
  on a working store and performs both reads. In `spec/custody` and
  `spec/pickup-mail`, `EventuallyOpen` assumes continuously enabled repairs
  eventually run. Each chart has a stalled version for each claim. Everystate
  must find the named failure with all safety rules intact. This leaves the
  scheduling of real operations and the availability of the disk unproved.
- **Shown, the files (L3):** the Rust writer and `tw` are killed before each operation, and fail in
  each. The recordings are behaviors of the model, and a wrong order is refused at the operation that
  is wrong. The C++ server goes on from what Rust has written, and Rust from what it has. It is killed
  before each operation of a save, and fails in each, too, and its recordings are behaviors of the same
  model (`install::server`). A test over its source finds whoever leaves out a flush. Each
  operation with which `tw` brings a save back fails once, too: after the next start NAME is that save,
  as old as it was, in a file of which no flush has failed.
- **Missing:** the thread above. Until then the server writes each save before it goes on. A loss of
  power is only in the model and in the proof: no test takes it away, and a disk that says it has flushed
  and has not breaks both promises.
- **How:** Lean for the steps; the files are killed for real.
- **Must fail:** renaming before the file is on the disk; saying so before the folder is; putting a save
  in place that was cut off; writing in place; flushing a file again whose flush has failed, and
  believing it.
- **Done when:** nothing but a `Disk` gets the path of a save.

### A3 Each item is in one place

- **Ways around it:** none: `rules::things::Things` has the items and their places in one, and no function of
  it does half a step. `World` has the only one, in `AllItems`, and no other way to an item.
- **In the C++ server:** one item is in no place for as long as an auction of it lasts
  (`auction->item` in `act.obj1.c`). Here it is in a `Place` of its own, `Place::Lot`: see A5.
  And whoever kills the server just when an item is given, sent or received has it in two saves, or in
  a letter and in a save: two files cannot change at once, and patch 0257 has the one first that loses
  nothing. `spec/letters.spock` is proved for any people and things, and drives the server.
- **Closed:** an item without a place, a place without an item, and two entries for one item: nobody but
  `Things` can write either of its two tables. An item that goes takes with it all that is in it.
  Copying an item, or a whole world: an `Item` that is not in the world was made of its kind, read from
  a save or taken out, and `World::add_item` uses it up. Replacing an item by another. `World::add_item`
  brings an item to a place, `World::put` takes it from place to place, `World::remove_item` ends it,
  and `World::extract_character` has to be told where the things of somebody go who goes: to the floor,
  into a corpse, out of the world with them.
  A character may be in no room, as in the C++ server; this is about items.
- **Shown (L5):** Lean proves on the code of `Things`, for any fewer than `usize::MAX` steps: an item is there
  exactly if it has a place, and is on the list of that place alone, once; what it is in is there, and it is
  not in itself; a slot has one item at most; whoever comes is the first on the list, and nothing changes
  for the others; what goes takes with it all that is in it, each after what it was in; what is handed over
  comes there in the order of the places. Lean also proves step-by-step refinement against `spec/places.spock`
  (`rules::things::each_step_is_one_of_the_model`, refuted by `who_forgets_what_is_inside_is_not_in_the_model`).
  Kani proves that each `Place` has a number of its own there.
- **Shown, the world (L4 and L3):** by examples that do not compile, and by `World::check` after each step of
  the generated histories. `spec/places.spock`, proved for any number of items, drives both servers.
- **Missing:** that every room and character that has things is there. `World::is_there` asks before each step,
  and whatever takes out a room or somebody sees to their things first; only tests show that none forgets it.

### A4 A handle finds what it was made for, or nothing

- **Scope.** An `Id` belongs to the table that gave it out. It carries no world identity.
  Removing a room and creating one with the same room number gives it a fresh handle within that world.
  `World` lends out no mutable reference to a whole character, item or room. The files that own the
  tables could still put something else behind a handle. Neither characters nor items can be cloned.
  `one-behind-each-handle` checks constructors and calls to `std::mem::swap`. A reader checks that
  nobody assigns a character or item taken out of the world to another handle.
- **Closed:** writing an `Id` or a `Birth`; putting another character, item or room behind an `Id`:
  whoever changes an item or a room gets all about it but its number; copying `Handles`, and so a
  whole world, after which two things could have the same number. Examples that go these ways do not
  compile.
- **Shown:** Lean proves on the code of `rules::handles::Handles`, for any fewer than `usize::MAX` steps: a
  handle finds what came with it, with the changes made to it since, or nothing; once it finds nothing it
  never finds anything again; a number is never given twice. `spec/handles.spock` drives the code.
- **By reading and tests:** `Arena`, which `World` has for characters and rooms, and `AllItems`, which is on
  `Things`, only add the type to the number; and the handles that `World` keeps itself are of what is
  there, as `World::check` finds.
- **Must fail:** a number that is given again; whatever compiles and goes a way that is closed.

### A5 Gold only moves

- **Ways around it:** in the C++ server everywhere: 84 lines of it write somebody's gold. In Rust
  whoever calls `World::pay` can name the world outside as the one who pays, which makes gold, so
  each such call needs its reason (`Outside`) and a look: the rule `gold-for-a-reason` has all who
  do, and reports another. `World::add_item` believes an item that says "a pile of coins", from a file, a
  save or whoever has made it, and a god can change the kind of one.
- **Closed:** writing what somebody has, in hand, in the bank or in a pile: the example does not
  compile. `World::pay` is the one way, and it takes from one what it gives to the other. What
  somebody comes with and leaves with (`Money`) is a copy that nobody in the game has. `Gold` cannot
  be copied, nor a whole world: whoever put an old one back would have again what they paid since.
  Whoever leaves by an inn pays before their save is written, and what they get for it (`Lodged`) goes
  to the one function that writes it, which gives the gold back if there is no save.
- **Shown, the code:** `rules::gold`, by Lean, for any number of purses: a payment moves what it says
  or changes nothing, nobody has less than nothing or more than a number can hold, all purses and the
  world outside together have 0, and a purse goes only when it is empty. Lean also proves step-by-step
  refinement against `spec/gold.spock` (`rules::gold::each_step_is_one_of_the_model`, refuted by
  `a_purse_too_small_is_not_in_the_model`). That `World` opens a purse for
  whoever comes, and closes it when they go, is shown by `World::check` in the histories.
- **Shown, both servers:** `spec/gold.spock`, proved for any number of purses, with what goes wrong
  when somebody pays themselves, when a payment does not fit, and when a split loses the rest;
  `spec/purses.spock`, which drives both servers through gifts, the bank, piles, programs and
  splits; and histories in which every purse is compared after each step, also through the death of
  a monster, and near the end of the number. Of a player who dies both servers leave the same in
  hand, in the bank and in the corpse, on both sides of each level where that changes. Whatever is
  refused changes nothing in the whole world.
- **The dump.** Kani checks what one item adds for any previous reward, item type
  and price. A scroll or an item with no positive price sets the whole reward to one.
  Adding to the reward for a scroll instead is caught. The proof checks saturation at
  the Rust limit. It says nothing about a C++ total too large for a signed integer.
  The comparison still checks the order, the things removed and the payment.
- **Blackjack** keeps one pack and at most one stake for each person at the table.
  A departure releases the chair. A broken connection alone leaves the hand in play.
  `spec/blackjack.spock` describes this for any number of chairs. With two chairs its
  walks ask each server who is sitting and what changed in each purse. With all ten
  chairs the story also observes the cards, shuffles, bank and reconnects. The paired
  proofs in `equal::blackjack` compare the scores and payments from the C++ code.
  `world::live::tables` checks that even the last ten prizes fit in the bank's range.
- **The auction** keeps the last bid in `Purse::Lot` and the item in `Place::Lot`. A bid is at least 100
  above the current price and at most what the bidder has before paying. The rules for each way a sale
  can end are in `rules::auction`. After a sale, `spec/debt.spock` checks the seller's gold and the
  buyer's item through a failed write, a read and a retry. The recordings observe both saves in C++
  and the buyer's save, the seller and the item in the world in Rust.
  A player receives what they are owed in the world or, while away,
  through their save. An unreadable result waits for the next good read. `telling::debts` checks both
  possible files and the disposition of the debt. Deletion ends the debt. `stories::sales_in_any_order_end_the_same`
  compares sequences of bids, deaths and departures. The two deliveries are separate and only the
  running game remembers outstanding debts.
- **Missing:** what the time away costs, loot, mail and all else that is not ported yet: each of the
  84 lines becomes a payment then, or gets its reason. How much a mortal may carry is a rule of
  `gold`, and how much the bank holds for them one of `bank`. Neither is one of the table: whoever
  calls `World::pay` has to ask.
- **Must fail:** a payment that takes and does not give; one that goes round the end of the number.
- **Done when:** each of the 84 lines has its call or its reason.

### A6 Wounds decide who lies and who dies, and nobody dies twice

- **Ownership.** In Rust, `live/character/life.rs` owns the hit points and
  position. A wound that kills issues one `Death`. The compiler warns about
  an unused death and `World::check` finds a pending one. A lethal room can
  instead drop a living character's things with `lay_down`. Extracting a living
  monster can leave remains. Neither path settles a death from a wound.
  In C++, `explode` has a rule of its own.
- **Shown:** `rules::life` and `rules::position`, for every input, by Kani, and the position by Lean
  (`rules::position::updated_is_the_rule`). `update_pos` in the C++ server gives the same position for
  every input (`equal::position::every_position_is_the_same`). `spec/life.spock`, proved for any number
  of people, drives both servers. Making a `Death`, or using one twice, does not compile.
  `@set hitpts` changes the position as a wound would, even to dead, and leaves no death to see to.
  Kani compares both paths in `rules::life`, including an earlier pending death. Both games show who
  lies there, refuse a command and let a god restore them in `stories::a_god_sets_everything_by_hand`.
  When a door holds or bursts, `a_door_leaves_at_least_zero` checks the Rust cost
  for every saved hit count and roll against wider arithmetic. The game applies
  it through the same position update as `@set hitpts`. The C++ comparison
  exercises all 15 rolls, including starts below zero. Both servers play the two
  cases in `stories::a_door_stuns_a_player_loaded_with_an_old_wound`, which
  checks the hit points and position before and after the charge.
  A player brought by a god comes in standing even without hit points. Kani proves that the
  saved wound stays, that the player cannot start a fight, and that recovery counts the wound.
  In `stories::whoever_is_purged_leaves_the_same` the player returns, sits and tries to stand.
  The wound then decides the position as usual.
- **Traps in `spells::traps`** use `World::hurt` and give the death to `fight::dies` without a killer. In
  `stories::deaths_are_the_same` the first person caught dies. The others still feel it. The two
  Kani proofs of `spells::traps` cover which ways a trap guards and exactly when it spends one
  charge. What it does to each person is compared in whole games.
- **During one life** Lean proves `rules::life::life_invariants` for any sequence of wounds,
  drains, healing, `@set hitpts` and explicit kills. These changes issue at most one
  `Outcome::Died` and leave a pending death alone. The proof also covers the position after
  every adjustment. The planted defects are `double_death_is_noticed` and
  `wound_without_position_update_is_noticed`.
- **Across lives** `rules::life::each_life_step` checks the translated hit points, position,
  pending flag and death count at every step, including `risen` and `after_death`. Poison
  preserves position. For a living character, a wound that leaves them lying dead or an
  explicit kill issues one death. A return from the dead clears it and gives one hit point.
  Only `after_death` also gives that one point to a living original body after a shape dies.
  The planted defects wake a sleeper through poison, ignore a kill with hit points left,
  or let the original body keep its health. The claim shares `restored` and saturating
  subtraction with the code. From sound starting states, Kani checks healing amounts,
  that wounds never add hit points and that drains never take the last one.
- **Between changes.** `World::live` stores the result with `Life::settle`.
  Kani checks that `Life::before` returns that result for the next change,
  for every rules state, file position or absence of one and both body flags.
  A deliberately retained file position allows a monster loaded stunned with
  one hit point to die twice. The Rust walk in `life::both_do_what_the_spec_says`
  tries a second death and a second revival at seven file positions.
- **Finishing a departure.** In `life::an_earlier_departure_cannot_clear_a_pending_death`,
  Rust holds a departure from a trap or a burial across a later death.
  Neither leaving nor staying after a failed save can clear that pending death.
  The check includes a player in another shape and a monster that needs no
  save. This tests the world interface. Ordinary play has no known way to
  interleave those calls. It does not cover an intervening complete revival.
- **Boundary.** Lean follows the rules calls for one body. The Kani check
  connects consecutive changes without intervening writes. The temporary
  position seen by players can differ. Handing the game's `Death` and
  `Settled` to the right body and completing a burial or return after
  callbacks remain outside these proofs.

### A7 Experience and levels are neither lost nor doubled

- **Ways around it:** in Rust, none that compiles and that semguard lets through. `Progress` in `rules` has the
  experience and the levels of somebody, both private, and changes them only by its steps: somebody learns,
  waits, runs away, dies, is robbed, gives some to a guild, comes home from a shape, pays for a level with a
  guild master. `Life` in `World` has one of them for each player and monster. The rule `levels-in-one-place`
  sees that nobody else begins one, and that nobody has a level for nothing but whoever begins to play. `World`
  asks the record of the player who is a god and learns nothing. A god in the shape of a monster has no such
  record yet, and would learn (#14).
- **Shown, each step (L5):** Kani proves on the code of `Progress`, for any experience and any levels: whoever
  has none or more is never left with less than none; only what is meant to does change a level, and only
  that of one class; what takes some gives none; what somebody gives to a guild is just what is gone, and
  can come back once; a death costs once what `rules::experience` says, and is remembered with what they
  had; whoever rises by what they have learned has paid just what the level costs, and whoever does not rise
  has all that they had; experience goes along from body to body, and levels do not. As nothing else changes a
  `Progress`, this holds for any number of steps. For what a kill is worth, nobody loses by a share, and none
  goes round the end of a number.
- **Shown, as in the old game:** what somebody learns and forgets is proved equal to the C++ code (the pair
  `experience`), the solo kill cap is proved equal to `DamageEpilog` (the pair `solo`), and so is who rises
  with a guild master and what is left of their experience (`level`). Shares
  of a group and what a death costs are compared for numbers by chance; `spec/character.spock` for logins. A
  death pays and costs once: anything else does not compile.
- **Missing:** a level by a god, which nobody can get in Rust yet. The shares are counted in floating point
  numbers, so what they add up to is not proved.
- **Known:** whoever waits for hours learns beyond the limit that holds for whoever learns by deeds, and the next
  deed takes them back to it. They read how much that is. It is so in the C++ server.
- **Must fail:** a loss counted twice for one death; a share that goes round the end of the number; a level
  for nothing. Kani refuses all three.
- **Done when:** a level and its experience can only change together: done for whoever pays for one.

### A8 A character is played by one player, who gave the password

- **Ways around it:** in C++, whatever writes to `desc` and `original` of a character. In Rust, code
  in one file, `session/player.rs`: it alone makes a `Player`, who has shown that a character is
  theirs (by the password, by `--no-passwords`, or by having made or played it). Its private
  wrapper holds the table of controllers and adrift bodies. A `Seat` shown to the world
  during a callback only reports whose body it is. Only creating a new seat issues an
  `Arrival`. Reconnecting takes back the existing body. A god's load creates an adrift
  seat and an arrival without a controller.
- **Comparisons with C++.** `spec/session.spock`, proved for any number of connections and
  characters, which drives both servers. Walks through `spec/body` run on both at once: who controls
  the body and where it starts is compared, and the void, idle hours and unsaved work are the C++
  server's alone. `spec/login` drives only the C++ server. In Rust nobody else can make or copy a
  seat, or spend an arrival twice. `load player` uses the same `Sessions::load` as the walks.
  In `stories` a god tries with somebody playing and at the menu, brings somebody from a
  save and tries again. The owner returns to that body with everything they had.
  Both seeds of the paired story `commands_of_gods_do_the_same` compare the
  ruling at reconnect for a player and for a god in a borrowed monster.
  The same servers also follow two idle players who lose their links. When they
  reconnect, one finds a new room at the old number and sets its timer going.
  The other number is gone and that player goes to the Void.
  Another one comes straight from a save with the armor, saving throws, bonuses and purse
  it says. Kani proves when entering changes the two amounts and energy before the checks
  for old debts and the effects of equipment.
- **Session walks.** The finite walks in `session::both_control_bodies_as_the_spec_says`
  exercise both servers. The Rust driver spends every successful login and load `Arrival`
  through `Login::new` and `World::enter_player`. After each step it matches the players
  in `World` one for one with the seats in `Sessions`, including those without a link.
  It uses `World::rename_player` and `extract_unsaved`. A separate five-step Rust walk
  refuses entry in the callback, checks that the connection ends without a body or seat,
  then loads that character. These walks model file operations, passwords and the
  contents of a save.
- **Password and admission rules.** Lean proves
  `rules::session::session_invariants` on the translated Rust code for slices of arbitrary length:
  `is_hash` (length ≥ 10, `crypt(3)` alphabet), `same_password` (both valid hashes and equal first
  10 bytes, so empty or malformed hashes never match), `name_is_enough`, `one_more_wrong`,
  `how_many_end` (ends every connection up to and including the newest playing connection for any
  number of connections), `may_load` (refuses when in the world or at the menu), and `may_rename`
  (refuses active or adrift collisions), with planted refutations
  `empty_hash_matching_is_noticed` and `leaving_old_controller_is_noticed`. Kani continues to check
  the bounded `game::session::decide::proofs::*` cases (including `closed_at`). That the login asks
  for them where the C++ server does rests on generated logins, which are the same on both, and on
  a test of the kinds of hashes that a save can have.
- **Connected seats.** `Sessions` stores the playing links in `rules::session::ownership::Links`.
  Both directions of lookup, command dispatch, release and attachment use this table. The
  playing stage holds only the reader and writer state. In that module Lean's `one_controller`
  follows arbitrary histories of admission, refusal and release. It checks each reply, the
  two lookups, the grant supplied with each new seat and preservation of unrelated links.
  The first granted login can play. `takes_over` checks refusal before the old player
  releases a seat and acceptance afterwards. Only the new player controls the body, even
  if a late command or disconnect for the old Id reaches this table. The game itself
  discards messages for a closed connection sooner.
- **Arrivals.** A player's entry or a permitted load issues an actual `Permit`. `arrival_once`
  follows the returned permit through arbitrary spellings and spends. Each successful spend
  has the original character's identity. It leaves no right to spend again. Rust also consumes
  the enclosing `Arrival` by value. Semguard's `one-seat` restricts the constructors and
  handovers. The planted Rust changes leave the old controller attached, take an unrelated
  seat on disconnect, or return an already spent arrival.
- **Admission.** In `rules::session::ownership::admission`, Lean's `grants` checks the
  password, explicit no-password mode and creation policies, including refusal. It also
  checks the connection and account in the returned grant. `takes_only_its_own_grant`
  compares a first reservation with a change of just one of these identities.
  `controls_entry` checks every reservation, entry and return to the menu after each
  history above. The game passes the account reread for entry or the actual adrift seat
  on reconnect. The Rust compiler rejects both keeping a copy of the grant and using it
  again after release. A successful entry reserves the name before world callbacks. An occupied
  name cannot get another permit. A reconnect reserves without receiving any permit.
  `returns_to_play` checks that a second quit returns nothing and that the first grant
  still permits re-entry and one spend, including after a change of spelling.
- **Bodies between connections.** The production owner `rules::session::ownership::seats`
  keeps both the connected table and the names of the bodies left in the world.
  `one_live_seat` checks the empty state and preservation by entry, load, disconnect,
  reconnect, quit, discard, removal and rename. A body can be controlled or adrift.
  Each name occurs at most once across both sets. The game keeps the reservation
  during entry, disconnect and quit callbacks, when the connection itself is hidden.
  `reclaims_seat` follows a takeover from the decision about which links to end,
  through the old player's disconnect and the new player's return, to a late lookup
  and disconnect for the old Id. It allows the two spellings of a name to differ.
- **Inside callbacks.** `session::logins_go_the_same_way` also looks during entry,
  link loss and return. `boards::a_board_conforms_to_its_model_in_rust` looks while
  a departing player finishes a post. The connection and body must be hidden but
  the name must still be reserved. Both a lookup and an attempted load with different
  capital letters must report a body already in the world. The login comparison checks
  that a player who leaves for the menu is then reported at the menu.
- **Whole histories.** `every_session` starts with the production empty table and
  follows any interleaving of login requests, menu grants, all the changes of seat
  above, spelling an arrival and spending it. Each grant comes from a permitted
  request or a controlled character leaving for the menu. Both lookups agree with
  the authorized controllers after every prefix. Each arrival keeps its identity
  and returns at most one name, even if other characters enter, leave or take over
  in between. The proof also constructs a first admission for each permitted login.
  A planted disconnect hands back the right body but leaves the old connection
  attached. `leaving_the_old_controller_on_disconnect_is_noticed` refutes the claim
  with that connection's own lookup. `session_control` strengthens `every_session`
  with direct single-controller uniqueness across distinct connections and direct
  purge/discard clearance; a planted purge that leaves the old controller attached
  is refuted by `leaving_the_old_controller_on_discard_is_noticed`.
- **Boundary.** The proofs assume case-insensitive equality, faithful cloning, fresh
  Ids and room to grow the tables. They trust `crypt`, the saved account, the creation
  policy inputs, menu and name use, and the newest-first list with its playing link.
  The proofs check the ownership operations on these inputs. For an arrival, Lean follows
  the permit returned by every operation, including spending it. For a login grant, Lean
  checks the request and its use. Rust's move and copy restrictions prevent retaining a
  second copy across calls. The game supplies the inputs to these operations,
  orders the callbacks, discards a failed entry and moves the files for a rename.
  Generated comparisons exercise that wiring. Identity continuity on disk, the other
  login stages and correspondence with all the bodies in `World` remain outside Lean.
- **Must fail.** The mutations accept an empty hash or a refused creation, ignore the
  account or connection, allow two controllers or a second arrival, disconnect the wrong
  player, lose the grant on quit, or spend a permit twice. Three more leave a body
  adrift on return, load it twice or fail to take it back.
- **Scope of L5.** The proof covers unique control of connected and adrift
  characters, authorization at entry, purge/disconnect clearance and a single use of
  each arrival. The remaining login stages and the ordering of callbacks are exercised
  by the comparisons. A refinement of every step of `spec/session.spock` is still open.

### A9 What a player types is text, and never a code

- **Ways around it:** in C++, whoever hands typed text to `act()` as its first text without
  `escape()`, and names that have codes in the middle of such a text. In Rust, whoever leaks the
  memory of a text (`String::leak`), so that it passes for one of our source: `typed-is-not-ours` lets
  nobody do so in what runs. Colors that somebody types are read as colors in both, on purpose.
- **Shown:** in C++, `order`, `force`, `suggest` and the title on a board were read for codes and
  could end the server; patch 0126 mends them, and each has a test. A `Phrase` of `game::telling`
  keeps what is typed apart from what our source says, and other text does not compile as codes.
  Both servers tell the same in generated scenes in which people type codes; Kani proves that a text
  is read sign by sign to its end and not past it, and that `rules::phrase::tokenize(Source::Typed, ..)`
  never emits a code. Lean proves on the Aeneas-translated `rules::phrase` (`typed_text_is_verbatim`)
  that any `Source::Typed` byte slice of arbitrary length is emitted verbatim byte-for-byte with zero
  `Sign::Code` or `Sign::Color` tokens, while `reading_typed_dollar_as_code_is_noticed` refutes a
  planted mutation that parses typed `$N` as a code.
  The texts with codes that come from files, for socials and fights, are `WithCodes`, which only the
  readers of these files make. What a keeper says to a customer is a format in the file of shops:
  here a `Message`, which has a place for the name and one for the price and no other, or the file is
  refused with its line.
- **Done:** proved in Lean for texts of any length (`rules::phrase::typed_text_is_verbatim`), with
  compile-fail doors on `Phrase` and `WithCodes` and `typed-is-not-ours` preventing leaks.

### A10 Nothing that a client or a file sends stops the game

- **Ways around it:** each reader of bytes is its own.
- **Shown:** generated bytes sent to the C++ server and to `tw`; Kani proves the numbers in the
  world's files. The text editor, scripts and typed codes had crashes that are being mended.
  Kani checks each step of the server telnet filter and the GMCP option choice.
  For an arrival, the name proof checks the switch, an unavailable worker, a failed or empty answer,
  the final allowed pulse and the fallback to that arrival's own address. An ordinary game story
  compares which player gets the synthetic name. The first-visit comparison also delays one reply
  while the number of people changes. Neither asks a name service or measures the time it takes.
  The panel proof also takes a connection through refusal and resumption. A client on each
  server turns the panels off, walks down to the square, then asks for the panels again.
  The walk yields only text on the wire. Turning the panels back on and both kinds of
  refresh bring the name, the current room, the meters and the character display in order.
  The client proof follows a partial message, a death and the next prompt across short writes.
  For two one-byte pages with or without a one-byte room notice, Kani checks each
  short write, the order of the bytes, and when the next prompt and turn can follow.
  Kani also checks the refusal when the game is full. After any short write the next
  call sends the rest, stalls or fails. Only the bytes the line took count towards Stats.
  With this bounded message, Kani checks each prior count from 0 to 119. A complete
  write clears the count. Otherwise the connection ends on the 120th busy pulse.
  The Slownames comparison reads the refusal through to the close on the C++ server
  and compares the text and byte count with the Rust writer taking a byte at a time.
  `whole-client-messages` checks who may take text from a terminal and count
  the bytes that a client has read. The telnet comparison reads the actual
  option replies through the client, together and one byte at a time.
  Two steps sent together on a real connection take the player only one room on when
  that panel stalls. The other player gets replies in plain text and reconnecting gives
  the first player a fresh display where the first step ended.
  Kani checks that a connection with a last word sends it after a pending byte, even
  if told to close again. With no last word the connection ends immediately. The same
  player changes from a page with a stalled panel to a text client on each server.
  The same walk through the actual web relay also runs against the ordinary Rust binary.
  The player's reported room is checked against what a god sees after each step and after
  a transfer. Each game starts with its own newly made players.
  The two death histories compare the order of the room, death and menu at the page. The
  death model checks the rooms mapped and marked. The ordinary page histories check the
  remembered room records and the displayed exits on a trade route. As a shifter changes
  bodies, the score supplies the expected values for the three meters. These checks use
  the page's message and display functions with synthetic storage. They do not draw a window.
  For `load file` Kani checks how much room a line takes for any lengths and capacity,
  and that up to two bytes after two others go in together or stay out. `world::deeds`
  compares reading a damaged table again while the game goes on.
- **Missing:** a proof for each reader: lines, telnet, the world, the page's messages. That of saves
  has one: A11. All baselined `nothing-stops-the-game` entries have been eliminated (`.semguard/baseline.json` is empty).
- **Change:** one small reader in `rules` that cannot go past the end, under all of them.
- **How:** Lean: it ends, never panics, and keeps no more than its limit.
- **Must fail:** a length that is believed; a limit that is checked too late.
- **Done when:** no reader in `game` indexes into bytes by itself.

### A11 Reading a save ends and never panics

- **Shown:** `savefile::read`, by Lean, for every file, of any length: there is an answer, which is a
  save with notes, or what is wrong with the file. Damaged saves go to both servers.
- **Assumed:** memory never runs out, nor does the stack, which no part of a file makes deeper; the
  translation by Charon and Aeneas is right; and three functions of Rust's library do what is written
  by hand (above).
- **Not said:** that it is the right save. That is A1. Nor that whoever has the save can go on with it:
  that no save stops `player::enter` is shown by generated characters, most of them damaged.
- **Must fail:** a length that is believed; a loop over a text that stays where it is.

### A12 A player is in one body, and what is theirs is in one place

- **In the C++ server:** two pointers of each body, a flag, and a connection that is moved from body to
  body. Each way out of the game had steps of its own for the way back, or none: see patch 0217.
- **Closed:** `World` has written down once who is in which body, and nobody else can write it. A
  shape is made by `World::take_shape` alone, and there is no way to set its flag by hand. Whoever dies
  or leaves comes back first, whichever body was named, and with them comes all that is theirs. A god who
  is in a monster that goes reads that they are back, and `game::leaving` sees to it for all of them. Only
  after an ordinary death of the monster they read nothing, in both servers. What a
  save is made of, only `World::to_save` puts together, and it gives the parts and no body: whoever
  writes the save cannot ask the wrong one. Nobody goes from another body on into a third, or into a
  shape while they follow somebody or lead.
- **Shown:** `spec/bodies.spock`, proved for any number of bodies: each player is in one, each body has
  one in it, no shape is empty, and what is theirs is in one place. Each body keeps its own
  program marker for as long as it is there. With distinct homes fixed for the walk,
  a shape takes its player's home and a borrowed monster keeps its own. The model
  drives both servers through changes of shape, deaths, purges, lost links and logins. The walks
  check both links and read which bodies wait from the rooms themselves, including the Void
  when there is no store. No ordinary move into either room is made on these walks.
  Shift frees the new monster's place before either move. The visitor story
  requires the store reset to bring both a leader and its follower at their limits
  before the cafe gets a second loaf.
  The two servers also show who sees a new follower at the first reset of the store.
  The change of shape is visible first and the player has already left the room.
  Giving up office in a sleeping area and taking a shape there still leave it
  asleep. Returning from the store is an entry. The watcher sees the new follower
  before the returning player and the player does not hear it. The Rust world
  alone refuses entry into a sleeping area in either direction and retains both bodies.
  The gift story changes a shape's home and reads both bodies before and after the
  save. It checks the number in the file after the gift and again on return.
  The meteor story sets a teleport before or after a wolf is taken away.
  The witness reaches the cafe only when the timer was set before the return.
  The programs story sets a monster's home and sees it go there. Moving belongings is also
  covered by the proofs of `rules::within` (A3). In the whole C++ server, a save in another body is
  the same byte for byte, also when the link is lost or the server crashes. Whoever dies in one
  leaves the same corpse and the same save as in their own body. In Rust, generated players have the
  same save in both bodies, whatever comes to them. How much of their life goes along, their strength,
  gold and fights, are those of the C++ functions in 4,000 generated cases.
  The messages story reads the waiting body's mana and coins before the link
  goes, on return to the game and after a save. Only Stat and Probe read the
  old amount. The shape can spend it and the waiting body cannot. Kani checks
  the choice of hand and bank in `a_save_has_the_live_hand_and_the_owners_bank`.
  The comparison of saves also pays into the bank from both bodies.
  Kani checks both idle counter advances and a reset from any count in
  `idle_hours_start_again`. Only `@set timer` may assign the count by hand,
  checked by `world-through-its-owner`. The two servers show the waiting
  body's timer on a wolf save and on return in
  `stories::a_message_is_for_whom_it_names`.
- **Missing:** a proof of `game::world::live` itself. Its parts are proved, and that a change of body
  uses them all is shown by the tests.

### A13 Who is gone cannot be used by a program

- **In the C++ server:** whatever keeps a pointer while a program runs. Until the pulse is over it can
  still read who is gone. Each function that would put them somewhere refuses, and says so in the
  log; a pointer that is kept for longer only the sanitizers find.
- **Closed:** what a program keeps is a handle: in a variable, as whose program it is, for those whom
  a loop still has to come to, for whom one program after the other hears of. Each function of
  `program::World` that is about somebody takes a `Here`, which only the question gives and which the
  compiler ends with the next command or function (`moment`). Whoever has left is nobody then, or the
  program is over. Examples that go on with them do not compile. Who does something of their own
  comes as an `Acting`: they live, or they are dying and the proof of that is with them. Nobody can
  write the first of the two for somebody dead.
- The proofs of `rules::handles` show that a new arrival has a different identity and a retired
  handle stays gone. Given those facts, Kani checks `Value::now`, `Value::kept` and `Moment::acting`
  across one command with two character identities and two item identities. Either original
  can leave, including while the first character's death is being told. A room reference
  keeps its value, including a null room. The proof does not read a deleted room.
- In `spec/room_owners.spock` one room has two possible bell programs and one number
  kept by that room. Both drivers read and replace real programs and room records. They
  inspect which program belongs to the room and what it remembers after each change.
  C++ runs the command. The Rust walk writes the compiled constant through the same
  room variable operation as `SetVar`. The purge history runs the command in both games,
  including after a file reload and after another room takes the same number.
- The model `spec/zone_events.spock` asks the installed school and flag programs of both servers
  how they answer a death and a return in an arena. It checks where the player ends up and
  which points change up to the reply. The ordinary return when a program declines and the
  following save are compared separately.
- **Shown:** `spec/gone.spock`, proved for any number of characters and items, drives the C++ server
  and asks each entrance by itself. `spec/programs.spock`, proved for any number of characters and
  programs, says that nobody who has left does anything, that nobody who comes in their place is
  taken for them, and that whoever is dying does nothing but in their own last words. It drives both
  servers, and only the C++ one lets others have somebody do things who is dying. On a running C++ one
  32 scenes take somebody out in the middle of a fight, a spell or a command. Both servers do the same
  in generated programs where people leave with one or more of the first commands.
  `Current` owns the installed scripts. Readers can hold the programs over a command.
  For changes between turns, Kani checks the running counter and when the callback may
  read a replacement. The room and purge histories compare the functions and constants
  in use with the listings after a reload and check what a monster remembers of its own.
- The server gets `Holds` and `Deaths` from its view of the world. The compiler refuses a
  separate answer to either question in such a view. The Rust walks of `spec/programs.spock`
  now use the same operations on a small world. A trace number keeps its original handle even
  after the character or item leaves. The trace still supplies their other properties. The
  programs comparison also checks what a monster sees when the item and its owner have gone.
  Both languages can see the hit points a program gives a monster during its last words.
  The fight history compares a reply and both readings. Kani checks the same temporary
  value across the two callbacks and a nested death. The life itself stays dead.
  When a shape dies, the zone sees the same share of health in the player's own body
  as on an ordinary return. The fight history compares that number and the one hit
  point the arena sees next. Kani checks that the start at one also holds for a
  body already alive when the shape died.
  On the flag field a shape stays. The same history checks the zone reading the
  wolf's points, giving it seven, and seeing one when the arena answers. Kani
  checks the same transfer on the death, including after marking a murder.
  Returning consumes the view once. Staying on the field leaves it for the zone.
  A follower that kills for a player can take worn items before that return.
  The fight story compares the number a ring sees and what it leaves the
  player with. Kani checks a further request in that interval.
  The same proof checks who hears a room act, including the first speaker
  during a second death, for every position and paralysis flag.
  The orc sits, reads Score, looks north, sleeps, tries to stand, wakes
  and stands before the ring speaks. A second proof checks the command
  and hearing positions and the reported pose and hit points, with
  and without a mount and temporary points, including a nested reply.
  Neither sitting nor standing gives the dead another turn.
  A visitor returns while a monster sits in its last program and again
  while it sleeps. The fight history compares both languages' replies.
  Kani checks the owner of the greeting and the actor of each line,
  including when another owner tries to use the speaker in `DoWith`.
  The history checks the time of the visit and which greetings start.
  The same visitor casts Armor on the seated speaker. Both games show
  the spell taking effect and the speaker answering. Kani checks when a
  reported position has the dead code, including during another death.
  The spell still asks about the actual condition of the caster.
- **Missing** Other sequences in the game, including fights and skills, still have to ask about
  each continuation. The program walks use one real world for presence and the trace for other
  properties. They do not prove every effect of a command in the server.
- **Must fail:** memory that goes back at once; a program that still holds somebody; a character who
  is used behind a command.

### B1 to B18

- **B1** Only `rules::timers` says when a timer goes off and which comes first. A `Timer` cannot be
  made or changed outside, nor `Timers` copied, and `game::pulse::timers` only gives a pulse and a
  time their types.
  The pulse comparison checks the order against C++ through two whole hours.
  For every periodic step in the same table, Kani checks that at any tick the
  interval is counted from the start of its hour. Carrying the count through
  the first hour instead already changes when poison takes effect.
  Lean proves on the code, for any number of timers and any fewer than `usize::MAX` steps in any
  order: it always answers, and as a book would that is kept by the rules (`Claims/Timers.lean`). So
  each goes off at most once, not before it is due, not after it was taken back, and not for what is
  gone. Whoever is told that nothing more is due can rely on it: what was due has gone off, was taken
  back, or was for something that the game itself said is gone, when the timer was due. Those for a
  pulse come before those for a time, then what was due first, and of two that are due together the
  newest. Nobody gets a timer that somebody had before. Three wrong versions are refuted: one that
  lets the oldest go first, one that gives a number again once its timer was taken back, and one that
  stops at the first timer for the gone. Shown on both servers: `spec/timers.spock` drives them, and
  generated histories are the same.
  What begins has its timer without anybody asking for it: `game::world::live` notes each in one list, in
  the order in which all began, and `Heart::next`, which is how the loop of the game goes on, takes them
  from there first. Only the owner of an effect, a zone, a sound, a corpse or a current or teleport can
  make its timer, and nobody can copy it.
  For a room, `spec/room_timers.spock` checks when one timer starts, repeats and ends.
  Its walks drive both servers, including a rider with a mount and a builder who clears a
  teleport after it starts. In Rust the walks also include a return or
  replacement during a look. The game keeps the timer's place until it has moved the people.
  Kani checks the delays chosen for all times, counts and flags, including a delay of zero and
  the order for two timers due at once. The two games also play a trip with cargo, a flying
  passenger, a pair of timers due together and a room that kills. In the same comparison,
  waking the destination puts a monster and a loaf in the room just vacated. Only the
  teleport takes the monster before the next traveller. Both leave the loaf behind.
  The walks do not prove the movements of a crowd or what spells and deaths can do on the way.
  L6 is for three theorems. The steps of `spec/timers.spock` are written once more in Lean, by the same
  names (`Claims/TimersModel.lean`), and whatever is asked of `rules::timers`, the code answers and does
  what a step of that model does. So all that holds there holds for the code. A pulse ends, as no more
  timers go off than waited when it was counted. And what is due goes off in the end: by the 299th pulse,
  or in the first that begins when its time has come.
  What this assumes of the game stands in `Claims/TimersInTheGame.lean`, as `Game.May`: `Heart` begins a
  pulse, counts it, asks until nothing more is due, and only then begins the next; it goes on doing so;
  whatever a timer sets off comes back; and a timer is for 1 to 299 pulses ahead, which Kani proves of
  `game::pulse`. The drivers show the rest (`Heart` in `game`). Nobody else can ask the timers for
  anything: what changes them is private to `game::pulse`.
  Not proved: that the model is what the C++ server does, as somebody has read that and written it down,
  and its driver only shows it; that the model in Lean is the one in Spock, which one has to read; that
  the `World` has all timers taken back that it should, and asks for none too many; that whoever is gone is
  said to be gone (`Timer::is_there`), which is only read; that an armed room has its timer, and that each
  effect has its timer, whether it
  has just begun, goes on, comes out of a save or goes along into another body. `Heart::check` looks at
  that after each step of the histories that both servers play. Inside `game::world::live` somebody could
  still drop the timer of one that goes on.
- **B2** Numbers and flags are worked out from their causes: `rules::effects` has the effects, and only
  `live/character/causes.rs` writes them and what is somebody's own. Closed: writing the effects, the
  flags or the own numbers from anywhere else; examples that do so do not compile. Shown:
  `spec/flags.spock` and `spec/effects.spock`, proved for any number of items and effects; both servers
  driven by them, and compared after each step of generated histories. Kani proves on the code how long
  an effect lasts, that two changes give the same flags in either order, and that `Effects::any_of` and
  `Effect::joined` match patched C++ `affected_by_spell` and `affect_join` (the pair
  `affect`).
  For a stun it checks the twelve pulses to the next decision and whether the attacker,
  duration, bonus and saving throw allow another round. Letting a bonus of four save fails.
  The bonus goes down with Rust wrapping. A C++ decrement below the least signed integer
  is outside the comparison. Lean proves on the code, for
  any number of effects and items: a flag is seen if something gives it and nothing holds it down; what
  ends takes its own flags and numbers with it and nothing else; what has ended does nothing; each effect
  of a save counts once; and no order of the changes matters for a number, as long as only one of them is
  about the guild. Two wrong ends are refuted: one that takes a flag away that something else still
  gives, as the server did, and one that brings back what an attack took away. A4 says what keeps a
  character with other effects from taking another's place. What `World` does with the effects when
  somebody comes and goes is only compared. In C++ the tests cover what 0062
  and the patches after it mended. Continual light and continual darkness take each other away when somebody
  comes into a room: `cuts::meet` says whose, `World::enter` does it, and what it gives back has to go to
  `Telling`, or the build warns, which CI refuses.
- **B3** `rules::web::{admit, admit_game}` owns the pure admission policy for `tw web`. Kani and Lean
  (`rules::web::web_admission_is_sound`) prove every combination of `Mode`, `Host`, `Origin`,
  `Sec-Fetch-Site`, navigation, local token, and proxy user header, with refutation controls for
  missing origin and unauthenticated local WebSocket access. `runner::web` gates every response and
  game session behind private `Admitted` / `AdmittedGame` witnesses enforced by `web-through-admit`.
  Each event stream and command also has to match the original proxy identity or prove the local
  key. The server serializes the writer check, ordinal claim and command handoff with replacement.
  The controller retains bounded output. The browser never resends input on resume.
  `spec/stream.spock` and `spec/lease/Lease.tla` check the writer and timeout against
  the production lease, including a late close, repeated ordinal and takeover at expiry.
  Lean proves `rules::web::replay_window_is_exact` for the Rust cursor decision,
  `rules::web::stream_lease_authority` for full-width 64-bit writer turns, detach
  grace deadlines, and ordered command claims (`rules::web::Lease`), and
  `rules::web::stream_delivery_during_handoff` for SSE output delivery (`rules::web::delivery`),
  including replacement immediately before expiry and delivering the final unread suffix to the
  active writer when the game ends during handoff while marking superseded turns replaced.
  Planted defects at the oldest cursor boundary (`rejecting_the_oldest_cursor_is_noticed`),
  stale-turn commands (`accepting_a_stale_command_is_noticed`), resumes at expiry
  (`resuming_at_expiry_is_noticed`), and dropped final output on game end
  (`dropping_final_output_on_end_is_noticed`) each refute their claims.
  These proofs cover the pure state, cursor and delivery decisions. Integration tests exercise
  actual socket I/O, authentication, eviction and command ordering end to end.
- **B4** Proved (Kani): the hour, the day, the month and the year of a `Date` add up to its one number, the
  hours since the calendar began, in each year of 16 bits; no date is before the calendar; and whenever a
  server starts, its first hour ends when the date changes. That the date is then the one that a restart
  finds, after any number of pulses and any row of restarts, is proved of the model,
  `spec/calendar.spock`, which drives both servers, the C++ one with its own main loop. The whole C++ server is started a second before midnight and once more a minute later.
  Assumed: nobody sets the clock, and the server keeps its pace. One that is held up is behind by the
  pulses that it has missed, does them without a pause, and is right again after that. A restart before
  then skips those pulses, and so an hour for each 75 seconds or part of them. Only read: that the server
  in Rust starts its heart and its calendar with the same second, and does each pulse when it is due.
  For all five disasters Kani checks the first draw, the level and immunity rules and the
  number, order and range of each extra cost in `game::disasters::impact`. The comparison
  `calendar::a_disaster_strikes_the_same_in_rust` exercises all 1,000 first draws and compares
  each strike in the original hour with real bodies in both games. It follows calls to look,
  death, a death trap and both weather programs up to the handoff. The ordinary death and
  program comparisons continue from those calls.
- **B5** Proved (Kani), for bounds whose difference fits 32 bits: whatever is drawn, `number` and
  `number_range` stay within them. For each number between them there is a draw of 31 bits with which
  `number` gives it. The generator behind `number_range` draws 24 bits, whatever it drew before, so each
  of up to 2^24 numbers can come, and of more only the lowest 2^24, in both servers. Nobody asks for so
  many: a drunken step takes one of 4, `percent` one of 100, and a new item one of 1,000 and of no more
  for its values, tried with every shipped one. A file that asks for more is not refused. Not shown: that
  each generator does give each draw, sooner or later, from the time that it starts with.
- **B6** Proved (Kani), for everybody and whatever a command could need: `Actor::may_use` says yes to just
  those who have the level or the trust, the group and the position, and can move, and tells all others
  the first that they lack. Shown: `commands::interpret` asks it for each command, and the table has the
  needs of the C++ server. Only read: what `server::acting` says of somebody in the world.
  Kani checks each possible line-ending byte. With a two-byte previous line it
  checks a repeat and a one-byte search and replacement, including an empty search
  at two adjacent carets. Changing the second match is caught. The paired input
  driver checks full lines, long lines, their division into reads and a repeat
  after a correction.
  `commands::a_line_goes_the_same_way` compares the bytes kept by
  `server::crash::LastLines` with the complete C++ `rl_dump` payload, including
  on either side of the wrap. `commands::an_alias_that_leads_to_itself_ends`
  compares multiple wraps. These drivers pass the argument of Vprint back
  without substituting variables. The comparison ends before the Rust server
  formats each entry for its crash report.
  Kani checks all 256 initial bytes for the three short commands. For each of
  those three it checks that the next byte belongs to the argument, for every
  nonzero byte. Losing the short form of Think is caught.
  For every command number, Kani checks the table used by `settings::turns` against the bits
  in `structs.h`. It rejects an exchange of the bits for sharing and taking gold. The shared
  commands story also reads the selected flags and compares the two saves.
  For every pair of trust values Kani checks which reply `laston` gives and who can see an address.
  The stories exercise live and offline names, also while asking from another body.
  Kani checks a title edit at opening and again with any current ranks or either body
  absent. It reaches the permission table and the check against editing one's own title.
  The two handles stand for the two bodies. The proof supplies the current ranks.
  Kani checks which pages `read` selects and in what order for any five item effects. The paired
  stories compare the words for a book carried by the reader or by someone else.
- **B7** Only `Zones` makes the timer of a zone, and it takes it back for one turn. It keeps a reset
  that has begun until it is over: nobody else can have one, and what somebody leaves halfway comes
  with the next timer of any zone. Shown: `spec/zones.spock`, proved for any number of zones, players
  and hours, and both servers driven by it; every shipped zone compared, command by command. Kani
  proves the limit and the clock of one zone on the code. Lean proves `rules::zones::zone_invariants`
  over arbitrary sequences of hours, timer fires, sweeps, manual resets, and wakes (timer accounting,
  player protection in `when_due`, and monster/item spawn limits), with planted refutations
  `monster_over_limit_is_noticed` and `double_zone_timer_is_noticed`.
  Given the indexed kind of a pending Shift, the monster limit proof checks
  that only that kind frees one place, and only until the handover.
  The visitor story checks both admissions during the reset.
  Kani checks a reset for every saved exit flag word and every door state. Only the closed
  and locked bits can change. An unknown state keeps both. Losing the secret bit when
  locking a door is detected.
  Kani checks which commands can open, close, lock or unlock a door or a container
  for every flag word and key state. It checks which bits each operation changes.
  The old game lets a key unlock an open chest. A refusal here is caught. The paired
  comparisons check the words, who has the key and what the other room can see.
  Kani compares the rooms each server clears on a sweep. A sweep by hand and one
  by timer both leave the Void and other zones alone, even when boundaries overlap.
  A new room beyond the last boundary counts towards the last zone but is left alone too.
  For an item a god makes with a chosen property, Kani proves that `Chosen::numbered`
  accepts exactly the positions in the table. The compiler checks that there is one
  property per position. `zones::every_random_property_is_as_in_the_original` compares
  each of the 236 choices, and separately the 229 that can come by chance.
  A mortal needs an open zone to enter. Only `Zones` may wake a zone or put it to sleep.
  The model `spec/waking.spock` covers ordinary rooms for any number of players and steps.
  Its walks drive the Rust server. A sweep never clears the Void. The two servers agree
  on the order of its visitors, the sleep after a sweep and who wakes the zone next.
  Kani checks the same room selection for clearing and for putting the zone to sleep.
  Its Rust driver follows the same player through a change of office with `wizset`.
  The model covers that change outside the zone or while it is open.
  `stories::whoever_waits_goes_to_the_same_void` checks both commands during a visit.
  A god who becomes mortal in a sleeping zone stays there until leaving.
  The next ordinary visit wakes it. The comparison uses `@set trust` and `wizset init`.
  A traveller between rooms does not see a follower made in the old one during the reset.
  Both games show who sees it while crossing by current or teleport. The movement driver
  also refuses a wake in Rust and checks absence during it and room order afterwards.
  Kani checks the name to type and the destination of a portal, mirror or stone pool
  for every item number and four values on an otherwise blank item. A portal that reads
  the fourth value is caught. The stories check the view and the crossing in both games.
  A caller of `room_mut` can move a room to another zone. `making::varied_item` makes something
  without asking for a limit, beside `newcomers` (`World::new_monster` is only for that one, which
  `world-through-its-owner` sees to);
  and dropping a `Waiting` taken from the heart loses the timer. The model
  `spec/zones.spock` gives a zone at most one timer and no further aging while it
  has one, provided no god has reset or swept it. A manual reset keeps the old
  timer and can start the clock again, so another timer can be due as well.
  The comparison walks allow a manual reset or sweep with up to one timer
  pending. The server has no such limit. Kani checks the initial state and an
  arbitrary turn of one zone, including a manual reset or sweep with any
  representable number of timers pending. The proof counts requests to the
  queue. It assumes delivery to the same zone, with the same rules. The loop
  over zones, the world queue and dispatch in the server still rely on the
  driven comparisons. B1 covers delivery once a timer reaches the heart.
  The C++ side runs `boot_db` itself up to the last zone, but without players, help and socials.
- **B8** An item counts from `add_item` to `remove_item`, and no caller is asked whether it does.
  The `zone` step of `spec/counts.spock` runs an actual item reset in each game, including when
  there are too many. The drivers ask each game what stayed and check the counts after a refusal.
  The rolls in these histories favour an eligible item. The `loading` pair separately checks every
  percentile draw and whether the same number is drawn in both games.
  A god loading a player from a save can wake one zone just before `enters_world`
  (`entry-of-a-load`). Only that reset sees the count before the load, including
  any earlier count from the file. The world still owns every item. The Kani proof
  of the item limit checks subtraction before saturation. The god command histories
  compare the actual reset with and without a count at startup.
  What is in a save counts while its owner is away. The world keeps what the file of each player has,
  also while they play, and only `player::away` changes that: `ToWrite::install`, which writes the file,
  `away::delete`, which deletes it, and whoever has just read it. Nothing else has the bytes of a file or
  can be given a `ToDelete`. When a step fails, `install` says what the file has now, and the world has the
  same: after `Step::Swap` it reads the file again. Two gaps: of a file that nobody can read then, the
  world goes on with the last save; and after a loss of power that brings the last save back, a
  server that still runs would not know, but none does. Ways around it: `ToWrite::to_bytes`, which is for
  tests; `savefile::write`, which clippy refuses; whoever hands bytes of their own to `rules::install`, as
  `tw` does with what it mends before the server starts; and that of A3, `*item_mut(id) = other`. Shown:
  `spec/counts.spock`, proved for any kinds, limits and numbers of things, and both servers driven by
  it. The model and an ordinary start count no saves initially. With `-p` the list reader
  asks for a second read (`initial-counts`). Before the first reset only this counts the
  contents of complete item lists. Neither read needs aliases. The Kani proof of report
  selection includes both reads. The god command histories compare both starts, a key
  in a bag, a sounding item, two limits, incomplete lists and the four reports.
  On departure the file already counts, and the same reader runs for its effects.
  `things_sound_from_the_same_pulse_on` compares the first sound draw when a
  player leaves at the start of an hour, and no such draw later in the hour.
- **B9** A player's command comes through `interpret` and `ask`. A monster's special procedure
  uses `decides`. Both give an `Able` only if the user may try. A draw consumes it, and examples
  of making one or spending it twice do not compile.
  Kani checks the first reason for refusal for any user and base price. A refusal checks the connection once
  without drawing, taking mana or making the user wait. The comparison checks the text.
  The command for Steal alone lets an immortal attempt it after reading a refusal.
  It costs no mana. The gold comparison checks this exception, the two saves on a transfer and
  the absence of both a save and a report when a worn item cannot be taken.
  For any trial the proof checks the bounds and result of the draw, the one call to take
  the stated mana, even zero, and the wait if any. Where the draw comes first, the caller
  can still cancel for free. Kani catches a second charge. The ordinary check requires the base price.
  Growing two limbs can take twice that price and leave them below zero, as in `do_limb`.
  The proof stops at these calls. The tests compare full commands, including what happens
  before the draw, what the caller does after it and the resulting mana and wait.
  The table checks at compile time that the steps in `before` change nothing. Damage dice and
  giving up a form can come before the check. The steps in `begins` can act before the skill roll.
  A monk's kick puts the price in `Step::Pays` after the contest.
  `feats::skills_do_what_they_do_in_the_server` compares the entries.
  A caller can drop an `Able`. The rule `skills-through-their-table` limits who can ask.
  `feats` asks before `sample`, `ration` or `tan` looks for a corpse. Taking a sample uses up
  material and tanning takes the corpse before the roll. A corpse loses weight only when
  the ration is made. All three charge the full price on a good roll and half on a bad one.
  `Carving::make` starts the wait on success, so a missing item costs full mana and no time.
  Taking a sample takes three rounds on success and two on failure. A ration takes one
  round either way and tanning takes four. The comparisons in `carving` cover all three commands
  with and without the item kinds.
  For `throw` and `fire`, `feats` asks before looking for a target. The launch succeeds on a
  roll below the skill out of 101. Kani checks that the result reaches the caller before
  it pays. A shot or throw takes no mana and costs one round even when the item drops.
  The `afar` comparison observes the wait at impact and again when the command ends.
  `feats` also asks before `aura`. Listing auras and ending one cost nothing. Starting one
  spends its own price, which can differ from the price in the list. The trial draws no
  number and costs no mana. Kani checks the upkeep on each third continuing beat and the
  floor of zero after payment. The comparisons in `auras`, `stories` and `blows` cover
  the request before the words and the blow after them.
  `brew` needs the base price. It spends the reagent and rolls between 1 and 101, even
  for a god. Kani checks both charges of a spoiled brew. The brewer pays half the price
  before the mishap and the full price after it. The wait is two rounds. On success
  the wait starts only once the bottle is made. The comparison in `brewing` checks
  the mana at the explosion, what is in the bottle and what the brewer has left.
  `probe` costs nothing while waiting. A failed roll costs half the price. Each participant
  pays once for the reading and once afterwards, then waits two rounds.
  Kani checks the caster and departure predicates on three distinct handles. The
  `waiting_cast` walks drive the Rust probe after a helper misses. They try a successful
  join or take the monster out of the game, including while a timer is in hand. The same
  walks remove the caster and replace the room. `probing` separately compares the
  commands with C++, including the charges and the monster moving or dying.
  A monk pays nothing to prepare an ambush. The `waiting_cast` walks drive the C++ and
  Rust timers before and after the next second. They include losing the room or caster.
  Withholding the next second must leave a pending timer when the model expects it to run.
  `ambush` compares the two games through the last attacker, including a leader who dies
  on the first blow and group members who spend mana only if they rush out.
  `Drain Mana` rolls the amount before it asks whether the target is immune. Kani checks
  the skill roll, the number of draws and the reduction for resistance. An early roll
  fails the check. The separate `World::drain_mana` proof checks the actual transfer.
  `feats` compares all four commands with C++, including the follower limit and the
  price of a failed summoning when the world has no ghost.
  For `breath`, Kani checks the choice for all levels, mana, powers and words up to
  ten bytes. No longer word names a power. A dragon chooses by level. Any user who
  lacks mana can fall back to a cheaper power. `spells::families::storms` compares
  the cost, flight attempts, damage and spell numbers with C++ in air and under water.
  The fight story puts a dragon in a closed room with two players and a god.
  Three more ask for themselves. `doorbash` spends movement according to the door and the
  outcome, with no mana charge. An open door needs no skill roll. `shift` takes the full
  price for a new shape and half for a failed roll or an unsuitable shape. Missing or used-up
  material can end the attempt for free. `retreat` takes no mana. A failed roll costs one
  round and attempting a permitted move costs three.
- **B10** Only the file of `Feelings` writes the two lists of a monster, and an example of the way
  around it does not compile. Whoever dies or leaves goes through one function of `World`, for all
  monsters at once, whether or not these can act on it now. Shown: `spec/grudges.spock`, proved for
  any number of people on a list, and both servers driven by it, for hatred and for fear; and
  generated stories, compared after each step. When a monster attacks or flees is no part of this.
  Ways around it: the operations of `World` that make somebody forget are open to every part of the
  game, as programs need them.
- **B11** `World::obeys` says whose orders somebody carries out, `World::group_of` who is in a group
  with them, and all ask these two: orders, the reward for a kill, `gtell`, spells for a group.
  `World::charm` and `World::take_in` need somebody whom they follow, and `World::follow` ends both.
  A skill or a spell cannot set the flag of one by itself: `EffectsMut::set` takes `Unbound`, which has
  neither, and whoever makes one gets the two back as what is left over. A program asks for the flags of
  somebody in the same type, and for those of a monster in `Habits`, which has none that say whom it
  hates, fears or has attacked, or what it is.
  Shown: `spec/followers.spock`, proved for any number of people, both servers driven by it, and
  generated histories in which everybody reads the same in both. Six kinds of monsters are charmed by
  their file and follow nobody: they obey nobody, and the model has them.
  Ways around it: `EffectsMut::begin` and `EffectsMut::join` strip `CHARM` and `GROUP` via
  `unbound_effect` (proved by Kani in `an_effect_cannot_charm_or_group_by_itself` with negative
  control `forgetting_to_strip_bonds_is_noticed`); only private `EffectsMut::begin_charm` (compile-fail
  checked and guarded by `bonds-through-company` alongside `World::binds`) installs a charming effect
  from `World::charm`. Saved flags can still come with a save. `World::follow` tells nobody that
  their group has ended, which `following::begin` does: that only `game::following` asks the first,
  the rule `world-through-its-owner` says.
  It says the same of whoever leaves the world: `game::leaving::leaves` alone takes them out, and parts them
  from all who follow, listen to or fight them, in the order of `extract_char`.
- **B12** The trail and the turns that are left are private to `Hunt`, and an example of the way
  around it does not compile. A turn takes one of them, or ends the hunt. Shown: `spec/hunt.spock`,
  proved for a row of any number of rooms, and both servers driven by it; and generated stories,
  compared after each step. That each hunt ends is checked for four rooms and six turns. A program that
  has its monster look for the trail again and again (`mptrack`) can keep a hunt going, as in the C++
  server: 10,000 turns each time that no patience is left. No shipped program does.
  Ways around it, all of them within `game::hunt` (`world-through-its-owner`): whoever calls
  `World::looks_for_the_trail` without `World::hunts_on` follows a trail and pays nothing, as `look` does
  for whoever sees the room again; and `World::begins_to_hunt` gives a new hunt in the place of the old one.
- **B13** One function walks through all monsters and gives each its turn. What somebody else can answer
  in a turn, such as a blow, a program or a step into another room, says whether the monster is still
  there, and the turn ends with `Gone`. Shown: `spec/monsters.spock`, proved for any number of monsters,
  and both servers driven by it; and generated stories of all that a monster does, in which anybody may
  die, leave or be moved in the middle of a turn. That each of them gets a turn in the end is checked
  for up to five.
  Ways around it: a `let _` before such an answer, as for the blow of a player who strikes first, which
  ends the turn anyway; and what a procedure does within itself is its own affair.
- **B14** `channels::who_hears` is asked for whatever is said on a channel, by somebody or by the game.
  Shown: Kani proves for any two people and each channel that the one hears the other exactly if the
  rule of the server, written out in the proof, says so, and for any word of a save that to block one
  channel changes no other one; and in generated scenes everybody reads the same in both servers.
  Kani also checks every command number and saved word against the channel bits in `channels.h`.
  It distinguishes speaking from switching a channel and notices a semicolon routed to Imp.
  Two wrong rules are refuted: somebody hears a channel that they have blocked, and a block takes
  another channel with it.
  Ways around it: whoever has the connections can tell somebody anything. A new part of the game that speaks
  to all has to ask here, which `news-through-channels` sees to: the news of a death, once it is ported.
  What gods read of the log goes through `channels::log::logs`. Kani proves which entries go to the
  file, which go to gods, and which to both. For every reader and every subject it checks the condition
  of `WriteToImmort` written out from the server. It also proves that each switch of `setlog` changes
  one subject. Only an entry can give the game a `LogLine` to keep. Stories compare the bytes that
  gods receive, including the subjects they choose and the order in which the lines arrive.
  The server's own words (`Game::log`) are only for the file. A save has the current connections through
  `Play`, so its errors reach the gods who are listening when it happens. No list of errors waits for a
  later command or a later login.
- **B15** `World::may_attack` answers with a reason, and an example that uses the answer as a yes or no
  is refused. What the gods have set can only be changed there, and `World::duels` tells it to whoever shows it, and who is in which guild comes from
  `World::guild_of` alone, whose `Guild` is not the older number that a save has as well. Shown: the
  same answers as `can_pkill` for generated people, the same guild for every pair of the two numbers in
  a save, and Kani proves for every two players outside of an arena that the rule is the one of the
  server and that the reason given is true.
  The comparison includes teams given by number and the names of colours that the flag
  programs use. Two nonempty names have the same value to this rule.
  Kani also checks the separate shield against ordinary damage for any room number and
  two numeric teams. Matching negative numbers count on that field. Shots bypass it.
  Ways around it: whoever attacks and does not ask. `compat/README.md` lists who does
  not in the C++ server; that is only read there, and nothing compares it.
- **B16** Only `Field::number` and `Field::added` make a `Number`, from what was typed, and an example
  of the way around them does not compile. The bounds are one table in each server, and a test says that
  they are the same. Shown for the server: every field with what is next to its bounds and with what is
  no number, and then somebody with the least and the most of it who fights, is saved and lives on.
  The Rust `@set` command passes the checked `Number` with its field to the code that changes a
  character. `stories::a_god_sets_everything_by_hand` compares the commands and what survives a
  save. `rules::progress::proofs::a_god_sets_one_thing` checks changes of experience and levels.
  `rules::effects::proofs::another_race_takes_what_only_the_last_one_gave` checks flags from a
  race, a worn item and a spell.
- **B17** In the C++ server `end_text` in `comm.c` is the one place where a text ends (0255),
  `begin_text` beside it the one where one begins, which ends the last one first (0292), and
  `board_save_board` the one that writes the file, by the steps of A2 (0256). Shown: `spec/boards.spock`,
  proved for any number of people, texts and lines. It drives the server through the ways in which a text
  can end, with a file that cannot be written and a kill at any time. Six of its mistakes are what the
  server did. A way around them in C++: `str` and `sstr` of a connection are fields like all others, and
  whoever sets them there begins a text without ending the last; nothing but reading notices that.
  Not in the model: how many messages there can be, and the order of them, which `boards::` tests.
  In Rust there is no pen: a board is written on exactly as long as a connection has a text for it, and
  only `boards::hears` makes a `Draft`, for somebody who may write. `Sessions` has one way out of a text,
  `Busy::ends`, for all the ways in which it can end, and what comes out is an `Ended`, which only
  `Boards::add` takes. The same model drives C++ for 20 walks and Rust for 200. Generated commands,
  texts and files give the same texts and the same bytes as `board.c`. Kani proves that a part of a
  file is there exactly if its bytes say so. A caller can still drop a `Draft`, `Ended` or `Busy` despite a warning
  from the compiler. Before moving an idle player to the Void, `idle::goes_to_the_void`
  asks the server to call `Sessions::leaves_the_board`. Final writes and recovery remain open.
  At the Ford C++ writes one notice, Rust reads it and adds another, then C++ reads
  both. The comparison also checks their order and the bytes on disk.
  A line on paper goes on the live item at once. The existing session comparison checks the text
  after each line. The command history includes a tell, a look and a save before the writer finishes.
  Kani checks how many bytes the editor can append and when it warns of a truncated line.
  For the command `string` Kani checks which fields each kind of body has, which take a
  lord or an implementor, and when an item needs a keyword. A title also requires the usual
  check of trust. The commands of gods compare two hands editing the same description,
  a new field under the old words, and a title which changes while a god edits it.
  Moving a player's name and files is still separate.
- **B18** In the C++ server `do_mail_receive` and `save_what_was_given` save whoever has it now
  first (0257), and `delete_mail` goes with the player (0258). Shown: `spec/letters.spock`, proved for
  any number of people and things, and the server driven by it, with either of two files failing and a
  kill between them; and the server killed before each operation on the files of the two, also with
  coins, of which the model says nothing. Ways around it: when whoever gets a thing by `give` cannot be
  saved, it is only in the last save of whoever gave it, until that one changes; whoever moves a thing
  from player to player and saves them in another order.
  `give`, `post`, `receive` and `steal` are all
  that were found to save at once. Whoever drops something, shares coins with `split` or leaves a corpse
  is saved when their time comes, and so is whoever has it then. What is for sale in an auction is in no
  save until somebody has it, which is read in the source and not tried. What is left is in
  [compat/README.md](compat/README.md).
  The bank of the guilds goes the same way since 0351: `save_both` in `act.other.c` and `write_both` in
  `game::player::saving` say who is first, for players and for `guilds.dat`. Shown:
  `spec/treasury.spock`, proved for any number of people and any sums, both servers driven by it, and the
  C++ server killed before each operation on the two files and refused each. Ways around it: what else
  changes the gold of a guild, `guild initiate` and `guild charge`, is not in the model; `guilds::keep`
  can be called without a player; and whoever calls `write_both` says which of the two gives, which only
  `save_both`, `guilds::bank` and `mail::sending` do.
  `post` goes through `write_both` since 0362: the letters of somebody are one more `Owner`.
  A thing goes out of the world, and the price out of the purse, only when the letter is written.
  For a hand delivery or a post the Rust server can prepare both files. One durable decision
  selects which copies survive. Kani checks that each answer from the pair rules out a separate
  write, including a refusal. The reservation identifies who must answer. Kani follows its
  decision through the same choice between paired and separate writes that the game uses.
  It also checks that only a completed transfer runs the callback while the names are held.
  A refused post leaves the sender with the item and the fee. The ordinary order still applies
  when no pair was prepared and to a hand delivery already made
  in the game when the pair cannot replace either file.
  Kani checks `rules::install::handover` for one transfer on a model disk, including interrupted
  recovery and a quiet retry. The launcher story interrupts a gift and a post, checks both
  files after recovery and then makes a later save. Kani also checks which file confirms
  a reported replacement error.
  At the Ford a chart travels by post from the C++ server to the Rust server and back.
  At each stop the comparison checks both mailboxes and both players' saved belongings.
  `receive` writes one save first. In the C++ comparison a refused removal gives everything
  back. In the Rust server a private link to the exact save survives until the mailbox has
  durably gone. A restart either leaves both the previous save and the letter intact, or
  keeps the new save and finishes the removal. Kani checks each interruption and retry of
  `rules::install::collection` on one item and the one-use save permission in `HeldNames`.
  If restored files include a second save for a player in a committed delivery, the launcher
  refuses the conflict before publishing either file. Resolving a mixed restore still needs review.
  A mailbox does not reserve its reader’s player file.
  Once collection starts the reader’s own save determines whether to remove the letter.
  Restart preserves a pending receipt and mailbox if another copy could supersede that save.
  Restart also checks that the linked save decodes without warnings and names the reader.
  Without an installed link or a mailbox the launcher preserves the receipt for review.
  A matching name alone cannot identify the contents of a lost save.
  For a committed gift both player saves must decode without warnings and name their owners.
  A committed letter needs the same check for the sender. The recipient’s file must be present
  once its private copy is retired. The surviving name cannot prove the identity of a replacement.
  The launcher and the game share `savefile::mail`. The last letter of a committed post must
  name both parties and match what the writer produces from the enclosed item and date.
  Until the mailbox changes, all earlier complete letters must match the old mailbox byte for byte.
  The old mailbox can end in a partial letter or contain unreadable items. After publication
  the receipt alone cannot distinguish another valid letter between the same two players.
  The C++ comparisons cover the envelope. The Lean proofs of character saves exclude it,
  as they do the separate item and corpse formats. This move changes no character theorem.
  If collection stopped before the save was installed, the mailbox must still hold a complete
  letter by the game’s counting rule. The receipt cannot identify a different copy of the mailbox.
  A new gift or post checks for receipts and pending name changes under the library lock.
  A blocked check leaves the earlier files alone and gives no permission to save separately.
  The storage checks try to give away a collected item during recovery of a pickup or letter,
  then repeat the gift after collection settles. The game also reserves names in memory.
  For a pickup and collection in one save, the Everystate chart in
  `spec/pickup-mail` keeps a pin on the mailbox until collection and requires
  eventual admission under fair repair. The comparison
  `combat::corpse::custody::mail::one_owner_after_pickup_and_mail` drives
  `mail::receives`, `ToWrite::install` and the server's `Files` under the lock.
  It checks the observed receipt handoff and repairs against the chart,
  including confirmation after a second stop. It interrupts the writer and
  launcher around recorded file operations and reads the player, corpse and
  mailbox after two starts. The ring and parcel must each have one owner.
  Untouched loot stays in the corpse. This covers process interruption with
  generated items and a single writer. It assumes atomic renames, same-device
  hard links and working flushes. It does not simulate power loss, writes
  inside a system call or the command loop.
  The corpse writer also stops before a new death can settle an earlier pickup.
  The storage check covers both a remaining corpse and an empty one.
  The letter story exercises the launcher before and after the swap, including a mailbox
  still present with a delivered save. The file adapter assumes the library lock, hard links
  on the same filesystem and successful folder flushes. Play stops if ownership stays unresolved.
  Things and coins change hands inside `player::saving::handing`, which semguard checks.
  Both owners are saved at each change of recipient and at the end. Kani checks that an existing
  reservation prevents a further write and that an unfinished pair stops the next gift. An ordinary
  save refusal still allows the next gift. The letter comparison checks both items in these cases.
  Generated gifts give the same texts, places, coins and saves in the same order as `do_give`. That
  the first of two who get something is saved when a program takes them away is shown in one story, in
  both servers. `game::mail` makes a `Done` from the receiver's installed save or the deletion
  of the player. The file adapter can also confirm the exact save by its two links.
  The letters model drives 12 C++ and 40 Rust walks through the ordinary commands, including
  the original refusal to remove a letter. The generated comparison observes who read what,
  the order of writes, the remaining items and coins, and the mailbox bytes. These fixtures
  use the separate writes. The paired fixture checks the same successful images and messages.
  Both game builds also check the sender's file after each post and the recipient's file
  before a manual save, including a delivery to the floor. Ways around it:
  `World::put` moves a thing between two players without anybody being saved.
- **B19** A table says what a kind of monster can do, and one function goes through all tables: ask how
  much use each thing is, pick the best, do it, pay. What is of no use cannot be a `Merit`, and only
  those are picked from. In `spec/abilities.spock`, Spock proves `any_table` for a table of any
  size. `turn_by_turn` drives both servers. Generated monsters judge, pick and pay the same in both.
  Kani checks that the choice leaves nothing better in a set of up to eleven, as many as
  the server allows.
  Lean proves `rules::merit::merit_invariants` for tables of any length. This covers zero-worth
  rejection, the count of ties and global maximality, with a compile failure on `Merit` and
  refutations `zero_worth_merit_is_noticed` and `picking_non_max_merit_is_noticed`.
  `rules::merit::best_at_in_order` compares the two Rust functions used by `choice::best`
  with the list of all maximal positions in table order. `best_count` gives the length of
  that list. `best_at` returns the position at the zero-based draw, or `None` exactly when
  the draw is outside the list. With two equal abilities, draw 1 must select the second.
  `always_taking_the_first_tie_is_noticed` catches a selector that sends every valid draw to
  the first. Each tied entry has the same chance if the draw is uniform over the list.
  The proof does not check the random number generator or how the table was built.
  Kani proves that each thing in the table of spells and skills is worth as much as the
  C++ server says, within the bounds of the pair `ability` above. The server's own table
  says what judges what. `Occasion::worth` decides and `judging` looks up the numbers and
  the place. That both servers find the same there is
  compared in `abilities::a_monster_does_what_it_does_in_the_server`. Where only the levels decide a stun
  or pinch the server takes a power of e. Both games judge each skill at all 511 level differences
  with exactly enough movement. Kani uses the resulting scores wherever the C++ judge reaches the
  exponential and checks the whole decision, including who is able to stun.
  Ways around it: a skill takes its own price, as for a player, and a procedure that is no
  table has to ask by itself.
- **B20** The dead are saved without what they had, and that is in a file as well, once. In the C++ server
  `corpse_has_changed` removes the copy (0141), and a new one that cannot be written leaves the last
  (0280). In Rust the world notes by itself that something has left the corpse, in `AllItems`, where each
  thing changes its place; and whoever opens a file for a save or a letter needs an `Apart`, which only
  `last_corpse::settle` or `settle_for_a_letter` makes after trying to remove a stale copy.
  A refusal leaves a retry due. It still permits the save. After a successful removal the
  copy stays gone even after a loss of power (`rules::install::remove`, checked by Kani
  on a disk that can fail or stop at each step). A `savefile::Corpse` has nothing beside
  the corpse. Since 0368 the C++ server too takes a whole copy or none.
  The positive models in `spec/last_corpse.spock` treat both death writes as one step and
  assume an opportunity to retry after a refusal. `both_saves_after_refusal` shows why that
  assumption matters. Both servers compare the file byte for byte through generated deaths,
  thefts and starts, including a copy that ends anywhere or has any byte
  changed. In one history of `slayings_with_a_sounding_corpse_template` the servers in C++, Rust
  and C++ again use the same files after clean stops. The comparison with three starts in C++
  checks a bag with a key in it, the removal of the copy, the first reset and the room timers.
  After each restart a builder reads the saved Ford back into the world. The next visit
  shows its new name. The room file and its backup keep the exit and both clock settings.
  That a copy has each thing of the corpse once, and in the bag that it was in, Lean proves: it is
  the list of a save (A1).
  For the proposed transfer in `spec/kept.spock`, Lean checks the order, result and
  first error of `rules::install::handover::Pair` through the translated Rust calls to
  publish, finish and retry (`the_pair_keeps_its_decision`) and proves step-by-step
  refinement against `spec/kept.spock` (`each_step_is_one_of_the_model`, refuted by
  `changing_the_giver_first_is_not_in_the_model`). For one item under one
  decision, `every_attempt_keeps_the_owner` uses that order to show that only one
  owner can be admitted, even after any number of interrupted attempts. One successful
  recovery suffices. Repeating it leaves the same owner. Reversing the two installations
  or skipping completion refutes the respective claim. This models the directory operations,
  the lock and the identity checks. The launcher checks interrupted pairs on real files in
  `combat::corpse::a_copy_that_is_not_written_changes_nothing`. These checks do not prove
  the filesystem implementation, power loss or the game actions that produce the two files.
  For unfinished pickups, `only_a_pending_pickup_can_continue` checks the
  translated decision after retry, including unsuccessful reads and failure to
  pin the files. A grant requires the published player image and the old
  source. In the one-item history both images then remain closed to ordinary
  access until recovery. Treating an already removed source as outstanding
  refutes this claim. The proof assumes truthful successful checks under the
  same lock. It does not verify the Unix calls or later live item selection.
  For the proposed pickup, the player save records the instances it serialized.
  `spec/continuation.spock` checks permission to save the same share again. The
  Rust comparison follows the actual holder, the saved copy and the set of items
  through transfers and a restart. Item counts and descriptions alone cannot
  identify the share. This check covers membership. It does not check whether an
  item moved between bags or changed fields after packing. For live play and
  offline edits, the Rust production file adapter (`server::files::Files` under
  `tw::runtime::DirLock`) uses the coordinated writer and distinguishes
  create-if-absent (`away::create`) from replacing an expected offline version
  (`away::write` / `away::change`), revalidating the actual on-disk bytes under
  the directory lock even after a world reopens with no recorded revision.
  Lean checks `rules::install::authority::only_current_draft_is_authorized`
  on the translated Rust. In `reopen_uses_the_file` the adapter creates V1,
  replaces it with V2 and reopens. Both drafts and the world now have
  `Absent(0)`. Only the disk comparison distinguishes the refused V1 from
  the accepted V2. `each_step_is_one_of_the_model` relates the enabled actions,
  replies and states to the Lean transcription of `spec/offline_authority.spock`.
  A retry uses the draft returned by `after_attempt`. An uncertain swap retires
  that draft even if V2 survives. The refutations distinguish a failed read,
  a different readable file trusted on restart, and a lost revision on retry.
  On Linux, `install::reopened_world_rejects_stale_offline_save` traces actual
  results, revisions and independent file reads, including two recoveries.
  Four additional failure paths use the game writer on an in-memory disk.
  Lean assumes a single offline name, an exclusive directory lock, correct
  byte equality from the digest, faithful reads and swap classification,
  fresh revisions without wraparound, and the reported flush guarantees.
  The adapter models the file and world updates. The proof does not cover
  the filesystem, concurrent external writers or the lock implementation.
  When players split the contents of a bag, Kani checks one step of the actual
  `keep_or_pass_on` operation for every 16-bit index. A bag already taken passes
  on its nearest remaining container. A missing parent or a failed append stops
  the operation. This assumes the earlier mapping. The real save comparison reads
  back a ring after two nested bags have left and distinguishes two rings with the
  same name. The proof covers neither the entire map nor the file operations.
  The Everystate chart in `spec/custody` follows a death, a pickup with another
  item left behind, or an empty corpse. It keeps readers out while both files
  claim the same item. It requires a return to service given fair progress of
  enabled recovery steps. The test `combat::corpse::custody::every_handoff_reopens_with_one_owner`
  compares actual file operations with this chart. It interrupts each publication
  and checks the contents after recovery twice. After a refused cleanup, the holder
  can finish it without issuing a new save. The trace distinguishes that permission
  from permission to publish another save. For a further save it assumes
  the same player still holds the item. These checks cover one transfer under
  the library lock and process restart. They leave the surrounding game open.
  Why this is a part only: a thing can still be there a second time if somebody
  kills the server between the copy and the first save of whoever died that works, which can be long after a
  full disk, or while the disk refuses to remove the copy, which the log says; and if somebody else has it in
  an older save, as what they gave to the dead.

### C2 One server to a directory

The rewind launcher waits for the old process group after collecting
its final copies. Only a check reporting no such group permits restart.
An interrupted check or a permission error can be transient. The launcher
uses the original five-second deadline and refuses to restart if it
cannot confirm that the group is gone.

`spec/last_copy.spock` checks that uncertainty gives no permission to
restart and that shutdown concludes under fair progress of the checks
and deadline. `bug_restart_without_confirmation` violates
`Shutdown::safe_to_restart`. The test
`timeline::tests::only_a_missing_group_allows_restart` supplies replies
to the production wait loop. The Mac timeline comparison also holds an
unannounced copy until the launcher reports waiting. The clock and the
operating system's report of absence remain assumptions.

## Order

1. The crate, the translation and the gate in CI, with A4 and the lists of A3: done.
2. A1. For the file it is proved; what is left is the way to the live character and back.
3. A3 for the world, and A5 to A7, **before** fights, spells and shops are built on public fields. The
   owners come first and the proofs follow; the parts that are being written now already use them.
4. A8 to A10 with the parts that they belong to.
5. A2 with the program around the game.
6. What is left of B1 to B18.

Each step lands alone. If the translation cannot read a part, the part gets simpler, or it stays at
L4 with Kani for its small rules, and this file says so.
