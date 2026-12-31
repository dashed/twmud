"""Player observations from two disposable copies of one generated roster.

No sleep or replacement clock in either game. A queued gold line takes one
turn. Its reply dates what a player saw, including relay and scheduling time.
"""
from bisect import bisect_right
from concurrent.futures import ThreadPoolExecutor, as_completed
from contextlib import ExitStack
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import subprocess
import sys
import time

from play import NAME, enter


SIDES = ("reference", "candidate")
WATCH = (NAME, "Jetbell")
WRITE = ("Bowsun", "Hullsong", "Bayhelm", "Quayside")
PEOPLE = WATCH + WRITE
ANSWERS = 101
SAVES = 16
PULSE_US = 250_000


def roster(port):
    for name in PEOPLE[1:]:
        page = enter(port, name, True)
        page.shown("alias beacon say settingout")
        assert "beacon: say settingout" in page.shown("alias")
        page.socket.close()


def stamp():
    return time.monotonic_ns() // 1000


def balance(page):
    before = page.expect(" in the bank.")
    assert "!!!SAVE FAILED!!!" not in before
    plain = re.sub(r"\x1b\[[0-9;]*m", "", before)
    answer = re.search(r"You carry (\d+) gold and have (\d+)$", plain)
    assert answer, "no complete gold answer"
    return answer.groups()


def login(port, who, second):
    page = enter(port, who, False)
    look = page.shown("look")
    if who == NAME:
        page.displayed(look)
        world = page.shown("world")
        assert f"Start time was: {date(second)} (UTC)" in world
        assert f"Total number of registered players: {len(PEOPLE)}" in world
        assert "bye: wave" in page.shown("alias")
    else:
        assert "beacon: say settingout" in page.shown("alias")
    page.say("gold")
    return page, balance(page)


def date(second):
    return datetime.fromtimestamp(second, timezone.utc).strftime("%a %b %e %H:%M:%S %Y")


def watch(page, money, start):
    begins = stamp()
    for _ in range(ANSWERS):
        page.say("gold")
    offered = stamp()
    heard = []
    for _ in range(ANSWERS):
        assert balance(page) == money
        heard.append(stamp() - begins)
    page.say("alias")
    tail = page.expect("Your aliases:")
    assert " in the bank." not in tail, "duplicate answer"
    return dict(start_us=begins-start, sent_us=offered-begins, heard_us=heard)


def change(page, marker):
    page.say(f"alias beacon say {marker}")
    page.say("alias")
    page.expect(f"beacon: say {marker}")


def save(page, start):
    sent = stamp()
    page.say("save")
    page.expect("Saving.")
    return sent-start, stamp()-sent


def still_theirs(page, money):
    # The failure text can follow the echo. Drain through one more turn.
    page.say("gold")
    assert balance(page) == money


def destinations(markers):
    return [f"{name[0].lower()}/{name.lower()}:{marker}" for name, marker in markers.items()]


def published(prefix, phase, side, markers, start):
    # Observe the actual live files before any of these clients can type
    # another command. The first marker of each batch belongs to Bowsun.
    server = f"{prefix}-{side}-game"
    args = destinations(markers)
    subprocess.run(["docker", "exec", server, "sh", "-euc", """
        folder=$1/lib/players.d
        shift
        for line; do
            grep -aFq "say ${line#*:}" "$folder/${line%%:*}"
        done
    """, "sh", f"/data/{phase}-{side}", *args], check=True, timeout=30)
    return stamp() - start


