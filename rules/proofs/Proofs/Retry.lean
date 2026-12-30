import Claims.Retry
open Aeneas Aeneas.Std Result

namespace rules.install.collection

theorem each_attempt_keeps_its_cause : EachAttemptKeepsItsCause := by
  intro T E A ops disk installed
  constructor
  · intro owner done h
    simp only [settle, h, bind_ok, uncurry_apply_pair]
  · intro first later h
    constructor
    · intro owner done h₂
      simp only [settle, h, h₂, bind_ok, uncurry_apply_pair]
    · intro again done h₂
      refine ⟨?_, rfl⟩
      simp only [settle, h, h₂, bind_ok, uncurry_apply_pair]

end rules.install.collection
