# Models of the parts that can lose a character, and of how two servers are compared

| File | What it covers |
|---|---|
| `save.spock` | Saving one character: the order of file operations, a crash between any two of them, saves made during a crash, and what `tw` recovers or mends before each start |
| `install.spock` | How a new save takes the place of the last one, by the flushes that make it hold: whenever the process is killed, and whenever the machine loses power, NAME is a whole save, and what somebody was told is saved stays so. Proved for any number of saves. The C++ server saves by the same steps (patch 0240), and its recordings are held against the same model. Only its saves of experience are not flushed: those survive a kill, and need not survive a loss of power |
| `supervisor.spock` | `tw serve`: one server per directory, restarts, stopping, and the memory limit |
| `last_copy.spock` | Stopping during a fork, collecting the last reply and withholding a restart while a copy remains |
| `timetravel.spock` | Rewinding the live game and undoing it: one live server, and memory, saves and open files all from the same moment |
| `debt.spock` | A buyer is at the menu. The payment goes to the seller and the item reaches the buyer's save once when the disk works again, even if nobody could tell whether the last replacement succeeded. Recordings of both servers check the amounts after a sale and after a retry |
| `character.spock` | The copies of one character: the save, the body in the world, and what each connection has read. Nothing the player owned is there twice or gone, and a changed password stays changed, whatever two connections, other players and gods do in between |
| `logins.spock` | What a save has of a character and what the next login gives back: everything where it was, each list turned round, so that two logins change nothing, every spell as long, and what is worn or cast counted once. Proved for any number of items and spells; its tests drive both servers |
| `counts.spock` | How many there are of each kind of thing, by which a zone decides whether it brings another: those in the world and those in the saves of players who are away, each once, whoever comes, leaves, is deleted, cannot pay or has a damaged save. Proved for any kinds, limits and numbers of things; eight models have the faults of the C++ server before patch 0143, and its tests drive both servers |
| `position.spock` | From dead to mounted: what hit points make of a character's position, for any number of hit points. It is the first rule that is ported to Rust |
| `calendar.spock` | The game's date, sun and moon: a server that runs has the ones that a server starting then works out, however often and at whichever pulse it was restarted, and one that is held up is behind by the pulses that it has to make up for, and no more. The programs of monsters for midnight are given hour 24. Proved for the real lengths and any number of pulses |
| `command_table.spock` | Which command a word selects: the first that begins with it, proved for any table and any words |
| `commands.spock` | Who gets a line that a player typed before its command does: programs, then special procedures, each in their order. Whoever takes it keeps it from everybody after them. Proved for any number of them |
| `room_magic.spock` | A room spell ends with the room. An aura keeps its caster. A preparation ends at the next check even if the room number was reused. A callback can return before its memory is freed, even if the room or caster goes first. Both orders and rebuilding are checked. |
| `timers.spock` | What waits for its pulse or its time: each timer goes off once, not before it is due, not after it was taken back and not for somebody who is gone, the newest first of those that are due together, and in the end if the game goes on. Proved for any number of timers, pulses and seconds |
| `programs.spock` | Programs of monsters that start each other while those whom they know leave the game: nobody who has left says or does anything, nobody who comes in their place is taken for them, the memory of somebody whom a caller still looks at is not given back, whoever is dying does nothing but in their own last words and nobody else takes them away, and in the end all programs end. PROVED |
| `gone.spock` | Who leaves the game while programs run, and when their memory is given back: once, not before the pulse is over, and never not at all. Whoever has left is in nothing any more, whatever old pointer somebody has, and the log says once for each that somebody used one. Proved for any number of characters and items, and programs of any depth |
| `zones.spock` | When a zone gets its monsters and items back: each comes again in the end, once for each time that it is too old, not while somebody plays there who should be left alone, with no more monsters than the limit, and what is unique only once. A zone that was swept is filled before a mortal is in it. Proved for any number of zones, players and hours |
| `waking.spock` | Who comes into a zone that was swept, when a reset takes several steps and others come meanwhile: a mortal is never in one that sleeps, finds everything there, and gets in at last if whoever began the reset takes it to its end. Proved for any number of players and steps, but for the last |
| `handles.spock` | What a timer or a follower holds of a monster or an item that comes and goes: an old handle never reaches what has taken the place, for any number of places and handles, also when the numbers for handles run out |
| `casting.spock` | One cast after the other: a spell works once in a cast that ends well and in no other, each end has its price, and it is paid once, with mana or with the page of a book, also when the spell takes the book away. Proved for any price and any mana |
| `places.spock` | Where every item is, and what it weighs with all that is in it: in one place at most and in the list there, never in itself, nothing lost or counted twice, whoever came last first in the list. Proved for any number of items and of whatever holds them |
| `company.spock` | Who follows and who rides whom: never in a circle, one rider to a mount, in the same room, and nobody is still with somebody who is gone. Proved for any number of characters |
| `riding.spock` | How somebody sits who rides, stands beside their mount, falls off, dies, or is on the way with it: in the saddle there is a mount, on foot there is none, and two who go together ride on at the end if both are there. Six mistakes are refused. Proved for any number of people and rooms; its tests drive the C++ server and `World` |
| `followers.spock` | What goes with following somebody. Whoever is under a charm obeys whom they follow, and nobody else; the charm and the place in a group end with the leader. A group is one leader and followers of theirs: it is the same group for each of them. Proved for any number of characters |
| `bodies.spock` | Who is in whose body: a player in another shape, or a god in a monster that they have borrowed. One body has one of them, nobody waits for a body that is gone, no shape is left without its player, and what is theirs is in one place, also over deaths, purges and lost links. Proved for any number of bodies |
| `gold.spock` | Who has how much gold: nobody less than nothing or more than a number can hold, and all of it is what was made and not destroyed, whoever pays whom. What does not divide in a split stays with whoever splits. Proved for any number of purses and any amounts, but for the split, which is several payments in one |
| `purses.spock` | What players do with it, in the steps of `gold.spock`: they give, go to the bank, drop coins and take them, split, and get it from programs or lose it to them |
| `boards.spock` | What somebody writes on a board. It is a message when it ends, and not before, with all that they typed and nothing else, whichever way it ends; only one writes at a time, and the pen always comes back; a stop takes a text that has not ended and nothing that was saved. Six mistakes are what the C++ server did until the patches 0255, 0256 and 0292. Proved for any number of people, texts and lines |
| `letters.spock` | Where the things are that go from one player to another, by hand or in a letter: in a save or in a letter, whichever of two files cannot be written, and whenever the server is killed. Twice is possible after a kill, and nowhere never is. The letters go with their player. Four mistakes are what the C++ server did until the patches 0257 and 0258. Proved for any number of people and things |
| `treasury.spock` | Where the gold and the experience are that go between a player and a guild: in the save or in `guilds.dat`, whichever of the two cannot be written, and whenever the server is killed. It says when they can be there twice: when the server ends between the two files, or while the second one cannot be written, which the log says and which each hour of the game ends for the guilds. Three mistakes are what the C++ server did until patch 0351. Proved for any number of people and any sums |
| `last_corpse.spock` | The old last-corpse copy. The positive models take both death writes as one step and require a retry after a refused removal before restart. The case `both_saves_after_refusal` shows why the latter assumption matters. Two earlier mistakes were fixed by 0141. |
| `prepared.spock` | Does a prepared player save still belong to this world, player, file and complete pack? A rejected save must not change any public image. A definite refusal before publication permits a retry. The proof covers arbitrary sets of kept instances. A difference in fields or holder is one input to the model. |
| `saving/Saving.tla` | One delayed save before and after a transfer, another publication, a refusal or a change to the pack. The recordings compare both player files and the corpse byte for byte, including two reopens. Progress assumes an eventual attempt on a working disk and both reads. |
| `custody/Custody.tla` | A death or pickup under one lock, including the last item and a later save by the looter. The chart follows links and directory flushes. After an interruption it requires a single owner before admission. Recovery must finish if enabled repairs can run. |
| `pickup-mail/PickupMail.tla` | A corpse pickup combined with collecting mail before another save. One player image holds both transfers while a mailbox pin bridges the handoff from the pickup receipt to the collection receipt. Five `Broken*.cfg` models check ordering, marker continuity, pinning, and single-owner admission. |
| `saved_shares.spock` | One gold pile split across up to two saving participants (`floor(P/2)` to the member and remainder plus half to the taker, or the whole pile if unshared). Proves across positive 32-bit piles that each installed share is debited once, both cleanup orders preserve installed gains, and six `bug_*` models catch lost shares, wrong remainders, repeated debits, lost receipts, and crossed claims. |
| `kept.spock` | A proposed decision for the two files at death or pickup. The recipient takes ownership when published. A complete recovery attempt must give every instance the chosen owner, even after another interruption. Models one group of items and process interruption. Power loss, nesting and overlapping transfers need separate checks. |
| `waiting_deaths.spock` | A published pickup still has its old source. Up to two deaths wait in order for cleanup and fresh saves. A missing image stays isolated. A moved item must come back before its death can go through. Progress assumes matching owners, working storage, stable items and fresh retries. |
| `telling.spock` | Who reads what somebody does or says: a message for one reaches that one alone, nobody reads the name of somebody whom they do not see, sleepers and writers are left alone, and nobody who should read it is left out. Proved for any number of characters |
| `snoop.spock` | Who listens to whom with `snoop`: each to one at most, each heard by one at most, nobody in a circle, nobody to somebody who is gone, and no text goes to whoever may not read it, also when somebody has less trust meanwhile. Four of its mistakes are what the C++ server did until patch 0265. Proved for any number of connections; that who could listen is not refused for nothing is checked for three |
| `grudges.spock` | Whom a monster remembers to hate or to fear: only those who gave it a reason and have not been forgiven, and every one of them, also a player who quit and came back and whatever happened while it was paralysed. Nobody who is gone is held on to. Two of its mistakes are what the C++ server did until patch 0173. Proved for any number of people |
| `hunt.spock` | How a monster hunts somebody through a row of rooms: no hunt lasts longer than its patience, none gives up before, nobody is hunted who is gone, and only the hated are struck. Whoever a program has look for somebody has a trail and patience then, or is with them. The ordinary track command uses the turns still left when an earlier trail has ended. Whoever gets past their hunter is rid of it, as in the old game. One of its mistakes is what the C++ server did until patch 0180. Proved for any number of rooms and turns; that every hunt ends in which no program has a hand is checked for four rooms and six turns |
| `monsters.spock` | Who has a turn when monsters do what they do by themselves: each once in three rounds, whoever hunts takes a step in every round and never two, nobody who is gone has one, and whoever comes waits for the next round. Proved for any number of monsters; that each gets its turn in the end is checked for up to five |
| `abilities.spock` | What a monster does in a turn with its spells and skills: the best thing of the first set in which anything is of use, never one that it cannot pay for, paid for once, and only while it stands. Each turn ends. Proved for any table of any size; that a monster gets all that it needs in the end is checked for seven abilities, and does not hold if one of them is always of use |
| `flags.spock` | Who gives a character a flag, such as to fly: race, items, effects, or a skill. It is there while one of them gives it and nothing took it away, whoever goes in between. Proved for any number of items and effects |
| `effects.spock` | How long effects last: each counts once from its beginning to its end, over saves, deaths and logins, and whatever ends one a second time does nothing. Proved for any number of effects |
| `visible_effects.spock` | Overlapping conditions, spells and skills share a display. Replacements clear old contributions and incomplete lists cannot establish absence |
| `session.spock` | Which connection controls which body: a body has one controller, a connection has one body, and what an old connection still sends, or its end, changes nothing for whoever came after it. Proved for any number of connections and characters |
| `life.spock` | Who lives, who has died, and what a death leaves: one corpse or another life, or nothing of a monster that vanishes, paid for once, with all that they had in it, whatever happens to them on the way. Proved for any number of people and things |
| `fights.spock` | Who fights whom, who charges whom, and who has a turn in a round: nobody strikes who is dead, gone or elsewhere, nobody has two turns in a round, and each round ends, whoever begins, stops, dies or leaves on the way. Proved for any number of people |
| `death.spock` | The browser marks a death in a room the map knows. A room it cannot place stays off the map. The two versions of the trap in the paired stories check both cases |
| `walk.spock` | Where the browser's map says that it can walk to, and the walk: rooms that only lead out, dangerous rooms, and a recall as the last resort |
| `gestures.spock` | Only an uninterrupted press can activate a room. A pinch, drag, lost capture, teardown or movement reported only on release cannot send a walk |
| `stream.spock` | At a fixed instant, three browser turns contend for one admitted game. Only the current writer can issue the next command in its sequence or detach |
| `lease/Lease.tla` | A refresh must arrive before the 60-second deadline even if it beats the timeout check. With fair 30-second sweeps, every detached game resumes or ends (`GraceSettles`) |
| `lockstep.spock` | How the `compare` tests run a server one pulse at a time: what players did before a pulse is what the server finds in it, whoever else connects and however slow the network is |
| `login/Login.tla` | Who gets to play which character: names, passwords, taking over, the menu |
| `body/Body.tla` | What becomes of a character's body when its player loses the link, says nothing for hours, comes back, is taken over, rents, quits or dies, and where the character starts the next time. It begins where `login/Login.tla` ends: whoever comes has the password |
| `midnight/Midnight.tla` | In which order things happen as an hour begins, above all at midnight: the programs of monsters see hour 24 of the old day, then the date moves on, then players are told of the month, then the weather changes |
| `group/Group.tla` | How somebody goes through an exit with all who follow them, while a trap or a program can move or end anybody: everybody comes before the first is greeted, whoever was taken away stays there, nobody follows from another room, and a walk that is refused costs nothing |
| `pulse/Pulse.tla` | What a pulse is for the players: their commands, the text, the prompt, then the world. Whoever reads has a turn in each pulse, whatever the clients of others do. A client that does not read has none, gets its text whole when it reads again, and is given up after 30 seconds |

