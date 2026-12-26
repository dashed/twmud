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
  - `db.random.c:481`: `%d` given a value of another width;
  - `skills.c:7268`: `%i` given the experience, a `long long`;
  - `skills.c:6803`: an extra argument with no conversion for it;
  - and the ones the compiler reports in the build log: `act.info.c:2588`
    and `act.obj1.c:1067-1068` (an extra argument), `db.player.c:1834`,
    `fight.c:1710` and `utility.c:320` (`%d` given a `long`), and
    `main.c:112` (`%ld` given an `rlim_t`).

  The loggers `cprintf` and `dlog` are not declared printf-like, so the
  compiler does not check their formats; the lines above were found by
  compiling with `__attribute__((format(printf, ...)))` added to them.
  `mlog`, that of programs, is declared so since patch 0146.
- **After a start, what is in saves does not count.** The server only counts
  the items of its zones then, and those of a player from their next login on.
  So a zone can bring a limited item that somebody who is away has too. The
  option `-p` reads every save at the start to count them, and `tw` does not
  use it: the zones would lack what somebody has who may never come back.
- **`get` knows a name by where it is** (`act.obj1.c:50`, `:295`, `:360`). It
  asks whether a corpse is of whoever loots it by the address of the name. When
  one text is used more than 16,000 times, `ss_share` makes a second one, and
  the log then says that somebody looted their own corpse. The game has far
  fewer things with one name.
- **A note in a save of version 12 or older** has no text at all, and whoever
  reads it would end the server (`act.info.c:469`). From reading: the server
  writes only version 33, and no older save is known.
- **`do_dir`** (`act.wizard.c:715-740`) runs `ls` with `popen` on a hard-coded
  directory of the old host and appends the output to a 2,400-byte buffer with
  `strcat`. No command reaches it: its entry in `cmdtab.c:539` is commented
  out.
- **The answers of a monster are not in the server** (`mobile_ui.c`). The file
  is in no list of what is linked, and does not compile. Its list of answers has
  room for 4,096 letters and no check.
- **The messages of the shops are formats** (`shop.c`), as `lib/tinyworld.shp`
  has them. Five of each shop are given a name for `%s`, and the two for buying
  and selling a name and an amount, for `%s` and `%d`. All shipped ones are
  right. The Rust server refuses a file with any other.
- **Two threats that a keeper answers** (`shop_keeper`, `shop.c`): only `kil`
  and `hi`, two commands that tell the player to type the whole word. The source
  says "Kill or Hit" there, so `kill` and `hit` were probably meant, but these
  have other numbers. In 33 of the 65 shops nobody can fight, as the room is
  peaceful. In the other 32 `kill` and `hit` begin a fight with the keeper, who
  hits back (tried in three of them). Mended, nobody could rob a shop by force.
- **A keeper who has a tenth of their first gold or less asks for more**
  (`shopping_buy_cost`, `shop.c`), in `list` and from whoever has less gold than
  that, but takes the ordinary price. Mended, shops would be dearer.
- **`purge room 3005` says "Ok." and purges nothing.** The cause is known from
  reading only: `do_purge` (`act.wizard.c:4357`) gives the first and the last
  room as `long`, and `purge_one_room` (`act.wizard.c:4258`) reads them as
  `int`, so the last room is 0. It is left for the port of the commands of
  gods: once it works, rooms really go, and whatever else points to one has to
  be looked at first. By reading, three timers keep the number of a room and ask
  for it later as if it were there: the end of a druid's forest
  (`magic.c:6338`), a pulse (`skills.c:6509`) and an aura (`skills.c:6865`).
- **78 titles of high levels lack a comma** in `title.c`: those of a ranger
  from level 150 to 243, with a gap, and of a cleric of 161 and 162. The
  title of a man is there joined with that of a woman, and a woman has a null
  pointer for hers. Three functions read the table. `levels` stops at 125.
  `gain_exp_heal` and `gain_exp` (`utility.c:2302` and `utility.c:2482`) name
  the title of the next level to somebody who is no god. No player gets there
  by playing, but a god can `advance` one to such a level. She then reads
  "(null)" once, which is what the C library writes for it, and nothing ends.
  `who`, `score` and `advance` itself do not use this table. The Rust server
  has the titles up to 126.
