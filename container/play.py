#!/usr/bin/env python3
"""Play through `tw web` as a browser behind the proxy would: see container/smoke.sh.

play.py PORT new SEEN     nobody plays without the proxy's header; a new character is made and saved,
                          and what they are, have, wear and say is written to the file SEEN
play.py PORT again SEEN   the character is still there, has its password, and is the same
"""

import base64
import json
import os
import re
import socket
import sys
import time

HOST = "mud.example.org"
NAME, PASSWORD = "Dockhand", "secret1"
PATIENCE = 30
TRIES = 10


# What a browser, Traefik and Authentik send besides: many headers, some of them long.
PROXY = [f"X-Authentik-Extra-{i}: {'x' * 40}" for i in range(28)]
PROXY += ["X-Authentik-Jwt: " + "t" * 6000, "Cookie: session=" + "c" * 6000]


def request(port, path, *headers):
    s = socket.create_connection(("127.0.0.1", port), timeout=PATIENCE)
    lines = [f"GET {path} HTTP/1.1", f"Host: {HOST}", *PROXY, *headers, "", ""]
    s.sendall("\r\n".join(lines).encode())
    head = b""
    while b"\r\n\r\n" not in head:
        piece = s.recv(1)
        if not piece:
            break
        head += piece
    return s, int(head.split()[1])


def open_game(port, *headers):
    key = base64.b64encode(os.urandom(16)).decode()
    return request(port, "/ws", f"Origin: https://{HOST}", "Upgrade: websocket",
                   "Connection: Upgrade", "Sec-WebSocket-Version: 13",
                   f"Sec-WebSocket-Key: {key}", *headers)


class Page:
    """The page's end of the WebSocket: text frames only, each shorter than 126 bytes."""

    def __init__(self, port):
        self.socket, status = open_game(port, "X-Signed-In: smoke")
        assert status == 101, status
        self.text = ""
        self.offers = 0
        self.frames = []

    def take(self, n):
        data = b""
        while len(data) < n:
            piece = self.socket.recv(n - len(data))
            assert piece, f"closed after {self.text[-300:]!r}"
            data += piece
        return data

    def read(self):
        first, length = self.take(2)
        if length == 126:
            length = int.from_bytes(self.take(2), "big")
        elif length == 127:
            length = int.from_bytes(self.take(8), "big")
        body = self.take(length).decode()
        if first & 15 != 1:
            return
        if body[0] in "TX":
            self.text += body[1:]
        elif body == "S":
            self.offers += 1
        elif body[0] == "G":
            self.frames.append(body[1:])

    def displayed(self, look):
        # The relay has already accepted the game's offer. Look and save
        # have followed the first panels, even with separate socket reads.
        assert self.offers == 1
        frames = [frame.split(" ", 1) for frame in self.frames[:3]]
        assert [kind for kind, _ in frames] == ["Char.Name", "Room.Info", "Char.Vitals"]
        name, room, points = [json.loads(body) for _, body in frames]
        assert name["name"] == NAME
        assert type(room["num"]) is int and room["name"] in "\n".join(look), (room, look)
        # A pulse can change the meters while this command is on its way.
        score = "\n".join(self.shown("score"))
        def reads(v):
            hp, mana, move = [f"{v[key]}({v['max' + key]})" for key in ("hp", "mana", "move")]
            return f"You have: {hp} hit, {mana} mana and {move} move points." in score
        fresh = (json.loads(frame.split(" ", 1)[1]) for frame in self.frames[3:]
                 if frame.startswith("Char.Vitals "))
        assert reads(points) or any(map(reads, fresh)), (points, score)

    def expect(self, text):
        """Wait for a text. What came before it."""
        until = time.time() + PATIENCE
        while text not in self.text:
            assert time.time() < until, f"no {text!r} in {self.text[-300:]!r}"
            self.read()
        before, self.text = self.text.split(text, 1)
        return before

    def say(self, line):
        body = b"L" + line.encode()
        mask = os.urandom(4)
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(body))
        self.socket.sendall(bytes([0x81, 0x80 | len(body)]) + mask + masked)

    def shown(self, command):
        """What a command shows, without colors, prompts and what the clock changes. The save
        after it marks the end."""
        self.say(command)
        self.say("save")
        text = re.sub(r"\x1b\[[0-9;]*m", "", self.expect("Saving."))
        lines = [re.sub(r"^[^<\[]*> ?", "", line).strip() for line in text.splitlines()]
        clock = ("You have been alive for", "It's your birthday")
        return [line for line in lines if line and not line.startswith(clock)]

    def steady(self, command):
        """What a command shows twice in a row. Somebody may shout or come in while one is read."""
        before = None
        for _ in range(TRIES):
            now = self.shown(command)
            if now == before:
                return now
            before = now
        raise AssertionError(f"{command!r} shows something else each time: {now}")

    def answer(self, *steps):
        for prompt, line in steps:
            self.expect(prompt)
            self.say(line)


