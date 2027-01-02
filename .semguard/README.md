# Semguard: rules about the shape of the code

[Semguard](https://github.com/leostera/semguard) reads the whole project as facts (who calls, names and holds
what) and checks our rules against them in a few seconds. A rule belongs here when neither a type nor clippy
can say it: mostly "only this module may do that". If a type can say it, let the type say it.

| Where | What |
|---|---|
| `rules/RULE.dl` | one rule: what it wants and why, in its first comment, and a Datalog query for what breaks it |
| `lib/twmud.dl` | what the rules share: what ships, what runs, what only tests and proofs build |
| `planted/RULE/PATH` | mistakes that the rule must notice, and what it must leave alone. It goes to the end of `PATH` in a copy of the project; a line that has to be reported ends with `//~ RULE` |
| `baseline.json` | what was there before its rule, each a debt. The list only gets shorter |
| `../semguard.toml` | what is read, and which ready-made rules are on. The root `tsconfig.json` enables the JavaScript reader for the browser modules |
| `cpp/` | the same for the C++ server with all patches: [cpp/README.md](cpp/README.md) |

[ASSURANCE.md](../ASSURANCE.md) says which guarantee each rule belongs to, and what no rule sees.

## Use

```sh
conformance/guard.sh                  # check: exit 1 when something new breaks a rule
conformance/guard-can-fail.sh         # each rule notices what is planted for it, and nothing else is reported
conformance/guard.sh --baseline       # only after places have gone from the list
semguard query 'ref(From, "std::fs::write", _, File, Line)'     # ask the facts
```

CI runs the first two on every push, with the version and checksum that `.github/workflows/ci.yml` names.

## Write a rule

1. Name the guarantee and its one owner. Ask first whether a type or private field can do it.
2. Ask the facts with `semguard query` until the answer is what breaks the rule, and only that. A call of a
   method (`method` in `ref`) is found by its name alone, so another type's `open` answers too: tie it to the
   type, as the rules here do, or name the function by its path. For the methods of `World` there is
   `asks_world` in the library.
3. Plant what it must notice, and next to it what it must leave alone.
4. Mend what it finds. For what cannot be mended now, use `--baseline`; for what is right as it is, a reason
   in the code: `// semguard: -RULE -- WHY`.

## Agents

An agent can ask the rules and the facts itself: `claude mcp add semguard -- semguard mcp`.
