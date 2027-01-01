import Claims.LifeSteps
open Aeneas Aeneas.Std Result

namespace rules.life
open history

/-- A living original body has seven hit points when the shape dies.
Calling risen alone leaves all seven in place. -/
theorem keeping_health_after_a_shape_dies_is_noticed : ¬ EachLifeStep := by
  intro claim
  let start : Life := ⟨7#i32, .At .Standing⟩
  let body : Body := ⟨false, false⟩
  obtain ⟨_, _, now, n, got, wanted, _⟩ := claim start [.afterDeath body]
  have wrong := got.trans wanted.symm
  have actual_step : actual start (.afterDeath body) = ok (start, 0) := by
    simp [actual, start, Life.after_death, Life.risen, Life.is_dead]
  have rule : expected start (.afterDeath body) = ok (placed 1#i32 .Standing body, 0) := rfl
  rw [actual_step, rule] at wrong
  have hp := congrArg (fun p : Life × Nat => p.1.hit_points.val) (Result.ok_injective wrong)
  change (7#i32).val = (1#i32).val at hp
  have different : (7#i32).val ≠ (1#i32).val := by scalar_tac
  exact different hp

end rules.life
