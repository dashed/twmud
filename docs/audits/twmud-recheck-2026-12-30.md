# Thieves’ World Rust port review · 30 December 2026

[Reviewed main 15d417d](https://github.com/dashed/twmud/tree/15d417dabbcc8ad9dc9befff205fe4031735153d) · [Latest run](https://github.com/dashed/twmud/actions/runs/52707032614) · [Completed CI for 137949d](https://github.com/dashed/twmud/actions/runs/52701293948) · [Original audit and kit](https://github.com/dashed/twmud/tree/15d417dabbcc8ad9dc9befff205fe4031735153d/docs/audits)

**Keep C++ as the default.** The new recovery protocol passes the earlier regressions on the in-memory store. The server’s actual file writer still reproduces both duplicates and the lost item. The next change should connect the existing protocol to that writer and run the same histories through both stores.

## Progress in 58 commits since the audit landed

The [last two merges](https://github.com/dashed/twmud/compare/137949d13e2882b7014c656578cf4db6ec5be330...15d417dabbcc8ad9dc9befff205fe4031735153d) added [stricter Lean rejection checks](https://github.com/dashed/twmud/pull/921) and [reserved-name and split-bag checks on the simulated store](https://github.com/dashed/twmud/pull/923). The production writer, model sources, proof declarations, inventory and assurance grades are unchanged from the completed run. The new CI run was in progress at review. Its Spock and Everystate job passed. I ran the added `after_a_refusal` function in isolation with its original imports and room constant. It passed. The ownership, restart and assurance experiments gave identical results at 137949d and 15d417d.

| Measure | Audit snapshot 1d62124 | Audit added 54c2175 | Reviewed main 15d417d |
|---|---:|---:|---:|
| Inventory rows credited to Rust, of 865 | 208 | 256 | 470 |
| Command spellings credited, of 572 | 111 | 111 | 317 |
| Distinct handlers with at least one credited spelling, of 319 | 67 | 67 | 79 |
| Guarantees at their stated target, of 35 | 11 | 11 | 11 |

[The inventory](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/conformance/inventory.tsv) now includes [all 195 social commands](https://github.com/dashed/twmud/pull/895). They share one handler. Of the **395 outstanding rows**, 394 are unobserved and one is characterized. These include 255 command names and 106 NPC special procedures. Inventory credit measures the reviewed behavior for a row. It cannot estimate the fraction of gameplay complete.

The [assurance table](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/ASSURANCE.md#L11-L71) has five full L5 guarantees and one L6 guarantee. A3, item location and uniqueness, remains partial L5. B20, last-corpse recovery, remains partial L4.

## P0 · Exercise the writer that actually runs

I used synthetic saves, a single labelled ring and the public Rust save, load and recovery functions on ordinary Linux files. Each history discards its world, drops the lock, reacquires the directory lock, runs `tw::runtime::recover_saves` and reads both images into a new world. A second independent reopen produced identical counts in every case.

| History | Player | Corpse | Result |
|---|---:|---:|---|
| Normal pickup and save | 1 | 0 | Correct |
| Removal refused, save succeeds, restart before retry | 1 | 1 | Duplicate |
| Same refusal, then a successful retry | 1 | 0 | Correct |
| Removal succeeds, next player save refused | 0 | 0 | Loss under the proposed durability rule |
| Both death writes finish | 0 | 1 | Correct |
| Restart after writing the corpse, before replacing the victim’s save | 1 | 1 | Duplicate |

The death case stages the write boundary. The two refusals use directory permissions on temporary files. The current last-corpse feature is best effort. Preserving a durable copy through a failed pickup save is a proposed stronger requirement. These checks establish behavior of the Rust file path. They do not exercise a complete fight, terminate a packaged server, simulate physical power loss, show a player incident or establish a difference from C++.

**Why both results are possible.** [The simulated store](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/conformance/src/corpse.rs#L17-L25) opts into paired recovery and [implements the write](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/conformance/src/mail.rs#L74-L79). All five original ownership tests passed there and all 15 distinct recovery traces conformed to the audit chart. The [server call](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/server/src/game.rs#L441-L452) uses [OfPlayers](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/server/src/files.rs#L937-L1001), which inherits [coordination disabled](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/game/src/last_corpse.rs#L64-L91) and [an unsupported paired write](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/game/src/player/away.rs#L36-L41). The project [documents this limitation](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/ASSURANCE.md#L1337-L1373).

**Acceptance criteria for [#15](https://github.com/dashed/twmud/issues/15) and [#18](https://github.com/dashed/twmud/issues/18)**

1. Implement the paired writer through the designated [Files::keep_corpse_transfer boundary](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/.semguard/rules/one-collection.dl#L50-L64). Reuse [save_with_corpse](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/machine/src/install/handover.rs#L281), its retry decisions and launcher recovery under the same lock. Enable coordination only with that implementation.
2. Replay shared Ephyra histories against both stores. Identify each item and saved image independently of its display name. Include a split bag, a stale holder, two equally named items, a second player and interruptions after each durable step. Require the expected owner and contents after both reopens. Also require that progress resumes once I/O recovers.
3. Retain the existing low-level handover tests. Compare actual gameplay write events with the Everystate custody chart. Preserve the Spock counterexample for the old ordering. Extend the Lean refinement through the runtime decision and state the file and lock assumptions.
4. Exercise packaged Rust restart and rollback to C++ on disposable data before switching defaults. Apply the [release rehearsal](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/conformance/src/evidence/rehearsal.rs#L83-L131) including its 11 Linux and two macOS phases.

## Two evidence checks to tighten

**P1 · Detect a missing final Ephyra call.** The original 137949d CI report was accepted by its matching checker. All 14 earlier negative cases were rejected after adjusting the expected number of generated program attempts. On separate disposable copies of the same report, deleting only the final request, only its result or both records of an interior call was detected. Deleting the last matching pair was accepted twice.

| Shard and final call | Property | Cases removed | Cases accepted |
|---|---|---:|---:|
| 2, call 33 | NPC procedure turns | 6,000 | 664,052 |
| 3, call 1186 | Undead and wind spells | 1,500 | 668,552 |

Both records were present in the actual artifact. [Reconciliation](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/conformance/src/properties.rs#L218-L250) derives the expected range from the surviving requests. Record a completion count and digest independently when each producer closes successfully, and reject a missing or inconsistent completion record. Separately require stable scenario identities for calls that never start.

**P1 · Run the existing approval comparison in CI.** A grade and completion edit alone was rejected for A3 and B20. When the corresponding open limitation in `guarantees.tsv` was cleared too, the single-revision `checked` function accepted each example. The history-aware test explicitly rejected both for lack of fresh support. [The comparison returns early without a proposal](https://github.com/dashed/twmud/blob/15d417dabbcc8ad9dc9befff205fe4031735153d/conformance/tests/suite/assurance/advances.rs#L358-L391). I found no invocation supplying it in the checked-in workflows. Compile the comparator from the trusted base, pass first-parent declarations and the proposed four tables as data, and require a completed comparison. These experiments isolate two checks. They make no claim that an entire altered PR would pass every job.

## Proof coverage and build cost

All 22 GitHub jobs passed on [137949d](https://github.com/dashed/twmud/tree/137949d13e2882b7014c656578cf4db6ec5be330). The following CI metrics refer to that run. Linux conformance recorded 1,015 passes, 8 ignored tests and 670,052 generated cases across 1,416 Ephyra reports. The evidence lists 96 positive Lean results and 29 expected refutations, plus 445 positive Kani results and 183 expected refutations. Lean 4 through slean now checks the translated handover decision and repeated recovery for one item under the protocol assumptions. Runtime admission and filesystem durability still need separate evidence. I used CI for Lean and Kani.

CI recorded 552 Spock results, including 39 unbounded proof results with 7,045 obligations, 139 bounded successes and 374 expected violations. I reran all 552 Spock checks locally. Every model identifier, outcome class, expectation, proof count, unknown count and pass result matched CI. I also reran the 23 checks in the three recovery specs individually and matched all 38 Everystate configurations, including the original ordering’s expected ownership violation. See the result tables in this archive.

The six Lean jobs consumed about 60.0 combined runner-minutes against 57.3 for the original audited run. The longest lasted 12 min 35 s. Durations span first to last log entries and overlap. Use several comparable runs before attributing any speedup to caching or balancing.

## Handoff for the repository agent

> Read `AGENTS.md`, `ASSURANCE.md`, the Markdown audit and ZIP under `docs/audits/`, and this follow-up kit. Check the current branch and open work on #15 and #18 first. In a disposable checkout reproduce the six disk histories with `audit_disk.rs`. Preserve the passing controls. Make the production writer exercise the paired transfer under the existing authority and recovery rules. Reuse the current proof and model work. Compare the same seeded histories on both stores and report the actual files, item identities and recovery results. Keep the release default and grades unchanged until evidence supports an upgrade. Record the two CI checks as separate follow-up work. Report commands run, failing histories before and after, assumptions and what remains unverified.

## Reproduction

Run on Linux as an ordinary user with Python 3.10+, Git and the repository’s Rust prerequisites. I used Rust 1.100.1, Ephyra 0.0.1, Spock 0.18.0, Everystate 0.4.6 and Z3 4.8.12. Start inside the extracted kit. Use a separate temporary checkout so compilation and temporary test sources stay out of your normal workspace.

```bash
repo=/absolute/path/to/twmud
tmp=$(mktemp -d)
git -C "$repo" worktree add --detach "$tmp/tree" 15d417dabbcc8ad9dc9befff205fe4031735153d
python3 replay.py "$tmp/tree" > "$tmp/replay.log" 2>&1
```

On the reviewed commit the two proposed upgrades should be rejected inside the script. The final disk test intentionally fails with Cargo status 101 and names the three wrong counts. See `results/actual-files.txt`, `results/review.txt` and `results/paired.tsv`. The script reads the original audit kit from the checkout, creates temporary tests and removes them on exit.

Download the [evidence ZIP](https://github.com/dashed/twmud/actions/runs/52701293948/artifacts/18221586022) while GitHub retains it. Its verified SHA-256 is `633f3bb4d44231761b442fc84b6c5f5d504bd81f4206a45ac9cf6da990fb30bc`. Extract it to a folder containing the `evidence-*` directories. Run separately after the expected disk-test failure. Build the matching checker in a second worktree so the commit check remains valid.

```bash
evidence=/absolute/path/to/extracted/evidence
git -C "$repo" worktree add --detach "$tmp/ci" 137949d13e2882b7014c656578cf4db6ec5be330
(cd "$tmp/ci" && cargo build --locked -p conformance --bin evidence)
python3 final_request.py "$tmp/ci" "$evidence"
```

Expect status 1 for the two unexpected acceptances. The script operates on copies. If Cargo uses another target directory, supply the executable via `--binary`. For the older 14 controls use the original kit’s `check-evidence.py --strict` on this checkout and artifact after changing its two program edit counts to 1,132 and 1,133 respectively. After review, remove the temporary worktrees with `git -C "$repo" worktree remove "$tmp/ci"` and `git -C "$repo" worktree remove "$tmp/tree"`.
