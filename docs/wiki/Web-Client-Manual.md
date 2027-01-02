# Web Client Manual

The Thieves' World browser client (`tw web`) turns a standard web browser into a rich MUD interface with ANSI color rendering, live hit/mana/move meters, an auto-mapping atlas with four visual styles, click-to-walk navigation, a 3D miniature diorama of your current room, a 3D character sheet showing live equipment and active effects, accessible motion controls, and resilient Server-Sent Events (SSE) reload recovery.

> **Navigation:** [Home](Home.md) · [Getting Started](Getting-Started.md) · **Web Client Manual** · [Command Reference](Command-Reference.md) · [Combat and Equipment](Combat-and-Equipment.md) · [World and Zones](World-and-Zones.md) · [Glossary](Glossary.md)

---

## Launching and Access Modes

### Local Play (Single Machine)

Start the game server (`cargo run -- serve`), then start the web client in a second terminal:

```sh
cargo run -- web
```

Common options:
- `--port N` — port for the browser page (default: `6002`)
- `--game-port N` — port of the game server on `127.0.0.1` (default: `6000`)

`tw web` prints a local URL containing a 64-character hex access key in its fragment:

```text
http://127.0.0.1:6002/#k=<64-hex-characters>
```

Open that full URL in your browser. Security details for local mode:
- `tw web` listens only on `127.0.0.1` and refuses requests whose `Host` is not `127.0.0.1:<port>` or `localhost:<port>`, requests from another `Origin` / cross-site `Sec-Fetch-Site`, or game requests lacking the key.
- Because the key is placed in the URL fragment (`#k=...`), browsers never send it in the initial page request. On load, the page stores the key in `sessionStorage` (`tw.key`) for same-tab reloads, removes `#k=...` from the address bar via `history.replaceState`, and sends it in the `X-Tw-Key` request header when opening `/events` or posting to `/command`.

### Hosted / Reverse-Proxy Play (Multi-User)

For public or shared servers behind an authenticating HTTPS reverse proxy (such as Traefik with Authentik):

```sh
cargo run -- web \
  --bind 0.0.0.0 \
  --public-url https://mud.example.org \
  --user-header X-authentik-username
```

- Players simply open `https://mud.example.org` and sign in via the proxy—no `#k=` key is required.
- `tw web` enforces the public `Host` and `Origin` and refuses any game request missing the configured user header (so if the proxy stops requiring authentication, everyone is shut out).
- Up to **16 simultaneous games** (and 64 concurrent HTTP connections) can run through one `tw web` instance. Every response also sends a strict Content Security Policy forbidding inline scripts, framing, and external resource loading.

---

## Interface Overview

### Top Bar

- **Title (`Thieves' World`)** and **Character Name button** (appears once you enter the game): Click your character's name to open the [3D Character Sheet](#3d-character-sheet-equipment-and-effects)—this works even when the map sidebar is hidden.
- **Connection Status:** Shows `Connecting…`, `Connected`, `Reconnecting…`, `Not connected`, or `No key`. When disconnected, a **Connect again** button appears.
- **Map button:** Shows or hides the map/location panel. Your preference is saved in `localStorage` (`tw.map-shown`).
- **Theme button:** Cycles through **`Auto`** (follows your OS color scheme), **`Dark`**, and **`Light`**, persisted in `localStorage` (`tw.theme`).

### Vitals Strip

While you are playing a character, a compact vitals bar displays live **Hits**, **Mana**, and **Moves** meters from GMCP `Char.Vitals`. Any meter below **25%** is visually highlighted as low.

### Game Output and Command Line

