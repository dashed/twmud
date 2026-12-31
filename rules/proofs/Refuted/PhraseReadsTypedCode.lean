import Claims.Phrase
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.phrase

/-- If `next_sign` treats `Source::Typed` as `Source::Coded`, then typed `"$N"` is parsed as
`Sign::Code(b'N')` instead of `Sign::Byte(b'$')`, violating `TypedTextIsVerbatim`. -/
theorem reading_typed_dollar_as_code_is_noticed : ¬ TypedTextIsVerbatim := by
  intro h
  let text : Slice Std.U8 := .from [36#u8, 78#u8] (by scalar_tac)
  have hlt : (0#usize).val < text.val.length := by simp [text]
  have hspec := h.1 text 0#usize hlt
  have hbug : next_sign .Typed text 0#usize ⦃ r => ∃ next, r = some (.Code 78#u8, next) ⦄ := by
    unfold next_sign
    have hlen : (Slice.len text).val = 2 := by simp [text]
    have hge : ¬ (0#usize ≥ Slice.len text) := by scalar_tac
    simp only [hge, ite_false]
    step as ⟨byte, hbyte⟩
    have hb : byte = 36#u8 := by simpa [text] using hbyte
    subst hb
    have hd : (36#u8 != 36#u8) = false := by decide
    simp only [hd, Bool.false_eq_true, ite_false]
    step as ⟨rem, hrem⟩
    have hrem2 : ¬ (rem < 2#usize) := by scalar_tac
    simp only [hrem2, ite_false]
    step as ⟨i3, hi3⟩
    step as ⟨letter, hletter⟩
    have hl : letter = 78#u8 := by
      have : i3.val = 1 := by scalar_tac
      simpa [text, this] using hletter
    subst hl
    have h1 : ¬ (78#u8 = 36#u8) := by decide
    have h2 : (78#u8 != 67#u8) = true := by decide
    have h3 : (78#u8 != 99#u8) = true := by decide
    simp only [h1, h2, h3, ite_true, ite_false]
    step as ⟨next, _⟩
    exact ⟨next, rfl⟩
  obtain ⟨r, hr, _, h1, _⟩ := rules.table.answer hspec
  obtain ⟨r', hr', _, h2⟩ := rules.table.answer hbug
  rw [hr] at hr'
  cases Result.ok_injective hr'
  rw [h1] at h2
  cases h2

end rules.phrase
