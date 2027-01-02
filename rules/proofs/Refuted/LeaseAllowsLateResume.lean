import Claims.Lease
open Aeneas Aeneas.Std Result WP

namespace rules.web

/-- At the exact grace deadline (`now = since + grace`), a detached game has
expired and must reject a resume. Weakening `elapsed >= grace` to `>` lets a
late refresh slip through. -/
theorem resuming_at_expiry_is_noticed : ¬ StreamLeaseAuthority := by
  intro h
  have wrong := h.2.2.2.2.1 (.Detached 1#u64 10#u64) 2#u64 70#u64 60#u64
  have resumed : Lease.attach (.Detached 1#u64 10#u64) 2#u64 70#u64 60#u64 ⦃ r => r.1 = true ⦄ := by
    unfold Lease.attach Lease.expire
    have hge : 70#u64 >= 10#u64 := by decide
    simp only [hge, ite_true]
    step as ⟨elapsed, hel⟩
    have notgt : ¬ (elapsed > 60#u64) := by scalar_tac
    simp only [notgt, ite_false]
    simp
  obtain ⟨r, checked, first⟩ := spec_exists (spec_and wrong resumed)
  simp at checked
  rw [checked] at first
  simp at first

end rules.web