def exercise(prefix, phase, second, ports, folder):
    with ExitStack() as stack:
        threads = stack.enter_context(ThreadPoolExecutor(max_workers=2*len(PEOPLE)))
        pages = {}
        # Stable connection order on both games. Issue corresponding commands in pairs.
        for who in PEOPLE:
            pair = {side: threads.submit(login, ports[side], who, second) for side in SIDES}
            for side, task in pair.items():
                pages[side, who] = task.result()
                stack.callback(pages[side, who][0].socket.close)
            assert pages[SIDES[0], who][1] == pages[SIDES[1], who][1], "different starting gold"
        for side in SIDES:
            pages[side, NAME][0].say(f"tell {WATCH[1]} the tide is turning")
        for side in SIDES:
            pages[side, WATCH[1]][0].expect("tells you 'the tide is turning'")
        start = stamp()
        watchers = {(s, w): threads.submit(watch, *pages[s, w], start) for s in SIDES for w in WATCH}
        writers = [(s, w) for s in SIDES for w in WRITE]
        samples = {side: [] for side in SIDES}
        for number in range(SAVES):
            markers = {w: f"ferry{i}trip{number:02}" for i, w in enumerate(WRITE)}
            changes = [threads.submit(change, pages[s, w][0], markers[w]) for s, w in writers]
            for task in changes:
                task.result()
            # The first side to answer can be checked immediately, even
            # while the other game still has saves in progress.
            saves = {threads.submit(save, pages[key][0], start): key for key in writers}
            answers, seen = {}, {}
            for task in as_completed(saves):
                key = saves[task]
                answers[key] = task.result()
                side, _ = key
                if all((side, w) in answers for w in WRITE):
                    seen[side] = threads.submit(published, prefix, phase, side, markers, start)
            for s in SIDES:
                end = seen[s].result()
                for w in WRITE:
                    sent, ack = answers[s, w]
                    samples[s].append(dict(sent_us=sent, reply_us=ack, checked_us=end-sent))
            drained = [threads.submit(still_theirs, *pages[key]) for key in writers]
            for task in drained:
                task.result()
        (folder / "final-lines").write_text("".join(line + "\n" for line in destinations(markers)))
        results = {}
        for s in SIDES:
            results[s] = dict(saves=samples[s], watchers=[watchers[s, w].result() for w in WATCH])
        # All six connections are still live. The child, not its launcher
        # or the web relay, is the subject of both memory readings.
        for side in SIDES:
            child = (folder / f"{side}.process").read_text().split()[3]
            assert child.isdecimal()
            process = subprocess.run(["docker", "exec", f"{prefix}-{side}-game", "grep", "-E",
                                      "^Vm(RSS|HWM):", f"/proc/{child}/status"],
                                     check=True, stdout=subprocess.PIPE, timeout=30)
            (folder / f"{side}.playing").write_bytes(process.stdout)
        return results


