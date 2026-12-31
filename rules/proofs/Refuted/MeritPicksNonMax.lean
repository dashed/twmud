import Claims.Merit
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.merit

/-- If `best_at` ignores merit scores and returns index `0`, picking `[worth 1, worth 5]` returns
the worse ability at index `0`, violating `MeritInvariants`. -/
theorem picking_non_max_merit_is_noticed : ¬ MeritInvariants := by
  intro h
  let low : Merit := { worth := 1#u8, level := 1#u8 }
  let high : Merit := { worth := 5#u8, level := 1#u8 }
  let merits : Slice Merit := .from [low, high] (by scalar_tac)
  have hspec := h.2.2.2.2.2 merits 0#usize
  obtain ⟨r, hr, hp⟩ := rules.table.answer hspec
  have hgt : Slice.len merits > 0#usize := by
    have : (Slice.len merits).val = 2 := by simp [merits]
    scalar_tac
  have hbug : best_at merits 0#usize = ok (some 0#usize) := by
    simp [best_at, hgt]
  rw [hbug] at hr
  cases Result.ok_injective hr
  rcases hp with ⟨_, hmax⟩
  have h0 : (0#usize).val = 0 := rfl
  have hnb := hmax 1 (by simp [merits])
  apply hnb
  left
  simp only [h0, merits, low, high]
  scalar_tac

end rules.merit
