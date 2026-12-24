import Claims.Save
import Proofs.Answer
open Aeneas Aeneas.Std Result WP

/-! The code that does not look for a 0 in a text. The C++ server would read the text up to there, and
nobody could say what the rest was. The shortest such text is a 0 alone. -/

namespace savefile

theorem a_zero_in_a_text_is_noticed : ¬ MadeWhole := by
  intro claim
  obtain ⟨answer, is, whole⟩ := claim.a_text 1#usize (.from [0#u8] (by scalar_tac))
  have : text.fitting (alloc.vec.Vec.deref (.from [0#u8] (by scalar_tac))) 1#usize ⦃ n => n.val = 1 ⦄ := by
    unfold text.fitting text.fitting_loop
    apply loop.spec_decr_nat (measure := fun n => 1 - n.val) (inv := fun n => n.val ≤ 1)
    · intro n small
      unfold text.fitting_loop.body
      by_cases h : n < 1#usize
      · have there : n < Slice.len (alloc.vec.Vec.deref (.from [0#u8] (by scalar_tac))) := by simpa using h
        simp only [h, there, ite_true]
        step as ⟨n', hn⟩
        scalar_tac
      · simp only [h, ite_false]
        exact (spec_ok _).mpr (by scalar_tac)
    · simp
  obtain ⟨n, fits, one⟩ := savefile.answer this
  have one : n = 1#usize := UScalar.eq_of_val_eq (by simpa using one)
  subst one
  have : answer = .Ok (.from [0#u8] (by scalar_tac)) := by
    unfold text.Bounded.new at is
    simp only [core.convert.IntoFrom.into, core.convert.FromSame.from, bind_ok, fits] at is
    have : 1#usize = alloc.vec.Vec.len (.from [0#u8] (by scalar_tac)) := UScalar.eq_of_val_eq (by simp)
    simp only [← this, ite_true] at is
    simp only [ok.injEq] at is
    exact is.symm
  obtain ⟨-, -, none⟩ := whole _ this
  exact none 0#u8 (by simp) rfl

end savefile