- **Some spells in programs of monsters never come.** `do_cast` refuses every
  monster without a humanoid shape, and says so only to the monster. So nothing
  comes of the spells of Thracdanilth (355), the Ravenman Sorcerer (3282) and
  the Inquisitor (32127), and of a few whom no zone brings. And no spell is
  called `vamp touch` (`mobprogs/scottish_duncan.prg`), `dispel_magic`
  (`alkian_master.prg`) or `water breath` (`prophecy/healer.prg`). Mending
  either makes monsters stronger, so it is for the owner to decide. The Rust
  server says the misspelt ones when it reads the programs (`Wrong::NoSpell`).
- **`beg` takes a number from the social before it.** Social 178 in
  `lib/actions` lacks its third number, the lowest position in which it can be
  done to somebody. `boot_social_messages` (`act.social.c:99`) does not look
  whether there was one, and keeps that of the social before, 176, which is 0.
  So anybody can be begged for money, also while they sleep, as with 159 other
  socials, and a player notices nothing. But whoever changes 176, or puts
  another social between the two, changes `beg`. A number in the file would
  mend it, and `lib/` stays as it was found. The Rust server reads the same,
  and has a note about it (`Oddity::PositionOfTheLast`).
- **What a monster boasts fits its buffer, though nothing says so.** `brag`
  (`comm.c`) writes two names into 256 letters with `sprintf`, and
  `DamageEpilog` (`fight.c`) two into 256 each. `string` cuts a short
  description at 60, so the longest boast is 60 + 60 + 89 letters, and the
  longest name in the world files has 41. Only another monster file, or
  `SetShort` in a program, which no shipped one calls, could make a longer
  one. The Rust server has no such buffer.
- **`GCMD_WIZSET`** (`structs.h:942`) is `(1 << 31)`, a negative `int`. In the
  64-bit `cmdset` it sets bits 31 to 63, and `HAS_GCMD` tests the same
  sign-extended value. Saves keep 32 bits, which still hold bit 31, and no
  command uses bits 32 to 63, so nothing behaves differently.
- **An astral berry is not used up by whoever does not eat it**
  (`astral_berry`, `spec_astral.c`). Whoever types `eat berry` where one is
  goes to the astral plane, also if it lies on the floor, or if they are too
  full for it. Only a fight keeps them.
- **Whoever prays pays no more than they have** (`pray_for_items`,
  `spec_rooms.c`). With no gold they get what Odin keeps for them all the
  same, as often as they pray. No file has such a thing: a god has to write
  the name of a player on one.
- **An alias that leads to itself through `vprint` or `at`** goes round up to
  200 times (`interpreter.c:215`): these hand the rest of their line to the
  interpreter again. Each time the line is a space longer, so it ends with
  "alias expansion overflowed internal buffer".
- **`afk` needs a room** (`do_afk`, `act.other.c:570`): somebody who comes back
  to the keyboard while in no room would crash the server. No way for a player
  to get there is known: whoever moves them out of a room puts them into
  another before the next line is read.
- **What a character may do is not looked at again after the special
  procedures** (`interpreter.c:301`). One that paralyses somebody and lets
  their line pass would not stop the command. None of the game's own does
  both, and a program does its work before the check.
- **Lines that the server gives a player go through their aliases.** After
  `allow` (`act.wizard.c:5551`) a player with an alias `save` is not saved
  then. Two masters of classes would let a player keep on what they wear
  (`spec_mobs.c:5130, 5238`), but no monster has these procedures.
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
- **Guilds are switched off** (`db.c:196`): the call that loads
  `guilds.dat` and `guilds.log` was commented out by the original authors, so
  the game knows no guild. A god cannot make one either: `guild add` looks for
  a place that this call has marked as empty. Patch 0314 mends how both files
  are read and kept, so that they could be switched on.
- **The storeroom keeps nothing over a restart** (`storeroom`,
  `spec_rooms.c`). Room 363 is to write what lies in it to
  `strms/363.storeroom`, but `lib/` has no such folder and nothing makes one.
  Whoever deposits something is not told: only the log says that the file
  could not be opened, and `save_storeroom` answers as if all were well. No
  exit leads to that room, so only gods and whom they bring get there. If it
  is ever opened, it needs the folder, an answer that says what failed, and a
  save that leaves the old file alone until the new one is whole: a write that
  fails now deletes it.