Models named `bug_*`, `original_*`, `limit_*` and `Broken*.cfg` are there to fail: each shows that
a rule can break, and `spock check` passes when they break the rule they name. A pass means the
rules hold for the small sizes in the model, not for every size.

A server that crashes saves everyone from memory that the bug may have damaged. A check of the
format finds a save that cannot be read, but not one that reads well and is wrong. So `tw` never
replaces a save with a crash-time one without keeping the previous save. The recovery rule is at
the top of `save.spock`, and `limit_wrong_save_goes_live` shows why the copy is needed.

A save that was cut off at the end, as two of the historical ones are, is mended only when the
character has no readable copy, and the damaged file is kept. A god's copy in `gods.d` counts as
one. Before patch 0310 a login of the god overwrote it with the damaged file:
`bug_gods_copy_not_kept` and `limit_gods_copy_lost_without_tw` show why `tw` keeps a copy of it too,
as one can roll back to such a server. A mending that a kill
interrupts is finished in the end (`fixed_mending_ends`, a liveness rule), if every start goes
through `tw` and `tw` is not killed at the same step every time: `limit_autorun_leaves_it_cut` and
`limit_mending_needs_a_whole_recovery` show what happens otherwise.

A rewind or an undo always ends with a live server, and no frozen copy outlives `tw`
(`design_settles`, a liveness rule), if `tw` takes its steps and a server that is not killed reads
its orders. `bug_copies_wait_when_tw_dies` shows why a copy must notice that `tw` is gone: then
nobody plays, although `game_outlives_tw` holds, since it speaks only of states without a frozen
copy.

