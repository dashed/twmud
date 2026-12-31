import Claims.Phrase
open Aeneas Aeneas.Std Result WP

namespace rules.phrase

/-- If `next_sign` treats `Source::Typed` as `Source::Coded`, then typed `"$N"` is parsed as
`Sign::Code(b'N')` instead of `Sign::Byte(b'$')`, violating `TypedTextIsVerbatim`. -/
theorem reading_typed_dollar_as_code_is_noticed : ¬ TypedTextIsVerbatim := by
  intro h
  let text : Slice Std.U8 := ⟨[36#u8, 78#u8], by decide⟩
  have hlt : (0#usize).val < text.val.length := by decide
  have hspec := h.1 text 0#usize hlt
  have hbug : next_sign .Typed text 0#usize = ok (some (.Code 78#u8, 2#usize)) := by
    simp [next_sign, text, Slice.len, Slice.index_usize, UScalar.ofNat, lift]
    decide
  rw [hbug] at hspec
  simp only [spec_ok] at hspec
  rcases hspec with ⟨_, hEq, _⟩
  cases hEq

end rules.phrase
