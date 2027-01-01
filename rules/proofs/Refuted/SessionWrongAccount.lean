import Claims.Admission
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.admission

private def pair : Names Bool where
  key x := if x then [0#u8] else []
  same := { partialEqInst := { eq := fun x y => ok (x == y) } }
  copy := { clone := fun x => ok x }
  compares := by intro x y; cases x <;> cases y <;> simp
  copies := by intros; rfl

/-- Two accounts can both log in. A valid grant for one cannot be used to
reserve the other, even though the same connection was used. -/
theorem accepting_another_account_is_noticed : ¬ TakesOnlyItsOwnGrant := by
  intro tested
  obtain ⟨s, t, _, _, _, right, _, wrong⟩ :=
    tested Bool pair (.created false false true) 0#u64 0#u64 false true
      (by simp [Admission.valid]) (by simp [pair])
  simp [Links.reserve] at right wrong
  rw [right] at wrong
  cases Result.ok_injective wrong

end rules.session.ownership.admission
