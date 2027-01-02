import Claims.Lease
open Aeneas Aeneas.Std Result WP

namespace rules.web

/-- When a game finishes right after handoff to turn 2, refusing delivery on
`Finished` misreports `Replaced` and drops the unread final output. -/
theorem dropping_final_output_on_end_is_noticed : ¬ StreamDeliveryDuringHandoff := by
  intro h
  have wrong := h.1 (.Finished 2#u64) 2#u64 true 2#u64 2#u64 1#u64
  have dropped : delivery (.Finished 2#u64) 2#u64 true 2#u64 2#u64 1#u64 ⦃ r => r = .Replaced ⦄ := by
    simp [delivery]
  obtain ⟨r, checked, first⟩ := spec_exists (spec_and wrong dropped)
  rw [first] at checked
  simp at checked

end rules.web
