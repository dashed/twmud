import Claims.Replay
open Aeneas Aeneas.Std Result WP

namespace rules.web

theorem replay_window_is_exact : ReplayWindowIsExact := by
  intro latest retained cursor
  unfold replay_start
  split
  · simp only [spec_ok]
    left
    scalar_tac
  · step as ⟨before, hb⟩
    split
    · simp only [spec_ok]
      exact Or.inr (Or.inl (by scalar_tac))
    · split
      · simp only [spec_ok]
        exact Or.inr (Or.inr (by scalar_tac))
      · step as ⟨start, hs⟩
        exact ⟨by scalar_tac, by scalar_tac, by scalar_tac⟩

end rules.web
