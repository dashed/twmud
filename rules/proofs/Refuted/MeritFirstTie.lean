import Claims.Merit
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.merit

/-- Two equally good abilities. Both draws still select a maximum, but the second
must select position 1. Redirecting every valid draw to the first tie loses it. -/
theorem always_taking_the_first_tie_is_noticed : ¬ BestAtInOrder := by
  intro claim
  let high : Merit := { worth := 5#u8, level := 1#u8 }
  let merits : Slice Merit := .from [high, high] (by scalar_tac)
  have positions : maximalIndices merits.val = [0, 1] := by decide
  obtain ⟨count, counted, len, first⟩ := rules.table.answer (claim merits 0#usize)
  have second := claim merits 1#usize
  rw [counted, spec_ok] at second
  rw [positions] at len
  have two : count.val = 2 := len
  have zero : 0#usize < count := by scalar_tac
  have one : 1#usize < count := by scalar_tac
  have same : best_at merits 1#usize = best_at merits 0#usize := by
    simp only [best_at, counted, bind_ok, zero, one, ite_true]
  rw [same] at second
  obtain ⟨_, ⟨left, _⟩, ⟨right, _⟩⟩ := spec_exists (spec_and first second.2)
  have different := left.symm.trans right
  rw [positions] at different
  exact (by decide : ([0, 1] : List Nat)[0]? ≠ [0, 1][1]?) different

end rules.merit
