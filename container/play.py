#!/usr/bin/env python3
"""Play through `tw web` as a browser behind the proxy would: see container/smoke.sh.

play.py PORT new     nobody plays without the proxy's header; a new character is made and saved
play.py PORT again   the character is still there, and has its password
"""

import base64
import os
import socket
import sys
import time

HOST = "mud.example.org"
NAME, PASSWORD = "Dockhand", "secret1"
PATIENCE = 30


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
        until = time.time() + PATIENCE
        while text not in self.text:
            assert time.time() < until, f"no {text!r} in {self.text[-300:]!r}"
            self.read()
        self.text = self.text.split(text, 1)[1]

    def say(self, line):
        body = b"L" + line.encode()
        mask = os.urandom(4)
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(body))
        self.socket.sendall(bytes([0x81, 0x80 | len(body)]) + mask + masked)

    def answer(self, *steps):
        for prompt, line in steps:
            self.expect(prompt)
            self.say(line)


def main():
    port, phase = int(sys.argv[1]), sys.argv[2]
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
    page.say("save")
    page.expect("Saving.")
    print(f"{phase}: played as {NAME}")


main()
