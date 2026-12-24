"""Draws Body.tla from the side of the character: where its body is, who controls it, and where it
starts the next time.

A step that changes nothing that a player sees is not drawn: an hour before the ninth, a line, or
one that an old client sends after somebody took over from it.
"""

_OUT = "The character is not in the game"
_PLAYED = "A player controls the body"
_ALONE = "The body is in the game and nobody controls it"

_PLACES = {
    "room": "It is where its player left it",
    "void": "It is in the void, and the server remembers from where",
    "limbo": "It is in the void, and the only way out is to walk up",
}


def state(v):
    if v["body"] == "out":
        if v["menu"] == "None":
            inn = v["kept"] == "inn"
            return [
                _OUT,
                "The save says to start at the inn" if inn else "The save says to start at home",
            ]
        inn = v["reads"] == "inn"
        return [
            _OUT,
            "A player is at the menu, and 1 starts at " + ("the inn" if inn else "home"),
        ]
    if v["by"] == "None":
        return [_ALONE, _PLACES[v["body"]] + ", without a link"]
    if v["body"] != "room":
        return [_PLAYED, _PLACES[v["body"]]]
    if v["late"]:
        return [_PLAYED, "The player plays, and an old client of the character is still open"]
    return [_PLAYED, "The player plays"]


def group(v):
    if v["body"] == "out":
        return None
    return "alone" if v["by"] == "None" else "played"


colors = {"played": "teal", "alone": "yellow"}


def step(action, from_, to):
    if state(from_) == state(to):
        return None
    inn = to["start"] == "inn"
    return {
        "Arrives": "a player logs in with the password",
        "TakesOverMenu": "a player logs in again elsewhere",
        "ComesBack": "a player logs in with the password",
        "TakesOver": "a player logs in elsewhere and takes over",
        "StartsAgain": "the player chooses 1 (starts at " + ("the inn)" if inn else "home)"),
        "StartsInACity": "the player chooses 6 (starts in a city)",
        "LeavesMenu": "the player leaves",
        "Types": "the player types a line",
        "Saves": "the player types a line",
        "WalksOut": "the player walks up",
        "Hour": "nine hours of the game go by without a line",
        "Quits": "the player quits",
        "Rents": "the player rents a room at an inn",
        "Dies": "the character dies",
        "LosesLink": "the player loses the link (the server saves)",
        "LateEnd": "the old client hangs up (nothing else changes)",
        "Crashes": "the server crashes and starts again",
    }[action]


title = "What becomes of a character in Thieves' World when its player goes away"
