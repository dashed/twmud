# Thieves’ World Rust port · Save ordering audit

**30 December 2026, evening in Seoul** · [Reviewed main 4eb4eed](https://github.com/dashed/twmud/tree/4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4) · [Six commits since the prior report](https://github.com/dashed/twmud/compare/77b8860407aa8d6c1b3ddc906d9057d1ab5be6a8...4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4) · [Audit history](https://github.com/dashed/twmud/tree/4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4/docs/audits)

**Keep C++ as the default.** The new CI checks address the two previously reported evidence gaps. The server still writes the two files separately. I also reproduced a case in which a delayed player save undoes a completed transfer. That last case occurs with either storage implementation, even when every write succeeds.

## New finding · An earlier save can replace a correct, newer one

I ran the same Rust test on [bce2279](https://github.com/dashed/twmud/commit/bce22792a6f776ef3bd269fd28d2bc380088df26) and [4eb4eed](https://github.com/dashed/twmud/commit/4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4). It uses two synthetic players, one uniquely named ring and the public save and install operations. Both versions gave the same results.

1. Ann takes the ring from a corpse and completes her save. Read back both files and confirm that Ann alone has the ring and the saved corpse is gone.
2. Prepare another save for Ann while she still has the ring. Hold this `ToWrite` value aside.
3. Move the ring to the floor and then to Ben. Save Ann without the ring and Ben with it. Read back the two files and verify that only Ben has the ring.
4. Offer Ann’s earlier save to `ToWrite::install`. Both the paired memory store and the real server writer accept it. After two independent reopens, each player has one ring. The control prepares the final save from Ann’s current inventory. Only Ben gets the ring.

**Scope matters.** This is a reproducible ordering of calls at the Rust API. The [ordinary save caller](https://github.com/dashed/twmud/blob/4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4/game/src/player/saving.rs#L80-L94) prepares and submits its image in sequence. I did not establish a player command that delays it through another player’s save. Any claim about player-visible frequency, the C++ server, physical power loss or an actual incident would exceed this evidence.

### Side-by-side replay

The results are counts after reading each player into a fresh world. A floor item is outside the two saved packs and the corpse in this experiment. The test does not assert that the floor itself was persisted.

| History | Paired memory store | Server file writer |
|---|---|---|
| Ann retains ring, original save | Ann only | Ann only |
| Ann drops it, original save | Rejected, neither | Accepted, Ann |
| Ann drops it, fresh save | Neither | Neither |
| Ben gets it before the first save, original Ann save | Rejected, Ben only | Accepted, both |
| Ben gets it before the first save, fresh Ann save | Ben only | Ben only |
| Both newer saves complete, earlier Ann save arrives last | **Accepted, both** | **Accepted, both** |
| Both newer saves complete, fresh Ann save arrives last | Ben only | Ben only |

Four of fourteen observations fail the proposed freshness rule. The three rows with stale inputs are deliberately staged. The server test releases and reacquires the directory lock, runs launcher recovery and reads the two player files and the corpse twice. Repeating recovery gives the same counts. The original item and the two restored items are compared by a unique fixture label. Production validation should use instance identities.

### Why the protocol misses the last case

[Packed::for_player](https://github.com/dashed/twmud/blob/4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4/game/src/last_corpse/transfer.rs#L16-L39) collects item evidence during a stale corpse transfer. [Writer::current](https://github.com/dashed/twmud/blob/4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4/game/src/last_corpse/transfer.rs#L180-L204) compares the corpse generation. After the transfer ends, that generation can stay the same across newer ordinary player saves. At [prepare](https://github.com/dashed/twmud/blob/4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4/game/src/last_corpse/transfer.rs#L267-L292) there is then no protected pack to recheck. [Installation](https://github.com/dashed/twmud/blob/4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4/game/src/player/away.rs#L146-L176) can publish the older bytes.

**Priority for [#15](https://github.com/dashed/twmud/issues/15) and [#18](https://github.com/dashed/twmud/issues/18).** First decide whether a prepared live save is allowed to outlive a change of inventory or a newer save. If the intended contract is immediate use, enforce that lifetime at the API and check delayed retry and rename paths. Otherwise revalidate the player, world, item identities and save revision at the final write. A revision incremented only at successful saves misses the drop before the first save. A guard tied only to a pending corpse misses the completed-transfer case. Preserve legitimate unrelated saves and retries. Test both orders of a split bag, changing form, disconnect, reused player names and two items with equal descriptions.

## Existing recovery blocker

[The server](https://github.com/dashed/twmud/blob/4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4/server/src/game.rs#L356-L374) still calls [OfPlayers](https://github.com/dashed/twmud/blob/4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4/server/src/files.rs#L937-L1001) with [coordination off by default](https://github.com/dashed/twmud/blob/4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4/game/src/last_corpse.rs#L64-L91). [#930](https://github.com/dashed/twmud/pull/930) introduces reservation decisions. The file writer still needs to use them. The original five in-memory tests pass and 15 distinct projected traces conform. The original server-file test still gives these outcomes.

| Controlled history | Player | Corpse |
|---|---:|---:|
| Normal pickup | 1 | 0 |
| Refused removal, restart before retry | 1 | 1 |
| Successful retry | 1 | 0 |
| Removal succeeds, player save fails | 0 | 0 |
| Both death writes complete | 0 | 1 |
| Reopen between death writes | 1 | 1 |

The loss row tests a stronger proposed durability requirement than the current best-effort feature. Exercise the actual paired writer through restart and rollback before cutover. Enabling it alone would still leave the delayed ordinary save above.

## What changed in assurance

| Check | Observed result |
|---|---|
| [History review, #929](https://github.com/dashed/twmud/pull/929) | The [GitHub job](https://github.com/dashed/twmud/actions/runs/52732034234/job/163203701974) passed and logged all 12 transitions. My local replay of the comparator accepted 11 real transitions at bce2279 and 12 at 4eb4eed. It rejected both invented A3 and B20 promotions after their open limitations were removed. |
| [Property journals, #931](https://github.com/dashed/twmud/pull/931) | On copies of the prior CI artifact, the old checker accepted losing the last 6,000-case or 1,500-case pair. The merged producer and folder reader rejected both omissions. They also detected a wrong count, missing completion and a changed suite file. |
| Remaining coverage question | In two replay fixtures where the last call never started, the producer and reader agreed. Require explicit scenario IDs for critical behaviors so a missing scenario is visible even when all started calls finish. Neither original CI shard was actually missing its last call. |
| Inventory and assurance | 470 of 865 rows have Rust credit. 395 still need a disposition. 11 of 35 guarantees meet their targets. A3 remains partial L5 and B20 remains partial L4. No grade changed. |

[The completed run at bce2279](https://github.com/dashed/twmud/actions/runs/52726734794) passed all 22 jobs, with 1,015 Linux conformance passes, eight ignored tests and 670,257 Ephyra cases in 1,532 records across 167 sites. All 552 Spock results and 38 Everystate configurations matched the earlier independent run on unchanged specs. The merged manifest adds one Kani proof obligation and leaves the Lean manifest at 96 positive results and 29 expected refutations. These numbers do not establish freshness of ordinary saves. I did not rerun all Lean or Kani jobs locally.

**CI snapshot.** [The run at 4eb4eed](https://github.com/dashed/twmud/actions/runs/52732034234) was in progress during the audit. Check its status before relying on it. I ran the merged repository’s assurance, cleanup-retry and log-integrity tests locally. All three passed. The cleanup test generated 100 Ephyra cases, including 44 restarts before retry. On copies of this fresh run, the reader accepted the original logs and rejected both loss of the last request/result pair and removal of the completion file. See `results/targeted.txt` for the exact selection and outcomes.

The larger journal trials replay the prior shard data through the new wrapper with synthetic start records. They check the producer and reader directly, independently of the full release gate.

## Formal verification experiments in the ZIP

- **Spock** proved all 12 obligations in an abstract model with arbitrary item sets. A completed transfer invalidates earlier proposals. The two-item model visited 24 states. Omitting invalidation gave a three-action counterexample with a ring in both player files.
- **Everystate** checked 10 states, uniqueness and eventual reopening under fair progress. The deliberately broken model violated ownership. The two fresh Rust traces conformed. Both delayed-save traces first disagreed at observation four, the install decision. The model uses asserted milestones and final readbacks, with no hidden steps.
- **Lean 4 with slean** should next check a translated Rust decision for which ordinary save is current at the write boundary. State the world and player identity assumptions. Prove that a change of ownership or a newer installation invalidates the old authority, that rejection preserves both newer images, and that a fresh retry can succeed. Keep the delayed-save counterexample as a negative control.

The models cover completed transfers and a delayed proposal. They assume the two newer files have already reached their correct state. They do not prove the Rust implementation, durability of the transfer itself, arbitrary concurrency or full gameplay parity.

## Reproduce the findings

Use a disposable checkout, an ordinary Linux account, Python 3.10 or later and the repository’s Rust prerequisites. The experiments used Rust 1.100.1, Ephyra 0.0.1, Spock 0.18.0, Z3 4.8.12 and Everystate 0.4.6. Run these commands from the extracted ZIP. The runner builds the locked conformance libraries, compiles the three standalone tests against them and writes game data only under new temporary directories. It uses the two older kits already present under `docs/audits/`.

```bash
repo=/absolute/path/to/twmud
tmp=$(mktemp -d)
git -C "$repo" worktree add --detach "$tmp/tree" 4eb4eed69dee2dc126c75935e2b8c4517b1f3cb4
python3 replay.py "$tmp/tree" "$tmp/logs" --reproduce
python3 check_models.py
python3 check_traces.py "$tmp/logs/stale.log"
```

The `--reproduce` option requires the observed failures in both disk and delayed-save probes, along with five passing original tests on the paired store. It is for the reference revision only. For a candidate fix run `python3 replay.py "$candidate" "$tmp/new-logs"` without that option, then run `python3 check_traces.py "$tmp/new-logs/stale.log" --strict`. The strict run should accept both stores. The Rust test checks the same observation after a second reopen. In `results/stale.log` the columns are history, store, installation accepted, Ann count, Ben count, corpse count and agreement with the proposed policy.

To repeat the journal comparison, obtain the [bce2279 evidence artifact](https://github.com/dashed/twmud/actions/runs/52726734794/artifacts/18231767774) while GitHub retains it. Verified SHA-256 is `e99f3842b36c0f8fe990f8902094be0bd443b085a1eca7b5c9a046740474775e`. Extract it to a directory containing the `evidence-*` folders. Use `python3 check_journals.py "$tmp/tree" /absolute/path/to/extracted/evidence`. The script works on copies of shards 2 and 3. It never submits the fixtures to CI. Remove the temporary worktree after review with `git -C "$repo" worktree remove "$tmp/tree"`.

In `results/history.tsv`, `main` denotes bce2279, `929` denotes 5f741d2, and `930+931` denotes 4eb4eed. A3 and B20 are independent negative controls on the bce2279 history. The two result tables named for bce2279 use its historical evidence binary and unchanged baseline report. The other journal table uses the merged implementation.

## Handoff for a repository agent

> Read AGENTS.md, ASSURANCE.md, the earlier Markdown and ZIP files under docs/audits and this follow-up kit. Check current #15 and #18 work before changing code. Reproduce SettledOld and SettledFresh on both stores. Trace all paths that can delay ToWrite. Either enforce immediate installation at the type boundary or bind installation to current player and inventory authority. Keep already correct saved images unchanged when an earlier image arrives. Replay the real-file crash cases separately and connect the paired writer through its existing designated entry point. Preserve unrelated saves and legitimate retries. Check the proposed rule with Spock and the observed traces with Everystate, generate reordered histories with Ephyra and refine the production decision in Lean 4 with slean. Report the exact commands, counterexamples, assumptions, remaining untested paths and any proposed grade change. Keep C++ as the default pending release rehearsal.
