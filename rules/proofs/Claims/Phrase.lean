import Rules.Funs
open Aeneas Aeneas.Std Result WP

/-! A9: What a player types (`Source.Typed`) is emitted verbatim byte-for-byte for texts of any
length, and `$` is never interpreted as a formatting code or color. -/

namespace rules.phrase

/-- A9 invariants for `rules::phrase::{next_sign, tokenize}`:
1. Every step on `Source.Typed` emits `Sign.Byte text[at]` and advances by 1.
2. Tokenizing any `Source.Typed` slice of any length emits `text.val.map Sign.Byte` verbatim.
3. Every step on `Source.Coded` within bounds advances strictly and stays within `text.val.length`. -/
def TypedTextIsVerbatim : Prop :=
  (∀ (text : Slice Std.U8) (at_ : Std.Usize) (h : at_.val < text.val.length),
    next_sign .Typed text at_ ⦃ r => ∃ next, r = some (.Byte text.val[at_.val], next) ∧ next.val = at_.val + 1 ⦄) ∧
  (∀ (text : Slice Std.U8),
    tokenize .Typed text ⦃ out => out.val = text.val.map Sign.Byte ⦄) ∧
  (∀ (text : Slice Std.U8) (at_ : Std.Usize) (_ : at_.val < text.val.length),
    next_sign .Coded text at_ ⦃ r => ∃ s next, r = some (s, next) ∧ at_.val < next.val ∧ next.val ≤ text.val.length ⦄)

end rules.phrase