- **A flag that code sets by hand goes with an item or effect that also gives
  it.** Patches 0062 and 0085 know what the race or the record of a monster,
  the effects and the worn items give. Nothing keeps that `berserk`, `sneak` or
  `hide` (`skills.c:694, 1417, 1448`), the charm of a bought pet
  (`spec_rooms.c:375`) or `SetFlags` in a program gave a flag. `game::effects`
  in Rust does, and lets them keep it.
- **Some code clears a flag whatever still gives it.** Dispel magic
  (`magic.c:5870-5936`) clears sanctuary, fireshield, haste and five shields,
  so a fire, frost or storm giant loses its own shield until the next login.
  An attack (`appear`, `fight.c:113`) and faerie fog (`magic.c:2925`) clear
  invisibility although a ring of invisibility is worn; the next save, which
  takes worn items off and puts them on again, brings it back.
- **A player has place 0 in the table of monsters** (`clear_char` leaves
  `nr` at 0), which is that of the first kind, monster 1. Only two pieces of
  code could mix them up. `get_char_num` (`find.c:142`) has no caller, and a
  `speech_prog` of monster 1 would not hear players (`mobprog2.c:4840`), but
  it has none. Since patch 0112 there is an entry for -1, but nothing in the
  shipped world would show that a player had it.
- **`mpload` looks up how many of an item there may be by the item's number
  and not by its place in the table** (`mobcmd.c:256`), and so reads behind the
  table for large numbers. With the right place it would refuse every item that
  has no limit, so it first has to be decided what programs may load.
- **Everybody knows every skill and spell 5% better than was meant, and elves
  get nothing for being elves** (`utility.c:2992`). `skill_chance` means to
  give elves 5% for call lightning and nature walk, as dwarves and gnomes get
  it for spells of theirs, but a semicolon behind the condition gives it to
  everybody and for everything. To mend it would take 5% from everybody, elves
  too but for these two, so it is for the owner to decide. In Rust it is the
  same (`Skill::chance`).
- **After renting, the menu is not the same as a new login**: 1 enters the
  game at home, and a new login at the inn. Patch 0061 leaves this.
- **The days of the week do not go on over the turn of a year**
  (`act.info.c:2559`): the last day of Volanr is an Eshisday and the first of
  Breen an Orulsday, because a year of 360 days is not a number of whole weeks.
- **Three monsters are in a position that does not exist** (9518, 9522 and
  9525 have position 10 in `tinyworld.mob`). The server takes it for one above
  all others: `look` shows only their description and `stat` says UNDEFINED.
  They stay so until something hurts them to 0 hit points, and stand after
  that. The rule in Rust (patch 0078) does the same.
- **No monster picks up anything** (`MobScavenge`, `mobact.c:213`). It was to
  leave the flowers alone, and asks for an item whose number is at once 8751
  or more and 8715 or less. There is none. A monster that is there to scavenge
  only draws a random number. In Rust it is the same. With the test mended,
  monsters all over the world would take what lies around and put it on, so it
  is for the owner to decide.
- **Whoever gets past their hunter is rid of it** (`path_dir`, `track.c`). A
  monster follows the trail that it found to the end, also when the one it
  hunts is behind it by then. It looks for a new trail only if they are nowhere
  on the old one. A hunter that something moved off its trail gives up: it
  finds a new one, and does not look at it. And if it has looked for a new
  trail, whoever then goes back to where the first one led is not looked for:
  the server takes that room for the end of the new trail too. In Rust it is the
  same, and `spec/hunt.spock` says so for both. With any of them mended monsters
  would hunt better than they ever did, so it is for the owner to decide.
- **What a monster is worth after `questup` depends on what it was before**
  (`generate_mob_by_level`, `act.wizard.c`): its experience is worked out from
  the new hit points and dice, but from the armor and the number of attacks that
  it had until then. A second `questup` to the same level gives another worth. In
  Rust it is the same.