## Who writes a character's file

In C++ every save goes through `save_char` in recept.c, and comes into its place by `install_save`, which
has the steps of `rules::install`: a new NAME.tmp is written, flushed to the disk, and renamed to NAME,
and the folder is flushed. For a god NAME is then copied to `gods.d` by the same steps. So NAME is the
last save or the new one, whenever the process is killed and whenever the machine loses power. The
saves of experience are not flushed (`gain_exp`, `gain_exp_heal`): a kill can save everybody in a group
at once, and everybody would wait. They keep the first half of that.

| Who saves | When | If the save fails |
|---|---|---|
| `do_quit`, the receptionist, a house | quitting, renting | the player stays, and is told in `do_quit` only |
| `do_save` | the command | the player is told |
| `do_save(.., 0)` | experience that comes or goes, items given, bought or sold, mail, a stolen thing, a lost link, the void | nobody is told but the log; the next save tries again |
| `extract_dead_char` | death | the player stays in the game, with what a death leaves (patch 0179) |
| `save_all` | SIGTERM, SIGINT, SIGHUP | only the log says so |
| `SaveUnplayedChar` | a change to somebody at the menu, or who is not there: password, description, resurrection, gold or an item from an auction | whoever changes their own password or description is told, and who pays for a resurrection. The god who gives a password (`chpwd`) and the winner of an auction are not |
| `panic_save` | a crash | the last save stays; this one goes to `panic.d/NAME.tmp`, then `panic.d/NAME`, never over NAME |