- **ANSI Colors and Login Styling:** The output pane renders the game's Latin-1 ANSI SGR colors safely as text nodes (never raw HTML) and adds helpful highlighting to the plain-text login, character creation, and menu screens. (If an older character has colors turned off in-game, type `color`.)
- **Scrollback:** Keeps up to **3,000 lines**. Scrolling upward pauses auto-scrolling and reveals a **Latest ↓** button to jump back to the bottom and refocus the command line.
- **Command Input:**
  - Supports lines up to 1,000 characters in the input box (up to 4,096 bytes on the wire).
  - Keeps a **200-command history** navigated with `ArrowUp` and `ArrowDown`.
  - Pressing `Escape` clears the current input line (when not auto-walking).
  - Typing any printable character anywhere outside another input, button, open dialog, or focused map/3D canvas automatically focuses the command line.
  - On mobile devices, the page uses `window.visualViewport` (`--play-height`) so the on-screen keyboard does not hide the command prompt or open sheets.
- **Password Privacy:** Whenever the game disables echo (`E0`, such as during login or `chpwd`), the input switches to `type="password"`, displays `"Password (not shown, not kept)"`, clears on disconnect/pause, and **never** records the password in command history.

### Location Header (Map Sidebar)

Above the map/3D stage, the location header shows:
- Current **zone** and **room name** (or `Not in the game` / `You cannot see where you are`)
- **Visible exits** with door names and closed status (e.g., `Exits: north (door, closed), east, down`)
- **Edit room note** pencil button (opens Room Details focused on the note input for your current room)
- **Stop** button (shown while auto-walking; shortcut `Escape`)
- **Expand / Done** button (expands the map or 3D room to fill the screen; `Done` or `Escape` restores the text pane)
- **Room marks** (`Dangerous` and/or your room note) and **remembered-way offers** (`From there`, `Anywhere`, `No`)

---

## The Interactive Atlas (Auto-Mapper)

As you walk through the world, `tw web` listens to GMCP `Room.Info` messages and draws an atlas of every room you have visited and every exit you have seen.

### How Rooms Are Placed and Stored

- **North is always up.** Each newly discovered room is placed one step in the direction you walked from the room you just left.
- **Non-grid worlds:** Because Thieves' World contains twisted exits, one-way drops, and overlapping zones, if a room's natural grid cell is already occupied, it is placed at the nearest free cell and its exit is drawn **dashed and bent**.
- **Multiple Areas (`parts`):** Arriving at a room with no exit from any mapped room (for example, via recall, teleport, death, or a coach) starts a separate **Area** with its own coordinate grid. Switch between areas in **Map options → Area**.
- **Levels (`z`):** Exits `up` and `down` place rooms on separate vertical levels (`Level 0`, `Level +1`, `Level −1`, etc.).
- **What Cannot Be Mapped:** Dark rooms (where you cannot see), secret doors the server does not report, and maze rooms that look alike (the server omits room numbers for indistinguishable maze rooms; the sidebar notes `"These rooms look alike: the map cannot place this one."`).
- **Browser Persistence and Limits:** Maps are stored per character in `localStorage` (`tw.map.1.<name>`), retaining up to **6 characters** and up to **3,000 rooms per character** (when trimming, oldest un-marked rooms are dropped first so rooms with notes or danger marks are preserved longest). Notes allow up to **200 characters**, and each room can store up to **8 remembered non-exit ways**. Your equipment and active effects are **never** saved to `localStorage`.

### Map Styles (`Plain`, `Illustrated`, `Relief`, `Tabletop`)

Open **Map options** (the stacked-layers button on the map) to choose from four rendering styles. Your choice is saved in `localStorage` (`tw.map-style`), and switching styles preserves your current viewport center and zoom:

| Style | Visual Presentation | Best For |
|---|---|---|
| **`Plain`** | Clean rectilinear grid of room boxes and exit links with no background scenery textures and no sky/weather overlays. | Maximum contrast, minimal visual noise, or low-power devices. |
| **`Illustrated`** *(default)* | Rectilinear grid with repeating ink-style terrain textures tucked between roads and crisp 16×16 landmark icons (inns, shops, guilds, temples, gates, fountains, portals). | Fast readability with clear terrain and landmark cues. |
| **`Relief`** | Rectilinear grid where each room sits on a raised tile bearing a colored 24×24 miniature terrain or landmark piece, using alternating silhouettes (such as `hall`/`inside`, `street`/`city`, `oak`/`forest`, `knoll`/`hills`) so long stretches keep visual landmarks. | Rich miniature clarity while keeping a strict compass grid. |
| **`Tabletop`** | Winding organic board projection (`tabletop.js`) where roads curve gracefully across hand-drawn countryside patches and octagonal or rotunda stone chambers. Your character is rendered as a **red-cloaked traveler** miniature whose token rim takes the color of your primary active effect (a **Danger** mark always takes precedence). Exit compass directions remain true—follow the drawn roads between tokens to see connections. | Immersive board-game atmosphere and visual exploration. |