- **Some attacks on a player never ask whether they are allowed** (`can_pkill`,
  `act.offensive.c`: guilds, levels, and what the gods have set). These do not:
  - the spells teleport and dispel magic, at somebody else by name: their row in
    `spelltab.c` has `TAR_VIOLENT` without `TAR_SELF_NONO`, and
    `spell_target` asks only if it has both;
  - `hit` and `kill` by a monster, also one that is told to by a player whom it
    follows: they ask only if both are players, or if everybody may fight;
  - `rescue`, `taunt` and `hrescue`: whoever helps somebody against a player
    fights that player from then on, and the other way round. Their rows in
    `spelltab.c` have no `TAR_VIOLENT`. `assist` does ask;
  - a monster that strikes whom it hates, guards its leader or helps a friend,
    the command `mpkill`, and what the compiled procedures do;
  - spells and skills for all who are around, but only if a god has set
    `AREA_FX_DEADLY` to 2 (`can_hurt`).

  `stories::a_god_sets_everything_by_hand` compares a storm before, during and
  after that change. The remaining cases follow the source. The owner decides
  the rules for attacking players.
- **A timer never waits for an hour of the game or more** (`next_pulse`,
  `events.c`): it keeps only the pulse of the hour. So room 4, which has 500
  pulses, moves people on after 200, and item 7822, which has 300, does what it
  does after 299. A zone gets its monsters back at a pulse from 0 to 300
  (`zone_update`, `db.world.c`), and the first and the last of these are the
  same.
- **A death that could not be saved is undone if the server is killed** before
  any save of that player has worked (patch 0179): the last save is all there
  is. What was in the corpse is in that save. If the server could still write
  its copy of the last corpse (`corpsedata.dat`), it is there a second time. If
  the server crashes, it saves everybody as they are then, and the next start
  takes that save because it is newer: they stay without what the corpse had.
  Only if the disk refuses the crash save too is the death undone. Whoever kills
  the server between the copy of the corpse and the save has it there twice as
  well: two files cannot change at the same time.
- **A save because of experience is not flushed to the disk** (`gain_exp` and
  `gain_exp_heal`, `utility.c`). Patch 0240 flushes every other one. The server
  does everything in one loop, so all players wait for a flush. In a file of
  8 KB and with a flush of its folder, half took 0.7 ms and the slowest 270 ms
  on a machine with much else to do, and 0.5 and 17 ms on one of GitHub's; 20 in
  a row took up to 690 ms and 33 ms. A kill saves everybody in the group, and a
  pulse can have more than one kill: five players who kill three monsters make 15
  saves in one pulse, and a pulse is 250 ms. Whoever kills the process takes
  nothing of them. After a loss of power such a save can be empty, and the one
  before it is gone, if the file system does not write the bytes before the
  rename. ext4 does, unless it is mounted with `noauto_da_alloc`. The next save
  of any other kind ends that. The Rust server will flush all of them in a
  thread.
- **Whoever is deleted or gets another name can be back after a loss of power**
  (`DelChar` and `RenameChar`, `recept.c`): the folder that their save is taken
  out of is not flushed. After another name there would be both, each with all
  that they had. The same holds for the copy of the last corpse, which goes when
  something is taken out of it (`corpse_has_changed`, `db.player.c`): it could be
  back with all that was in it. If the disk refuses to remove that copy, nobody
  asks it again. Known from reading the code only. The Rust server flushes the
  folder each time that it removes a file, and asks again with the next save.
- **On a Mac a flush does not reach the disk itself**: fsync(2) gives the bytes
  to the disk, which may keep them in a memory of its own. Patch 0240 does not
  use F_FULLFSYNC, which waits for that.
- **What else the server writes is not flushed, and most of it goes over the
  old file in place**, so that also a kill in the middle can harm it. This is
  known from reading the code only:
  - the rooms and zones that a god writes with `rsave` (`utility.c`), which
    keeps the last file as `.bak`, and with `instazone` (`act.wizard.c`);
  - what lies in the storeroom, all of it anew with each thing that is brought
    or taken, if it had the folder for it (see above).
  Harm to the others is no harm to players. The logs and the reports of bugs,
  ideas and typos only grow at their end (these up to a MiB, patch 0366). And
  nothing in the game reads `eqlist.d`, what each player owns (`save_char`,
  `recept.c`).
  A list of murders that nobody has confirmed is not among them, although
  `spec_court.c` has the code for one: that file is not built (`OTHER_FILES` in
  the Makefile), and does not parse.
