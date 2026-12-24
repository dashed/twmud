"""Draws Group.tla: you go through an exit, and one follower comes after you.

A greeting can move or end anybody. The chart does not show that, because by then nobody is on the
way.
"""

_YOU = "You go first"
_FOLLOWER = "Your follower goes next"


def state(v):
    you, ann = v["step"]["you"], v["step"]["ann"]
    if you == "asked":
        return [_YOU, "The room and its rules say whether you may go"]
    if you == "pays":
        return [_YOU, "You have paid, and a trap may be in the way"]
    if ann == "asked":
        return [_FOLLOWER, "The room and its rules say whether your follower may go"]
    if ann == "pays":
        return [_FOLLOWER, "Your follower has paid, and a trap may be in the way"]
    if you == "waits":
        return "You are about to leave, and nobody has gone yet"
    if you == "refused":
        return "You are not allowed to go, and have not paid"
    if you == "held":
        return "You have paid, and a trap or death has ended your walk"
    if "greeted" in (you, ann):
        return "The programs of the room greet one after the other"
    if ann == "waits":
        return "You have arrived, and your follower is still to come"
    return "Everybody has arrived who can, and nobody was greeted yet"


def group(v):
    return "greeted" if "greeted" in v["step"].values() else None


colors = {"greeted": "teal"}


def step(action, from_, to):
    before, after = state(from_), state(to)
    if before == after:
        return None
    you = before[0] == _YOU or after[0] == _YOU
    who = "you" if you else "your follower"
    if action == "Ask":
        return "you go" if you else "your follower goes after you [in the same room]"
    if action == "Pay":
        return f"nothing is against it and {who} {'pay' if you else 'pays'}"
    if action == "Stop" and "may go" in before[1]:
        return f"{who} may not go"
    if action in ("Stop", "Trap"):
        return f"a trap stops {who}"
    if action == "Come":
        return "you arrive" if you else "your follower arrives"
    if action == "Die":
        return "the room is deadly"
    if action == "Greet":
        return "the first one is greeted"
    raise ValueError(f"{action}: {before} to {after}")


title = "How you and your follower go through an exit in Thieves' World"