### Terrain, Sky, and Weather

- **Observed Terrain:** As you visit rooms, the map records the server-reported terrain (`type` and `outdoors`, matching the in-game `terrain` command) across 12 sector types: `inside`, `city`, `field`, `forest`, `hills`, `mountain`, `water`, `river`, `air`, `underwater`, `desert`, and `sky`. Inspect any room to read its terrain and indoor/outdoor status. On older maps or generic `"inside"` sectors, room and zone names can still suggest cave, ruins, or sky illustrations.
- **Live Sky and Weather:** In outdoor rooms, the server reports four light phases (`dawn`, `day`, `dusk`, `night`) and six weather states (`clear`, `cloudy`, `rain`, `snow`, `storm`, `blizzard`). Conditions update live even while you stand still and appear in your current room's details sheet. Sky state belongs only to the live visit and is never saved to the map. `Plain` style hides weather effects; pausing animations or enabling system Reduce Motion freezes raindrops and snowflakes in place.

### Map Key and Symbols

| Symbol / Visual | Meaning |
|---|---|
| **Bright circle** (or **red-cloaked traveler** in `Tabletop`) | Your current location |
| **Green room / sign** | Room in another zone (zoom in to read zone signs placed along ways into neighboring zones) |
| **`▲` / `▼`** | Exits leading up or down |
| **Short stub with circle end** | Exit leading to an unvisited room, another level, or another map area |
| **Arrowhead on exit** | One-way exit (does not lead back in the opposite direction) |
| **Dashed, bent line** | Indirect or displaced exit that does not align with a single grid step |
| **Bar across exit** | Door (**red** when closed) |
| **Small dot on corner** | Room has a player note |
| **Small diamond on corner** | Room has a remembered non-exit way (command or automatic ride) |
| **Dashed room outline** | No known safe route from your current room (for example, blocked by dangerous rooms or one-way exits such as the Portal of Creation) |
| **`!` mark** | Dangerous room (never entered by auto-walk) |
| **Blue / Copper ghost rooms** | Adjacent level above (**blue**) and below (**copper**) when **Show adjacent levels** is enabled |

### Map Controls, Gestures, and Keyboard Shortcuts

| Action | Mouse / Touch | Toolbar / Keyboard (with map focused) |
|---|---|---|
| **Pan map** | Drag | `ArrowUp`, `ArrowDown`, `ArrowLeft`, `ArrowRight` |
| **Zoom in / out** | Mouse wheel or two-finger pinch | `+` / `=` and `-`, or **Zoom in / out** buttons |
| **Re-center on you** | — | `C` or `Home`, or **Crosshair** button |
| **Change level** | — | `PageUp` / `PageDown`, or **Map options** level arrows |
| **Walk to a room** | **Mouse:** left-click room<br>**Touch:** tap room → **Walk here** | — |
| **Inspect a room** | **Mouse:** right-click room<br>**Touch:** tap or press-and-hold (500 ms) | **Map options → Inspect a room**, or pencil button for current room |
| **Expand / collapse map** | — | **Expand / Done** button, or `Escape` to collapse |
| **Map options** | — | **Layers** button (also shows current level badge when multi-level) |
| **Show adjacent levels** | — | **Map options → Show adjacent levels** switch (saved as `tw.map-floors`) |

---

## Auto-Walking, Notes, and Danger Marks

### Click-to-Walk Safety