- **The Rust server does not write `eqlist.d`.** Nothing reads it, and the C++ server
  writes there only if somebody has made the folder: neither it nor `tw` does. Whoever
  is deleted goes from there, too, in both.
- **What goes from one player to another can be there twice, but never
  nowhere** (patch 0257). `post` writes the letter and then saves the sender
  without the item, `receive` saves the receiver with it and then deletes the
  letters, and `give` and `steal` save whoever got it first. Whoever kills the
  server in between has it on both sides. It is in two files as well if the
  second save fails, until the next one: the log says so (patches 0351 and
  0362). After a loss of power letters that were deleted can be back, since
  nothing flushes that folder then; the Rust server does. Only one file can change at a time, so one
  of the two has to come first. When whoever gets it cannot be saved, it is in
  the last save of whoever gave it, until that one changes. An item that is
  put on the floor because the receiver cannot carry it is lost if the server
  ends, as all that lies there. There is one way to nowhere: the disk refuses
  to flush the folder of a letter, and then the power goes before anything
  else has flushed it. The letter was there and may be gone, and its sender
  has been saved without the item. Before patch 0290 they got it back at once,
  and there were two for certain.
- **Any song can be played on any instrument** (`is_hold_instrument`,
  `magic.c`). Its list says "flute 1-10", "Harp 11-20" and so on up to 60, and
  what stood behind it meant to ask for a better instrument for a better song.
  It never did, so patch 0207 took it out. With such a rule a bard with the
  flute could play light and fly, and nothing else. Lullabye and friends would
  ask for the second of the list, and so would blur and silence, which ask as
  if they were lullabye. Inspire and terror would ask for the third, despair,
  slow and suggestion for the fourth, haste for the sixth, and unweave (level
  90) for one of the last four. That is a question of balance.
- **Text that does not fit into a connection is lost** (`write_to_descriptor`,
  `comm.c`): the server throws the rest of that text away and goes on
  as if it had been sent, also with a long one since patch 0211. Only GMCP
  messages wait for a client that is slow (patch 0063). In Rust all text waits
  (`game::client`), and the connection ends if it waits too long.
- **Whoever sneaks can walk in the sky** (`RawMove`, `act.move.c`). The sky
  above the Neverland (27 rooms from 13467 on) asks for a flag of the second
  set, "flight", in the first set, where the same bit is that of `sneak`.
  Nothing in the game gives "flight". The other way in is an item for the
  sky, and there is one kind, 9402. No exit leads there from the rest of the
  world, and from four places the sky is the only way out on foot: to mend
  the test alone would lock people in there.
- **By day a dark room shows its items but not who is there** (`look`), and
  camouflage lasts for the first step out of the wilds (`RawMove`).
- **The month of the Renegade never comes** (`periodic.c:162, 252, 320`):
  characters would heal faster in month 15, and a year has 12.
- **What perishes does not after a login.** A save keeps how many hours an item
  has left (`obj_flags.timer`), and `object_from_data` (`db.player.c:2601`)
  starts no timer for it. So a pile of scraps, and the "REIMB" armor that a god
  hands out with `reimb` and a fountain lends to whoever begs in a night of
  chaos, stay for ever once their owner has quit and come back. The same holds
  for them after a start of the server, in a letter that its reader fetches
  later, and in a corpse that comes back out of its copy after a crash. Corpses
  and heads are in no save. `players::hours` shows it on both servers. If a
  login started the timer again, players would lose things that they have now,
  so that is the owner's to decide.
- **Nobody counts what is begged in a night of chaos** (`SPECIAL(Fountain)`,
  `spec_rooms.c`): each `beg` lends up to 19 things more, also to somebody who
  has them all or can carry nothing. After 1,725 lines that is more than a save
  can count. The C++ server then writes a number below 0 (`putobjects`,
  `db.player.c`), and the next login gives them nothing. The Rust server refuses
  the save, and they stay until they have let go of enough. Known from reading
  the code only. To lend only what somebody does not have would change the game,
  so that is the owner's to decide.
