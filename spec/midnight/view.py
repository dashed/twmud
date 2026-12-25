"""Draws Midnight.tla: what a monster's program, a player and the weather see at midnight.

All the hours that do not end a day are one box, because the clock shows the same before and
after the date's step then.
"""

_HOURS = 2  # as in Chart.cfg
_MIDNIGHT = "Midnight strikes, and the clock shows hour 24 of the old day"
_AFTER = "The date has moved on, and the clock shows hour 0"


def _at_midnight(v):
    # `stroke` is the last hour of the day: then alone the date is another one afterwards, or
    # the clock shows an hour that no day has.
    return v["striking"] and v["stroke"] == _HOURS


def state(v):
    if not v["striking"]:
        return "Players act, and the clock shows an hour from 0 to 23"
    if not _at_midnight(v):
        return (
            "Another hour strikes: what belongs to it happens, such as plants that grow, "
            "then programs run, then the weather changes"
        )
    ran = [g for g in v["given"].values() if g != "None"]
    if not v["moved"]:
        if not ran:
            return [_MIDNIGHT, "A tornado may come, and no program has run yet"]
        if len(ran) < len(v["given"]):
            return [_MIDNIGHT, "Some programs have run, and others still wait"]
        return [_MIDNIGHT, "Every program for midnight has run"]
    if v["sky"] != "None":
        return [_AFTER, "The weather has changed by the new date"]
    if v["told"] != "None":
        return [_AFTER, "Players outdoors know that a new month has begun"]
    if v["month"] != v["last"]["month"]:
        return [_AFTER, "A new month has begun, and nobody was told yet"]
    return [_AFTER, "A new day has begun in the same month"]


def group(v):
    if not _at_midnight(v):
        return None
    return "new" if v["moved"] else "old"


colors = {"old": "yellow", "new": "teal"}


def step(action, from_, to):
    if _at_midnight(from_) or _at_midnight(to):
        return {
            "Strike": "the last hour of the day ends",
            "RunProgram": "a monster's program runs and is given hour 24",
            "MoveDate": (
                "the day and the month and the moon move on"
                if to["month"] != from_["month"]
                else "the day and the moon move on"
            ),
            "TellMonth": "players outdoors are told of the month",
            "ChangeWeather": "it draws dice and may rain or snow",
            "Over": "the game loop heals everybody a little",
        }.get(action)
    return {
        "Strike": "an hour ends that is not the last of the day",
        "Over": "the game loop heals everybody a little",
    }.get(action)


title = "What happens at midnight in Thieves' World"
