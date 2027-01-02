import Claims.Replay
open Aeneas Aeneas.Std Result WP

namespace rules.web

/-- The page saw event one. The second event is retained. Refusing this
cursor would lose a complete, recoverable suffix at the oldest boundary. -/
theorem rejecting_the_oldest_cursor_is_noticed : ¬ ReplayWindowIsExact := by
  intro h
  have wrong := h 2#u64 1#u64 1#u64
  have refused : replay_start 2#u64 1#u64 1#u64 ⦃ r => r = none ⦄ := by
    unfold replay_start
    have fits : ¬ (1#u64 > 2#u64) := by decide
    simp only [fits, ite_false]
    step as ⟨before, hb⟩
    have boundary : 1#u64 ≤ before := by scalar_tac
    simp [boundary]
  obtain ⟨r, checked, first⟩ := spec_exists (spec_and wrong refused)
  rw [first] at checked
  simp at checked

end rules.web