- **Some monsters never do all that they could** (`engine.c`, `englogic.c`).
  A monster with spells and skills does the best thing of the first set in
  which anything is of use. For twenty that its tables name, such as `bless`,
  `armor`, `true sight` and `dodge`, nothing says when they are of use, so no
  monster ever uses them. And the illusionary shroud is always of use, also for
  whoever has one. So between fights the psionicists (`generic_psi`, 80 places)
  try to put it on in every turn, whether they have it or not, and never vanish
  or use `tolerance`, which come after it. The 26 of their 35 kinds that stay in
  their room put on the spell shield first, if they do not have it. To mend
  either would make these monsters stronger.
- **A giant weighs 255 pounds at most** (`db.player.c:1260`): the six races of
  giants are made with 1,500 to 2,200 pounds, and a save has one byte for the
  weight. What is left is the rest after 256, from 0 to 255: "you are 10' 10"
  tall, and you weigh 136 lbs". It is so from the first moment in the game,
  because a new character comes into it out of the save. So giants push others
  no better than anybody and are pushed as easily (`skills.c:635`), whom they
  bash or trip is not down for longer (`skills.c:3547`), their shield punch
  does not hit harder (`skills.c:4776`), and anybody can carry their corpse
  away. How much they can carry themselves does not depend on it. To mend it
  takes another format, which older servers cannot read. And the game would
  have to be balanced for it: with the weight that is meant, the shield punch
  of a giant of level 50 throws 25 dice of up to 2,000 sides.
- **Hands that a monk trained stay strong until the next login** when the monk
  gains a level in another class (`advance_level`, `db.player.c:2180`): it
  clears what the save has of them and not the dice in play. Two can meet
  this: a monk to whom a god gave a second class, and whoever changes from
  monk to another class. In the Rust server the dice in play are worked out
  from what the save has, so there it is over at once, on purpose.
- **`animate dead` and `possession` raise a corpse that belongs to the world**
  (`magic.c:3955, 4021`), as they never ask whose it is. Only read, not tried.
- **A `clone` that fails destroys what is inside as well** (`magic.c:710`). The
  spell also takes a corpse on the floor, for which it fails nineteen times in
  twenty. Then all that the dead player had is gone. Only read, not tried.
- **A copy of something that no file describes any more loses its number**
  (`clone_object`): the save of whoever has it says -1, and the first one's
  still says what it was. In Rust the copy keeps the number, so that both come
  back if the file has them again. Only read, not tried.
- **Poison from a shield is as strong as whoever is struck** (`fight.c:1947`),
  and not as whoever has the shield, whose level counts for all else that
  the shield does.
- **A weapon that snaps in a backstab counts its own bonus each time**
  (`fight.c:2929`). A backstab counts the bonus of strength and items once,
  and what the dice give as often as the thief is good. It takes the bonus
  off after the weapon is gone. Only a weapon without sides snaps.
- **Two oddities of looking far.** `scan` takes a letter with an accent for the
  end of the word (`argument_split_2`, `act.info.c:401`, which nothing else
  calls). And nobody sees into the room with the number 0 or out of it
  (`clearpath`, `act.obj1.c:807`).
- **Whoever has lost their opponent turns to the last attacker in the room**
  (`fight.c:4271`), and so do those who help others (`mobact.c`). The function,
  `FindAnAttacker`, weighs the classes of all attackers by how clever somebody
  is, as the two for aggressive monsters do. But it takes each of them before
  it has weighed them, so the weights do nothing. Without that line clever
  monsters would turn to those who cast spells, and fights would be harder.
- **Whoever misses with the last blow of the off hand gets more of them**
  (`fight.c:3489`). A miss is to cost the next blow, too. If there is none, the
  count goes below 0, and the off hand is asked after each blow for the rest of
  the turn. Mended, two weapons would be weaker for whoever has many blows.
- **The second best level is the third** (`GetSecMaxLev` and `GetThirdMaxLev`,
  `multiclass.c:239`). They ask for number 2 and 3 of a sorted list that
  begins at 0, so they give the third and the fourth. Only `do_flee` asks, for
  the experience that running away costs: somebody of two classes loses as much
  as if they had one, unless whom they flee from has three.
