# Models of the parts that can lose a character

| File | What it covers |
|---|---|
| `save.spock` | Saving one character: the order of file operations, and a crash between any two of them |
| `supervisor.spock` | `tw serve`: one server per directory, restarts, stopping, and the memory limit |
| `login/Login.tla` | Who gets to play which character: names, passwords, taking over, the menu |

Models named `bug_*`, `original_*` and `Broken*.cfg` are there to fail: each shows that a rule can
break, and `spock check` passes when they break the rule they name. A pass means the rules hold
for the small sizes in the model, not for every size.

## Check everything

```sh
spock check spec                    # save and supervisor, a few seconds (spock 0.18.0)
spock check spec/supervisor.slow    # three runs of tw at full size, 10.7 million states

cd spec/login                       # everystate 0.4.6
everystate -config Login.cfg Login.tla                  # exit 0: every rule holds
everystate -config Original.cfg Login.tla               # exit 12: passwords reach the log
everystate -config BrokenMasterPassword.cfg Login.tla   # exit 12, as do the other Broken*.cfg
```

`login/Login.mmd` is the login chart, drawn from `Chart.cfg` with `view.py` by the `statechart`
skill's script, with `--engine everystate`. Arrows from a box apply to every state inside it. A
first or second wrong password asks again, and the chart does not draw that.

## Check a recording of the real programs

```sh
spock trace spec/save.spock RUN.ndjson --model trace_fixed
spock trace spec/supervisor.spock RUN.ndjson --model trace_design
everystate conform -trace RUN.jsonl -config Login.cfg Login.tla
```

`trace_original` is for the unpatched server. `trace_today` is for `tw` as it is now, without a
deadline for a stop that a person asked for.

## Drive the real `tw` from the model

`supervisor.spock` has two `test` blocks for `spock test`, which picks each step and compares what
`tw` does with the model. They need the driver program from `conformance/`; see its README.
