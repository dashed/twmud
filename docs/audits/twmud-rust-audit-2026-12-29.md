# Thieves’ World · Rust port audit

**29 December 2026** · [dashed/twmud at 349e274](https://github.com/dashed/twmud/tree/349e274474aea6ca372894c1d4257993f3bf7a4b) · [Linux CI](https://github.com/dashed/twmud/actions/runs/52502615008) · [Previous run](https://github.com/dashed/twmud/actions/runs/52496732602)

**Continue the port. Keep C++ as the default.** Rust can dispatch almost every command name. The cutover risks are what survives a restart, how a passing run establishes each claim, and whether the packaged server can return to C++ with intact data. My first change would make the lost and duplicated ring cases permanent regressions. My second would make an omitted comparison fail the evidence check.

**Revision note.** The tested code and latest complete evidence are from 349e274. [1d62124](https://github.com/dashed/twmud/commit/1d62124d656176097be354f9278332f6b1782b53) then changed only the inventory. It gave Rust credit to 34 more entries, including all 27 menu rows. All 22 tests cited by those edits passed on the preceding commit. The [new run](https://github.com/dashed/twmud/actions/runs/52505267544) was in progress at review. The inventory counts below include that update.

## Readiness at a glance

| Question | Measured answer | Implication |
|---|---|---|
| How much dispatch exists? | 571 of 572 original spellings route to 318 of 319 handler variants. The table has 561 distinct numeric slots. | `server --missing` is empty because [Ident is excluded](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/server/src/missing.rs#L37-L46). Routing says nothing about the result. |
| What has release credit? | [Inventory](https://github.com/dashed/twmud/blob/1d62124d656176097be354f9278332f6b1782b53/conformance/inventory.tsv) has 865 registrations. 208 say Rust, 650 unobserved and 7 characterized. | 657 still need a Rust disposition under the [rehearsal rule](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/src/evidence/rehearsal.rs#L117-L131). These include 461 command names and 196 other rows. Some already have working code. |
| Which guarantees are complete? | [ASSURANCE.md](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/ASSURANCE.md#L11-L71) marks 11 of 35 at their own goals. Five are fully L5 and one is L6. Eight more are partial L5. | Full L5 covers handles, save-reader totality, calendar, random bounds and command authority. Timers have L6 step refinement. Overall gameplay parity C1 and input resilience A10 carry no Rust grade. |
| Did CI pass? | All 22 jobs succeeded on 349e274. Linux conformance logged 1,013 passes and 8 ignores. The latest report contains 1,623 property records at 166 source sites and 669,993 generated cases. | Both reviewed reports pass the ordinary checker. A separate release rehearsal is still required. |

A percentage of the game completed would be misleading. One handler accounts for 195 gestures. One missing recovery decision can affect every saved player.

## 1 · Block cutover on crash recovery

I exercised the Rust game code with the repository’s [in-memory disk](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/src/disk.rs) and [restart helper](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/src/corpse.rs#L138-L191). Each fixture starts with one uniquely labelled ring. Restart discards the world, restores the corpse and loads the player from saved bytes. The checker for live world consistency still succeeds when two independently reconstructed objects represent that one ring.

| Controlled sequence | In player | In corpse | Assessment |
|---|---:|---:|---|
| Loot, successful cleanup and save | 1 | 0 | Correct |
| Cleanup refused, successful save, retry succeeds before restart | 1 | 0 | Correct |
| Cleanup refused, successful save, restart before retry | 1 | 1 | Duplicate |
| Both death writes complete | 0 | 1 | Correct |
| Corpse written, restart before replacing the victim’s previous save | 1 | 1 | Duplicate |
| Cleanup succeeds, new player save fails, restart | 0 | 0 | Loss under a stronger durability requirement |

The death fixture stages the real file operations in [production order](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/game/src/fight/death.rs#L275-L287) and [stops before the victim save](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/game/src/fight/death.rs#L344-L358). It does not simulate a full fight. The final row tests a proposed policy of preserving the last durable copy through a transfer. The current last-corpse feature is best effort. These are controlled Rust reproductions, with no claim about player incidents, physical power loss or a difference from C++.

**Why the checks pass.** [settle and settle_for_a_letter](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/game/src/last_corpse.rs#L61-L85) issue the same permission even if deletion fails. [Player installation](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/game/src/player/away.rs#L119-L139) then proceeds. That choice preserves the ability to save other progress. The [existing retry test](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/tests/suite/combat/corpse.rs#L388-L414) restores normal I/O before restarting. The [Spock model](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/spec/last_corpse.spock#L143-L166) combines the death writes and [rules out restart during refusal](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/spec/last_corpse.spock#L216-L231). The maintainers describe the exposure in [B20](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/ASSURANCE.md#L1276-L1297).

**Independent check.** The original bounded Spock model explored 1,956 states. Allowing restart during refusal and checking only `Game::is_once` produced a five-action witness. A character obtains the ring, dies, takes it back, saves while cleanup fails, then restarts. Ephyra seed 824 also found a duplication with repeated refusal. A fixed regression reduces the necessary save-time attempts to one.

### Proposed recovery rule

Use one owner for a transfer between persistent images. Adapt the existing [receipt](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/rules/src/install/collection.rs#L20-L81) and [two-file handover](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/rules/src/install/handover.rs#L1-L52) operations. Establish which exact versions belong to this transfer. Keep the previous image recoverable until the new one is durable. Record uncertain I/O explicitly and prevent either server from exposing both versions. Allow unrelated saves to proceed where independence is established.

```mermaid
stateDiagram-v2
    direction TB
    [*] --> Old
    Old --> Prepared: Keep durable intent
    Prepared --> Published: Publish target
    Published --> Cleaned: Remove old claim
    Cleaned --> New: Retire intent
    Prepared --> Recovery: Restart
    Published --> Recovery: Restart
    Cleaned --> Recovery: Restart
    Recovery --> Old: Target absent
    Recovery --> New: Target durable and cleanup complete
```

The accompanying pilot checks this decision for **one item and one isolated transfer**. Everystate explored 10 states, checked eventual reopening under fair recovery, and caught all three deliberately broken configurations. Projecting the known fixture, restart and Rust counts into the chart admitted all three fixed controls and rejected the three bad sequences at reopening. Intermediate writes were hidden. This tests possible outcomes, leaving the write-by-write correspondence open.

I compiled the same Lean source separately under slean and official Lean 4.36.0 and ran both checkers. The three main theorems report no axioms. For any finite abstract history, admission implies one owner. After the last interruption, two successful abstract recovery steps suffice, the published target wins, and another recovery changes nothing. One theorem also shows why retiring the marker early is wrong.

**The pilot proves a design.** Production still needs exact image identities, stale-owner handling, repeated cuts, nested contents, multiple players, durability barriers, and a rollback rule for an older binary that cannot read the marker. Resolve pending transfers before launching either server, or refuse to expose the affected files. Require actual file-operation traces and a translated Rust refinement before upgrading the claim. Track this through [#15](https://github.com/dashed/twmud/issues/15), [#18](https://github.com/dashed/twmud/issues/18) and [#20](https://github.com/dashed/twmud/issues/20).

## 2 · Make missing evidence fail the build

I verified the ZIP digests and ran the repository checker on both original artifacts. I then altered disposable copies. The same decisions occurred on both revisions. **The original reports contained the spell comparison and consistent proof totals.**

| Change to the latest evidence input | Current decision | Required behavior |
|---|---|---|
| Omit the 6,000-case typed-spell property but retain the 4,000-case item spell at the same line | Accepted, 663,993 cases remain | Require each planned comparison |
| Omit both spell records | Rejected | Keep this control |
| Keep one of 1,341 generated-program attempts | Accepted | Require a final result for every expected program and trigger, with explicit exemptions |
| Remove or zero a recorded rare combat outcome | Accepted | Require the declared label and minimum count |
| Set a “proved” Spock record to 0 proved and 134 unknown | Accepted | Validate status, obligation totals, unchecked items and expectations together |
| Supply the first Lean shard twice | Accepted | Deduplicate or reject duplicate shard identity, allowing explicit repeats |
| Wrong commit, wrong tool version, wrong chart violation, replay, short run or failed proof flag | Rejected | Retain these controls |

[The collector](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/src/properties.rs#L161-L260) largely tracks source locations. Seven locations have multiple records. The skills comparison already has an explicit list, a good template. The [spell helper](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/tests/suite/magic.rs#L315-L350) multiplexes two tests. Program attempts vary because [the runtime test](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/tests/suite/programs/generated.rs#L768-L796) seeks a useful event for each program. It separately checks exemptions. Hardcoding 1,341 would fail on valid runs. The previous run had 1,238.

For [#5](https://github.com/dashed/twmud/issues/5), make the planned key include capability, scenario, variant, platform and comparator. Derive finite lists from the source tables. Record the required outcomes, minimum cases, seeds, completed attempts and explicit exclusions. Match required keys to actual results, reconcile [proof fields](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/src/evidence.rs#L370-L396) and emit one verdict [after all checks](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/src/bin/evidence.rs#L51-L71). Today a success sentence can precede a failing exit.

**A separate claim gap.** In memory I changed only the order of A3 and B20 to done. The [assurance checker](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/tests/suite/assurance.rs#L119-L162) rejected each edit. Removing “part” at the same time let each pass with identical evidence. The published table correctly calls them partial. Give each remaining obligation its own identifier, scope, production owner, positive case, deliberately broken case and evidence link. Derive completion from that list. Add the two promotion attempts as permanent negative tests.

## 3 · Reuse existing comparisons

The [paired story](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/tests/suite/stories.rs#L11366-L11462) explicitly requires 237 spellings. [Both handlers must run](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/tests/suite/stories.rs#L5115-L5127) in [every telling of at least one history](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/tests/suite/stories.rs#L4645-L4665). All 13 paired story tests passed in both reviewed runs. The [inventory assertion](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/src/inventory.rs#L608-L619) checks that every credited spelling ran. It does not report the converse.

**195 names are candidates for one review.** Only 42 of those 237 have Rust credit. Every omitted name belongs to `do_action`. The story types the bare command and checks for 11 unsupported-action responses in aggregate. Review which names those are, compare per-name text, and preserve the exact scenario scope. Add target, self, absent target, posture, visibility and observer cases once per behavior family where applicable.

| Inventory measure | Now | If all 195 are accepted for this scope |
|---|---:|---:|
| Rust command spellings | 111 of 572 | 306 of 572 |
| Distinct command handlers with credit | 67 of 319 | 68 of 319 |
| Command spellings awaiting disposition | 461 | 266 |
| All registrations awaiting disposition | 657 | 462 |

Emit the existing paired observations as structured records. Generate a review diff for observed but unclaimed spellings. Keep human review for credit and show both handler and spelling counts. A crash-only sweep earns no behavior credit. For [handwritten rows](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/README.md#L671-L685), bind the named test to an observed outcome such as a changed menu state, recipient or reopened file.

Next reconcile the 106 NPC special procedures, 34 of 35 timers, 11 of 14 save rows and five operator rows still awaiting disposition. Use [#21](https://github.com/dashed/twmud/issues/21) and [#22](https://github.com/dashed/twmud/issues/22). Decide how to record the intentionally omitted [Ident handler](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/server/src/handlers.rs#L37-L41), its timeout and client lookup. Require an explicit disposition and regression for accepted behavior changes.

## 4 · Use proofs to shorten each porting cycle

**Prove the shared operation once.** For each feature, write the observable compatibility contract, the allowed differences and one history that must fail. Move decisions into the smallest owner callers must use. Use the compiler and existing structural checks to prevent bypass. Then connect each caller to that operation with a short C++ and Rust comparison of output, effects and persistence.

| Tool | Highest-value job | Evidence to retain |
|---|---|---|
| Spock | Find missing transitions and ordering faults before wiring UI or disk. Split each durable step, acknowledge ambiguous outcomes and allow a crash between any two steps. | Named failing trace, bounded results and unbounded obligations reported separately. Replay real transitions where possible. |
| Everystate | Check takeover, crash recovery and shutdown statecharts for safety and progress. Reuse the [recording helper](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/tests/suite/main.rs#L159-L190) and [login comparison](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/tests/suite/login.rs#L365-L387). | Same projected observations from each implementation. Require a deliberately invalid trace to fail at the intended step. |
| Ephyra | Generate valid histories with identical time, seed and inputs. Include targeted rare events. Compare bytes, clients, ownership and the next restart. | Small regression fixtures and stable scenario IDs. Keep edge cases when replacing random tests with a proof. |
| Lean 4 and slean | Translate the authoritative Rust transition through Charon and Aeneas. Prove preservation, recovery and caller-visible outcomes. Generalize batches by induction. | Checked theorem statements and assumptions, refuted mutations, and eventually [step refinement like the timer proof](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/rules/proofs/Proofs/TimersInTheGame.lean#L652). |
| Existing Kani checks | Keep finite arithmetic, flags, array bounds and suitable C++ to Rust function comparisons here. | Bounds and assumptions per function, with a negative control. |

Start with durable ownership. Reuse the same protocol for handovers and mail after verifying their different commit points. In parallel, focus on [A1 reconstruction](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/ASSURANCE.md#L360-L382), [#16 session ownership](https://github.com/dashed/twmud/issues/16) and the [existing exceptions](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/unproved.tsv). Seven of the 13 public-rule exceptions are effects. Prioritize `joined`, `any_of` and `put_on` ahead of trivial accessors. For spells, prove costs and one-time effects centrally. Keep old-server comparisons for specific targets, text, scripts and ordering. Freeze the [reference named in #1](https://github.com/dashed/twmud/issues/1) and record every accepted correction so the two implementations cannot drift together unnoticed.

### Evidence volume and CI time

[The manifest](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/evidence.tsv) declares 2,577 entries. Its 744 proof entries include 442 positive Kani and 94 positive Lean results, plus 181 Kani and 27 Lean refutations. Spock has 38 proved models with 6,987 discharged obligations, 137 bounded successes and 362 expected violations. Everystate covers five positive configurations and 24 broken ones across login, body, group, midnight and pulse. The remaining entries include 1,080 live checks, 56 traces, 126 compile refusals and five tool identities. Eighteen declarations are macOS-only. Counts describe scope and controls. They do not establish whole-server equivalence.

| Job log duration | 9f3b95e | 349e274 |
|---|---:|---:|
| Six Lean jobs combined | 63.7 runner-min | 57.3 runner-min |
| Longest Lean job | 13 min 06 s | 11 min 13 s |
| Longest conformance job | 11 min 43 s | 9 min 46 s |
| Longest Kani job | 11 min 31 s | 10 min 36 s |
| Models job | 2 min 24 s | 1 min 57 s |

Times include setup and span first to last log entry. Jobs run concurrently. The slowest Lean job shifted from a negative control shard to savefile. Revise [#60](https://github.com/dashed/twmud/issues/60) against [today’s script](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/prove-lean.sh#L159-L194). Only the first rules shard builds the complete positive set. The others build needed dependencies. Rebalance the [negative checks](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/prove-lean-can-fail.sh#L123-L148) by measured cost, cache immutable dependencies and compare three matched runs for elapsed time, runner minutes and identical results.

The current project [trusts slean’s own checker](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/ASSURANCE.md#L303-L318). For release candidates, independently compile the same generated source and positive claims with official Lean in a separate build directory. Compare statements, axiom sets and translation identities. Never share compiled proof outputs between compilers. Pin Z3 as an evidence input. With 5.5.0 I saw timeouts for `calendar::for_ever` and `telling::any_company`. With CI’s 4.8.12, all 537 Spock results matched.

## 5 · Release decision and audit limits

[The default container](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/Dockerfile#L4-L24) runs the C++ game. [The smoke jobs](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/.github/workflows/ci.yml#L130-L154) cover the default and the C++ server with Rust rules. The standalone Rust path uses `GAME=rust-server` in the image or [TW_SERVER](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/README.md#L84-L91) with the launcher.

1. Add a packaged standalone Rust smoke job now. Compare Telnet, GMCP and browser behavior, disconnect and reconnect, a saved item and a cold reopen. Keep the existing jobs.
2. On disposable data, run candidate, rollback and resume with the same archive digests. Include interrupted transfers and an older reader. Prove that an unresolved image cannot be admitted.
3. Require [all 11 Linux and two macOS phases](https://github.com/dashed/twmud/blob/349e274474aea6ca372894c1d4257993f3bf7a4b/conformance/src/evidence/rehearsal.rs#L80-L131), the completed inventory, strict evidence checks and no unexplained difference. Publish only the package that passed. Use [#23](https://github.com/dashed/twmud/issues/23) and [#24](https://github.com/dashed/twmud/issues/24).

**What I verified.** I reviewed the two completed runs and the inventory-only follow-up. Between 9f3b95e and 349e274 only three test files changed. I built the server and conformance tools, ran 21 evidence and assurance tests plus eight selected gameplay tests on 9f3b95e, reran all Spock and Everystate model outcomes, and ran the new Rust regressions on 349e274. The local environment denied Unix socket creation for the 13 paired stories before gameplay. I verified their passing results from CI. Full project Kani and translated Lean results come from CI. I independently ran both compilers on the new pilot only. I did not perform a packaged Docker rollback, a macOS rehearsal or a physical power-cut test.

The companion archive contains reproductions, the proposed statechart and proof, result tables and a review list. I left the repository, issues, grades and release configuration unchanged.