- **A `taunt` is told as a rescue** (`do_taunt`, `skills.c:346`), whether it goes
  well or badly: only what keeps somebody from it has words of its own.
- **Every monster hates whom it fights** (`DevelopHatred`, `utility.c`). It
  draws how patient it is, and an `if` that has only an `assert` behind it
  forgets what came of that. Mended, some would forgive.
- **Some code makes a monster or a thing without asking whether there is such a
  kind** and would end the server if a file lost it: a corpse (thing 21,
  `make_corpse`), scraps (30) and what else procedures and the weather make
  (things 3052 and 18510, monsters 529, 21124, 21138 and 21139). The shipped
  files have each of them. Only the hunter of 0304 was missing.
- **Nobody can count among what is worn.** `remove 2.ring` does not find the
  second ring (`get_object_in_equip_vis`, `handler.c`), and no other command
  that looks there does. And `remove all` says nothing to whoever does it: only
  the others in the room read of it (`do_remove`, `act.obj2.c`).
- **What comes into a zone that sleeps lies there until its next sweep**
  (`obj_to_room`, `handler.c`). Only a player who walks in wakes a zone, and a
  sweep takes everything in it. So it would take the corpse that a demon
  brings to the morgue, room 3032, if its zone were swept. The files of the
  zone do not allow that, so nobody loses anything in the shipped world.
- **Water on top of another drink makes slime, and nobody reads so**
  (`SPECIAL(Fountain)`, `spec_rooms.c`). Whoever fills a cup at a fountain that
  is not empty and has no water in it reads nothing, and so does whoever fills
  a full one. The Rust server does the same.
- **A newcomer can beg for ever if a god has set it so** (`SPECIAL(Fountain)`,
  `spec_rooms.c`). With `set fountlev` at 0 or 1 nobody learns enough by
  begging to be no newcomer any more, and gets the gold of `set fountgold` each
  time. As shipped it is level 3 and no gold. The Rust server does the same.
- **Whoever tastes food without any strength can do so for ever** (`do_taste`,
  `act.obj2.c`). A taste takes 1, and the food is gone when 0 is left. Some
  begins with 0 and goes below it. The Rust server does the same.
- **A web gives movement** (`spell_web`, `magic.c`). Its help says that it
  lowers the movement points of its victim as long as it lasts. But its effect
  adds the level of the spell to the most that they can have, and for a
  monster twice that (`move_limit`, `limits.c`). It takes as much only once,
  when it comes, and not from whoever has more than their old most. A web that
  holds somebody is a stronger spell, so it is for the owner to decide. The
  Rust server does the same.
- **A potion of blessing gives everybody nearly all** (`spell_blessing`,
  `magic.c`). By its comment a potion is to give less than the blessing of a
  paladin, whose strength comes from their level and how good they are. But
  with `MAX(rating - 35, 34)` whoever drinks it, evil or not, gets at least
  what 34 gives, up to sanctuary and a heal. `MIN` seems to be meant. That
  would make the potion weaker, so it is for the owner to decide. The Rust
  server does the same.
- **Whoever flees from a bash or a trip and dies on the way is thrown down
  too** (`bash`, `skills.c`). Those in the room read that somebody was thrown
  down who has gone already. Nothing else comes of it, and one hardly ever
  sees it. The Rust server says nothing of the dead.
- **`doorbash` asks for mana and takes none, and an open door costs more than a
  closed one** (`do_doorbash`, `skills.c`). Whoever has less than the 5 mana of
  the table may not try, but nothing takes them. Running through an open door
  costs 20 movement, though it asks for 10 and says nothing of more: the end of
  that way is written twice. A door that bursts costs 20 or 15, and one that
  holds 10. The Rust server does the same.
- **The better somebody can gouge, the less often it goes well** (`do_gouge`,
  `skills.c`). The two ways that it can end stand the wrong way round behind
  `SkillChance`, so whoever wins the contest has failed. What helps against it
  is given as the number 10, which is what helps against cold and energy. And
  sneaking counts for it only as an effect, which nobody has by sneaking.
  Mended, thieves of level 70 would blind nearly everybody, so it is for the
  owner to decide. The Rust server does the same.
- **When the blows of a fury are spent** (`do_fury`, `skills.c`) is a matter of
  balance, so it is for the owner to decide. The Rust server does the same.
