import Claims.LifeSteps
open Aeneas Aeneas.Std Result

namespace rules.life
open history

/-- A god ends a healthy life. Merely limiting how many deaths are issued
would accept an implementation that issues none here. -/
theorem ignoring_a_forced_death_is_noticed : ¬ EachLifeStep := by
  intro claim
  let start : Life := ⟨1#i32, .At .Standing⟩
  obtain ⟨_, _, now, n, got, wanted, _⟩ := claim start [.during .ended]
  have wrong := got.trans wanted.symm
  have positive : 1#i32 > 0#i32 := by scalar_tac
  have actual_step : actual start (.during .ended) = ok (start, 0) := by
    simp [actual, start, runSteps, execStep, Life.ended, Life.is_dead, positive]
  have rule : expected start (.during .ended) = ok (⟨1#i32, .Died⟩, 1) := rfl
  rw [actual_step, rule] at wrong
  have count := congrArg Prod.snd (Result.ok_injective wrong)
  cases count

end rules.life
