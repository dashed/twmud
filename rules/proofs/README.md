# Proofs about the Rust code

What is proved here is about the text of `rules/src` itself, for every input and any number of
entries, and not about a model of it. Charon and Aeneas translate the Rust code that both servers
are built from to Lean, and Lean checks the proofs.

| Folder | What it has | Who has to read it |
|---|---|---|
| `Claims/` | What is claimed, each with a sentence in plain words | everybody who wants to know what is shown |
| `Rules/` | The translation, made by [translate.sh](../../conformance/translate.sh), and `FunsExternal.lean`, which is written by hand | whoever doubts the translation |
| `Proofs/` | Why the claims hold | nobody: Lean does |
| `Refuted/` | A defect in the Rust code (`.patch`), and a proof that the claim is **false** of that code (`.lean`); what only helps there is `private` | whoever doubts that a claim says anything |

A theorem has the name of its claim: `new_is_empty` proves `NewIsEmpty`. Which claim a refutation is
about stands beside it in `conformance/evidence.tsv`: `refuted(rules::table::new_is_empty)`.

That a proof stops working on wrong code shows little: it may stop on a harmless change too. So a
wrong version counts only when Lean proves that the claim is false of it.

## After a change in `rules/src`

    conformance/translate.sh rules rules/proofs

and commit what changes in `Rules/`. A function that Aeneas does not know turns up in
`FunsExternal_Template.lean`, and has to be written in `FunsExternal.lean`. It says in seconds when
Lean cannot read what came out ([Reads.lean](../../conformance/Reads.lean)): Lean keeps some names for
itself, such as `given`. Whether the proofs still hold, only `prove-lean.sh rules` says.

## How it is checked

    eval "$(conformance/lean-tools.sh DIR)"   # pinned slean, Aeneas, Charon, Mathlib
    conformance/prove-lean.sh rules           # slean + leanchecker + all defects
    conformance/prove-lean.sh savefile
    conformance/prove-lean-can-fail.sh        # failure controls (including checker & artifact checks)

To run the split CI stages locally (clean `slean` build exporting a bound artifact, followed by
isolated defect shards):

    PROVE_MODE=slean-clean PROVE_EXPORT_BUNDLE=/tmp/clean conformance/prove-lean.sh rules
    PROVE_MODE=refuted PROVE_CLEAN_BUNDLE=/tmp/clean PROVE_PART="1 2" conformance/prove-lean.sh rules
    PROVE_MODE=refuted PROVE_CLEAN_BUNDLE=/tmp/clean PROVE_PART="2 2" conformance/prove-lean.sh rules

[prove-lean.sh](../../conformance/prove-lean.sh) translates the Rust code again and refuses files in
`Rules/` that are not the same. `slean` compiles every positive proof from source, replays each
finished file through its `leanchecker`, and exports a digest-bound bundle for isolated mutation
shards. [Check.lean](../../conformance/Check.lean) looks for each theorem that
`conformance/evidence.tsv` lists. `External.lean` and `external.rs` compare `FunsExternal.lean` with
Rust. [prove-lean-can-fail.sh](../../conformance/prove-lean-can-fail.sh) shows that each of these
(including substituted checker binaries and tampered/missing clean artifacts) notices what it is
there for.

What Lean prints about a theorem is not looked at:

- `#print axioms` says of a theorem that was refused as a whole that it `does not depend on any
  axioms`. Here it does so, and only the exit code 1 tells:

      set_option maxHeartbeats 5 in
      theorem slow : List.range 2000 = (List.range 2000).reverse.reverse := rfl
      #print axioms slow

- Of a theorem in another file it says what that file says of itself. `Check.lean` goes through all
  that the theorem uses instead.
- Shared clean artifacts bind the workflow run ID, commit SHA, crate, source inputs, `slean` binary
  digest (`bin/lean` and `bin/leanchecker`), Aeneas/Charon and library digests, and per-file output
  digests, and `slean` runs with its own `LEAN_SYSROOT`.

## What is trusted

- Charon and Aeneas: that the Lean text does what the Rust code does.
- `FunsExternal.lean`: what `Vec::remove` does, which is compared with Rust for lengths up to 7.
- That a `Vec` has fewer than `usize::MAX` entries before something comes in. The claims that need it
  say so. Memory that runs out is not in the translation at all.
- What a disk does. `Claims/Install.lean` says that at its top: `install` is proved for such a disk, and
  not for a file system that is another.
- The kernel of `slean`, and Lean's axioms `propext`, `Classical.choice` and `Quot.sound`.
  `leanchecker`, which goes through each finished file once more, is `slean`'s own; Mathlib and
  Aeneas's library are taken as their authors built them.
