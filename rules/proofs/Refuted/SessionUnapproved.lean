import Claims.Admission
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.admission

/-- Neither the first player nor an open door, and approval was refused. -/
theorem admitting_without_approval_is_noticed : ¬ Grants := by
  intro claim
  obtain ⟨r, did, refused, _⟩ := claim Unit (.created false false false) 0#u64 ()
  rw [refused.mpr (by simp [Admission.valid])] at did
  simp [request, Grant.newcomer] at did

end rules.session.ownership.admission
