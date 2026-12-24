import Savefile.FunsExternal
open Aeneas Aeneas.Std Result

/-! What `Savefile/FunsExternal.lean` says of Rust's own functions, for small cases: external.rs prints
the same lines from Rust itself, and prove-lean.sh compares them. -/

def said {T : Type} [Repr T] (answer : Result T) : String :=
  match answer.match with
  | .ok value => reprStr value
  | .vis (.fail .panic) _ => "a panic"
  | _ => "something else"

/-- A copy that is not the same: one more, and none of 5. So it shows whether, and how often, the copy
is asked for. -/
def more : core.clone.Clone Nat where
  clone x := if x = 5 then fail .panic else ok (x + 1)

def list (T : Type) : Result (List T) := do
  let new ← alloc.vec.Vec.Insts.CoreDefaultDefault.default T
  ok new.val

def main : IO Unit := do
  IO.println s!"Vec::default of numbers: {said (list Nat)}"
  IO.println s!"Vec::default of texts: {said (list String)}"
  IO.println s!"Option::default of a number: {said (core.option.Option.Insts.CoreDefaultDefault.default Nat)}"
  IO.println s!"Option::default of a text: {said (core.option.Option.Insts.CoreDefaultDefault.default String)}"
  for x in none :: (List.range 8).map some do
    IO.println s!"Option::clone of {reprStr x}: {said (core.option.Option.Insts.CoreCloneClone.clone more x)}"