Others touch the files too. `DelChar` removes the copy in `gods.d`, then NAME: a god who is killed in
between is there without the copy. A god who gives a player
another name (`RenameChar`) moves NAME with one rename, and the player is saved after that. Until then
another name is in the file, and `LoadChar` goes by the name of the file.
Nobody is taken out of the game for being idle: that code is a comment.

In `tw`: what it does before a start, `make-god` and `set-password`. In the Rust game:
`ToWrite::install`. All of them put a save in place with `rules::install`, which writes a new file
and flushes it and the folder. `tw` does so also with a save that it finds whole in another file: the
flush of that file can have failed before, and then a second one says that it went well although the
bytes are lost (`bug_failed_flush_trusted`).

What `save.spock` leaves out: a loss of power, which is in `install.spock`; a kill inside `DelChar`; and
two characters at once. Letters, boards and the copy of the last corpse are not a character's file, and
have models of their own. `eqlist.d` has none, as nothing reads it.

## Check everything

```sh
spock check spec                    # all but the slow ones (spock 0.18.0, and z3)
spock check spec/supervisor.slow    # three runs of tw at full size, 10.7 million states

spec/check-charts.sh                # each TLA+ model with everystate 0.4.6 and jq

cd spec/login                                           # or one of them by hand
everystate -config Login.cfg Login.tla                  # exit 0: every rule holds
everystate -config Original.cfg Login.tla               # exit 12: passwords reach the log
everystate -config BrokenMasterPassword.cfg Login.tla   # exit 12, as do the other Broken*.cfg
```