Clicking a room with a mouse (or choosing **Walk here** from Room Details on touch screens) computes the safest low-cost path from your current room and walks it **one step at a time**:

- **Verified every step:** The walker waits for the server to confirm arrival in the expected room before sending the next step (4-second step timeout; 40-second timeout when riding an automatic transport).
- **Never explores blindly:** The walker only traverses rooms you have previously visited and **never walks into or through any room marked Dangerous**.
- **Smart door handling:** Closed doors along the path are opened automatically (`open <door> <direction>`) unless a short open detour exists. If a door fails to open (for instance, because it is locked), the walker stops, remembers that the door was stuck during this session, and routes around it on subsequent walks whenever another path exists.
- **Instant cancellation:** Click **Stop**, press `Escape`, or type any command of your own to halt walking immediately. Marking any upcoming room on your route as dangerous also stops the walk.

### Room Details, Notes, and Death Auto-Marking

Right-click a room (or tap it on touch, or click the **pencil icon** beside your current room name) to open **Room Details**:
- View its zone, name, terrain, live sky/weather (for your current room), and exits.
- Add or edit a personal **Note** (up to 200 characters; press `Enter` to close).
- Toggle **Dangerous · avoid on walks**.
- Review or **Forget** any remembered non-exit ways attached to that room.

Whenever the game reports that you died (GMCP `Char.Died`), `tw web` **automatically marks the room where you died as Dangerous** so you will not accidentally walk back into it unprepared.

### Automatic Rides, Commands, and Recall

Not every transition uses a standard compass exit:
- **Rooms that carry you on:** Transport rooms such as the **Sanctuary Coach** (and roughly 260 similar rooms) move you automatically without typing a direction. The map detects and remembers these rides automatically; during an auto-walk, it boards and waits (`Waiting to be carried on.`) for up to 40 seconds.
- **Typed movement commands:** When a single command you typed (such as entering a portal or casting a movement spell—excluding unpredictable commands like `flee` or `goto`) takes you to another mapped room without a known exit, an offer banner appears:
  - **From there:** Allow the map to type that command when leaving that specific room.
  - **Anywhere:** Treat the command as your **recall** (used only when no ordinary walkable route leads to the destination, since recalls spend a scroll or mana).
  - **No:** Decline for the rest of this visit.

You can remove any remembered ride, room command, or recall at any time from **Room Details → Forget**.

---

## 3D Miniature Room View

Click the **`3D`** button in the map toolbar (available whenever your current room can be placed on the map) to inspect an interactive 3D miniature diorama of the room you are standing in. Click **`Map`** (or press `Escape` when focus is not in the command input) to return to the 2D atlas.

What the 3D room shows:
- **True-to-game layout cues:** Compass paths and doorways follow the exits you can see, **red bars** indicate closed doors, **stairs up** and a **hatch down** reflect vertical exits, and terrain/landmarks/lighting/weather come from live GMCP data when available.
- **Your live miniature:** The same 3D figure from your Character Sheet stands at the center of the plinth, wearing your visible equipment and surrounded by your active effect auras.
- **Purely visual:** Rotating or zooming the diorama **never** turns or moves your character in the game. Unplaceable rooms (such as dark rooms or unnumbered mazes) have no 3D miniature.
- **Reload memory:** Whether you had the 3D room open is remembered across a same-tab reload (`sessionStorage` key `tw.room`).

### 3D Room Controls

| Action | Mouse / Touch | Buttons / Keyboard (with 3D canvas focused) |
|---|---|---|
| **Rotate & tilt** | Drag | `ArrowLeft`, `ArrowRight`, `ArrowUp`, `ArrowDown`, or **Rotate left / right** (45° steps) |
| **Zoom in / out** | Mouse wheel or pinch | `+` / `=` and `-`, or **Zoom in / out** buttons |
| **Face north** | — | Click the rotating **Compass (`N`)** button |
| **Reset camera** | — | `C` or `Home`, or **Crosshair** button |
| **Fullscreen** | — | **Expand / Done** button |

---

