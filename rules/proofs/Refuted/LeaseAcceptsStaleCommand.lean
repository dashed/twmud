import Claims.Lease
open Aeneas Aeneas.Std Result WP

namespace rules.web

/-- Turn 1 has been replaced by turn 2. Accepting turn 1's command violates
`StreamLeaseAuthority`. -/
theorem accepting_a_stale_command_is_noticed : ¬ StreamLeaseAuthority := by
  intro h
  have wrong := h.2.2.2.2.2.2 (.Attached 2#u64 0#u64) 1#u64 1#u64
  have accepted : Lease.claim (.Attached 2#u64 0#u64) 1#u64 1#u64 ⦃ r => r.1 = true ⦄ := by
    unfold Lease.claim
    have notmax : ¬ (0#u64 = core.num.U64.MAX) := by decide
    simp only [notmax, ite_false]
    step as ⟨next, hnext⟩
    have hord : ¬ (1#u64 != next) := by
      have : next = 1#u64 := by apply UScalar.eq_of_val_eq; scalar_tac
      simp [this]
    simp [hord]
  obtain ⟨r, checked, first⟩ := spec_exists (spec_and wrong accepted)
  simp at checked
  rw [checked] at first
  simp at first

end rules.web