`conformance/evidence.tsv` lists each Spock model and each statechart check with its expected result.
Update it when adding or removing a check, or changing the rule a control breaks.
`spec/check-charts.sh --list` names the designs and controls. Each model has its own folder.
`Recording.cfg` is for comparing traces and `Chart.cfg` is for drawing the chart.

Each progress claim has its own `PROPERTY Name` line in the design and a
`StalledName.cfg` control. Keep the same specification and all the safety
rules. Select just that property and set `Fault` to `"stallName"`. The runner
checks this difference, then asks Everystate to finish the safety search
before looking for a fair cycle. Its JSON must identify that property and
give the looping trace (exit 13). Exit 12 is for the named safety controls.

`Saving` assumes weak fairness for preparing a save, making a real attempt
and reading it back twice. Withhold the second read and `EventuallyChecked`
fails. Disable the attempt on a fresh draft and `FreshCanFinish` fails.
`Custody` and `PickupMail` assume weak fairness for repair. Disable source
cleanup or parcel collection in recovery, respectively, and `EventuallyOpen`
fails. These faults disable a step. Weak fairness requires progress only
while a step remains enabled.

`visit/Visit.tla` checks which reports the browser may display and when it
may start walking. Two connected outdoor rooms and an unplaced character
cover movement and loss of sight. `FrameSettles` assumes that the browser
eventually paints a pending 3D frame if its canvas stays visible and has
a size. Canceling the frame when the room goes away also settles it.

