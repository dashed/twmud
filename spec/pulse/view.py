"""Draws Pulse.tla: what one player reads in a pulse, and what a client that does not read costs.

The game is drawn for a client that takes all its text, part by part. For one that does not, all
the parts of a pulse are one box, because the player has no share in them.
"""

_READS = "The client has taken all that it was sent"
_BEHIND = "Text waits for the client for less than 30 seconds, and the game goes on without the player"
_PARTS = {
    "commands": "The player's next line was carried out, if there is one",
    "output": "The player has read what came of it",
    "changes": "The map and the health of the client are up to date",
    "prompts": "The prompt shows hit points that the player has read about",
}


def _player(v):
    ((name, _),) = v["on"].items()
    return {key: v[key][name] for key in ("on", "reads", "waits", "behind", "turn", "news")}


def state(v):
    p = _player(v)
    if not p["on"]:
        return "The connection is closed, and the character stays in the game"
    if p["waits"]:
        return _BEHIND
    if v["part"] != "over":
        return [_READS, _PARTS[v["part"]]]
    return [_READS, "Between two pulses, the player types"]


def group(v):
    p = _player(v)
    return "closed" if not p["on"] else "behind" if p["waits"] else "reads"


colors = {"reads": "teal", "behind": "yellow", "closed": "pink"}


def step(action, from_, to):
    a, b = _player(from_), _player(to)
    if not a["on"]:
        return None
    if action == "Changes" and not b["on"]:
        return "it was behind in 120 pulses in a row"
    return {
        "StopsReading": "the client stops with text on its way",
        "ReadsAgain": "the client takes all that waits for it",
        "Commands": "a pulse begins",
        "Output": (
            "the text goes out and the client does not take it"
            if b["waits"]
            else "the text goes out"
        ),
        "Changes": "the changes go out",
        "Prompts": "the prompt goes out",
        "World": "an hour or a timer or a fight or a monster has its turn",
    }[action]


title = "What a pulse is for a player in Thieves' World, four times in a second"
