import Savefile.Funs
open Aeneas Aeneas.Std Result

/-! Reading the file of a character. The file may be any: damaged, cut off, made by somebody else, and
of any length that Rust can have.

What is assumed: the proofs know nothing of memory running out. -/

namespace savefile.read

/-- Whatever the file is, reading it ends, and it never panics. The answer is a save, with notes on what
of the file is not in it, or what is wrong with the file. (A function that panics has `fail` for its
result here, and one that goes on for ever has `div`. So `ok` says both.) -/
def AlwaysAnswers : Prop := ∀ file : Slice U8, ∃ answer, read.read file = ok answer

end savefile.read