`login/Login.mmd` is the login chart, drawn from `Chart.cfg` with `view.py` by the `statechart`
skill's script, with `--engine everystate`. Arrows from a box apply to every state inside it. A
first or second wrong password asks again, and the chart does not draw that. `body/Body.mmd` is
about the character, whoever has it, and leaves out lines and hours that change nothing.
`midnight/Midnight.mmd` is made in the same way. It draws an hour that does not end a day as a
single box. So is `pulse/Pulse.mmd`, for one player, and `group/Group.mmd`, for you and one
follower. It draws what a trap or a program does only where it ends a walk.

## Check a recording of the real programs

```sh
spock trace spec/save.spock RUN.ndjson --model trace_fixed
spock trace spec/supervisor.spock RUN.ndjson --model trace_design
spock trace spec/timetravel_trace.slow RUN.ndjson
everystate conform -trace RUN.jsonl -config Recording.cfg Login.tla   # in spec/login
everystate conform -trace late_end.jsonl -config Recording.cfg Body.tla   # in spec/body
everystate conform -hidden 1 -stutter -trace RUN.jsonl -config Recording.cfg Midnight.tla
everystate conform -trace RUN.jsonl -config Recording.cfg Pulse.tla   # in spec/pulse
everystate conform -trace RUN.jsonl -config Recording.cfg Group.tla   # in spec/group
everystate conform -trace RUN.jsonl -config Recording.cfg Custody.tla # in spec/custody
everystate conform -hidden 0 -trace RUN.jsonl -config Recording.cfg PickupMail.tla # in spec/pickup-mail
everystate conform -hidden 0 -trace RUN.jsonl -config Recording.cfg Saving.tla # in spec/saving
node runner/tests/visit-driver.mjs > visit.json
everystate conform -trace visit.json -config spec/visit/Recording.cfg spec/visit/Visit.tla
```

`trace_original` is for the unpatched server, and reports a crash that damaged the save.
`trace_fixed_cut` is for a recording that starts from a save that was cut off.
A login recording calls its connections `you` and `other`, and its characters `ann` and `bob`.
In one of a midnight, the step of the date is the only one that may be missing: nobody sees it.

## Each spec drives both servers

A spec says how the old game works, and binds the new one. So its `test` blocks drive the C++ server
(`NAME_cpp`), whose source it was written from, and the one in Rust (`NAME_rust`): if either does
something else, a test fails. Where that cannot be, the spec says why in its head, in one of these ways,
with the name of what checks it instead, or the issue that brings the other half:

```
// Not driven in C++: ...
// Not driven in Rust: ...
// Driven in neither server: ...
```

`evidence::a_spec_drives_both_servers_or_says_why_not` in `conformance/` refuses a spec that does neither,
and such a line once it is no longer true.

## Drive the real `tw` from the model

