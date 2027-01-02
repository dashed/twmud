# Thieves' World MUD

[![CI](https://github.com/dashed/twmud/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/dashed/twmud/actions/workflows/ci.yml)

The `master` branch holds the original source as it was found. The `main`
branch holds the revival work: compatibility patches in `compat/`, and the `tw`
tool that builds and runs the game on a current machine.
[FIXES.md](FIXES.md) lists everything that was fixed in the original game.
[ASSURANCE.md](ASSURANCE.md) says what is guaranteed, and how well that is shown.
The [Thieves' World Wiki](docs/wiki/Home.md) provides the player manual, web
client guide, command/combat/spell/class reference, world atlas, glossary, and
builder/gods manual.

Thieves' World is a text multiplayer game (a MUD). The game server is the C++
program in `src/` and the world and player data are in `lib/`. The `tw` tool in
`runner/` builds the server, runs it on your machine and connects you to it.

The server has been ported to Rust ([`game/`](game/README.md) and `server/`),
with all 866 behaviors in `conformance/inventory.tsv` accounted for and
verified against the original C++ server. The default container image built by
[Dockerfile](Dockerfile) now runs the standalone Rust server (`rust-server`),
while the C++ reference server remains reproducible for regression comparisons
and rollback (`--build-arg GAME=thievesworld`).

You need the Xcode command line tools (`xcode-select --install`, for `make` and
the C++ compiler) and Rust 1.89 or newer. `tw sandbox` also uses Homebrew's
`llvm` if it is installed (`brew install llvm`), for leak detection.

## Run the server

```sh
cargo run -- serve
```

On the first run, `tw` builds the server (see [Building](#building)), copies
`lib/` to `run/lib`, then starts the server on 127.0.0.1 port 6000 and keeps it
running:

- a reboot from inside the game restarts it;
- a crash restarts it after 5 seconds, but 5 crashes within 10 minutes stop `tw`;
- a shutdown from inside the game stops `tw`.

The server's output goes to `run/logs/server.log`; the terminal only shows status.

Ctrl-C stops the server cleanly: it saves every connected character, including
changes made since their last save, then exits. A second Ctrl-C kills it at
once, losing play since each character's last save. A server that has not
stopped 30 seconds after a stop request (Ctrl-C, `kill`, or closing the
terminal) is stuck: `tw` kills it and says that play since the last save is lost.

Before every start, `tw` finishes or undoes any save that the last server was
killed in the middle of, and installs the saves that a crashing server makes
(`run/lib/panic.d`). It never deletes a save that checks as exact: a copy it
does not use, and a save that a crash save replaces, go to
`run/character-backups/NAME.1`, `NAME.2` and so on, and `tw` says which. A
crash save can be wrong, so `tw` names the copy to go back to.

It also mends a save that was cut off at the end, when the character has no
readable copy: the character and the items before the cut stay as they were,
and the items after it are lost. The item that the cut went through comes back
only if every whole item in `players.d` that begins the same way agrees on the
rest, which is then taken from them, and it goes to the inventory, because
where it was is not known. `tw` keeps the damaged file in
`run/character-backups` and says what came back, what was lost and why, and
what is not known, such as whether the character had any aliases. If
`run/lib/gods.d` has a readable copy of the character, `tw` leaves both files
for you to choose. A mending that is stopped part way is finished at the next
start.

Options:

- `--port N`: the server also uses N+1 for its `who` service.
- `--bind 0.0.0.0`: let other machines connect.
- `--dir DIR`: keep the runtime somewhere other than `run/`.
- `--max-memory SIZE`: the memory ceiling, below.
- `--no-confine`: turn off confinement, below.
- `--no-passwords`: play any character without its password, see
  [below](#become-a-god-or-play-an-old-character).
- `--rules rust`: have the rules that are ported to Rust decide, see
  [below](#who-decides-the-rules).

`run/` is created readable only by you (mode 0700): the logs and saves hold
password hashes and players' typing. While `tw serve` runs it holds a lock on
the directory, so a second `tw serve` on the same directory refuses to start.
If `tw` is killed while the server keeps running, the server inherits the lock,
and `tw` names its pid instead of starting a second server.

### Selecting the standalone Rust server

To try the port, build it with `cargo build -p server --locked` and set
`TW_SERVER` to the path of that executable for `tw serve`. Use a separate
test directory with `--dir`. The usual launcher still supervises the game.
Leave `--rules` out when selecting a binary. The `--rules rust` switch
chooses who decides the rules inside the C++ server built by the launcher.

### Confinement

On macOS the server runs inside `sandbox-exec` with a deny-by-default profile.
The server can:

- read and write only the runtime directory (`run/`);
- read its own binary and the system files it needs;
- listen only on its two ports;
- run only `/bin/sh`, `cp` and `mv`. The game used these to copy god characters
  into `gods.d` and to back up world files, and needs none of them any more.

It cannot read anything else, such as `~/.ssh` or the repository. It cannot
write elsewhere or make outbound connections. The profile in use is copied to
`run/logs/confinement.sb` for reference; editing that copy changes nothing.
`sandbox-exec` exists only on macOS. Elsewhere, `tw` says the server runs
unconfined.

### Memory ceiling

A normal server uses about 42 MB. `tw` checks the server's memory footprint
every second. If it exceeds the ceiling (`--max-memory`, default `256M`; `off`
disables it), `tw` logs it, sends SIGTERM so every character is saved, sends
SIGKILL if the server is still running 10 seconds later, and then restarts it
as after a crash. The footprint is recorded every 10 seconds in
`run/logs/footprint.tsv`.

## Connect

In another terminal:

```sh
cargo run -- connect
```

Type a new name to create a character; new characters don't need a god's
approval. Passwords can have at most 10 characters and are not echoed. In the
game, `quit` saves your character and returns to the menu, where `0`
disconnects. Ctrl-D or Ctrl-C closes the client at any time. Add `--port N` if
the server runs on another port.

Any telnet or MUD client also works: host 127.0.0.1, port 6000.

### Play in a browser

```sh
cargo run -- web
```

prints an address such as `http://127.0.0.1:6002/#k=...`: open it in a browser
on this machine. The page shows the game's text in its colours, and gives some to
the login screens, which the game sends plain. A character made elsewhere may
have colour off: type `color`. Below the text is a command line (Up and Down go
back through what you typed; a password is neither shown nor kept), and beside
it are your hit points, mana and moves, and a map. `--port` picks the page's
port and `--game-port` the game's (6000 unless you give another). Ctrl-C stops
`tw web`; a character in the game stays there as after a dropped line.

The map shows the rooms you have been in and the exits you saw from them.
North is up. The bright circle is you. On a phone the map fits above the
game text, or beside it in landscape. The diagonal arrows by the room name
expand it to fill the screen. **Done** or Escape brings back the text.

Drag to move the map, scroll or pinch to zoom, and use the crosshair to come
back to your character. With the map in focus, the arrow keys pan, + and -
zoom, Page Up and Page Down change level, and C brings you back. The layers
button opens **Map options**. There you can change level, inspect a room
by name and see the map key. **Show adjacent levels** lets you see and pick
rooms one level above (blue) and below (copper).

The map learns the terrain of each room as you visit it. Inspect a room
to see the ground and whether it is outdoors, as the `terrain` command
reports them. The background follows the room you are in. The little
drawings along the paths show the ground you have explored. On older
maps and servers, room and zone names suggest illustrations until the
game reports terrain. A name can also distinguish a cave from a hall
when both are classed as inside.

Outdoors, the light changes through dawn, day, dusk and night. Rain
and snow follow the game’s seasons. Inspect the room you are in to
read the current conditions. Plain hides the effects. If you prefer
reduced motion, the drops and snowflakes stay still.

Choose **Plain**, **Illustrated**, **Relief** or **Tabletop** in **Map options**.
Illustrated shows small drawings between the paths. Relief puts the
terrain and landmarks on raised tiles. Tabletop puts a red-cloaked
traveler on the map. Roads wind through the countryside and between
stone chambers. Follow the roads to see which rooms connect. The compass
directions of the exits stay the same. Switching styles keeps your
position and zoom. Rooms of another zone are green. Zoom in for signs
at the ways into them.

Choose **3D** to look around your current room. Drag to turn or tilt
the miniature, pinch or scroll to zoom, and tap the compass to face
north. The arrow keys, +, - and C also work when the room has focus.
The crosshair resets the camera. **Map** returns to the same map view.

The paths, stairs up and hatch down follow the exits you can see.
Red bars mean closed doors. Terrain, light and weather come from the
game when available. The shapes, buildings and furnishings illustrate
the room. Turning the model never moves you. A room the map cannot
place has no miniature.

Choose **your name** at the top to turn your character around and
see your equipment and active effects, even with the map hidden.
The same figure stands in the 3D room. Try `wear helmet` with the
starting mining helmet, then `remove helmet`. The lamp comes and goes
as you play. The two neck slots show their numbers from `equipment`.
Use `remove 4` to take off the item in **Neck [4]**.
Drag or use the arrow keys to turn, pinch to zoom, and
choose the middle button to reset the view.

The figure illustrates the names the game reports. A silver sword
and a staff look different. Flight gives the figure wings and sanctuary
a halo. On the tabletop, the rim of your piece takes the colour of
one active effect. A danger mark always takes precedence.

The sheet lists each effect by name and shows whether it comes from
a condition, a spell, a skill or a combination. It announces changes
while open. If the list is incomplete, type `affects` to see the rest.
An item you cannot identify reads “Something” and adds nothing to the
figure. The map never saves an outfit or effects.

Small triangles in a room are exits up and down. A dashed, bent line is an
exit that does not lead where its direction says, and an arrow one that does
not lead back. A small circle at the end of an exit means it leads off this
map or level. A door is a bar across its exit, red when closed.

A room drawn as a dashed outline is one that you know no way to from where you
are, or none past the rooms you marked as dangerous. Some rooms only lead out,
such as the Portal of Creation. Only a recall goes back there.

Click a room to walk there. On a touch screen, tap it to see its details,
then choose **Walk here**. Each step is checked on arrival. **Stop**, Escape
or a command of your own stops the walk. The walk opens closed doors unless
there is a short way round. A door that does not open, because it is locked,
is left alone as long as another way exists.

Right-click a room for its details, or press the pencil by the room name
for the room you are in. Write a note or mark it as dangerous. No walk goes
through a dangerous room. The map marks the room where you die when the game
says that you died. It cannot warn of what you have not met, but it never
walks into a room that you have not been in.

Some rooms are left by no exit. The Sanctuary Coach and some 260 other rooms
carry you on by themselves: the map remembers where to, and a walk boards the
coach and waits. When a command took you somewhere else, such as a spell, the
map asks whether it may type it again to walk there: only from the room you
were in, or, for a recall, from anywhere. A recall costs a scroll or mana, so
the map types it only to get to what no other way leads to. The room's details
list such ways, each with a button to forget it.

Rooms are placed as you find them, each one step from the room it is reached
from, so that the map grows like the paths you walk. The world does not fit a
grid: where a room's place is taken, it goes to the nearest free one and its
exit is drawn bent, and a room you reach by no exit starts a part of the map
of its own. With more than one part, choose **Area** in **Map options** to
look at another. The map knows only what the game shows you. A dark room,
a secret door, and the rooms of a maze, which look alike, are not on it.
It is kept in this browser for each character, six characters at most, with
your notes.

Only this machine can open the page, and only with the key in its address:
`tw web` listens on 127.0.0.1, and refuses a request that names another host,
comes from another site, or lacks the key. Whoever has the address can play,
and with `--no-passwords` play any character. The page takes the key out of
the address bar once it has read it.

#### For others, behind a proxy that signs them in

```sh
cargo run -- web --public-url https://mud.example.org --user-header X-authentik-username
```

is for a server whose address belongs to a proxy, such as Traefik with
Authentik. The proxy holds the https address, asks people to sign in, and says
who did in the header named here. The page then needs no key. `--bind` lets the
proxy reach `tw web` from another machine or container.

The proxy decides who may play, so `tw web` must be out of everyone else's
reach, and the proxy must replace that header if a browser sends it. `tw web`
itself still refuses a request for another address, a game opened from another
site, and a game without the header: if the proxy stops asking people to sign
in, nobody can play. Up to 16 games run at once. Every player's character still
has its own password. With `serve --no-passwords`, whoever the proxy lets in can
play every character, gods too: only for a proxy that lets in nobody else.

#### In containers

[Dockerfile](Dockerfile) makes one image for both parts, run as two containers
that share a network, as in a Kubernetes pod:

- `serve --dir /data/run`, the default, is the game. It listens on 127.0.0.1
  only, so nothing outside the pod reaches it. Its characters and logs are in
  `/data`: mount a volume there. Give it 40 seconds to stop, so that it can save
  everybody.
- `web --bind 0.0.0.0 --public-url ... --user-header ...` is the page, on port
  6002, for the proxy only.

Both run as user 10001 without any rights, on a file system that cannot be
written but for `/data`. The image holds the finished server and no compiler,
and starts without the old players' characters: anyone can read the hashes of
their passwords in this repository, and some of them are gods.

`container/smoke.sh` builds the default standalone Rust image (`GAME=rust-server`)
and plays on it with Docker, including crash recovery and rollback to the
pinned historical C++ image and back again. To build the C++ reference/rollback
image instead, pass `--build-arg GAME=thievesworld` (or run
`GAME=thievesworld container/smoke.sh IMAGE`).

**Rollback and operator actions:** Both images use the same `tw` launcher and
save format (`version 33`). To roll back a container deployment to C++, stop
the game container cleanly (allowing 40 seconds for character saves), then
start either a previously pinned C++ image (such as
`ghcr.io/dashed/thieves-world:0e456de3199b118d1144b96af70f31b2dc788488`) or an
image built with `--build-arg GAME=thievesworld` against the same `/data`
volume. On startup, `tw` finishes or rolls back any interrupted paired save or
`.tmp` file automatically before the game opens. To verify a full packaged
migration and rollback rehearsal on disposable volumes, run
`container/smoke.sh --rehearse <ref-image-id> <rust-image-id> <out-dir>`.

**Performance budgets and timing reports (#24):** During Linux rehearsal,
`container/timing.sh` and `container/timing.py` run both the patched C++
reference and the standalone Rust candidate side-by-side on identical clean
and recovery rosters and seeds, producing `timing.json` plus the raw `clean/`
and `recovery/` samples (uploaded as `rehearsal-linux-timing` even when a
comparison fails). `evidence --rehearsal` requires `timing.json` bound to the
rehearsed `linux/tw` and `linux/server` digests and checks every metric in
`conformance/timing-budgets.tsv`. Reply pacing and save latency are
client-observed over localhost TCP + `tw web` relay, lifecycle durations come
from `tw`'s `turns.jsonl`, and `VmRSS`/`VmHWM` come from `/proc/<pid>/status`;
direct in-process pulse-duration instrumentation remains tracked in #24.

The game tells the page where you are with GMCP, which other MUD clients
understand too; [compat/0063-gmcp.patch](compat/0063-gmcp.patch) says what it
sends, and what it keeps from mortals, and
[compat/0077-gmcp-death.patch](compat/0077-gmcp-death.patch) how it tells of a
death. [Terrain on the map](compat/0471-map-terrain.patch) adds an optional
`terrain` object to `Room.Info`, for example
`{"type":"hills","outdoors":true}`. Only visible, numbered rooms with a
known sector have one. Exits carry no terrain.

[The sky](compat/0472-map-sky.patch) travels in the same message when
that room is outdoors. For example, `"sky":{"light":"dusk","weather":"snow"}`.
The light can be dawn, day, dusk or night. The weather can be clear,
cloudy, rain, snow, storm or blizzard. A change can arrive while a player
stands still. The current sky belongs to this visit, never to an exit or
a saved map.

[The character display](compat/0473-character-appearance.patch) adds
`Char.Appearance` after the meters. A complete replacement can look like
`{"equipment":{"6":"A dwarven mining helmet","16":null},"states":["HASTE"],"effects":[{"name":"armor","kind":"spell"},{"name":"sneak","kind":"skill"}],"more":false}`.
The keys are slot numbers from `equipment`. An absent slot is empty.
A null value means the game says “Something” and withholds the name.
If the character cannot check equipment, the whole field is null.
The states are the flag words from `affects`. Each [effect](compat/0474-listed-effects.patch)
has the name and kind (`spell` or `skill`) from one line of that command,
in the same order. Adjacent changes from one spell or skill share a line.
The display covers only the body the player is using. It never includes a pack's
contents, item numbers, effect times or spell strengths. Names are
shortened after 48 Latin-1 bytes. If some effects do not fit, `more`
is true and `affects` shows the full list.

Their tests: `cargo test -p tw --test web` for `tw web` itself, `cargo test
-p tw --test gmcp -- --ignored` for GMCP on the real server (it builds the
server), `cargo test -p conformance --test suite gmcp::` for a client that
does not keep up, and `node --test runner/tests/page.test.mjs` for the page's
own logic: the text, the map and walking on it. `cargo test -p conformance
--test suite walk::` has spock pick what happens on the map, and compares where
it says it can walk, and how, with [spec/walk.spock](spec/walk.spock). The page as a whole is looked
at by hand.

## Where characters live

Each character is one file, `run/lib/players.d/<first letter>/<name>`.
Characters with god powers are also copied to `run/lib/gods.d/`.

`tw serve` copies `lib/` only when `run/lib` does not exist, so later runs, and
later changes to `lib/` in the repository, never touch your characters. `run/`
is ignored by git. To back up, copy `run/lib` while the server is stopped.
`run/character-backups` holds old copies of saves that `tw` replaced or set
aside; the server never reads it.

To check that save files are intact:

```sh
cargo run -- check-saves                 # run/lib/players.d and run/lib/gods.d
cargo run -- check-saves lib/players.d   # or any directory
```

It prints only character names and their status, never the passwords or
hostnames stored in the files, and exits with an error if any save is damaged.
Two of the historical saves in `lib/players.d` (`k/krin` and `m/maxx`) were
cut off long ago. `tw` mends them in `run/lib` before the server starts: krin
gets back 58 of its 67 items and maxx 45 of 48, and both lose any aliases they
had. krin's scroll of recall and maxx's Golden crown, which the cuts went
through, are completed from the whole items like them in `players.d`, and are
in their inventories.

## Become a god, or play an old character

A new game has no gods, and only a god can make another. Create a character,
stop the server with Ctrl-C, then:

```sh
cargo run -- make-god NAME
```

Start the server again and log in. `wizhelp` lists your commands. For example,
`wizset init NAME builder` gives another player some of them,
`chpwd NAME PASSWORD` sets the password of a character who is not in the game,
and `shutdown reboot` restarts the server.

The old characters came with their passwords, which nobody can read back. To
play them anyway, start the server with

```sh
cargo run -- serve --no-passwords
```

and type a character's name when you connect: the game does not ask for the
password. The one in the save stays as it is, also after you play. New
characters still choose one. While the server runs like this, anyone who can
use your machine can play any character, so `tw` refuses it together with
`--bind` to an address that other machines can reach.

To give a character a new password instead, which replaces the old one, stop
the server and run:

```sh
cargo run -- set-password NAME
```

It asks for the password twice and does not show it. The game allows 10
characters and only looks at the first 8.

Both commands work on `run/` (or `--dir DIR`), never on `lib/` in the
repository, and refuse to run while a server is using the directory. They
first copy the save to `run/character-backups/NAME.1`, `NAME.2` and so on. To
go back to one, stop the server and copy it over
`run/lib/players.d/<first letter>/NAME`.

## Time travel and recording (macOS)

```sh
cargo run -- serve --time-travel   # keep moments of the running game
cargo run -- timeline              # in another terminal: the moments to go back to
cargo run -- rewind 5m             # take the game back 5 minutes
cargo run -- rewind --undo         # return to where the last rewind left
```

With `--time-travel`, the game keeps a moment every 10 seconds. A rewind
returns the players and their saves together to one of these moments.
The game keeps the present for `--undo` and puts the files of abandoned
presents in the `rewound` folder. It never deletes those files.

The C++ server keeps frozen copies of itself. The Rust server keeps the
starting files and retraces the game up to the selected turn. This can
take longer late in a game. The players stay on the same server and the
clock resumes from that turn.

Without `--record`, the Rust server keeps the inputs needed for rewinding
in memory only. If that memory runs out, normal play and saving continue.
Rewinding becomes available again on the next start.

Keep these points in mind before rewinding.

- You can go back up to an hour: to every 10 seconds of the last 2 minutes,
  every minute of the last 15, and every 5 minutes before that. `tw` picks the
  moment closest to what you ask for, and says which it took.
- It takes everyone back, not one character. Players who connected after that
  moment are told to connect again.
- `--undo` brings the game back, but not a connection that was closed since.
  That character stands in the game without a player until they log in again.
- There is one undo, and undoing that rewinds again. The next rewind replaces
  it.
- When the server restarts, after a crash too, the moments and the undo are
  gone. The game goes on from the saves, and those are the ones you went back
  to.
- Frozen games count towards the memory ceiling. The oldest moments go
  first, then the undo. On the C++ server a copy takes about 1.3 MB and
  delays the game by less than a tenth of a second. The undo takes about
  50 MB. On the Rust server moments share memory with the running game.

`--record` keeps everything that reaches the server, players' passwords too,
in `run/recordings/` (readable only by you; the last 5 runs are kept), so that
a run can be replayed exactly, with no players, for example to see a crash
happen again:

```sh
cargo run -- replay --list         # the recordings
cargo run -- replay                # replay the latest to its end, or its crash
cargo run -- replay 3 --back 30s   # stop 30 s before the end of run 3...
cargo run -- replay 3 --at 1200 --debug   # ...or before pulse 1200, in lldb
```

A replay runs in `run/replay/`, never in `run/lib`, and needs no server
stopped. A recording that was rewound continues in `3.2`, `3.3` and so on.

A replay uses the server saved with the recording. It checks each pulse
against the game that was played and reports where the two first differ.
A replay that never starts or ends too early fails. A part left by a
rewind ends at the last turn played there, without a new shutdown save.

The two servers have separate recording formats. An interrupted native
recording can end at its last complete entry. A Rust recording needs a
confirmed ending or rewind point to count as complete. In either case
the replay can only tell us what happened up to the interruption.

A recording keeps how the server ran, such as `--no-passwords`, and its
replay runs the server the same way. Recordings made before 2026-12-23 do not:
if one of those differs where a player logs in, try `tw replay --no-passwords`.
Those recordings also do not say which write to a player failed when a
connection dropped, and `tw` says so when a replay differs in such a pulse.

To see what the players saw, watch a replay. It shows what the game sent to
them, as `tw connect` shows it, at the speed it was played:

```sh
cargo run -- replay 3 --watch      # every connection, each line after its number
cargo run -- replay 3 --watch 2    # the second connection that the game took
cargo run -- replay 3 --watch 2 --speed 4 --back 5m   # 4 times as fast, from 5 min before the end
```

Connections are numbered in the order the game took them; `tw` says when
each opens and closes. Time stands still while nobody you watch is connected.
Ctrl-C stops it, also when the output goes to a file, and `tw` says the pulse
to go on from with `--at`. What players typed is not shown, so neither are
their passwords. Typed text appears only where the game sent it back, as a
god who snoops a player sees it: there the password of `chpwd` is shown as
`********`. Recordings from before `--watch` replay as they did, but cannot be
watched.

`spec/timetravel.spock` describes how rewinding on the C++ server keeps
one server live. To check a run against it, set `TW_TIMELINE_EVENTS=FILE`
for `tw serve` and give the file to `spock trace spec/timetravel_trace.slow FILE`.
The conformance tests do this for rewinds, undos, crashes and stops
([conformance/tests/suite/timeline.rs](conformance/tests/suite/timeline.rs)).
The [Rust replay comparison](conformance/tests/suite/replay/host.rs) follows
the commands, replies and saves on both sides of a rewind. On macOS
it also runs the launcher and the server kept with the recording.

`tw sandbox` does both by default; `--no-time-travel` and `--no-record` turn
them off. Use `--dir sandbox` with `timeline` and `rewind` there.

## Sandbox: try things out and find memory bugs

```sh
cargo run -- sandbox
```

`tw sandbox` runs a disposable copy of the game on port 6010, in `sandbox/`
(mode 0700, ignored by git). It runs a separate build of the server with
AddressSanitizer and UndefinedBehaviorSanitizer, plus LeakSanitizer when
Homebrew's `llvm` is installed. `tw` says which build it uses. Confinement
applies as for `serve`. The memory ceiling defaults to `2G`, because the
sanitizers make the server use about 290 MB.

- Each start replaces `sandbox/lib` with a fresh copy of `lib/`. Use `--keep`
  to continue with the last sandbox's data.
- `--from DIR` copies another runtime directory, such as `--from run`, to try
  something on your real characters. `DIR` is only read, never written. `tw`
  refuses if a server is running in it.
- `--dir DIR` must be new or a sandbox: `tw` refuses a directory whose game
  data it did not copy for a sandbox, and the repository's `run/`, so that a
  fresh start can never delete characters. `tw serve` likewise refuses a
  sandbox.
- `--port`, `--max-memory`, `--no-confine`, `--no-passwords` and `--rules` work
  as for `serve`.

When the sandbox stops (Ctrl-C), `tw` writes `sandbox/logs/report.txt`, and
exits with status 1 if it found a memory error or the server crashed. Undefined
behaviour and leaks are only reported: the old code has some of both. The
report contains:

1. memory errors (use after free, overflows), each with its stacks;
2. undefined behaviour, by source line;
3. leaks, grouped by allocation site with object counts, bytes, file and line,
   and the callers of each site;
4. memory footprint over time.

A crash in the sandbox is reported with its stack instead of the game's usual
save-everyone-and-exit, so characters in the sandbox are not saved on a crash.
Line numbers refer to the patched sources in `build/sanitize/stage`. The raw
sanitizer logs are in `sandbox/logs/sanitizer/`. Leaks are checked when the
server exits normally, so a run that crashed or was killed has no leak check;
the report says which runs those were.

## Building

`src/` is never modified: no build output and no patches are written there.

`tw serve`, `tw sandbox` and `tw build` copy the sources (`src/*.c`, `src/*.h`
and `src/Makefile`) to `build/<variant>/stage/`. They apply the patches in
`compat/` to that copy and run `make thievesworld` there. Build output goes to
`build/<variant>/build.log`. Platform settings (compiler, C++ standard, no
`-lcrypt` on macOS) are passed to make as variable overrides, so the Makefile
needs no patch.

On macOS the C++ server is also linked with `build/<variant>/libtwtime.dylib`,
built from `runner/native/timetravel.c`, for time travel and recording. It does
nothing unless `tw` turns it on.

A build is reused until the sources, the patches, the compiler or the flags
change. A failed or interrupted build is never reused.

```sh
cargo run -- build              # the server that `tw serve` runs
cargo run -- build --sanitize   # the one `tw sandbox` runs
```

### Who decides the rules

`tw serve`, `tw sandbox` and `tw build` take `--rules`:

| | Who decides |
|---|---|
| `--rules cpp` | the server's own C++ rules; this is what you get without the option |
| `--rules rust` | the rules in `rules/`; the C++ ones that they replace are not in the server |
| `--rules both` | both each time, for tests: the server stops when they do not agree |

```sh
cargo run -- serve --rules rust   # stop it, and start it without the option to go back
```

The game and the saves are the same, so you can change at any restart, in both
directions. Each choice has its own directory, `build/<variant>-rust/` and
`build/<variant>-both/` beside `build/<variant>/`, and is built again when a file
in `rules/`, the Rust compiler or its flags change. A rule that does not compile,
or gets a number that no character has, is an error: the server never goes on
with the C++ rule instead.

### Adding a compatibility patch

Patches are unified diffs with `a/src/...` and `b/src/...` paths, named
`compat/NNNN-short-name.patch` and applied in filename order. To make one:

1. Edit a scratch copy of the sources, or edit `src/` and revert it afterwards.
2. Save the change with `git diff -- src/file.c > compat/0002-fix-something.patch`.
3. Restore `src/` with `git checkout -- src`.
4. Run `cargo run -- build`.
5. Add a line to [FIXES.md](FIXES.md). A test fails while a patch is missing there.
6. Run `conformance/guard-cpp.sh` on Linux: it says when the patch does the work of an owner beside it, such as
   writing a save without `install_save`. See [.semguard/cpp](.semguard/cpp/README.md).

Patches apply strictly: every hunk must match exactly at its line numbers, with
no fuzz and no offset. If a hunk does not match, nothing is built, and `tw`
names the patch, the file and the line. Patches can change files or add new
ones, but not delete or rename them. Sources are handled as bytes, so
latin-1 files are fine.

## Continuous integration

GitHub runs the full checks in [.github/workflows/ci.yml](.github/workflows/ci.yml)
on pushes to `main` and on pull requests from forks, on Linux (Ubuntu 24.04).
**Compare guarantee claims** also runs on pull requests from this repository,
including drafts. It checks [the evidence for changes to a guarantee](conformance/README.md#reviewing-a-guarantee).

A pull request from a branch here is a **draft** while somebody works on it.
It is **ready** when it has been read and the comparison, `cargo clippy`
and the tests it touches are green on GitHub. The focused checks use
[try.yml](.github/workflows/try.yml). The full checks run once it reaches
`main`. Publication requires all checks to pass. To run the full checks on a
branch, use `gh workflow run ci.yml --ref BRANCH`.

Most jobs run side by side, and the last one looks at what they ran:

- **Rust**: `cargo fmt --check`, `cargo clippy` with warnings as errors, and
  the tests of `tw`, including the one that checks that FIXES.md lists every
  patch; and the tests of the browser page's own logic, with Node.
- **Server on Linux**: `tw build` and `tw build --sanitize` with g++, also with
  `--rules rust`, and semguard's rules for the patched C++ sources. Then the
  tests in `runner/tests/play.rs`, through `tw serve`. A
  new character plays, saves, and is found as it was after a restart, with the
  C++ rules, the ones in Rust, and the C++ ones again. An old character logs in
  with `--no-passwords`. `tw check-saves` finds exactly the two damaged saves,
  `k/krin` and `m/maxx`. Then `runner/tests/gmcp.rs`: what the game tells the
  browser client, on the real server and through `tw web`.
- **Container image & gated promotion**: `image` builds the standalone Rust
  Linux candidate once, retains its immutable archive (`image.tar.zst`) and
  config ID (`candidate.tsv`), and smoke-tests that exact loaded image ID with
  `container/smoke.sh --loaded` (plus a separate C++ reference smoke build). On
  `main`, `rehearsal-linux` loads and rehearses that exact archive across all 11
  packaged phases (without rebuilding), `rehearsal-macos` and
  `rehearsal-macos-conformance` run the macOS packaged phases and full macOS
  evidence suite in parallel, `verdict` runs `evidence --rehearsal` across both
  platforms, and only after ordinary CI and the combined verdict both pass does
  `publish` (running none of this repository's code) verify the archive digest
  and config ID, promote `ghcr.io/dashed/thieves-world:<sha>`, and confirm that
  the pushed registry manifest's `.config.digest` matches the tested config ID.
- **Models**: `spock fmt --check` and `spock check` on `spec/`, and the
  statecharts with everystate. The configuration that has the name of the chart
  must hold, and every other must break the rule that its "Breaks" comment
  names.
- **Proofs**: what Kani and Lean prove of the Rust code, and that wrong proofs
  are noticed.
- **Conformance**: the tests in `conformance/` that Linux can run, among them
  those that compare `rules/` with the C++ server. Four machines share them:
  `conformance/suite-part.sh 1 4` runs the first part. The summary of the
  Evidence job says how many ran, and names each test that was left out, with
  the reason.
- **Evidence**: runs whatever became of the others, and fails unless their logs
  show every test and model that `conformance/evidence.tsv` asks for, with the
  outcome it asks for. A new test needs no line there; one that is deleted,
  renamed or ignored does. See "What must have run" in
  [conformance/README.md](conformance/README.md).

When a job fails, the build logs and the servers' logs are kept for 7 days
with the run. Saves and recordings never are: logs and files of a run are
public.

[.github/workflows/try.yml](.github/workflows/try.yml) runs one command on a
branch, started by hand (`gh workflow run try.yml --ref BRANCH -f command=…`).
The default is Linux. Add `-f macos=true` to run a command on a Mac, for
example `-f command="cargo test -p tw --locked --test timeline"` to try
rewind and undo. A run of Try covers just the command you give it. What
goes to `main` needs all of the above.

### What only a Mac checks

Linux exercises the Rust host with synthetic players, including recording,
replay and a change of time. The ordinary launcher offers these features
on macOS. The original C++ server uses a Mac library for them. The
following checks still need a Mac.

- Build with Apple's compiler and `libtwtime.dylib` with both choices of
  [rules](#who-decides-the-rules).
- Launch under confinement, record a game with the chosen executable,
  replay it, rewind and undo with the players' files.
- Run the conformance tests listed as macOS only in the CI summary,
  including all of `conformance/tests/suite/timeline.rs`.

Run everything on a Mac before a release, and after a change to
`runner/native/`, to confinement, time travel, recording or replay in `tw`, to
`conformance/interpose/`, or to the build settings for macOS:

```sh
conformance/evidence.sh   # all tests and models, and a report of what they show
```

### Before a release

A report is about one commit, which its first line names. The commit to release
needs two, and both must say that nothing is missing or wrong:

- **Linux**: the summary of the job Evidence in the CI run of that commit on
  `main`. The run keeps it for 90 days, with the logs that it was made from:

  ```sh
  gh run list --workflow CI --branch main --commit SHA
  gh run download RUN --name evidence   # report.md, and the logs
  ```

- **macOS**: what `conformance/evidence.sh` prints on a Mac with that commit
  checked out. One for a commit that ends in `-dirty` is about files that were
  changed since, and does not count. The proofs are made on Linux only. With the
  logs from there, the Mac also says whether they are whole:

  ```sh
  gh run download RUN --name evidence --dir linux
  conformance/evidence.sh "$(mktemp -d)" linux
  ```

What the Linux report names under "Not shown here" is what still needs the Mac,
and its report must not name any of it.

Neither has the long runs. Do them after a change to what they are about:

```sh
cargo test -p conformance -- --ignored   # anything typed, every command, the old save order
spock check spec/supervisor.slow         # three runs of tw at full size
```

## Event log

For checking `tw serve` against the model in `spec/supervisor.spock`: when the
environment variable `TW_EVENTS` names a file, `tw` appends one JSON object per
line for each supervisor step (lock taken, server started, ready, signals
sent, server ended, restart, lock released). The fields are described in
`runner/src/events.rs`.

## Reset

Stop the server first.

- One character: delete it from the game menu ("Delete this character"), or
  delete `run/lib/players.d/<letter>/<name>` together with any `.tmp` or `.bak`
  beside it, which `tw` would otherwise take for an interrupted save and
  restore.
- Everything: `rm -rf run`. The next `cargo run -- serve` copies a fresh
  `lib/`. This deletes every character made since the first run.
- Builds: `rm -rf build` forces a full rebuild.
