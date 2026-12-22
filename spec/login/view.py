"""Draws Login.tla from the side of one connection, "you", in the words of a player.

"Someone else" is the other connection, which can log in as the same character.
"""

_YOU = "you"

_PLACES = {
    "closed": "You are not connected",
    "name": ["You are logging in", "The game asks for a character name"],
    "password": ["You are logging in", "The game asks for the character's password"],
    "takeover": [
        "You are logging in",
        "The character is already in use and the game asks for its password",
    ],
    "refused": ["You are logging in", "The game has refused you and hangs up next"],
    "confirm_name": ["You are making a character", "The game asks if the new name is right"],
    "new_password": ["You are making a character", "You choose a password and type it twice"],
    "making": ["You are making a character", "You choose race and sex and class and behavior"],
    "menu": ["You are logged in", "You are at the menu"],
    "change_password": ["You are logged in", "You type a new password twice"],
    "confirm_delete": ["You are logged in", "The game asks if you really want to delete"],
    "playing": ["You are logged in", "You are playing the character"],
}


def state(v):
    return _PLACES[v["at"][_YOU]]


def group(v):
    at = v["at"][_YOU]
    if at == "playing":
        return "playing"
    if at in ("password", "takeover", "new_password", "change_password"):
        return "secret"
    return None


colors = {"playing": "teal", "secret": "yellow"}


def step(action, from_, to):
    before, after = from_["at"][_YOU], to["at"][_YOU]
    if before == after:
        # Someone else did something that leaves you where you are, or you typed a wrong
        # password for the first or second time, which asks again.
        return None
    if after == "closed":
        if action == "DeleteCharacter":
            return "you say yes and the character is deleted"
        if action == "WrongTakeoverPassword":
            return "you type a wrong password once"
        if action == "RightTakeoverPassword":
            return "someone else logs in as this character with its password"
        return "you hang up or lose your link"
    return {
        ("closed", "name"): "you connect",
        ("name", "password"): "you name a saved character",
        ("name", "takeover"): "you name a character that someone else is using",
        ("name", "confirm_name"): "you name a character that does not exist",
        ("confirm_name", "name"): "you say no",
        ("confirm_name", "new_password"): "you say yes",
        ("new_password", "making"): "both passwords match",
        ("making", "menu"): "you finish and the character is saved",
        ("password", "refused"): "you type a wrong password for the third time",
        ("password", "menu"): "you type the right password",
        ("password", "playing"): "you type the right password [character still in the game without a link]",
        ("takeover", "menu"): "you type the right password and the other connection is closed",
        ("takeover", "playing"): "you type the right password and take over the character in the game",
        ("menu", "playing"): "you enter the game",
        ("playing", "menu"): "you quit or die",
        ("menu", "change_password"): "you ask to change your password",
        ("change_password", "menu"): "both passwords match",
        ("menu", "confirm_delete"): "you ask to delete the character",
        ("confirm_delete", "menu"): "you say no",
        ("confirm_delete", "name"): "you say no and see the menu but the game wants a name",
    }[before, after]


title = "Logging in to Thieves' World"
