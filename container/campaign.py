"""The same generated ordinary commands on fresh copies, then the saved effects."""
import json
from pathlib import Path
import random
import sys

from play import NAME, OTHER, enter


SWITCHES = {
    "brief": ("Brief mode on.", "Brief mode off."),
    "autosplit": ("You will now split any gold you get.", "You will no longer split gold you get."),
    "autoloot": ("You will now loot things you kill.", "You will no longer loot things you kill."),
}
ACTIONS = ("tell", "beacon", *SWITCHES)
SEEDS = (17, 103)
TURNS = 128


def toggle(page, command):
    lines = page.shown(command)
    answers = [text for text in SWITCHES[command] if any(text in one for one in lines)]
    assert len(answers) == 1, (command, lines)
    return answers[0]


def generate(pages):
    last = [{}, {}]
    turns = []
    for seed in SEEDS:
        choices = random.Random(seed)
        for turn in range(TURNS):
            who = choices.randrange(2)
            action = choices.choice(ACTIONS)
            page, peer = pages[who], pages[1 - who]
            if action in SWITCHES:
                outcome = toggle(page, action)
                assert outcome != last[who].get(action), (seed, turn, who, action)
                last[who][action] = outcome
            else:
                token = f"voyage{seed}day{turn}"
                target = (NAME, OTHER)[1 - who].lower()
                line = f"tell {target} {token}"
                if action == "beacon":
                    page.say(f"alias beacon {line}")
                    last[who]["beacon"] = line
                    page.say("beacon now")
                else:
                    page.say(line)
                # The alias appends one space and keeps the one before the argument.
                suffix = "  now" if action == "beacon" else ""
                peer.expect(f"tells you '{token}{suffix}'")
                peer.say(f"reply back{token}")
                page.expect(f"tells you 'back{token}'")
                outcome = token
            turns.append((seed, turn, who, action, outcome))
    assert {(who, what) for _, _, who, what, _ in turns} == {
        (who, action) for who in range(2) for action in ACTIONS
    }
    return {"turns": turns, "last": last}


def campaign(port, phase, record):
    beginning = phase == "generated"
    assert beginning or phase == "continued"
    pages = [enter(port, NAME, False), enter(port, OTHER, beginning)]
    for page in pages:
        page.shown("look")
    history = generate(pages) if beginning else json.loads(record.read_text())
    assert len(history["turns"]) == len(SEEDS) * TURNS
    for page, last in zip(pages, history["last"], strict=True):
        aliases = page.steady("alias")
        assert "beacon: " + last["beacon"] in aliases, aliases
        if not beginning:
            for word in SWITCHES:
                assert toggle(page, word) != last[word], word
                assert toggle(page, word) == last[word], word
    if beginning:
        with record.open("x") as output:
            json.dump(history, output, sort_keys=True)
    print(f"campaign {phase} completed")


if __name__ == "__main__":
    campaign(int(sys.argv[1]), sys.argv[2], Path(sys.argv[3]))
