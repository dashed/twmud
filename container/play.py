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
        if first & 15 == 1 and body[0] in "TX":
            self.text += body[1:]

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


def main():
    port, phase, seen = int(sys.argv[1]), sys.argv[2], sys.argv[3]
    assert request(port, "/")[1] == 200, "the page"
    assert open_game(port)[1] == 403, "a game without the proxy's header"
    page = Page(port)
    if phase == "new":
        page.answer(("known? ", NAME), ("(Y/N)? ", "y"), ("Give me a password for ", PASSWORD),
                    ("retype password: ", PASSWORD), ("1) ", "1"), ("ale", "m"),
                    ("Class:  ", "1"), ("Behavior:", "1"), ("Hit Enter", ""))
    else:
        page.answer(("known? ", NAME), ("Password: ", PASSWORD))
    page.answer(("PRESS RETURN: ", ""), ("Pick one: ", "1"))
    page.shown("look")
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
        with open(seen, "w") as file:
            json.dump(now, file)
    with open(seen) as file:
        before = json.load(file)
    assert now == before, f"it was {before}, and is {now}"
    print(f"{phase}: played as {NAME}")


main()