- **Some whom somebody fails to pinch or stun do not strike back** (`do_pinch`
  and `do_stun`, `skills.c`). They are asked whether they are under the skill
  by `IS_AFFECTED`, which wants a flag and gets the number of the skill: 346
  or 154. So nobody strikes back who sees what is invisible, for instance. The
  Rust server does the same.
- **`explode` costs what `brainstorm` costs** (`do_explode`, `skills.c`): 50
  mana, though it asks for the 20 of its own. The Rust server does the same.
- **A phantasm costs hardly any mana to keep** (`do_phantasmal_killer`,
  `skills.c`). What an hour of it costs is worked out by its level, and it gets
  its level only after that. So its master pays for the ghost of level 1 that
  the file of the world has. The Rust server does the same.
- **`layhands` does not ask who is hurt as the rest of the game does**
  (`do_lay_on_hands`, `skills.c`). It leaves out the hit points that a player has
  by their age. Whoever has all of theirs is taken for hurt, so it costs the
  mana and heals nothing, and whoever misses just as many as their age gives
  them reads that nothing ails them. The Rust server does the same.
- **In an ambush whoever leads deals every blow** (`do_group_attack`,
  `skills.c`). Those who come along pay their mana and strike nobody. Whoever
  leads and has made ready as well counts twice, so the dice have three sides
  more than for the same people otherwise. If they die of the first blow, by a
  shield, the others still read that they rush out, and pay for it. The Rust
  server does the same. Both check each second whether someone who was
  ready is still in the room.
- **What leaves somebody against their will is still in their last save**
  (patch 0307): a weapon that is struck out of a hand, what falls out of a bag
  that breaks (`scrap.c`), and also what they throw. If somebody else takes it
  and is saved, and the server is killed or loses its power before the first
  one is saved again, both have it. A save at each of these would make
  everybody wait for the disk in the middle of a fight. Whoever wants to double
  something would need the server to end at the right moment.
- **What somebody takes from the floor is in no save until their next one**
  (`do_get`, `act.obj1.c`). This doubles nothing: what lies somewhere is in no
  save either. But the copy of the last corpse goes with the first thing that is
  taken out of it. If the server is then killed or loses its power, before the
  dead one is saved, all that was in the corpse is gone. When the server itself
  crashes it saves everybody into `panic.d`, and `tw` brings that back.
- **A mortal can put a cursed thing into a bag, and a god cannot** (`do_put`,
  `act.obj1.c`): the test for a god has lost its "not". Mended, mortals would
  lose a way to be rid of what sticks to them. The owner decides.
- **A bag never gets full** (`do_put`). It looks whether its own weight, with
  what is in the thing that comes into it, is less than what it holds. What is in
  the bag already does not count, and neither does what the thing itself weighs.
  Mended, everybody could carry less. The owner decides.
- **Some commands do not ask whom a god may touch** (`act.wizard.c`). `scatter
  NAME` sends players and other gods to any room, whatever their trust is, but
  `transfer` and `teleport` ask for it. `deny NAME` asks for levels: a god of
  little trust can shut out one of the highest if both have the same level. And
  `logall` and `allow` ask nothing. The owner decides. In the Rust server it is
  one word for each in the table of `game::gods::whom`.
- **The wraith who hunts for the ring of the hero gets up at its next turn**,
  also when it is stunned (`herohunter`, `spec_mobs.c`). So a stun holds it for
  7.5 seconds at most, and everybody else for as long as it lasts. The Rust
  server does the same. The owner decides whether it stays so.
- **`stat` says three things of somebody that the Rust server says in another way**
  (`do_stat`, `act.wizard.c`). "Action pointer" is a place in the memory of the
  C++ server, which tells nobody anything: in Rust the line ends with the race.
  "File version" is the version of the save that somebody was read from. In C++ it
  is 0 for a player who has never come back from a save, because only the reader
  of saves sets it. In Rust it is 33 for every player, the only version that it
  reads and writes. So it is no promise about the file: a god reads there how
  this server saves. For a monster both show 0. And while a player is in another
  shape, C++ shows the gold that they carry twice: there, and in their own body,
  which waits. In Rust that body has none, as nobody can take it from there.