def distribution(values):
    ordered = sorted(values)
    result = {"n": len(values), "max": ordered[-1]}
    for percent in (50, 95, 99):
        result[f"p{percent}"] = ordered[(len(values)*percent-1)//100]
    return result


def pacing(watcher):
    heard = watcher["heard_us"]
    assert len(heard) == ANSWERS and heard == sorted(heard)
    # First reply fixes the origin. Preserve catch-up and coalesced replies.
    ticks = [heard[0] + i*PULSE_US for i in range(len(heard))]
    drift = [at - tick for at, tick in zip(heard, ticks)]
    late = [max(0, i+1-bisect_right(heard, tick)) for i, tick in enumerate(ticks)]
    return dict(first_us=heard[0], gaps_us=distribution([b-a for a, b in zip(heard, heard[1:])]),
                slip_us=distribution(drift), final_slip_us=drift[-1], overdue_replies=distribution(late))


def summary(folder, side, data):
    events = [json.loads(line) for line in (folder / f"{side}.events").read_text().splitlines()]
    assert [item["event"] for item in events] == [
        "tw_starts", "server_starts", "server_ready", "tw_sends_term", "tw_reaps", "tw_exits"]
    assert [item["lock"] for item in events] == [True] * 5 + [False]
    assert events[4]["exit"] == 0
    stamps = [item["t_ms"] for item in events]
    assert stamps == sorted(stamps)
    fields = (folder / f"{side}.process").read_text().split()
    image, container, tw, server, launch_hash, game_hash = fields
    assert all(int(tw) == e["tw"] for e in events)
    # Every step from launch through reap names this child. Both ends of
    # a clean run identify the first and only launch of this supervisor.
    assert all(int(server) == e.get("server") for e in events[1:5])
    assert events[1].get("run") == events[4].get("run") == 1
    memory = {}
    for when in ("ready", "playing"):
        rows = (folder / f"{side}.{when}").read_text()
        values = {k: int(n) for k, n in re.findall(r"^Vm(HWM|RSS):\s+(\d+) kB$", rows, re.M)}
        assert values["HWM"] >= values["RSS"] > 0
        memory[when] = values
    assert memory["playing"]["HWM"] >= memory["ready"]["HWM"]
    saves = data["saves"]
    assert len(saves) == SAVES * len(WRITE)
    assert all(0 <= one["reply_us"] <= one["checked_us"] for one in saves)
    assert len(data["watchers"]) == len(WATCH)
    pace = [pacing(w) for w in data["watchers"]]
    # The writer load must overlap each queued observer. Keep late samples.
    for w in data["watchers"]:
        a, b = [w["start_us"] + w["heard_us"][i] for i in (0, -1)]
        assert any(a <= one["sent_us"] < b for one in saves)
    return dict(image=image, container=container, tw=launch_hash, game=game_hash,
                preparation_ms=stamps[1]-stamps[0], boot_ms=stamps[2]-stamps[1],
                ready_ms=stamps[2]-stamps[0], shutdown_ms=stamps[4]-stamps[3],
                memory_kib=memory, replies=pace,
                save_reply_us=distribution([a["reply_us"] for a in saves]),
                save_checked_us=distribution([a["checked_us"] for a in saves]))


def report(parent):
    rows = {}
    for phase in ("clean", "recovery"):
        path = parent / phase
        game = json.loads((path / "players.json").read_text())
        assert (path / "seed-log").read_text().strip() == (
            f"{date(game['second'])} :: Reading news, credits, help, info, policy, story motd and imotd.")
        rows[phase] = {"seed": game["second"]}
        for side in SIDES:
            rows[phase][side] = summary(path, side, game[side])
    for side in SIDES:
        a, b = [rows[phase][side] for phase in ("clean", "recovery")]
        assert a["container"] != b["container"]
        assert all(a[k] == b[k] for k in ("image", "tw", "game"))
        b["preparation_minus_clean_ms"] = b["preparation_ms"] - a["preparation_ms"]
    assert rows["clean"]["reference"]["image"] != rows["clean"]["candidate"]["image"]
    assert rows["recovery"]["seed"] > rows["clean"]["seed"]
    rows["workload"] = {
        "watchers": list(WATCH),
        "writers": list(WRITE),
        "answers_per_watcher": ANSWERS,
        "save_rounds_per_writer": SAVES,
        "pulse_us": PULSE_US,
        "units": {
            "preparation_ms": "ms",
            "boot_ms": "ms",
            "ready_ms": "ms",
            "shutdown_ms": "ms",
            "preparation_minus_clean_ms": "ms",
            "memory_kib": "KiB",
            "replies_us": "us",
            "overdue_replies": "count",
            "save_reply_us": "us",
            "save_checked_us": "us",
        },
        "observation_boundary": (
            "client-observed reply pacing and save latency over localhost TCP + web relay; "
            "supervisor lifecycle timestamps from turns.jsonl; child process /proc/<pid>/status "
            "VmRSS/VmHWM; direct in-process pulse-duration histogram is not yet instrumented"
        ),
    }
    print(json.dumps(rows, indent=2, sort_keys=True))


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("the observations require assertions")
    mode, *args = sys.argv[1:]
    if mode == "roster":
        roster(int(args[0]))
    elif mode == "play":
        prefix, phase, second, first, last, folder = args
        ports = dict(zip(SIDES, [int(first), int(last)]))
        result = exercise(prefix, phase, int(second), ports, Path(folder))
        print(json.dumps(dict(second=int(second), **result)))
    elif mode == "report":
        report(Path(args[0]))
    else:
        raise SystemExit("expected roster, play or report")
