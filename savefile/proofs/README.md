# Proofs about the reader and the writer of a save

What is proved here is about the text of `savefile/src` itself, for a file of any length and with
anything in it. How it works, what each folder has and how it is checked is the same as for
[the rules](../../rules/proofs/README.md); the translation is in `Savefile/`. After a change in
`savefile/src`:

    conformance/translate.sh savefile savefile/proofs
    conformance/prove-lean.sh savefile

## How the proofs go

Reading and writing go through the file by one description (`pass` in `savefile/src/pass.rs`), and so
do the proofs. For each part of a save, from a number to the whole character, there is one theorem
that it is `Good` (`Proofs/Fields.lean`). This says three things:

- whatever the file has there, the part is read or refused, and what is read keeps its rules;
- it is written, unless the file would get longer than 16 MiB, and has at most so many bytes;
- those bytes are read as the same again, whatever was there before.

A record is `Good` when its fields are, so there is one line for each. `Proofs/Written.lean` puts the
parts and the header together, and `Proofs/Again.lean` reads that.

The rules, such as that no text has a 0 in it, are in `Claims/Save.lean`. In Rust the types own them.
`MadeWhole` there names each function that makes a part of a save, and says that it keeps them. A new
one belongs there too: nothing notices if it is missing.

That nothing goes on for ever, and that there is always room for one more note, both come from one
number that gets smaller with everything that is read: two for each byte that is left in the file, and
one for each note that there is (`Reader.left` in `Proofs/Way.lean`).

## What is trusted, besides what the rules trust

- `FunsExternal.lean`: what `Vec::default`, `Option::default` and `Option::clone` do. `external.rs`
  compares each with Rust, the last with a type whose `clone` gives another value, or panics.
- `left-out` names what is not translated: how things are printed, compared and gone through from
  outside. Nothing that reads or writes a file uses it, or the translation fails.
