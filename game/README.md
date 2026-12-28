# The game server in Rust

The whole server is being ported to Rust, along the issues
[#1](https://github.com/dashed/twmud/issues/1) to #24, and this crate is where it goes.
Until it can do all that the C++ server does, `tw serve` runs that one, and nothing here
decides anything in a game that somebody plays.

## What is decided

**A whole server, not a mixture.** `tw serve --rules rust` has shown that a rule in Rust can
decide inside the C++ server. No other rule is put in there: each would cost a patch, a bridge
and counters that are thrown away at the end. The parts are built here instead, compared with the C++
server one by one, and joined to a server that is compared with it as a whole.

**The game decides, and the outside is handed in.** This crate opens no socket, reads no clock
and draws no random number of its own. It gets what the players typed, the time and a source of
random numbers, and gives back what each player reads and what is to be saved. The same input
gives the same game, which is what makes two servers comparable. Files are read and written by
the program around it, but the formats are here.

**One world has one owner.** The world owns every room, character and item. Everything else
holds a handle: a number that the world gives once and never again. A handle to what is gone
finds nothing, whatever has come since. Nobody can keep a reference, so what the C++ server
does with a pointer to a freed character cannot be written here.

**Each kind of number has its own type.** The number of a room, a monster or an item in the
world's files is not a handle, not a place in a table and not a number of another kind. A
number that refers to nothing is kept as it is: old saves and scripts have them.

**Text is bytes.** The world's files, the saves and the players send bytes that need not be
UTF-8.

**Nothing is left out in silence.** What cannot be read is an error that says where. What can be
read and is odd is kept, and reported to whoever asked for it.

**What the game does stays, and its faults go.** A part does what the C++ server does: the
order of commands, the balance, the wording, also where it is odd. A fault is something else:
what crashes, uses memory wrongly, loses or duplicates something, or contradicts the game's own
text, help or data. [Those are fixed](#faults), and each is written down.

## Which crate knows which

| Crate | What it is | It may use |
|---|---|---|
| `rules/` | rules that need only values, also for the C++ server; the tables that the world is kept in | nothing |
| `game/` | the world and all that happens in it | `rules` |
| `server/` | the server around `game`: files, sockets and a clock. `server --missing` lists what the C++ server does and this one not yet | `game`, `machine`, `rules` |
| `machine/` | what both programs need of the operating system: how a save takes the place of the last one, signals, `crypt` | `rules` |
| `runner/` | `tw`: starts, watches and repairs | `machine`, `rules` |
| `conformance/` | the tests, with readers of its own that `game` must agree with | all of them |

`game` knows nothing of `runner` or `conformance`, and has no unsafe code.

## The parts

| Part | What it does | Compared with |
|---|---|---|
| `calendar` | The date, the sun and the moon from the time alone; how old a character is. `calendar::hour`: what happens as an hour begins, one event after the other. `calendar::weather`: what becomes of the sky | `weather.c`, `reset_time`, `mud_time_passed` |
| `commands` | From what a player sends to a command: lines, aliases, what a word selects, whether the character may, and who gets the line first. No command gets a longer line than one can type, wherever it comes from. Whoever is behind a body lends it their rights for a line that they typed, and only the reader of a connection can say that they did. The handlers are not here yet: a `Scene` gets the command, with the number and the bytes that the C++ handler gets | `process_input`, `command_interpreter`, `special`, the `command` triggers in `mobprog2.c`, `cmd_list` |
| `effects` | What spells, potions, items and races do to a character while they last. Who gives each flag is known, and what took it away; numbers are the character's own, and what all of these add. What is seen (`World::flags_of`, `World::numbers_of`) is worked out from that, so nothing has to be taken away again and nothing can stay behind. That core is `rules::effects`, where proofs can reach it. The abilities as they count, cut to what the race can have, are `World::abilities_of`, by `rules::abilities`. The one thing that stays when an item goes is the strength that a monster gets for a weapon: `World::put` gives it. How long an effect lasts, by hours, by mana or by rounds, and what is read at its end; what an attack, a fog and dispel magic do; what a save, a death and 24 hours away leave. | the server's own functions, for each place, flag, race and spell, and after each step of generated histories; `spec/flags.spock` and `spec/effects.spock` |
| `wearing` | What somebody puts on, takes in hand and takes off. Who may use a thing, by class, level and alignment; to which place it goes, and what the hands and the strength allow. Two functions do it for every command and program: `put_on` and `take_off`. `notch` puts something on a bow. Kani proves of every thing and everybody that nothing goes where something is, that nobody holds anything beside a two-handed weapon, and that one class that may use a thing is enough | `wear`, `perform_wear`, `remove_equip` and the commands around them in `act.obj2.c` |
| `class`, `skills` | The classes and the levels of somebody; every spell and skill with its number, name, cost, position, targets and the least level of each class; how likely it is to go well, and what the use of a spell teaches; the one entrance to skills, `skills::using`, which asks, draws and takes the price. `skills::feats` says what a skill does. Some give somebody an effect or a flag, those of `skills::shifter` by a change of the own body; `skills::afar` throws and shoots, and what flies is where it was until it comes down. Thrust and those of `skills::attacks` hurt, hold or hinder somebody, and those of `skills::around` hurt all around; those of `skills::fighters` are for a fight in which others are, who fight somebody else by it (`fight::aims`); `skills::gattack` leads the group that has prepared an ambush. `skills::spirit` handles drain, laying on hands, the holy warcry and the phantasm. Melt and cocoon give another body: an entry in a table for each, with the steps of `spells::gives`, and one function that goes through all of them. What needs a corpse that lies there is a function of its own: `skills::shifting`, and `skills::carving` for samples, rations and hides. `skills::auras` handles the eight auras. `world::live::rites` keeps time for them. `skills::brewing` makes the potions of druids. `skills::probing` shows psionicists what they learn together about a monster. In `skills::mind`, a psionicist can hypnotize a monster and a bard can suggest a command to it | `spell_list`, `locate_spell`, `CanLearn`, `skill_chance`, `skill_learn`, `BestMagicClass`, `can_do`, `set_target`, `charge_mana`; `skills.c` |
| `find` | Whom and what a name means: `2.sword`, `all.bread`, `me`. Which one is the second depends on the order in which a place is gone through and on whom and what the finder sees, and both are decided here alone. What was typed is read once, into a `Wanted` or an `Asked`. `find::unseen` is for programs and shops, where nobody looks | `find.c`; `isname`, `get_number`, `getall` and `getabunch` in `util_str.c` |
| `sight` | Who sees whom, and who sees the room around them. `World::rank` says what counts for it of what a player has and a god sets | `CAN_SEE`, and when `look` and the map show a room |
| `spells` | `spells::casting`: from what somebody types behind `cast` or `sing` to what it has cost them, as one operation. Around it a `Scene` says who is there, and does what comes of it; what everybody reads goes through `telling`. `spells::target`: on whom or what it goes. `spells::saving`: who is saved from it. `spells::working`: what it does. `spells::breaths` chooses and pays for the breath of a dragon or a player. It uses the same storms and the same chances to flee as the rest of the game. For 28 of the 30 that only hurt, most of the 69 that give or cure something and seven of the eight that make a thing that is an entry in a table, in `spells::harm`, `spells::gives` and `spells::makes`: the second says step by step what happens and what ends it. `spells::blows` has turning the undead and the gust of wind, `spells::ends` what tears down the magic of others, `spells::things` what a spell does to a thing, `spells::locate` who finds one, and `spells::identify` all that can be known of it. `spells::heals` heals, refreshes, and takes life and wounds from one for another. `spells::moves` takes somebody elsewhere, by the same way as whoever walks into a room, `spells::skies` changes the weather, and `doors` opens a lock. `spells::moods` frightens, calms and charms. `spells::company` calls somebody who was not there: the dead, elementals, monsters, golems and mounts. `spells::copies` makes another thing like one. `spells::together` has the two for which several come together in a room, and `world::live::rites` how long that goes on and which rooms are forests by it. `spells::forms` gives the caster another shape, and `spells::returns` life to somebody dead, also to a player who is away: then it is in their save. All 153 are here. A spell writes nothing itself: a `Magic` says who is hurt and who turns on whom, and the `World` holds what is left on somebody. `spells::caster` answers what casting asks about somebody in the `World`, `spells::due` does all that happens when the time of an effect is over: the throw against a charm or a stun, what is read, and that somebody who comes round fights on, `spells::items` lets the magic out of potions, scrolls, wands and staves, and `spells::within` out of weapons that strike and food | `do_cast`, `do_sing`, `spell_target`, `say_spell`, `ImpSaveSpell`; `do_spell` and `magic.c`; `do_quaff`, `do_recite` and `do_use` |
| `learning` | Somebody gains experience by a kill or by healing, or loses some, and reads about it, with the titles that they could have now. Their file has to be written after each of these: that is a step of the `Scene`, so nobody can forget it. Whoever has a part in a kill or loses something waits two rounds for it, a monster too. How much it is belongs to `rules::experience` | `gain_exp`, `gain_exp_heal` |
| `masters` | Guild masters raise whoever has learned enough, and teach the skills of their class: `gain` and `practice`. Elsewhere `practice` shows what somebody knows of a class. What a level costs belongs to `rules::progress`, what a new one brings to `World`, and whom a master teaches how much to `skills::lesson`, of which each lesson takes one practice | `GuildMaster`, `GainLevel`, `PracSpell` and `ShowPracs` in `spec_mobs.c`, `do_practice` in `act.other.c` |
| `random` | What a source of random numbers has to do, and which of the two that the game has each draw comes from. `random::generators`: both of them, which give the same numbers as the C++ server from the same seed | `number`, `dice`, `number_range` and `percent`, `random` of the C library, `xrand.c` |
| `pulse` | What is done four times in a second and in which order, one thing after the other. `pulse::timers`: what waits for its pulse or for a time, such as an effect that counts down; the rules for it are in [`rules::timers`](../rules/src/timers.rs). Nobody asks for a timer: the world notes what begins (`world::live::begun`), and `Heart::next` takes it from there. They are in one table: 10,000 of them cost 0.4 ms in each pulse, and 50,000 cost 27 ms. In an hour of the C++ server, with two idle players in the whole world, at most some 300 wait (`few_timers_wait_in_the_whole_world`) | `game_loop`, `events.c` |
| `leaving` | The one way out of the world, for a monster, a player and the dead: they part from whom they follow and who follows them, nobody listens to them any more, they are gone, and whoever fought them stops | `extract_char` |
| `presence`, `prompt` | A player comes from the menu into the game, begins there, is saved, quits, loses the link and is back: what it costs, who reads what, and in which order it happens. What a new level brings is `class::rise`. With `presence::temple` they choose where they begin after a death. `prompt` is what stands where they type | `enter_game`, `ChargeRent`, `do_temple`, `do_start`, `advance_level`, `do_save`, `do_quit`, `close_socket`; `player_prompt` |
| `client` | What is kept for the connection of a player: lines that wait for their turn, and text that is not sent or not taken yet. Who has a turn, and when a client that does not read is given up | `gmcp_busy`, `gmcp_update`, the turns in `game_loop` |
| `session` | What each connection is in the middle of, from the greeting to the game and back: names, passwords, new characters, the menu, the line editor and texts of many pages. It is the only place that knows who controls which body, and `Addresses` in it who comes from the same address. An `Outside` answers what only the saves and the world know, until those are here. A first read gives the connection temporary effect timers. Entry reads the save afresh, and a menu after quitting has none | `nanny`, `enter_game` and `close_socket`, `char_create.c`, `modify.c`, `editor.c`, `trackchar.c` |
| `telling` | All that a player reads goes through here: a line for one, for a room or for all, and what somebody does, in which each reads only the names of those whom they see. Codes such as `$n` are read in what our own source says, and what somebody typed is kept apart from it, so that it never means anybody | `act`, `format_string` and the functions `send_to_...` in `comm.c` |
| `asking` | What everybody may ask of the world and its rules, and gets the same answer to: `time`, `weather`, `terrain`, `levels`, `commands`, `wizhelp`, `allspells` and `allskills`. `class` has the titles | `act.info.c`, `do_commands` in `act.other.c`, `title.c` |
| `shops`, `bank` | `shops`: what a keeper sells, buys, lists and says, and what something costs. A thing changes hands when it is paid. `bank`: how much it holds for somebody, and who may take how much out. Every coin goes by `World::pay` | `shop.c`, `SPECIAL(bank)` in `spec_rooms.c` |
| `giving` | `give`, things and coins: who may have what, and what everybody reads. What then goes from hand to hand is in `player::saving::handing`, as with a letter that comes at once: whoever has got something is saved before the next one gets anything, or at the end, and whoever gave it after them | `do_give` in `act.obj1.c`, `save_what_was_given` |
| `carrying` | What somebody picks up and lets go: `get`, `drop`, `put`, `junk` and `donate`, what a killer takes out of the corpse, and that nobody takes from the chests for donations by the handful. Which things are meant is `find::Each`, where each is belongs to `World`, and gold in a pile is moved by `gather` and `new_pile` alone | `act.obj1.c`, `do_junk` in `act.other.c`, `SPECIAL(Donation)` in `spec_rooms.c` |
| `storeroom` | What a god puts down, takes out and lists in room 363. The shipped game keeps it on the floor until the server restarts | `SPECIAL(storeroom)` in `spec_rooms.c` |
| `pawnshop`, `morgue`, `dump` | The rooms that deal with whoever types something there: the pawnshop gives a little for anything, the morgue sells a player the corpse that they left, for what `rent` says of it, and in the dump all that lies there vanishes, with thanks to whoever dropped it | `SPECIAL(pawnshop)`, `SPECIAL(morgue_shops)` and `SPECIAL(dump)` in `spec_rooms.c` |
| `behind`, `pets` | `behind`: the rooms that sell what waits in the room behind them, the morgue and the pet shops. `pets`: two shops where somebody buys a monster that obeys for good. It is a new one of the kind that waits in the room behind the shop, as wild as others of its kind, and its end teaches nobody anything. Whoever plays is not for sale | `SPECIAL(pet_shops)` in `spec_rooms.c` |
| `auction` | One item is for sale at a time. Each bidder pays at once. The `World` holds the item and the gold, including anything still owed when the sale ends (`world::live::sale`) | `do_auction`, `auction_update` and `leave_auction` in `act.obj1.c` |
| `votes` | Gods nominate candidates for a hero point. Everyone gets one vote. Chance decides ties (`world::live::election`) | `do_nominate`, `do_vote` and `vote_update` in `act.obj1.c` |
| `berry` | A berry that takes whoever eats it to the astral plane. It is enough that one lies there | `astral_berry` in `spec_astral.c` |
| `lamp` | A lamp with a genie, and figurines of a horse or a dragon. Whoever wears one and rubs it is served for good by the monster that comes out, as often as the lamp has it in it. It goes back when they take the lamp off | `genie_lamp` in `spec_obj.c` |
| `prayers` | What Odin keeps for somebody: whoever prays at his altar gets one more of each thing in the room behind it that has their name, and pays what it is worth, or all that they have | `pray_for_items` in `spec_rooms.c` |
| `drinks`, `drinking` | `drinks`: what there is to drink, what it does to somebody, the words of a container that has it, and `pour`, which makes and spills nothing. `drinking`: `eat`, `drink`, `pour`, `sip` and `taste`, and the fountains. What a container weighs follows from what is in it: `world::live::Weight` | `act.obj2.c`, `SPECIAL(Fountain)` in `spec_rooms.c`, `drinks`, `drinknames` and `drink_aff` in `constants.c` |
| `rent`, `inn` | `rent`: what a day in an inn costs somebody, for whoever sleeps there, for each save, and for a corpse. `inn`: `rent`, `offer` and `checkin`. Who leaves has paid by a `Lodged`, and `player::saving` alone writes their save, or gives all back when it cannot. What a save does not keep is in `world::live::kept` | `OfferChar`, `drop_unrented` and `SPECIAL(receptionist)` in `recept.c` |
| `lent` | What the gods lend to whoever begs at a fountain in a night of chaos, and to whom a god lends it with `reimb`: one list, one length, and the one timer of `decay` | `give_reimb_items` in `act.wizard.c`, with `telling` |
| `reading` | What everybody reads in the same words: the news, the policy, the credits, `info`, the messages of the day, the story, the help and what it says about zones. `world::template::Writings` reads their files | `do_help` to `do_twstory` and `do_zones` in `act.info.c`, `db.zonehelp.c`, `build_help_index` in `modify.c`, `file_to_string` in `util_str.c` |
| `aliases` | Somebody gives a word a line of their own, or takes it back. `Aliases` in the world alone knows which line a word means, for this and for `commands::interpret` | `do_alias`, `do_unalias` |
| `notes` | What players and gods write down for whoever looks after the game, and how a god reads it: one function for bugs, ideas, typos and reports. A line shows its bytes only to whoever says how much is in the file, so none gets longer than it may | `do_bug`, `do_idea`, `do_typo`, `do_wizrep`, `do_viewfile` |
| `oneself` | What somebody asks about themselves: `score`, `gold`, `affects`, `attribute`, `points`, and `name` and `title`, with which they choose what others read. | `do_score`, `do_gold`, `do_affect`, `do_attribute`, `do_name` and `do_points` in `act.info.c`, `do_title` |
| `settings` | One table of thirteen switches, including `brief`, `color` and `more`. `mask` and `flags` also report choices. With `wimpy`, the choice to flee goes with the player and the threshold stays with the body. | `do_plrtog`, `do_color`, `do_mask`, `do_flags`, `do_more`, `do_wimp` |
| `looking` | What somebody sees when they look: around, to a side and into the room there, at somebody or something, into it; what they carry and wear. `look_from_afar` is for all who see another room, and cannot change the world. `whereabouts` is `where`; `scan` and `far_look` look for people through open doors, as far as `find::far` goes. An `Eyes` says what the world does not know: the time, and where a trail leads | `do_look` and what it calls in `act.info.c` |
| `who` | Who plays: `who`, and `whozone` for those in the same zone. The letters that choose are read into one value first, and that decides who is listed and what is shown of each | `do_who`, `who_list_add` and `who_list_print` in `act.info.c` |
| `guilds` | Which guilds there are, who is in them and what they may do there: `guild`, the bank of the guilds, and their two files, which are always written as a whole. The gold of a guild is in the same ledger as all other gold. The server has them switched off (`HAS_GUILDS`), as the C++ server has: then every guild is closed | `guilds.c` |
| `clans` | The altar in the keeps of the clans, the shop there that gives a thing other words, the one with copies of what somebody has donated to the clan, and the forger, who makes one weapon of two | `spec_rooms.c` |
| `socials` | `smile` and all that means nothing to the game, `pose` and `insult`: who reads which of the texts in the files | `act.social.c` |
| `following`, `tells` | `following`: somebody goes with somebody else, is charmed by them, leaves them, takes them into a group, and splits gold with it; and an order, which goes through `commands::interpret` as if it had been typed. Whom somebody obeys, and who is in a group with whom, `World` answers for everybody who asks: `obeys` and `group_of`. `tells`: something for one alone, or for the group | `add_follower`, `stop_follower`, `die_follower`, `do_follow`, `do_group`, `do_split`, `do_order`, `tell_one`, and `spec/followers.spock` |
| `channels`, `speech` | What is said on a channel, and to those around somebody. Who hears it is one question, `who_hears`, for all who speak, for auctions and for votes; which channels somebody has blocked is a word of their save with a bit for each, `Blocked`. `speech`: `say`, `rpsay`, `whisper`, `ask`, `report` and `write` on paper | `channels.c`, `do_say`, `do_whisper`, `do_ask`, `do_write`, `talk_auction`, `talk_vote`, and the channel proofs in `game/src/channels/hearing.rs` |
| `channels::log` | What the server says of itself: an `Entry` says what it is about and whom it is for, and `logs` brings it to the file, to the gods who want to read of it, or to both. `all_gods_read` and `the_file_has` are for the usual cases, and nobody else can write a `LogLine`. `setlog` is a switch for each subject | `log_msg`, `slog`, `nolog`, `WriteToImmort`, `do_setlog` |
| `tag` | The game of tag: who has to tag somebody (`is_it`), and `tag` | `do_tag` |
| `gateways` | Things and pools that lead to another room, for whoever types `look`, `examine` or `enter` and their name: two portals, a mirror, a pool of stones, and the fifteen pools of the astral plane, each of which draws one of its five exits every time | `portal`, `mirror` and `stones` in spec_obj.c, `astral_pool` in spec_astral.c |
| `hero_ring` | The emperor hands a ring to whoever bows and is the first in the list of heroes, and holds none yet. Whoever holds it up gets all their strength back for ten million of experience. It vanishes when it is picked up or given away, but for gods | `mob_hero_ring` in spec_mobs.c and `obj_hero_ring` in spec_obj.c, as patch 0369 has it |
| `monsters::wraiths` | The wraith goes after the first ring of the hero that the hero does not have, wherever it is, but not where only gods are. It asks a player twice and a monster once, then takes the ring, and destroys it. What it seeks is in `World::search_of` | `herohunter` in spec_mobs.c, as patch 0380 has it |
| `boards` | Boards on which people leave messages: `look`, `read`, `write` and `remove` in front of one, and the file of each kind of board. A text that somebody writes is no message yet: it is with their connection in `session`, which has one way out of a text for all the ways in which one ends, so a board is written on exactly as long as somebody writes. Any file can be read; what is whole before the first damage is kept | `board.c` and `end_text`, with the same commands and files and byte for byte; and `spec/boards.spock` |
| `notices` | What gods write for everybody, `fedit` and `fsave`: the news and the messages of the day. A text is with the connection of its writer until it ends, as one for a board is. Then it is `Ready`, which always has a text and its file, and it waits there until that file is written, whole. `world::template::Writings` has what everybody reads | `do_fedit` and `do_fsave` in `act.wizard.c`, in a story that both running servers play |
| `gods::whom` | Whom a god may touch. Each command of gods has one line in a table for it, by the trust of the players and not of the bodies they are in, and what it does to somebody asks for the `Right` that comes of that | proved for any two gods: nobody touches whoever is above them; and with `stories` |
| `session::decide` | With `-l` mortals must wait on weekdays from nine until six in the evening, in the local time of the server. They read the original notice and the time. The notice still says eight | `TimeCheck`, the login histories and Kani |
| `session::names` | A god can switch on host name lookup for new connections with `slownames`. A worker asks once. A missing reply or one that takes more than eight pulses leaves the numeric address in place for that connection | `comm.c`, `do_slownames`, `stories` and Kani |
| `session::Sessions::find` | A god looks up and edits groups of players who came from the same address | `trackchar.c`, the session histories and the gods story |
| `gods::places` | `goto`, `home`, `at`, `transfer`, `teleport` and `scatter` | with `stories`, on the real servers |
| `gods::admission`, `bans` | `auth`, `wizlock`, `ban`, `unban`, `deny`, `freeze`, `logall` and `allow` | with `stories`, on the real servers |
| `gods::last_on` | `laston` shows when somebody was last in the game and protects a higher god's privacy. It shares the character lookup in a save with `page` | `stories` and the proof of who can read an address |
| `gods::messages` | `page`: what players leave for the gods to read. The list shows and gives a message only to a `God` whom it is for, or back to whoever has left it, so nobody else can take one away | with `stories`, on the real servers |
| `gods::judging` | `judge`, `noshout` and `nohassle` | with `stories`, on the real servers |
| `gods::meteor` | `meteor`: a player goes out of the game for good, whichever body they are in. Their files go first, and without that they stay: whoever leaves the world without a save has to show `player::away::Deleted` | with `stories`, on the real servers, where nobody has these names afterwards |
| `gods::seen` | `poofin`, `poofout`, `stealth`, `invisible` and `vis` | with `stories`, on the real servers |
| `gods::snoop`, `world::live::listeners` | `snoop`: who reads what somebody else reads and types | [`spec/snoop.spock`](../spec/snoop.spock) for any number, `suite::listeners` for each step of four, and `stories` on the real servers |
| `gods::through` | `force` and `switch` | with `stories`, on the real servers |
| `gods::shutdown` | `shutdown`, at once or in so many minutes. What is to come waits in the `Heart` and nowhere else | that the waits add up to the time that the god gave, for every number of minutes (Kani); the whole countdown with `stories`, on the real servers |
| `gods::favors` | What a god does for players: `advance`, `exp`, `restore`, `reimb`, `absolve`, `reincarnate`, and `reroll`, which does nothing | with `stories`, on the real servers; the steps are in `rules::progress` and `rules::effects::numbers`, with their proofs |
| `gods::setting`, `world::live::character::set` | `@set`: what a god sets by hand is what the game reckons with from then on. Nobody else sets any of it to a number that somebody typed: elsewhere it changes by what is done | that a set number is the one that is seen, and that a race takes only what it gave (Kani); each field with `stories`, on the real servers, and its bounds in `suite::gods` |
| `gods::powers`, `gods::system` | `wizset` and `wizcomm`: what a god is and which commands they have. Only a player in their own body can be a god; `system`: what a god says to all who play | with `stories`, on the real servers |
| `mail` | Things that people send each other: `post`, `receive` and `check`, and the file with the letters of each player. Whenever the server ends, a thing is in the save of one of them or in a letter: letters go with a `Done`, which only the save that has all that was in them makes, and what goes from hand to hand goes by `player::saving::handing`, which saves both in the one order in which nothing is lost | `mail.c` and `save_what_was_given`, with the same commands and files and byte for byte; and `spec/letters.spock` |
| `gods::listings` | `mpstat`, `opstat` and `rpstat`: the programs of a kind of monster or item, or of a room, as they are written | each kind and each room of the shipped files, by number and by name, in `program_list`; and with `stories` |
| `looking::read` | `read` lists the writing in a spell book or looks at the named thing | `stories` and the proof that every page appears in order |
| `looking::player` | What `player` shows of another person and their belongings, by rank | `telling::stat`, `stories` and the proof of which parts are allowed |
| `asking::world` | The time, population and accounts that `world` gives a player or a god | `stories` and the proof of who can read each part |
| `gods::show` | What `show` tells a god about zones, rooms and the lists of monsters and items | `zones::resets` and `stories` |
| `gods::stat` | `stat`: all that there is to know of a room, of somebody or of something. It only reads the game | with `telling::stat`, and with `stories` |
| `gods::strings`, `session::Surface` | `string` edits a character or an item. Every line goes to the same field in the world. Giving a player a new name is not ported yet | Kani for the choice of fields and `stories` with several people writing at once |
| `gods::loading` | `load` and `duplicate`: a god brings a monster or an item into the world, by number or by name, or more like a monster that is there. With `load object random` they can pick a property by number or by name. `load player` brings somebody from their save, without a link. `load file` reads pages, help, actions, poses, messages and programs anew | with `stories`, also as the program of a quest does it |
| `gods::tinkering` | `make`, `fiddle` and `inscribe`: a god makes a thing out of words, changes the numbers of one and writes a spell into a book | with `stories`: each number of a sword, a cup, a pile, a book, a bag and a torch |
| `gods::purging` | `purge` and `chomp`: a god takes away somebody, something, all that is in a room, or rooms. Whoever plays is saved in their own body first | with `stories`, also in other bodies and without a link |
| `gods::gaps` | `qfunc`: which numbers no room, item or monster has | with `stories` |
| `world::template` | Reads the files of the world: rooms, zones with their commands, kinds of monsters and items, shops, and programs as text. It gets bytes and names, and gives the whole world or an error with a file and a line | what the C++ server has in its memory after it read the same files |
| `program` | The two languages in which builders have programmed monsters, items, rooms and zones: functions with variables in the newer one, lists of commands of monsters in the older. Reads both into trees, works out the constants, says with file and line what is wrong, and runs them when what they wait for happens. They ask and change the game through a `World`: [what they change](#what-a-program-changes). One count ends programs that never end | `mobprog2.c` and `mobprog.c`: each call, change, random number and line in the log, one after the other; and the constants in the server's memory |
| `moment` | Who is in the game at this moment, as a value that the compiler lets nobody use any more behind something that can make somebody leave. For whatever does one thing after the other, as `program` does | nothing: the wrong code does not compile |
| `world::live` | Owns the rooms, characters and items that are in the game, and gives out their handles. Who fights and who charges whom is there too, once for both sides | `spec/handles.spock`, proved for any number of places and handles; and the lists and counts of the C++ server, while everything comes and goes |
| `world::live`, places | Who and what is where: characters in rooms, their leaders and mounts, and items on floors, carried, worn and in each other. `World` has it once for both directions, in a file of its own, and works out weights and light from it. Whether somebody can lift one more thing is right for every weight and every strength, with Kani. Magic light and darkness that meet there end each other, and whoever moved somebody is given what faded, for `telling`. Who takes a character away is told what they leave behind | `spec/places.spock` and `spec/company.spock`, proved for any number of characters and items; and `db.relate.c`, `extract_obj`, `extract_char`, the lists of followers and `do_mount` of the C++ server, list by list |
| `world::live`, bodies | Who is in whose body: a player in the shape of a monster, or a god in a monster that they have borrowed. Everybody asks who somebody is and which body acts, and a save, a death and a way out of the game take what is theirs along | `spec/bodies.spock`, proved for any number of bodies; and the whole C++ server, which spock drives through the same steps |
| `world::live`, what is set | What is set for a body: the flags, the blocked channels, and who sees it. The flags of a player go along into another shape, and the other two belong to each body. A monster has its own, and all else that only a player has, such as trust, a title or a guild, is asked of the world as well, so no part of the game can have another answer | with `sight`, `telling`, `channels` and `looking`, for people in every shape |
| `shapes` | What a new shape is like, and what everybody reads when somebody goes into another body or back: `polymorph self`, `tree`, `melt`, `cocoon`, `shift` and `return`. Nobody takes a shape without the `Store` where the own body waits, and its zone wakes for that. `shapes::still`: what somebody can do in a pool and in a cocoon, and how that one heals | `spell_poly_self`, `do_melt`, `do_cocoon`, `do_shift` and `do_return`, for generated people in every shape; `liquid_proc` and `cocoon_proc` with `stories` |
| `movement` | How somebody walks through an exit: doors, movement points, what a room asks for, followers, mounts, and what everybody reads. `enter` and `leave` choose the exit themselves, and `run` goes on until the way ends or they are tired. Fights, spells, traps and programs are not here yet: a `Scene` is asked or told, in the server's order | `act.move.c`, as far as `do_move` and `do_run` reach. `enter` and `leave` in a story that both servers play |
| `riding` | Getting on a mount and off it, staying on it when it is struck or goes its own way, and falling off. A fight and a walk ask `stays_on` and call `falls_off`, and no other function lets a rider fall | `do_mount` and `Dismount` in `act.other.c`, `MountEgoCheck`, `RideCheck` and `FallOffMount` in `utility.c` |
| `posture` | `stand`, `sit`, `rest`, `sleep` and `wake`: one table says from which position which command leads where, and what is read. Whoever gets up and has a mount is back in the saddle | `do_stand` to `do_wake` in `act.move.c`. A story that both servers play has every row of the table |
| `doors` | `open`, `close`, `lock`, `unlock` and `pick` work on doors and containers. A door also changes on the other side when a matching exit leads back. `skills::feats` handles the roll and cost of picking a lock. `skills::doorbash` handles running against a door. | `do_open` and related commands in `act.move.c`, `do_pick`, `raw_unlock_door` and `raw_open_door` in `skills.c` |
| `map` | What the map of a player's client may show of a room and its exits, and which rooms are mazes | `Room.Info` in `gmcp.c` |
| `gods::raising` | `questup`, and `mpquestup` in a program: a monster gets a level from 1 to 250 and what goes with it. The world does that at once (`World::gets_level`), and `making::GivenLevel` has no 0 | with `stories` |
| `world::making` | Makes a monster or an item from its template, with the random numbers that the C++ server draws for it, and says what a level makes of a monster. `making::property`: what one item in 25 gets on top, such as "of Frost" | copies that the C++ server makes with the same random numbers, one of each kind raised to a level, each property by itself, and what a monster is worth by `equal::worth`: all that counts for every monster below level 10, and the factor of each level |
| `save` | What was read of the file that a player's character is saved in, with a note for whatever is not exact, and what may go into it: only a `Writable`, and that is what was read exactly, whose losses somebody accepted, or who comes from the world. The format is in a crate of its own, [`savefile`](../savefile/src/lib.rs): bytes to a `Save` and back. The loop of the game must not wait for the disk: a kill saves everybody in a group, which can be 20 to 200 saves in a pulse of 250 ms, and one flush can take longer than that. So it will keep a list of who is due, with one save for several gains, and a thread writes them ([ASSURANCE.md](../ASSURANCE.md), A2) | the functions `get...` and `put...` in `db.player.c` |
| `player` | From a save into the world and back: which rules cut a value at a login, where each item goes and in which order. The character in the world keeps their own numbers, so a save has nothing to take off. `player::away`: what is in the save of somebody who is not there counts for the zones. The world keeps what each file has, and only writing or deleting one, which happens there and nowhere else, changes that. `player::as_if_here` says what somebody who is away would be like now, by the same way as a login. `leaving::leaves` takes the `Installed` of their save, also for the dead, so nobody is out of the game whose save is not in its file for certain; if it is not, whoever asked has an `InFile`, which says what is there | `LoadChar`, `read_player`, `reset_char`, `getobject`, `SaveChar`, `write_player`, `extract_char`; `spec/logins.spock`; `spec/counts.spock` |
| `newcomers` | New monsters and items for whoever wants one, with all that they need: `make_mobile` and `make_object`. A keeper comes with the gold and the things of the shop. Whoever asks is a `Making`, whose `Parts` are the world, luck and the pulse of the one `Heart`, for the zones as well | with `zones`, and one of each kind of the shipped world |
| `sounds` | What monsters and items are heard doing by themselves, and who hears it: `mob_sound_proc`, `obj_sound_timer` and `MakeNoise` | with `zones` |
| `zones` | When a zone gets its monsters and items back and when it is swept, and what a reset does, one command after the other. It asks for its timers itself, and only it can make one, so no zone is forgotten and none comes twice; and it keeps what has begun until it is over, so nobody leaves a zone half reset | `spec/zones.spock`, proved for any number of zones and players; and `db.world.c` of the C++ server, on every shipped zone and on generated ones |
| `idle` | Who is away from their keyboard: `afk`, and whoever types nothing for hours goes to the void, learns there and comes back: `check_idling` | with `stories`, on the real servers |
| `recovery` | What every hour does to everybody: hit points, mana and movement come back, and players get hungry, thirsty and sober while their lights burn down. `recovery::amounts` is only arithmetic. How drunk, full and quenched somebody is changes in `World::gain_condition` alone | `give_regens` with `limits.c`, for generated groups of players and monsters, number by number |
| `following` | What everybody reads when somebody no longer goes with somebody else | `stop_follower`, with `recovery` |
| `fight` | A whole round, and each blow in it from its first draw to its last: by hand, with the other hand, in the back, or thrown. `round` gives everybody their turn, and lets those arrive who charge; `fight::whom` says to whom somebody turns who has lost their opponent. `fight::afar` is for whatever comes from another room: whether it hits, and that a monster charges for it. `strike` is the blow, `damage` and `shot` are for whatever else hurts somebody, and each says whether the one who was struck still lives. `fight::damage` has the order in which protection, resistance, skins and tiredness count, `fight::shields` the shields of fire and the like, `fight::words` what everybody reads. To ask how hard somebody strikes takes the `World` as it is, so it cannot break a weapon; only the blow itself can. `consider` asks it for somebody who thinks about a fight. A `Scene` does what belongs to other parts: fleeing, falling off, wear of items, spells in a weapon, programs in a turn, and what comes of a death | `perform_violence`, `hit`, `MissileHit`, `damage`, `MissileDamage`, `FindAHatee` and `FindAnAttacker` in `fight.c`, with `blows::whole` and `blows::round`; `do_consider` |
| `attacking` | What somebody types to begin a fight and to get out of it: `hit`, `kill`, `assist`, `flee` and `retreat`. Whether a way is open, `retreat` asks the walk itself (`movement::is_let_through`) | with `stories`; `retreat` in generated lands with `movement`, and what a flight costs by `equal::flee` |
| `scraps` | What breaks of the things that somebody has, by a blow or by fire, lightning and acid, and the scraps that are left. The rules know no world, and one function lets what somebody has suffer | `scrap.c`: `DamageStuff` and `MakeScrap`, with `spells` |
| `plants` | What grows wild twice a day, and in which rooms: `GrowPlants` | with `stories`, on the real servers |
| `decay` | What is gone after some hours: corpses and parts of them, scraps, and what the gods gave back. Each has one timer, which only this module makes. How many hours an item has left is one number, which its save has too, and only `world::live::perishing` writes it: something that perishes cannot begin to do so again. Making a corpse and scraps is for whoever has fights and items | `corpse_timer`, `pc_corpse_timer`, `scraps_timer`, `reimb_timer` and `ObjFromCorpse`, with `recovery` |
| `last_corpse` | The copy of the last corpse of a player, in case the server is killed, and how it lies there again after a start. The copy goes as soon as anything of it is somewhere else: the world notes that where each thing changes its place, and nobody can open a file for a save or a letter without an `Apart`, for which a stale copy goes first. If the disk does not let go of it, each of them tries again | `spec/last_corpse.spock`, proved for any number of corpses; `savecorpse`, `corpse_has_changed` and `loadcorpse`, with `combat` |
| `lightning` | Whom lightning strikes in a thunderstorm, and what everybody reads of it. Whoever has the dead gets the death: `dies` | `beware_lightning`, with `recovery` |
| `feelings`, `world::live` | Whom a monster hates and of whom it is afraid, in person or by what they are like. Whoever leaves the game or is forgiven goes through one place, whether the monster can act on it at that moment or not. A player who left stays remembered by name. `feelings` has what a god reads of it | `Opinion.c` and `extract_char`, with stories that are made up and with `spec/grudges.spock` |
| `hunt`, `doors`, `world::live` | How a monster hunts somebody: it finds a trail once, follows it one room a turn, opens the doors on it, and strikes whom it hates when it has them. The trail and the turns that are left are the world's, and each turn takes one, so every hunt ends, unless a program has its monster look for the trail again: that gives new patience (`mptrack`, `mpotrack`). Whoever leaves the world is hunted no more | `track.c`, `SetHunting`, `MobHunt`, `track`, `do_mptrackgo`, `go_direction`, `open_door` and `IsHumanoid`, with stories that are made up and with `spec/hunt.spock` |
| `monsters`, `monsters::prey` | An idle monster tries its procedure before its programs, help for a friend, hunting, movement and attacks. Each step reports whether the monster is still there. | `check_mobile_activity`, `mobile_activity`, `FindVictim` and `FindMetaVictim`, with stories that are made up and with `spec/monsters.spock` |
| `monsters::guard` | A monster is ordered to strike whomever its leader fights | `do_guard` |
| `monsters::abilities` | The first set with a useful choice wins. The monster stands up if needed, spending that turn. Otherwise it chooses the best in the set. A spell costs its listed mana on success and half on failed concentration. A skill takes its own cost. Each choice in these sets and the city guard’s rescue must have an action at compile time. | `engine.c`, `englogic.c`, `enginit.c` and `engprecall.c`, with monsters and enemies that are made up and with `spec/abilities.spock` |
| `monsters::procedures` | Each of the 105 listed procedures determines how a monster starts and what it does on its turn. The compiler checks that each one has a turn. A shop assigns the keeper procedure in place of any listed one. When the server starts with `-s`, it leaves shops closed and skips all compiled assignments. Scripts still run. The tables, `monsters::habits` and `monsters::guards` handle the shared behavior. | `mob_specials` in `spec_assign.c`, and the procedures as `make_mobile` calls them, for each kind of the shipped world |
| `peace` | Whether a room is one in which nobody begins a fight | `check_peaceful`, with `hunt` and `lightning` |
| `world::live::duels` | Whether somebody may attack somebody else, and if not, why. Fights, spells and monsters all ask this one function, and nobody else decides by what the gods have set for all players | `can_pkill`, with people who are made up |
| `pkill` | What somebody types about it: whether others may attack them, which players a god lets fight, and which items nobody may loot | `do_pkill` |
| `world::live::guilds` | Which guilds there are, and in which of them somebody is. The older number of a guild that a save has as well, which only boards and `stat` show, is no `Guild` | `inguild`, for saves with every pair of the two numbers |

## What a program changes

Each thing has one owner, who keeps to its rules. In C++ some programs go around them; none of
these does harm, as far as we could see. Here a program can only ask the owner.

| In a program | Owner | In the C++ server | Here |
|---|---|---|---|
| `SetFlags` of `NPC`: is a monster, in a shape, hates, is afraid, began a fight | shape, feelings, the fight | left as they are since 0237, and the log says so | the same |
| `SetFlags` of `Aff`: charmed, in a group | who follows whom | the same | the same |
| `SetFlags` of `HP`, `MANA`, `Exp` | life, energy, experience | from 1 or 0 to the most, and experience only down, since 0219 and 0237 | the same: `give_hit_points`, `put_mana`, `lose_experience` |
| `SetFlags` of `Home` | `gods::Field`, which numbers rooms have | another number is refused since 0247 | the same |
| `SetFlags` of all else, `SetName` and the like | nobody: each says something of its own bearer only | written | written |
| `kill_prog`: they get up to do it | life | written by hand; they have won | `stand_up` |
| `death_prog`: they do it standing | the death that is being told | written by hand: they stand until they are taken away | `rises`, and `Acting` for each command: they are as dead as before |
| `StopFighting`, `mpset fighting` | the fight, feelings | by the function for it | `stop_fighting`, `forgive` |
| `mpset state`, `mpset qnum` | the body | also writes state when taking some shapes | `World::writes_number` and taking the shape |
| `SetVar`, `mpset var` | the body, item or room | programs share one list for each | `World::leaves_variable`. A variable stays with its owner until that body, item or room goes |
| `SetWaitState` | waiting: `World::holds_back` | by the function for it | `wait` |
| `SetHuntChar` | the hunt | by the function for it | `hunt` |
| `SetHuntObj`, `SetHuntRoom`, `StopTracking` | the hunt | written by hand, in the same steps | `walk_to_item`, `walk_to_room`, `stop_hunting` |
| `mpexp` | experience | no entry in the command table | no entry |
| `bribe_prog`: the coins that it gets as an item | gold | written by hand; it has just got them | `heap_of_gold` |
| `mpgold` | gold | no entry in the command table | no entry |

Whoever is dead does nothing, but for the commands of their own `death_prog`. For these the fight
lends its proof of the death (`Settled`) to `Programs::death`, and each command goes to the game
together with it. What others make somebody do who is dying comes without, and nothing happens. In
the C++ server they stand there as if they lived, and do it. No shipped program depends on that.

## How to add a command

1. Find the row in [the table](src/commands/table.rs). Keep the C++ rows in their
   original order. Both `k` and `ki` mean kiss because it comes before kill.
   For a new word, add a row at the end of `OURS` with the next free number, the
   handler and the lowest position. The first free number is 571. Use `.at_level`
   for a minimum level or `.of` for a group of god commands. The compiler checks
   that each new word can be typed in full and the numbers rise, stopping
   below 10000 where the bard's list ends.
2. For a new handler, add a variant to `Handler` and an arm to
   [`doing`](../server/src/handlers.rs). The compiler asks for the arm. For a
   second spelling of an existing command, use its handler. When the spelling
   matters, use `CommandNumber::of` in a constant. Some old numbers are shared.
3. Put the work with its part of the game. The interpreter checks the caller
   and gives special procedures their turn. Read the argument with
   [`first_that_counts` or `whole`](src/commands/line.rs) as the command requires.
   A god acting on somebody may need a [`Right`](src/gods/whom.rs) as well.
4. For a port, add lines to `COMMANDS` or `OF_GODS` in
   [the stories](../conformance/tests/suite/stories.rs). Choose a caller who
   can actually run the command. `commands_do_the_same` checks that each
   handler was reached. Give a new game rule a proof and show a difference
   that the comparison catches.
5. For a word of our own, compare the result with what that command promises.
   Keep the checks for all original words, even their short forms. The first
   addition will also need explicit expectations for the lists in `commands`
   and `wizhelp`, and a record that the new handler ran.

## How a part is shown to be right

By proofs as far as they reach, and it is said where they end. There are three claims, and each
needs its own evidence:

1. **The model is right.** What must hold is written in [spock](../spec/README.md) and proved for
   any size, or checked in full for a small one. The order of a lifecycle is a statechart in
   TLA+, checked with everystate, that a person can read and judge.
2. **The Rust code does what the model says.** A rule that needs only values is proved for every
   input: by trying them all where there are few, or else with [Kani](https://github.com/model-checking/kani),
   which reads the compiled code instead of running it (`conformance/prove.sh`). That works for
   small functions without text, lists or I/O, so such rules are kept apart. What has states is
   driven by the model, step by step, also with steps that it has to refuse.
3. **The C++ server does what the same model says.** The same model drives a program linked with
   the C++ server's own objects (`conformance/drive/`). Nothing here proves the C++ code: this
   rests on complete or generated runs, and the tests say how many.

What the models leave out is compared: on all the shipped data, on histories that
[Ephyra](https://crates.io/crates/ephyra) generates, and once the Rust server starts with
`compare`, which plays the same game on both.

A check that cannot fail shows nothing. So every rule has a broken model, every test has caught
a defect that was put in on purpose, a generated test counts the outcomes that it reached, and
`conformance/evidence.tsv` lists what must have run.

## What stays out

- `ident` asks the connecting machine for a user name. The Rust server leaves that protocol
  out and tells a god who asks for it.

## Faults

1. The fault is first shown on the C++ server.
2. It is fixed there with a patch in `compat/`, a test and a row in [FIXES.md](../FIXES.md). The
   Rust code then does the same, the two stay comparable, and today's players have it too.
3. Where C++ gives nothing to compare with, such as what is read behind the end of a table, the
   fix is in Rust alone. Its row in FIXES.md is under "Only in the Rust server", with the test
   that shows both. Besides [what stays out](#what-stays-out), no other difference between the servers
   is allowed.
4. What is odd but no fault stays, and is listed in
   [compat/README.md](../compat/README.md#known-and-left-alone). A change of the game's balance
   is up to its owner.
