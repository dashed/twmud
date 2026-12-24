import Rules.FunsExternal
open Aeneas Aeneas.Std Result

/-! What `Rules/FunsExternal.lean` says of Rust's own functions, for small cases: external.rs prints the
same lines from Rust itself, and prove-lean.sh compares them. -/

def removed (length index : Nat) : String :=
  if h : (List.range length).length ≤ Usize.max then
    let gone := alloc.vec.Vec.remove Unit (.from (List.range length) h) ⟨BitVec.ofNat _ index⟩
    match gone.match with
    | .ok (value, rest) => s!"{value} of {rest.val}"
    | .vis (.fail .panic) _ => "a panic"
    | _ => "something else"
  else "too long"

def main : IO Unit :=
  for length in List.range 8 do
    for index in List.range (length + 3) do
      IO.println s!"Vec::remove {length} {index}: {removed length index}"
