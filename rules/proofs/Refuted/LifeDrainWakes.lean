import Claims.LifeSteps
open Aeneas Aeneas.Std Result

namespace rules.life
open history

/-- A drain of one point leaves a sleeping victim alive and asleep.
Changing the position alone preserves the old death count. -/
theorem waking_a_sleeper_by_draining_is_noticed : ¬ EachLifeStep := by
  intro claim
  let start : Life := ⟨2#i32, .At .Sleeping⟩
  obtain ⟨_, _, now, n, got, wanted, _⟩ := claim start [.during (.drained 1#i32)]
  have wrong := got.trans wanted.symm
  let left := core.num.I32.saturating_sub 2#i32 1#i32
  let hp := if left < 1#i32 then 1#i32 else left
  have actual_step :
      actual start (.during (.drained 1#i32)) = ok (⟨hp, .At .Standing⟩, 0) := by
    simp [actual, runSteps, execStep, Life.drained, Life.is_dead, lift, start, hp, left]
    split_ifs <;> simp [bind_ok]
  have rule :
      expected start (.during (.drained 1#i32)) = ok (⟨hp, .At .Sleeping⟩, 0) := by
    simp [expected, living, start, hp, left]
  rw [actual_step, rule] at wrong
  have state := congrArg (fun p : Life × Nat => p.1.state) (Result.ok_injective wrong)
  cases state

end rules.life
