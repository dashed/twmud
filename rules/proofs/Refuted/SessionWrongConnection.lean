import Claims.Admission
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.admission

/-- The name is right. Only the connection is different. -/
theorem accepting_another_connection_is_noticed : ¬ TakesOnlyItsOwnGrant := by
  intro tested
  obtain ⟨s, t, _, _, _, right, _, wrong⟩ :=
    tested Unit single (.created false false true) 0#u64 1#u64 () ()
      (by simp [Admission.valid]) (.inl (by decide))
  simp [Links.reserve, single] at right wrong
  rw [right] at wrong
  cases Result.ok_injective wrong

end rules.session.ownership.admission