## 3D Character Sheet (Equipment and Effects)

Click **your character's name** in the top bar at any time while playing—even if the map panel is hidden—to open the **Character Sheet** dialog.

### Live 3D Character Miniature

- Renders your character on a detailed pedestal using the same 3D figure shown in the 3D room.
- **Equipment silhouettes and colors** are drawn from the visible item names the game reports: try `wear helmet` and `remove helmet` with your starting dwarven mining helmet to see it appear and vanish in real time. Distinct item types (such as a silver sword vs. a staff, cloaks, shields, boots, and lamps) change appearance and material color based on their names.
- **Visual effect motifs:** Active spells, skills, and conditions add distinct layered visual cues—for example, **wings** for flight, a **halo** for sanctuary/bless/life protection, **fire/frost/venom/ward/veil/speed/hex/growth/spark** auras, and a blindfold cue when blinded.
- **Portrait controls:** Drag or pinch on the canvas, use the five portrait buttons (**Rotate left**, **Zoom out**, **Reset camera**, **Zoom in**, **Rotate right**), or focus the canvas and use Arrow keys, `+`/`-`, and `C`/`Home`.

### Active Effects and Equipment Lists

- **Effects:** Lists each active effect by name and source (**Condition**, **Spell**, **Skill**, or a combination when both apply). While the sheet is open, newly started and ended effects are announced via an accessible status region. If the server indicates more effects exist than fit in the GMCP message (`more: true`), the sheet displays `Type “affects” for the full list.`
- **Equipment:** Displays every occupied slot out of the game's **19 numbered slots** (`Light` through `Loaded`). The two neck slots are labeled **`Neck [3]`** and **`Neck [4]`** to match the in-game `equipment` command—so you can type `remove 4` directly to unequip the second neck slot.
- **Privacy and accuracy:**
  - Items you cannot identify read **`Something`** and add nothing to the 3D figure.
  - If your character cannot inspect equipment, the panel reads `Equipment unavailable`.
  - The sheet never exposes bag contents, item vnums, remaining effect durations, or spell strengths, and is **never saved** to browser storage.

---

## Animations and Motion Accessibility

One unified motion controller governs map step-hop transitions (280 ms curve-following movement between directly connected rooms), 2D weather/scenery animations, and both 3D miniature canvases (targeting 24 fps with adaptive frame pacing on slower devices):

- **Manual Toggle (`tw.animations`):** Turn animations on or off from **Map options → Animations**, or click the floating **Pause / Resume animations** button in the map toolbar or the Character Sheet header. Your choice is persisted in `localStorage` under `tw.animations` (`"1"` enabled, `"0"` paused) and automatically synced across open tabs.
- **OS Reduce Motion (`prefers-reduced-motion: reduce`):** When your operating system requests reduced motion, `tw web` automatically turns animations off, disables the switch with the label **`Animations off · Reduce Motion`**, hides the pause/resume buttons, freezes rain and snow, and draws clean resting poses for the 3D miniatures while keeping full interactive drag, rotate, and zoom responsiveness.
- **Automatic Power Saving:** Animations automatically pause whenever the browser tab is hidden, cached via `pagehide`, covered by a modal dialog, or scrolled out of view.

---

## Connection Reliability and SSE Same-Tab Reload Recovery

`tw web` uses **Server-Sent Events (SSE)** for game output (`POST /events`, `text/event-stream` with a 10-second `:ping` keepalive) paired with serialized `POST /command` requests for input—designed specifically so refreshing your browser tab or riding out a brief network hiccup does **not** kick your character out of Thieves' World.

### How Same-Tab Reload Recovery Works

