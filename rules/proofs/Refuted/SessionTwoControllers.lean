import Claims.Session
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.session

/-- If `how_many_end` stops right before the playing connection (`return at;` instead of
`return at + 1;`), taking over a character leaves the existing playing connection open (two
connections controlling one body), violating `SessionInvariants`. -/
theorem leaving_old_controller_is_noticed : ¬ SessionInvariants := by
  intro h
  let plays : Slice Bool := .from [true] (by scalar_tac)
  have hspec := h.2.2.2.2.2.1 plays
  have hbug : how_many_end plays ⦃ ends => ends = 0#usize ⦄ := by
    unfold how_many_end how_many_end_loop
    apply loop.spec_decr_nat (measure := fun _ => 0) (inv := fun at_ => at_ = 0#usize)
    · rintro at_ rfl
      unfold how_many_end_loop.body
      have hlen1 : (Slice.len plays).val = 1 := by simp [plays]
      have hlt : 0#usize < Slice.len plays := by scalar_tac
      simp only [hlt, ite_true]
      step as ⟨b, hb⟩
      have hbt : b = true := by simpa [plays] using hb
      subst hbt
      simp only [ite_true, spec_ok]
    · rfl
  obtain ⟨ends, hres, hprops⟩ := rules.table.answer hspec
  obtain ⟨ends', hres', heq0⟩ := rules.table.answer hbug
  rw [hres] at hres'
  cases Result.ok_injective hres'
  subst heq0
  have hlen : (0#usize).val < plays.val.length := by
    have hp : plays.val.length = 1 := rfl
    scalar_tac
  rcases hprops.2.2 hlen with ⟨hpos, _⟩
  scalar_tac

end rules.session
