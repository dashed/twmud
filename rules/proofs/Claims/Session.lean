import Rules.Funs
open Aeneas Aeneas.Std Result WP

/-! A8: Password-hash validation, password matching, takeover cutoff, load refusal, and rename
collision checks on `rules::session` for slices of arbitrary length. -/

namespace rules.session

/-- Whether a byte is in the `crypt(3)` alphabet (`.`, `/`, `0-9`, `A-Z`, `a-z`). -/
def isHashByte (b : Std.U8) : Prop :=
  (46 ≤ b.val ∧ b.val ≤ 57) ∨ (65 ≤ b.val ∧ b.val ≤ 90) ∨ (97 ≤ b.val ∧ b.val ≤ 122)

/-- Whether a byte slice of any length is a valid `crypt(3)` hash (at least 10 valid bytes). -/
def isHash (bytes : Slice Std.U8) : Prop :=
  10 ≤ bytes.val.length ∧ ∀ i (hi : i < bytes.val.length), isHashByte bytes.val[i]

/-- A8 unbounded decision invariants for `rules::session`:
1. `is_hash` accepts a slice iff it has length ≥ 10 and every byte is in the `crypt(3)` alphabet.
2. `same_password` accepts iff both slices are valid hashes and agree on their first 10 bytes
   (so empty or malformed hashes never match).
3. `name_is_enough` admits only when `--no-passwords` is set (`passwords = false`) and either the
   character has a password or nobody else is using the name.
4. `one_more_wrong` counts up to 3 wrong attempts and refuses at `before ≥ 2`.
5. `how_many_end` ends every connection up to and including the newest playing connection (never
   stopping before it, and ending all connections if none is playing), for any number of connections.
6. `may_load` refuses whenever the body is already in the world or at the menu.
7. `may_rename` allows a different name only when it is neither in use nor adrift. -/
def SessionInvariants : Prop :=
  (∀ (b : Std.U8),
    is_hash_byte b ⦃ r => r = true ↔ isHashByte b ⦄) ∧
  (∀ (bytes : Slice Std.U8),
    is_hash bytes ⦃ r => r = true ↔ isHash bytes ⦄) ∧
  (∀ (kept made : Slice Std.U8),
    same_password kept made ⦃ r =>
      r = true ↔
        isHash kept ∧ isHash made ∧
        ∀ i (h1 : i < kept.val.length) (h2 : i < made.val.length),
          i < 10 → kept.val[i] = made.val[i] ⦄) ∧
  (∀ (passwords has_password in_use : Bool),
    name_is_enough passwords has_password in_use =
      ok (!passwords && (has_password || !in_use))) ∧
  (∀ (before : Std.U8),
    one_more_wrong before ⦃ r =>
      match r with
      | none => 2 ≤ before.val
      | some n => before.val < 2 ∧ n.val = before.val + 1 ⦄) ∧
  (∀ (plays : Slice Bool),
    how_many_end plays ⦃ ends =>
      ends.val ≤ plays.val.length ∧
      (∀ i (hi : i < plays.val.length), i + 1 < ends.val → plays.val[i] = false) ∧
      (ends.val < plays.val.length →
        0 < ends.val ∧ ∀ (hp : ends.val - 1 < plays.val.length), plays.val[ends.val - 1] = true) ⦄) ∧
  (∀ (in_world at_menu : Bool),
    may_load in_world at_menu =
      ok (if in_world then .Err .IsInTheWorld
          else if at_menu then .Err .IsAtTheMenu
          else .Ok ())) ∧
  (∀ (same in_use adrift : Bool),
    may_rename same in_use adrift = ok (same || (!in_use && !adrift)))

end rules.session
