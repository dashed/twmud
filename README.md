# Thieves' World MUD

Thieves' World is a text multiplayer game (a MUD). The game server is the C++
program in `src/` and the world and player data are in `lib/`. The `tw` tool in
`runner/` builds the server, runs it on your machine and connects you to it.

You need the Xcode command line tools (`xcode-select --install`, for `make` and
the C++ compiler) and Rust 1.88 or newer.

## Run the server

```sh
cargo run -- serve
```

On the first run, `tw` builds the server (`make -C src`, with output in
`run/logs/build.log`), copies `lib/` to `run/lib`, then starts the server on
127.0.0.1 port 6000 and keeps it running:

- a reboot from inside the game restarts it;
- a crash restarts it after 5 seconds, but 5 crashes within 10 minutes stop `tw`;
- a shutdown from inside the game stops `tw`.

The server's output goes to `run/logs/server.log`; the terminal only shows status.

Ctrl-C stops the server cleanly: it saves every connected character, then
exits. A second Ctrl-C kills it at once, losing play since each character's last save.

Options: `--port N` (the server also uses N+1 for its `who` service),
`--bind 0.0.0.0` to let other machines connect, and `--dir DIR` to keep the
runtime somewhere other than `run/`.

## Connect

In another terminal:

```sh
cargo run -- connect
```

Type a new name to create a character; new characters don't need a god's
approval. Passwords are not echoed. In the game, `quit` saves your character
and returns to the menu, where `0` disconnects. Ctrl-D or Ctrl-C closes the
client at any time. Add `--port N` if the server runs on another port.

Any telnet or MUD client also works: host 127.0.0.1, port 6000.

## Where characters live

Each character is one file, `run/lib/players.d/<first letter>/<name>`.
Characters with god powers are also copied to `run/lib/gods.d/`.

`tw serve` copies `lib/` only when `run/lib` does not exist, so later runs, and
later changes to `lib/` in the repository, never touch your characters. `run/`
is ignored by git. To back up, copy `run/lib` while the server is stopped.

To check that save files are intact:

```sh
cargo run -- check-saves                 # run/lib/players.d and run/lib/gods.d
cargo run -- check-saves lib/players.d   # or any directory
```

It prints only character names and their status, never the passwords or
hostnames stored in the files, and exits with an error if any save is damaged.
Two of the historical saves in `lib/players.d` (`k/krin` and `m/maxx`) are
truncated.

## Reset

Stop the server first.

- One character: delete it from the game menu ("Delete this character"), or
  delete `run/lib/players.d/<letter>/<name>` and its `.bak`.
- Everything: `rm -rf run`. The next `cargo run -- serve` copies a fresh
  `lib/`. This deletes every character made since the first run.
