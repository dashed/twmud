import Claims.Life
open Aeneas Aeneas.Std Result

namespace rules.life

/-- If `Life::ended` ignores `is_dead()`, calling `ended` on an already-dead `Life` emits a second
`Outcome::Died`, violating `LifeInvariants`. -/
theorem double_death_is_noticed : ¬ LifeInvariants := by
  intro h
  let dead : Life := { hit_points := 0#i32, state := .Died }
  rcases h.1 dead [.ended] with ⟨l', deaths, hrun, hdead, _⟩
  have h1 : runSteps dead [.ended] = ok (dead, 1) := by
    simp [runSteps, execStep, Life.ended, dead]
  rw [h1] at hrun
  cases Result.ok_injective hrun
  rcases hdead rfl with ⟨_, h0⟩
  cases h0

end rules.life
