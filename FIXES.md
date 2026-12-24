# What was fixed in the original game

This lists every difference between the original source in `src/`, which stays as it was found,
and the game that `tw` builds. Each line links to the patch that makes the change, and the text
at the top of the patch has the full explanation. A test checks that every patch is listed here.

Faults that are known and were left as they are, with the reasons, are in
[compat/README.md](compat/README.md#known-and-left-alone).

## Changes you can notice while playing

| What was wrong | What happens now | Patch |
|---|---|---|
| New characters roll a small permanent movement bonus, but a later login wiped it. | The bonus stays. Characters who had already lost it do not get it back, because the old saves do not have it. | [0013](compat/0013-movement-bonus.patch) |
| The effect of a potion, such as better armor, stopped working at the next login although it was still listed, and left armor and other values worse than normal when it wore off. | It keeps working until it runs out, and leaves nothing behind. Harmful effects keep working too: blindness still lowers hitroll and damroll after a login, and a curse still weakens saving throws. Spells that you keep up with mana still end when you log out, as the game intended. | [0059](compat/0059-saved-effects-login.patch) |
| A character who quit or rented, and chose 1 or 6 at the menu instead of logging in again, lost the effects of potions for good. | They come back with the time they had left, as after a login. After a death, 1 and 6 still give no effects. | [0061](compat/0061-effects-after-menu.patch) |
| A death ends the effects of potions and spells, but its save kept some of them, or all of them in a death trap. Leaving the menu with 0 and logging in again brought those back. | A death ends every effect, also for the next login. | [0070](compat/0070-effects-end-at-death.patch) |
| When an effect ended or an item came off, everything it gave went away, even what the race, another effect or another worn item still gave: a pixie stopped flying when a fly potion wore off or when it took off flying boots, and two items that both gave fire resistance lost it when one came off. | A flag, resistance, immunity or susceptibility stays while something else still gives it, and goes with the last thing that gives it. | [0062](compat/0062-keep-given-flags.patch) |
| A monster still lost a flag, resistance or immunity of its own when an item came off or an effect ended that also gave it: a pixie guard without its flying boots fell to the ground, and Blade, who has a sanctuary of its own, lost it with its belt. The zones dress 118 kinds of monsters in such things. | A monster keeps what it has by nature, and disarming it takes away only what the item gave. | [0085](compat/0085-monsters-own-flags.patch) |
| Whatever weakened somebody with a strength of 19 or more could take some of it for good. Strong monsters have up to 25. One with 19 on whom you cast weakness, or whom a cold spell froze, had 18 and 10 percent when it was over. After a remort it could also be the other way round: one point stayed when a strength spell of 10 points ended. | Strength is again what it was. | [0113](compat/0113-strength-comes-back.patch) |
| Whoever is neither male nor female, such as a corpse that you animate, became male with an item that changes the sex, such as the fox stole, and female for good when it came off. | They stay what they are. | [0114](compat/0114-neither-stays-neither.patch) |
| Poison from a drink or from food, and the sleep of a trap, could stay for ever: whether they wore off depended on what was in the server's memory before. Dispel magic did not help then either. | They wear off after the hours that they last. | [0115](compat/0115-poison-wears-off.patch) |
| Every save of a player in another shape, also the ones that the game makes, began the current hour of every spell and potion again. Whoever saved more often than once an hour kept them all for ever, and paid no mana for those that cost it. Two effects of the same spell on the same value became one that lasted as long as both together. | Effects go on as they are, in any shape, however often you save. | [0116](compat/0116-effects-in-another-shape.patch) |
| A new character lacked what the race gives until the next login: a new pixie or avian could not fly, and a new dwarf or drow did not see in the dark. | They have it from the start. | [0119](compat/0119-new-character-has-its-race.patch) |
| The charm on the phantasm that a psionicist summons ended, but its effect stayed listed for as long as the phantasm was there. When the phantasm stopped following for another reason, the psionicist went on paying mana for it. | Nothing is left of a charm that has ended. | [0120](compat/0120-end-of-any-charm.patch) |
| Heal promises a cleric at least 100 points, cure critic 50 and cure serious 25, but the server threw the dice once to compare and once more to heal. Where the dice give about as much on average it was often less: one heal in four of a cleric of level 40. In the same way costly armor could come out worth 0, one in four of armor 1, and mana and moves could rise above their limit for who meditates. | The dice are thrown once, and the bounds hold. Away from these levels the spells heal as before. | [0094](compat/0094-min-and-max-once.patch) |
| The server counts how many of each item are in the game, because a zone brings no more than its limit. The first item of its list, a dwarven mining helmet, was not counted down when one went away. After a hundred of them, the young troglodytes of the Troglodyte Caves came without helmets until the next start. | It is counted like any other item. The first monster of the list could not keep a shop, and now can; no shipped shop wants it to. | [0093](compat/0093-place-0.patch) |
| While the server ran, a month had 31 days and a year had a thirteenth month without a name: on Linux, `time` called it "Ilsday", which is a day of the week. So the date fell a day behind with every month, and jumped at the next start. | A month has 30 days and a year 12 months, also while the server runs, and a restart does not move the date. Outdoors, "A biting wind blows" now announces Breen, the first month, which began without a word before. "It is bitterly cold outside" announced the thirteenth month, and is gone with it. | [0071](compat/0071-calendar-length.patch) |
| After a restart between eight and nine in the evening there was no night: `sunray` found a sun until the morning, and `moonbeam` no moon until the next evening. And with each restart the moon jumped to another phase, that of the day of the month. | A restart leaves the sun and the moon as they were. For this the moon is in another phase today than before the change, once. | [0081](compat/0081-sky-after-a-restart.patch) |
| In Eseris it started to snow, and then the rain stopped. In Volanr it started to rain, and then the snow stopped. | It rains from Eseris to Escharia and snows from Volanr to Drellan, in everything that you read about the weather, also after the spell `control weather`. | [0082](compat/0082-snow-or-rain.patch) |
| A god who ordered a disaster with `@set disaster` read that it comes at 11am, whichever it was. | The answer names the hour in which it does come: the earthquake at 11am, the volcano at 2am, the lightning storm at 11pm, the tornado at 12am and the dark cloud at 1am. | [0090](compat/0090-disaster-hours.patch) |
| After answering "n" to deleting your character, the menu appeared but the next choice was read as a character name. | The menu works. | [0016](compat/0016-delete-confirm-menu.patch) |
| A gift that made the orc lattimore run away changed how the giver looked to others, not the orc. A gift made just after a start was forgotten. | The orc is the one shown running, and it remembers. | [0055](compat/0055-lattimore-give-target.patch) |
| Typed lines could be up to 1,022 characters, far more than most commands had room for. | Lines are cut at 254 characters, with the same message as before. | [0019](compat/0019-input-line-limit.patch) |
| Whoever sent 4,095 characters without the end of a line, as a client that pastes a long text may, was not heard again, and had to connect anew. And the rest of a line that was too long could be done as a command: when the line came in two pieces, the first together with a whole line, or when it began with `^` but replaced nothing. | A line that is too long is cut when its end comes, and the rest of it is not done. | [0087](compat/0087-line-without-end.patch) |
| Some telnet clients end a line with a carriage return and a byte 0. Of several such lines that came together only the first was done, and the others were lost without a word. | All of them are done. | [0089](compat/0089-byte-0.patch) |
| An alias with a capital letter in its word was listed, but never did anything and could not be removed, and defining it again took another of the 20 places. One called `at`, `in`, `from`, `with`, `the`, `on` or `to` worked, but `unalias` did not remove it. | Capital letters make no difference to aliases, and `unalias` removes any of them. | [0088](compat/0088-alias-words.patch) |
| An item hardened by magic was listed with 32 "UNDEFINED" flags. | It is listed as "HARDENED" only. | [0051](compat/0051-harden-flag-unsigned.patch) |
| A new character's first message of the day was full of codes such as `$CM`. | The codes become colour, or are left out where colour is off. | [0073](compat/0073-motd-colour-codes.patch) |
| `;`, the short form of the gods' `think`, was not found: "Wanna try typing that again?" | It works, for gods only, as `think` does. | [0075](compat/0075-semicolon-think.patch) |
| When a blow or a trap stunned or killed you, everybody in the room read so except you: the text stopped, or the menu came up without a word. Lightning that killed and a spell that paralyzed were as silent. | You read what hit you, and "You're stunned.", "You are mortally wounded." or "You are dead!" as well, also of blows that hit you while you lie there. | [0079](compat/0079-tell-the-fallen.patch) |
| The line editor did not do what `help lineeditor` says: `.d`, `.i` and `.r` without a number took the first line and not the last, `.l 4` showed all lines from the fourth on, and `.r 2 3 apples` lost the third line and the 3. | It does. | [0100](compat/0100-line-editor.patch) |
| Whoever died while writing on a board could not use the menu: each choice went onto the board as another line, until an `@`. The board was blocked for everybody until the next start of the server. After a long text that was not read to its end, the first command in the next game was lost. | Whoever leaves the game is done with writing and reading. What is on the board stays, and others can write. | [0101](compat/0101-stop-writing.patch) |
| A player whom a god denied could log in again at once and play on, as long as the body was still in the game. One whom a god had deleted with `meteor` was back with everything once the game saved the body that was left behind. | Both stay away. | [0102](compat/0102-gods-verdicts.patch) |
| A character whose name has one letter could not get a password: "Passwords don't match." came for ever. | It can. | [0103](compat/0103-dead-ends-at-login.patch) |
| Choice 6 of the menu, another place to start from, told whoever had been auto-saved that it is only for those who have been auto-saved. | It works for them, and still not for those who have rented a room. | [0103](compat/0103-dead-ends-at-login.patch) |
| A room counted the lights in it, and the count went wrong. It went dark although somebody there still had a burning lantern, when a monster with a torch or somebody with a glowing helmet left. After continual darkness had passed through, torches gave no light until their bearers came in again. | Whatever burns or glows on somebody in the room gives light, from when they put it on until it burns out or they leave. Continual darkness still takes in the light of all who came before it, and gives it back when it leaves. | [0104](compat/0104-light-of-a-room.patch) |
| A severed head that dissolved in a bag went on weighing in it, and on whoever carried it, until the next login. An item that a monster's program took out of the world while somebody wore it left its armor and its magic on them as long. | What an item weighed and gave goes with it. | [0105](compat/0105-items-leave-nothing.patch) |
| When continual light and continual darkness met, both items lost it, and some lost everything else that they gave, too: nightbringer its spell, and the whip of snorklewacker hide its 4 to hit and damage and its 100 movement points. Whoever held it kept those until the next login. | Only the light and the darkness go. | [0106](compat/0106-other-effects-stay.patch) |
| A monster that greets whoever comes in greeted nobody who led a pet or a group: its greeting was for those who were about to leave. When a greeting is a fireball, as from the balrog, and killed the leader, the server crashed. | Everybody in the group walks first, and then whoever led others is greeted where they arrive. | [0107](compat/0107-greet-a-group-that-arrives.patch) |
| When you looked at somebody on a horse, you read your own name for that of the horse: Ben read "Ann is mounted on Ben." It was the same for the rider when you looked at the horse, and `score` said that you ride on yourself. | You read who rides on what. | [0127](compat/0127-who-rides-whom.patch) |

## Characters and items that could be lost

| What was wrong | What happens now | Patch |
|---|---|---|
| During every save there was a moment when the character's file did not exist. If the server died then, the name was offered as a new character. A god's backup was always one save behind. | The new save replaces the old one in a single step, and the backup is made after it. | [0014](compat/0014-atomic-save.patch) |
| When the server crashed, it saved everyone from memory that the fault may have damaged, over their last good save and a god's backup too. | Crash saves go to a separate folder. `tw` checks them at the next start and keeps the save that each one replaces. | [0022](compat/0022-crash-saves.patch) |
| Logging in to a character whose file could not be read crashed the server, and so did some odd names typed to `laston`, `page` or `mail`. | The login is refused and the file is left alone. | [0015](compat/0015-unreadable-player-file.patch), [0036](compat/0036-name-in-creation.patch) |
| An item that the world no longer defines was saved with a number read from the wrong place in memory. Entering the game with such an item read the same place to count it for rent, which on Linux often crashed the server. | It is saved as an unknown item, and counted without that read. | [0039](compat/0039-unknown-item-number.patch), [0064](compat/0064-unknown-item-rent.patch) |
| A stop (Ctrl-C, SIGTERM or SIGHUP) that came while the server was writing to its log could hang it for good. `tw serve` then killed it, and everyone playing lost what they had done since their last save. | The server stops and saves everyone. | [0067](compat/0067-signal-safe-shutdown.patch) |
| When somebody resurrected the corpse of a player who had come back, got new equipment and left for the menu, the player's save lost every item and effect, and 1 at the menu did not bring them back. During a login the items and aliases were lost in the same way. For a player who was not connected, no rent was due for the time away, the inn was forgotten, and that time counted as played. A god's `chpwd` did the same, except to the inn. | Only what the death took changes in the save, wherever the player is. When the save cannot be written, the priest is told so, keeps the money, and can try again. Besides, the server no longer saves a character that lacks what its save has. | [0074](compat/0074-resurrection-keeps-save.patch) |
| Gold, experience and effects were read when a name was typed, and items only on entering the game. Whoever typed a name, played on with another connection, gave the gold away or died, left, and then typed the password in the first one, had it all back, and who had sold something had neither the thing nor the money. An old password still worked there after a god's `chpwd`, and at the menu 1 undid a `chpwd`. A god's `load player` could put somebody at the menu into the game twice. Who bid in an auction, died, was outbid and left at the menu lost the bid. | The save is read again when a password is typed and when the character enters the game, and nothing read before counts. A password or description that is changed at the menu, and what the auction pays somebody there, go into the save at once. `load player` refuses somebody who is at the menu. | [0076](compat/0076-only-the-save-counts.patch) |

The original start script, `src/autorun`, also deleted every half-finished save when it started,
which could be the only good copy. `tw` replaces that script, and finishes or undoes such a save
instead.

Two of the saves that came with the game, `k/krin` and `m/maxx`, had been cut off at the end, so
nobody could play them. No patch changes this: before each start `tw` mends such a save, when
the character has no readable copy, and keeps the damaged file. The character and the items before
the cut come back unchanged. The item that the cut went through comes back too when every whole
item that begins the same way agrees on the rest: krin's scroll of recall, like 919 others, and
maxx's Golden crown, like the one other. What the cut took of it is inferred from those, and it
goes to the inventory, because where it was is not known. krin got back 58 of 67 items and maxx
45 of 48. The items after the cut are lost, and so are any aliases: both files stop before them,
so whether there were any is not known.
| When the line of a seller dropped, the auction ended and whoever had made the last bid lost that gold. | They get it back. Somebody whose own line drops still loses their bid. | [0080](compat/0080-auction-forgets-the-gone.patch) |
| After `unalias` of any alias but the last, the next login had lost others: all of them after the first was removed, and otherwise the last ones. `tw` then took the save for a damaged one. | All that are left are saved. Aliases that an old save counts too few of are not given back. | [0096](compat/0096-alias-count.patch) |
| An item that the world does not define lost its number at the next save, so it did not become itself again when the world had it back. | It keeps the number. | [0098](compat/0098-keep-item-number.patch) |
| The keys and passes of Muntham House, and every other item with a number above 32767, were no longer what they were after a login or a restart: a key said "You do not have the proper key for that" at its own door. | They stay what they are, also in the saves from before, if they were not saved again after a login since: that lost their number for good. | [0117](compat/0117-high-item-numbers.patch) |
| Whoever logged in with a file that has the name of another character in it, such as a copy of their save under a new name, was saved over that other character. | The login is refused, as for any file that cannot be read, and both files are left alone. | [0099](compat/0099-name-in-the-save.patch) |
| `post` to somebody who was not in the game kept only a part of the item: an enchantment, a new name and random properties were lost, an item for more than 5000 coins could lose its own properties as well, and any item could gain a random one. The item was gone when the disk was full. When the world no longer knew the item, `receive` crashed the server, and when the file of the letters had broken off, so did each login of the player. | The item arrives as it was sent. What cannot be stored stays with the sender, and a damaged file is left as it is. The elf now takes the 500 coins that she says she gets, which she only did when both were in the game. The files that came with the game have no folder `mail/`, and without one nothing is stored. | [0133](compat/0133-mail-keeps-the-item.patch) |

## Crashes and hangs that a player or a god could cause

| What was wrong | What happens now | Patch |
|---|---|---|
| A long word or line overflowed the space that many commands had for it: `put`, `group`, `name`, `wear`, `who`, `steal`, shops, summoning spells and more. | Each has room for a whole typed line. | [0009](compat/0009-long-input-lines.patch), [0020](compat/0020-long-word-buffers.patch), [0028](compat/0028-more-word-buffers.patch) |
| Text such as `%s` or `%n` in a help request, an action, or something said near certain monsters was run as a formatting instruction. | It is treated as plain text. | [0006](compat/0006-format-strings.patch), [0042](compat/0042-mobprog-format-strings.patch) |
| Very long text from a monster's program overflowed the log. | It is cut to fit. | [0043](compat/0043-log-format-bounds.patch) |
| Answering "n" to "Did I get that right" and then disconnecting freed the name twice. | The name is released once, and others can use it. | [0035](compat/0035-refused-name-free.patch) |
| Pressing Enter at the "Already playing" password prompt used a connection that was already closed. | The connection is closed, and nothing else happens. | [0017](compat/0017-csocket-empty-password.patch) |
| Looking at someone with two or more magic shields, the last one electric, wrote past the end of a buffer. | The text fits. | [0037](compat/0037-shield-list-length.patch) |
| The orc lattimore had no room for the second player it remembered, and giving it a wrong key could crash the server. | It remembers everyone, and ignores other keys. | [0034](compat/0034-affect-status-growth.patch), [0057](compat/0057-lattimore-other-key.patch) |
| Giving the beautiful charming comb to Mallune's avatar crashed the server, unless all three things she asks for were the first three you carried. | She finds them anywhere in your inventory. If one is missing she says so, and you keep the comb. | [0066](compat/0066-avatar-quest-items.patch) |
| A mortal with a race that is not for players crashed the server at the next `score`, and an unknown race number crashed it at once. | Such a character has human limits, and `@set race` refuses those races. | [0053](compat/0053-race-fallback.patch), [0054](compat/0054-set-race-bounds.patch) |
| `create 1 2000000000` kept the server busy without end, answering nobody. | `create` stays inside the world, and makes at most 13,500 rooms at a time. | [0058](compat/0058-create-room-range.patch) |
| `zexit` without a zone number, `deny` used by a high-level god, and `stats` right after a start read the wrong memory or divided by zero. | They answer normally. | [0030](compat/0030-zexit-zone-number.patch), [0049](compat/0049-deny-level-compare.patch), [0050](compat/0050-stats-uptime-zero.patch) |
| Saving rooms with long descriptions overflowed a buffer, and an exit with no description was saved with the text of the room before it. | Long descriptions fit, and empty ones stay empty. | [0048](compat/0048-roomsave-buffers.patch) |
| Whoever bid or sold in another shape and then died, or was in a vote for a hero and left the game, was still paid, handed items or counted after the server had freed that character. That could crash it for everybody. Somebody who changed shape during an auction also lost their price, their item or the bid that came back, and could vote twice. | The auction and the vote remember the player, in whatever shape, and forget whoever leaves the game. | [0080](compat/0080-auction-forgets-the-gone.patch) |
| A god purged the pier (room 3144) while the pirates were in town. At nine in the evening, when their ship leaves, the server crashed. | The ship leaves all the same. | [0083](compat/0083-pirates-without-a-pier.patch) |
| When a room carried a player into a death trap at the very moment at which their spells counted down, the server went on with a spell that had gone with them, and could crash. The same held for any other death by something that was timed, and for an item that was destroyed in that way. Without a crash, the effects, corpses and sounds that came next waited for another hour of the game, or came an hour early. | What went with the dead is left out, and all others come when they are due. | [0091](compat/0091-timers-taken-back.patch) |
| Whenever somebody connected, the server asked the name server what their address is called, and did nothing else until it had the answer. If none came, the game stood still for everybody for ten seconds. The who list on the next port did the same. `tw` lets only this machine connect, whose name is known, so it showed only on a server that others can reach. | No name is looked up: the log, `users`, bans and "Last connected from" have the address, so 127.0.0.1 and not localhost. A god can turn the names on with `slownames`, and then the game waits for them as before. | [0118](compat/0118-names-of-hosts.patch) |
| While the server went through all characters, the oldest one died and then the newest: the newest stayed in its list, and the next time it read memory that was freed. The same could happen with items. Once a hunter of the flag game, whom only a god brings, had looked for a flag, the server never tidied its list of items again, which made it likelier. | Who is gone is out of the list, and every walk through a list comes to an end. | [0095](compat/0095-lists-of-the-living.patch) |
| Any player could end the game for everybody while writing a description, a note or a message: with `.m` before the first line, with `.d 5 2`, with `.i` or `.r` in a text that was full, with more than 512 lines, or with `.v` of a long line. | They do what they should. Text that has no room is refused with "String too long.", and nothing is lost. | [0100](compat/0100-line-editor.patch) |
| When a paper was burnt, stolen or thrown away while somebody was writing on it, the next line went to memory that had been freed, and could crash the server. | The writer is told that there is nothing left to write on. | [0101](compat/0101-stop-writing.patch) |
| When a god was writing on a monster with `string` and it died, or on an exit or a sign in a room with `edit` and another god deleted the exit or loaded the room anew, the next line crashed the server. With an extra description of an item it wrote into memory that had been freed. | The writer is told that there is nothing left to write on. | [0121](compat/0121-writing-on-the-gone.patch) |
| If a save had the hash of a password of a newer kind, such as `$1$` or `$6$`, every password opened it. The server never writes one itself; somebody would have to put it there by hand. | No password opens it. A god can give the character a new one with `chpwd`. | [0132](compat/0132-hash-of-another-kind.patch) |
| Whoever took over a character, or logged in again beside an old connection, crashed the server if anybody else was connected who had no name at that moment: one who had just said no to "Did I get that right", who was not let in, or who had typed a name that somebody was still making a character with. | They take it over. | [0103](compat/0103-dead-ends-at-login.patch) |
| `$` and a letter stand for a person or an item in the game's own sentences, and in some commands those that you typed did, too. Any mortal could end the game for everybody with `order followers say $N`, as long as somebody else was in the room, and a god with `force <player> say $p`. | What you type is shown as you typed it, also when a bard suggests it, or in the title of a message on a board. | [0126](compat/0126-codes-for-what-is-there.patch) |
| A player's description that ends in `$` showed whoever looked at the player what came after it in the server's memory. | It ends where it ends. | [0126](compat/0126-codes-for-what-is-there.patch) |
| A line full of `$n`, each of which becomes a name, wrote past the end of a buffer and ended the game if the name was long. So did the first word of an item's name when it had 100 letters or more, though without a crash that we saw. | The line and the word are cut to fit. | [0126](compat/0126-codes-for-what-is-there.patch) |
| Two archers who hit or missed the same monster before the next round ended the server. So could a monster that was shot at and left the game before it came: killed by somebody else, or purged. When the archer left first, the monster looked for somebody who was no longer there. | It comes for the last one who shot at it. Whoever is gone comes for nobody, and nobody comes for them. | [0122](compat/0122-who-charges-whom.patch) |
| When a player killed another outside of the arena, as with something thrown, the killer's loot ended the server if what was drawn was cursed, and once in twenty draws if the victim carried anything at all. | The loot comes only from what the victim wears. What is cursed stays with them, and is in the corpse. | [0123](compat/0123-loot-from-the-slots.patch) |
| Whoever died with more than 30 heads, limbs, corpses and other things that cannot be rented ended the server. From about level 35 on a character can carry that many. | All of them fall to the ground, however many there are. | [0124](compat/0124-many-things-fall-at-death.patch) |
| A program of a monster, item or room that divided by 0 ended the server, and one that asked whether a text is empty could crash it. No shipped program does, but one letter in a program was enough. | Nothing can be divided by 0: that gives 0, and the log says so. An empty text is false. | [0108](compat/0108-program-values.patch) |
| A god led a rider and their mount into a room that kills, and both followed the god. The two die together there, but the server still had the second one follow, and crashed. | Whoever is gone follows nobody. | [0142](compat/0142-dead-followers.patch) |
| A mage who took their group along with `cast 'group astral'` stopped the game for everybody, for good, if one of the group was at that place already. Otherwise only one of the group came along, and all others stayed behind. | All of the group who are in the room come along. | [0150](compat/0150-astral-group.patch) |

## Crashes at startup, and damaged files

| What was wrong | What happens now | Patch |
|---|---|---|
| The tables of zones, monsters and items grew without being cleared, so the server sometimes crashed while starting. | New entries are cleared. | [0020](compat/0020-zone-table-growth.patch) |
| A damaged or unusual save could write outside its space while the server read every character at startup: too many skills, an unknown race, or a god without a level. | Whatever does not fit is skipped. | [0038](compat/0038-skill-count-bound.patch), [0040](compat/0040-old-save-race-age.patch), [0041](compat/0041-wizard-list-bounds.patch) |
| A damaged strength effect held up the start for seconds or minutes. | It is limited to 128 points. No real effect is that strong. | [0056](compat/0056-strength-effect-steps.patch) |
| On a system without a list of network services, such as a small container image, the server crashed at every start. | It uses the standard port. | [0069](compat/0069-ident-service.patch) |
| Very long texts, or items with more than five effects, in the world files were written past the end of their space. | They are cut to fit, or the server stops with a message, as it already did for texts that are too long. | [0044](compat/0044-fread-string-room.patch), [0045](compat/0045-ss-fread-room.patch), [0046](compat/0046-object-affect-count.patch) |
| A god could not load the receptionist 10210, whose record has a space behind the `~` that ends a text: "Internal Errors Occured". | A `~` with space behind it ends a text of a monster or an item, as it does for a room. | [0086](compat/0086-space-behind-tilde.patch) |
| Other damage in a save ended the server or wrote into other memory when the character logged in, and some of it at the start: a text that is too long, an item worn where nothing can be worn, or one whose number in the file is below 0. An item in itself hung the server. Of two items worn at the same place one was lost, and what it did for its wearer stayed. A file in `players.d` that is no save at all kept the server from starting. | Such a text is cut, such an item is carried, and such a file is passed over. | [0097](compat/0097-damaged-save.patch) |

## Passwords and security

| What was wrong | What happens now | Patch |
|---|---|---|
| A master password built into the server opened any character, and gave free long-term rent. | It is gone. | [0012](compat/0012-master-password.patch) |
| Passwords typed when making a character, when changing a password, or by a god with `chpwd` were written to the logs. | They are hidden. A `chpwd` given through `force`, `at` or `order` is still logged. | [0011](compat/0011-password-logging.patch), [0032](compat/0032-chpwd-logging.patch) |
| A god's `rsave` passed the file name to a shell, so it could run any command on the machine. | The file is renamed without a shell. | [0047](compat/0047-rsave-no-shell.patch) |
| The server listened on whatever address the machine's name pointed to. | It accepts connections only from your own machine unless you use `--bind`. | [0005](compat/0005-bind-address.patch) |

## Memory that was used wrongly

These were found with tools that watch the server's memory. Most did no visible harm, but any of
them could have caused odd behaviour or a crash.

| What was wrong | Patch |
|---|---|
| Text was moved within itself in a way that can scramble it, for example in `get 2.sword`. | [0007](compat/0007-overlapping-copies.patch) |
| Eight loops and lookups went one place too far, or used the wrong index. | [0008](compat/0008-array-bounds.patch) |
| Three values were used before they were set, one of them in the log of player kills. | [0010](compat/0010-uninitialised-values.patch) |
| Languages were saved and loaded one place past the end of their list. | [0018](compat/0018-talks-array-bounds.patch) |
| An empty name was read from before its start. | [0029](compat/0029-empty-name-match.patch) |
| Two checks of an item's saving throw looked past the end of its effects. They never had a result, so the odds are the same. | [0031](compat/0031-item-save-bounds.patch) |
| For a room above the last zone of the world files, the server read one place past the end of its list of zones when that was full, as it is with the 150 of the shipped world. No shipped room is there. | [0084](compat/0084-zone-of-a-room.patch) |
| A corpse, coins and everything else that is made in the game are not in the list of kinds of items. `lock`, `unlock`, the pawnshop, mail and about twenty other places looked there for their number all the same, and read the memory in front of the list. If that was 0, a corpse was the key of any door whose key has the number 0. Now there is an entry that says "of no kind". | [0112](compat/0112-items-of-no-kind.patch) |
| Before the save that it makes in a crash, the server tried whether the disk had room, and closed the file for that twice, which frees its memory twice. | It closes it once. | [0134](compat/0134-disk-tried-once.patch) |
| When somebody typed a name of more than 100 words, such as `look a-a-a-a` and so on, the server wrote past the end of its list of words. | [0128](compat/0128-names-read-as-typed.patch) |
| `fill` at a fountain, the spell `knock` and `noshout` with nothing after them looked for a name that was left in memory, often the one that somebody had typed before. A god could so silence somebody whom they did not name. | [0128](compat/0128-names-read-as-typed.patch) |

## Memory that was never given back

Each of these made the server grow a little for as long as it ran.

| What was left behind | Patch |
|---|---|
| A character's password hash and arrival messages, at every logout and every lookup | [0023](compat/0023-player-strings-leak.patch) |
| A character's saved prompt text, at every logout and every lookup | [0068](compat/0068-prompt-leak.patch) |
| Variables of monsters' programs | [0024](compat/0024-mobprog-variable-leak.patch) |
| Actions that a monster saw and did not react to | [0025](compat/0025-mob-act-list-leak.patch) |
| A label for every spell effect that ended | [0026](compat/0026-affect-timer-tags.patch) |
| Paths of hunting and tracking | [0027](compat/0027-track-path-leaks.patch) |
| Characters loaded by `laston` and `chpwd` when the command stopped early | [0033](compat/0033-offline-player-leaks.patch) |
| A list made each time a dungeon master picked an item | [0052](compat/0052-dm-pick-bitmap.patch) |
| A label each time that an inferno, a probe, an enforested room and other spells and skills with a timer went on, for some of them four times in a second | [0092](compat/0092-spell-timer-labels.patch) |

## Changes only to run on a modern machine

These were not faults on the 32-bit Linux machines that the game was written for.

| What changed | Patch |
|---|---|
| One system function is declared in the way that macOS needs. | [0001](compat/0001-darwin-select-prototype.patch) |
| A field that sometimes holds a memory address is large enough for a 64-bit one. | [0002](compat/0002-lp64-act-ptr.patch) |
| Save files keep the original 32-bit format, so the old characters load without conversion. | [0003](compat/0003-save-dwords-32bit.patch) |
| Large numbers, such as experience and prices, are printed in the way that macOS understands. | [0004](compat/0004-printf-long-long.patch) |

## Added

| What it does | Patch |
|---|---|
| `tw serve --no-passwords` lets you play any character without its password, and leaves the stored password as it is. It is off unless you ask for it, and it works only on a server that other machines cannot reach. | [0060](compat/0060-no-passwords.patch) |
| `tw web` plays the game in a browser, with a map. The game offers GMCP to every connection, and tells a client that takes it the room the player is in, its exits and the player's points, but nothing that `look` and `exits` would not show. A client that does not take it gets the same bytes as before but for the three of the offer. Telnet commands that a client sends no longer end up in what it types. | [0063](compat/0063-gmcp.patch) |
| A character made in a client that takes GMCP, such as the page of `tw web`, starts with colour on. Anywhere else a new character starts without it, as before, and typing `color` switches it. | [0072](compat/0072-colour-for-new-characters.patch) |
| A client that takes GMCP is told when its character dies, and in which room. The page marked the room by guessing: after `quit` and another line typed at once it marked a safe one, and after a death trap the room before it. | [0077](compat/0077-gmcp-death.patch) |
| `tw serve --rules rust` has the rules of the game that are ported to Rust decide instead of the C++ ones: so far, what hit points make of a character's position, from dead to standing. You cannot notice a difference, and without the option nothing changes. | [0078](compat/0078-rust-position-rule.patch) |

## Only in the Rust server

`tw serve` does not run it yet. Here the C++ server does something that has no meaning, and so there is
nothing to compare with, or a patch would be out of proportion.

| What was wrong | What happens now | Test |
|---|---|---|
| If the machine's clock stood before August 1990, where the game's calendar begins, the server started with days and months below 0. `time` then looked for the name of a month outside the list, and could crash. | There is no such date, and the start says that the clock is wrong. | `calendar::rust_has_no_date_before_the_first` |
| A damaged file of the world made the server read or write memory that is not its own: when a zone breaks off or lacks a number, an exit has a direction that does not exist, a program includes itself, or the file ends inside a text. It started without a word, with half a room or half a monster, when a room or a kind of monster breaks off, a room is behind the last zone, or a kind of item has the number -1, which stands for none. And it never came to an end when the file of shops or the list of older programs breaks off. | There is no world then, but an error with the file, the line and what is wrong there. | `world::what_the_original_cannot_read_is_an_error_that_says_where` |
| A pointer to a monster or an item that is gone is only cleared where the server thinks of it, and then points to whatever comes next into that memory. | What a timer, a follower or a program holds finds nothing when the monster is gone, and never another one. | `world::live::an_old_handle_does_not_find_the_replacement` |
| An item that makes its wearer look like a member of another guild remembered the wearer's own guild for good. If a god put them in another one later, the old one came back when they took the item off. Only a god can bring this about, or a damaged save: no zone has the one item that does it, and nobody joins a guild in any other way. | Their own guild is what it is, whatever they wear. | `effects::numbers::the_own_guild_is_kept` |
| Who hid or sneaked by skill, or whom a program had given something such as flight, lost it when an item or a spell that gave the same came to its end. The server knew that they had it, and not from whom. | What a skill or a program gave stays until something takes it away. | `effects::tables::what_a_skill_set_stays`, `spec/flags.spock` |
