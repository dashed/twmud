import Claims.Position
open Aeneas Aeneas.Std Result

/-! The code with -10 for -11 as the number at which somebody is dead. -/

namespace rules.position

theorem one_wrong_number_is_noticed : ¬ UpdatedIsTheRule := by
  intro claim
  have := claim .Standing ⟨(-10)#i32, false, false⟩
  simp [Position.updated, rule, massert] at this

end rules.position