`supervisor.spock` has two `test` blocks for `spock test`, which picks each step and compares what
`tw` does with the model. `position.spock` has three: for `update_pos` in the server's own objects,
for the same rule in Rust, and for a wrong one, which must be noticed. `commands.spock` has three
like these, for the way of a line. `character.spock` has one, for the real server. `calendar.spock`
has three: for the C++ server's clock, for the one in Rust, and for that one in a game that gives the
programs hour 0 at midnight, which must be noticed. `timers_driven.slow` has four: for the timers of
the C++ server, for those in Rust, and for two games with a mistake. Its models are those of
`timers.spock` with an hour as it is and a game without end, too large to check in full.
`bodies.spock` has five. Two drive C++ and Rust. The other three catch a shape that only sends its
player back when it ends, a shape that takes its player's team and a borrowed monster that takes
the god's home.
`zones_driven.slow` has three, for a world of five zones and three players: in the C++ server, in
Rust, and in a game that resets a zone although somebody plays there. `waking.spock` has two: for
the Rust server, and for one that begins a reset for each who comes.
`session.spock` has seven. Four are of one character: for the logins of the C++ server, for
`game::session`, and for two that go by the name of a character, not by the connection, when an old
one ends or still sends a line. Three are of two characters and their new names: for both servers,
and for one that gives somebody a name that is taken. With two characters a body is taken over in
one of eight walks or, for the C++ server, in none, so nothing about that rests on them.
`programs_driven.slow` has six in the same way: for the programs in Rust, for the same where whoever
has left still counts as there, and one for the C++ server, where whoever is dying does what others
have them do, or is taken away by them. The fourth asks Rust for that as well, which has to refuse.
In the last two, one for each server, monsters act on what they have seen: among all steps no walk
came to that.
`handles.spock` has two: for the owner of the things in `game`, with steps that it must refuse, and
for one that looks at the place alone, which must be noticed. `places.spock` and `company.spock`
have five each: for the C++ server and for Rust, each with items and with characters or with
followers and with riders, and one with a mistake. `flags.spock` and `effects.spock` have four each:
for Rust, for the C++ server, and two with a mistake. `life.spock` has six: for the C++ server
and for Rust, each with corpses and in the arena, for Rust with other things between a death and its
end, and one with a mistake. `fights.spock` has five: for the C++ server, and for Rust with fights,
with steps that it must refuse, with charges, and with a mistake. `purses.spock` has three: for both
servers, and for the one in Rust as it would lose what does not divide. `telling.spock` has three: for
the C++ server, for Rust, and for one in which others read what is for one. `casting.spock` has five:
the C++ server's `do_cast` and the one in Rust, each for a mortal and for a god, and one that never
tells who casts that their book is gone. `grudges.spock` has five: the C++ server and Rust, each for hatred
and for fear, and one that forgets everybody with one. `followers.spock` has three: for the C++ server,
for Rust, and for one in which a leader who follows somebody still leads a group.  `hunt.spock` has eight.
Both servers take any walk, go on when a program sends a weary hunter and follow names after
another hunt. One mistake takes two turns for one. Another forgets the turns between trails. `monsters.spock` has three too: the C++
server, Rust, and one in which a hunter takes two steps. `abilities.spock` has three: the C++ server,
Rust, and one that pays twice. These need the driver programs from
`conformance/`; see its README. `walk.spock` has two, which need Node only: for the page's own map and
walker (`runner/tests/walk-driver.mjs`), and for the same with a defect. `spock test spec/walk.spock`
runs them.

**What has to come of a test.** A test in `conformance/` that runs a spec says of each `test` block what
has to come of it: `agrees("arena")`, or for a planted mistake
`differs("arena_without_numbers", "State::reach", &[])`, with the step at which the walk goes wrong and the
fields that are wrong then. `conformance/src/spock.rs` runs spock, and believes its report only if the exit
status fits, every block is there, each seed was walked, every step came up, the drivers ended well, and the
mistake shows where it should. When a change of the spec makes other walks, the failed test says where the
mistake shows now: look whether that is still the mistake that was planted.

**How often a step is done.** spock is content if a step was done once in all walks. A mistake that
shows only after a rare step can then be missed as soon as a change of the spec makes other walks.
`conformance/src/walks.rs` stands between spock and each driver, writes down each walk, and counts those in
which each step was done. A failed test shows the counts, and `cargo test … -- --nocapture` always does; a
step in fewer than one of twenty is marked there as thin. That each step is done at all is up to spock with
`coverage = strict`, and with `partial` up to the test, which has to name the others: `without`. `Walks::assert_often` makes a test fail if a step
is done too rarely; spock takes the same walks every time, so this is no matter of luck. The test of
`session.spock` asks for the steps that take somebody's place or their name. Count over all seeds of
a test: in a run of many, spock does other walks than with one `--seed` at a time.
