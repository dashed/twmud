# Proofs about the Rust code

What is proved here is about the text of `rules/src` itself, for every input and any number of
entries, and not about a model of it. Charon and Aeneas translate the Rust code that both servers
are built from to Lean, and Lean checks the proofs.

| Folder | What it has | Who has to read it |
|---|---|---|
| `Claims/` | What is claimed, each with a sentence in plain words | everybody who wants to know what is shown |
| `Rules/` | The translation, made by [translate.sh](../../conformance/translate.sh), and `FunsExternal.lean`, which is written by hand | whoever doubts the translation |
| `Proofs/` | Why the claims hold | nobody: Lean does |
| `Refuted/` | A defect in the Rust code (`.patch`), and a proof that the claim is **false** of that code (`.lean`) | whoever doubts that a claim says anything |

That a proof stops working on wrong code shows little: it may stop on a harmless change too. So a
wrong version counts only when Lean proves that the claim is false of it.

## After a change in `rules/src`

    conformance/translate.sh rules rules/proofs

and commit what changes in `Rules/`. A function that Aeneas does not know turns up in
`FunsExternal_Template.lean`, and has to be written in `FunsExternal.lean`.

## Versions

| What | Version |
|---|---|
| Lean and Mathlib | 4.36.0; Mathlib fc4f59e577feb1a4956671bc04ac18aaaf8cd842 |
| Aeneas and Charon | nightly-2026.12.24-e70d34e |
| Rust, for Charon | nightly-2026-11-25 |
| slean, a faster Lean | 1.12.0 |

## What is trusted

- Charon and Aeneas: that the Lean text does what the Rust code does.
- `FunsExternal.lean`: what `Vec::remove` does.
- That a `Vec` has fewer than `usize::MAX` entries before something comes in. The claims that need it
  say so. Memory that runs out is not in the translation at all.
- Lean, and its axioms `propext`, `Classical.choice` and `Quot.sound`.