1. **Session Lease (60-Second Grace Period):** When your tab connects, `tw web` assigns the underlying MUD telnet connection a 64-character hex session ID (`X-Tw-Session`) and a monotonically increasing writer turn (`X-Tw-Turn`), saved in the tab's `sessionStorage` as `tw.session`.
2. **Surviving a Browser Refresh:** If you reload the page (`navigation.type === 'reload'`), the freshly loaded document reads `tw.session`, increments the turn number, and reattaches to the live MUD connection—as long as it reconnects within the **60-second grace period** after the previous stream detached.
3. **Clean Snapshot on Reload:** Because a reloaded document starts with a fresh screen and empty panel state, `tw web` sends a clean snapshot containing up to **32 KiB** of recent game text, re-announces GMCP (`S`) so the page fetches fresh `Char.Name`, `Char.Vitals`, `Char.Appearance`, and `Room.Info` state, and restores the exact password-echo mode (`E0`/`E1`). Stale historical events (such as an older `Char.Died` or past room steps) are never replayed into a reloaded document.
4. **Tab Isolation:** Opening the page in a **new tab** (even one that inherits `sessionStorage` from its opener) is not a `reload`, so it starts a fresh game session rather than stealing your active tab's game.

### Transient Network Drops, `Last-Event-ID`, and Input Safety

- **Automatic Reconnect:** If a stream goes silent for 30 seconds, drops mid-read, or receives a retryable HTTP status (`5xx`, `408`, or `429`), the status switches to `Reconnecting…` and retries with exponential backoff (starting at 300 ms, capped at 5 s, up to **45 seconds** total patience).
- **Exact Replay via `Last-Event-ID`:** Within the same document, the client sends `Last-Event-ID` so the server replays only the exact missed events from its bounded history buffer (up to **256 KiB** or **1,024 messages**). If too much output arrived during the outage and a gap occurred, the server automatically sends a fresh snapshot and the page notes `Some output was missed. Showing recent game text.`
- **Back/Forward Cache (`bfcache`):** Navigating away and back parks the stream cleanly on `pagehide` (`event.persisted`) and reattaches automatically on `pageshow`.
- **Never Resends Ambiguous Input:** Commands are sent one at a time in strict order (`X-Tw-Ordinal`, queue limit 64, 12-second per-command timeout). Because a lost HTTP response cannot prove whether the MUD server already acted on your command, **`tw web` resumes output but never automatically resends an unconfirmed command** (notifying you: `The last command may have reached the game. It will not be repeated.`). Auto-walking also stops immediately on pause so you never walk blind.

### Common Connection Messages

| Status / Message | Cause and What to Do |
|---|---|
| `No key` | Local `tw web` was opened without `#k=<key>`. Copy and open the full address printed by `tw web`. |
| `Access to the game was refused. Sign in again.` (`403`) | Access key mismatch or expired proxy login. Reload and sign in again. |
| `This game is open in another page.` / `This game continued in another page.` (`409`) | A newer turn took over the session in another page/tab. Continue in the newer page or click **Connect again** to start a new connection. |
| `The previous game is no longer available.` (`410`) | More than 60 seconds elapsed while detached, or the game server closed the session. Click **Connect again** (your character will have auto-saved or returned to the menu as usual). |

---

## GMCP Messages Used by the Client

For players curious about how the web client stays in sync—or using third-party GMCP-capable MUD clients—the server negotiates GMCP (`Core.Hello`, `Core.Supports.Set ["Char 1","Room 1"]`) and emits:

- **`Char.Name`** — identifies the logged-in character (and resets on logout/menu).
- **`Char.Vitals`** — live `hp`/`maxhp`, `mana`/`maxmana`, `move`/`maxmove`.
- **`Char.Appearance`** — live numbered `equipment` slots (`0`–`18`, `null` for unidentifiable items), `states` flag words, `effects` (`name` and `kind`: `spell` or `skill`), and `more` flag.
- **`Char.Died`** — room number where your character died (when known).
- **`Room.Info`** — room `num` (or `null` in indistinguishable mazes), `name`, `zone`, visible `exits` (with door name and `closed` state), optional `terrain` (`type`, `outdoors`), and live outdoor `sky` (`light`, `weather`).

---

*Need to look up an in-game command or spell? Continue to the [Command Reference](Command-Reference.md), [Combat and Equipment](Combat-and-Equipment.md), or [Getting Started](Getting-Started.md).*
