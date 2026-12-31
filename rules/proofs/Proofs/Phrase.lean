import Claims.Phrase
open Aeneas Aeneas.Std Result WP

namespace rules.phrase

private theorem typed_step (text : Slice Std.U8) (at_ : Std.Usize) (h : at_.val < text.val.length) :
    next_sign .Typed text at_ ⦃ r => ∃ next, r = some (.Byte text.val[at_.val], next) ∧ next.val = at_.val + 1 ⦄ := by
  unfold next_sign
  have hlt : ¬ (at_ ≥ Slice.len text) := by scalar_tac
  simp only [hlt, ite_false]
  step as ⟨byte, hbyte⟩
  step as ⟨next, hnext⟩
  exact ⟨next, by simp [hbyte], by scalar_tac⟩

private theorem coded_step (text : Slice Std.U8) (at_ : Std.Usize) (h : at_.val < text.val.length) :
    next_sign .Coded text at_ ⦃ r => ∃ s next, r = some (s, next) ∧ at_.val < next.val ∧ next.val ≤ text.val.length ⦄ := by
  unfold next_sign
  have hlt : ¬ (at_ ≥ Slice.len text) := by scalar_tac
  simp only [hlt, ite_false]
  step as ⟨byte, _⟩
  cases hdollar : (byte != 36#u8) with
  | true =>
      simp only [ite_true]
      step as ⟨next, hnext⟩
      exact ⟨.Byte byte, next, rfl, by scalar_tac, by scalar_tac⟩
  | false =>
      simp only [Bool.false_eq_true, ite_false]
      step as ⟨rem, hrem⟩
      by_cases hshort : rem < 2#usize
      · simp only [hshort, ite_true]
        step as ⟨next, hnext⟩
        exact ⟨.Byte byte, next, rfl, by scalar_tac, by scalar_tac⟩
      · simp only [hshort, ite_false]
        step as ⟨i3, hi3⟩
        step as ⟨letter, _⟩
        by_cases htwice : letter = 36#u8
        · simp only [htwice, ite_true]
          step as ⟨next, hnext⟩
          exact ⟨.Byte 36#u8, next, rfl, by scalar_tac, by scalar_tac⟩
        · simp only [htwice, ite_false]
          cases hC : (letter != 67#u8) with
          | true =>
              simp only [ite_true]
              cases hc : (letter != 99#u8) with
              | true =>
                  simp only [ite_true]
                  step as ⟨next, hnext⟩
                  exact ⟨.Code letter, next, rfl, by scalar_tac, by scalar_tac⟩
              | false =>
                  simp only [Bool.false_eq_true, ite_false]
                  step as ⟨rem3, hrem3⟩
                  by_cases hshort3 : rem3 < 3#usize
                  · simp only [hshort3, ite_true]
                    step as ⟨next, hnext⟩
                    exact ⟨.CutOff, next, rfl, by scalar_tac, by scalar_tac⟩
                  · simp only [hshort3, ite_false]
                    step as ⟨i6, hi6⟩
                    step as ⟨c, _⟩
                    step as ⟨next, hnext⟩
                    exact ⟨.Color letter c, next, rfl, by scalar_tac, by scalar_tac⟩
          | false =>
              simp only [Bool.false_eq_true, ite_false]
              step as ⟨rem3, hrem3⟩
              by_cases hshort3 : rem3 < 3#usize
              · simp only [hshort3, ite_true]
                step as ⟨next, hnext⟩
                exact ⟨.CutOff, next, rfl, by scalar_tac, by scalar_tac⟩
              · simp only [hshort3, ite_false]
                step as ⟨i6, hi6⟩
                step as ⟨c, _⟩
                step as ⟨next, hnext⟩
                exact ⟨.Color letter c, next, rfl, by scalar_tac, by scalar_tac⟩

private theorem typed_tokenize (text : Slice Std.U8) :
    tokenize .Typed text ⦃ out => out.val = text.val.map Sign.Byte ⦄ := by
  unfold tokenize tokenize_loop
  apply loop.spec_decr_nat (measure := fun (_, at_) => text.val.length - at_.val)
    (inv := fun (out, at_) => at_.val ≤ text.val.length ∧ out.val.length ≤ at_.val ∧
      out.val = (text.val.take at_.val).map Sign.Byte)
  · rintro ⟨out, at_⟩ ⟨hle, hlen, his⟩
    unfold tokenize_loop.body
    by_cases h : at_ < Slice.len text
    · simp only [h, ite_true]
      have hlt : at_.val < text.val.length := by scalar_tac
      have htake := List.take_succ_eq_append_getElem hlt
      apply spec_bind (typed_step text at_ hlt)
      rintro r ⟨next, rfl, hnext⟩
      step as ⟨out1, hout1⟩
      refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
      · rw [hout1, hnext, List.length_append]
        simpa using hlen
      · rw [hout1, his, hnext, htake]
        simp only [List.map_append, List.map_cons, List.map_nil]
    · simp only [h, ite_false, spec_ok]
      rw [his, List.take_of_length_le (show text.val.length ≤ at_.val by scalar_tac)]
  · simp

theorem typed_text_is_verbatim : TypedTextIsVerbatim :=
  ⟨typed_step, typed_tokenize, coded_step⟩

end rules.phrase