OTHER = "Dockbell"


def enter(port, name, new):
    page = Page(port)
    if new:
        page.answer(("known? ", name), ("(Y/N)? ", "y"), ("Give me a password for ", PASSWORD),
                    ("retype password: ", PASSWORD), ("1) ", "1"), ("ale", "m"),
                    ("Class:  ", "1"), ("Behavior:", "1"), ("Hit Enter", ""))
    else:
        page.answer(("known? ", name), ("Password: ", PASSWORD))
    page.answer(("PRESS RETURN: ", ""), ("Pick one: ", "1"))
    return page


def together(page, port):
    # The second visitor is created through the ordinary menu in this disposable copy.
    other = enter(port, OTHER, True)
    other.shown("look")
    page.say(f"tell {OTHER} the ferry waits")
    other.expect("tells you 'the ferry waits'")
    other.say("reply the tide turns")
    page.expect("tells you 'the tide turns'")


def check_manual_save(page, marker):
    # The game says "Saving." before it writes, then reports any failure.
    # Ask for the new alias without saving a second time or disconnecting.
    page.say("alias")
    answer = page.expect(marker)
    assert "!!!SAVE FAILED!!!" not in answer, f"manual save refused for {marker}"


def main():
    port, phase, seen = int(sys.argv[1]), sys.argv[2], sys.argv[3]
    assert request(port, "/")[1] == 200, "the page"
    assert open_game(port)[1] == 403, "a game without the proxy's header"
    page = enter(port, NAME, phase == "new")
    look = page.shown("look")
    if sys.argv[4:5] == ["--panels"]:
        page.displayed(look)
    if phase == "new":
        for command in ["put bread bag", "wear helmet", "wear shield", "alias hail say Well met", "alias bye wave"]:
            page.shown(command)
    commands = ["attribute", "inventory", "equipment", "look in bag", "alias"]
    now = {command: page.steady(command) for command in commands}
    # What they carry turns around with each login.
    for command in ["inventory", "look in bag"]:
        now[command] = sorted(re.sub(r"^\[ *\d+\] ", "", line) for line in now[command])
    if phase == "new":
        print(json.dumps(now, indent=1))
        assert all(now.values()), "a command showed nothing"
        if sys.argv[4:5] == ["--panels"]:
            # The same failed put or wear before and after a handoff would also agree.
            assert now["look in bag"].count("a load of bread") == 1, now
            heads = [line for line in now["equipment"] if line.startswith("[ 6] <worn on head>")]
            assert len(heads) == 1 and "helmet" in heads[0], now
            assert "hail: say Well met" in now["alias"] and "bye: wave" in now["alias"], now
        with open(seen, "w") as file:
            json.dump(now, file)
    with open(seen) as file:
        before = json.load(file)
    if phase in ("change", "kept", "returned"):
        aliases = before["alias"].copy()
        aliases[aliases.index("bye: wave")] = "bye: nod" if phase == "returned" else "bye: smile"
        if phase == "change":
            assert now == before, f"it was {before}, and is {now}"
            page.shown("alias bye smile")
            if sys.argv[5:] == ["together"]:
                check_manual_save(page, "bye: smile")
            now["alias"] = page.steady("alias")
        before["alias"] = aliases
    assert now == before, f"it was {before}, and is {now}"
    if sys.argv[4:5] == ["--panels"] and phase in ("new", "change"):
        idea = "a ferry at the ford" if phase == "new" else "a landing for the ferry"
        answer = page.shown(f"idea {idea}")
        assert any("Ok. Thanks." in line for line in answer), answer
    if sys.argv[5:] == ["together"]:
        assert phase == "change"
        together(page, port)
        print("both players exchanged messages")
    elif sys.argv[5:] == ["return"]:
        # This is the C++ launch on the trial after Rust has saved the first edit.
        # The next Rust game must find this new line on the very same copy.
        assert phase == "kept"
        page.shown("alias bye nod")
        check_manual_save(page, "bye: nod")
        print("the reference saved the return")
    elif sys.argv[5:]:
        action, = sys.argv[5:]
        assert phase == "kept" and action in ("crash", "reboot", "resumed")
        other = enter(port, OTHER, False)
        other.shown("look")
        if action == "crash":
            other.shown("alias fog wave")
            check_manual_save(other, "fog: wave")
        aliases = other.steady("alias")
        assert "fog: wave" in aliases, aliases
        if action == "reboot":
            other.say("shutdown reboot")
            page.expect(f"Reboot by {OTHER}.")
        print(f"second player checked {action}")
    print(f"{phase}: played as {NAME}")


if __name__ == "__main__":
    main()
