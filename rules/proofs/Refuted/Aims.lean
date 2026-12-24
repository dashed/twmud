import Proofs.AimsPlace
import Proofs.Table
open Aeneas Aeneas.Std Result WP

/-! The code that lets somebody stop who waits for a turn, and counts them among those who wait. In
their place somebody else has a turn, or nobody is there. -/

namespace rules.aims
open rules.table (answer remove_spec)

theorem whoever_stops_and_still_waits_is_noticed : ¬ WhoeverStopsIsGone := by
  intro claim
  -- 0 aims at 1, and waits for a turn.
  let one : Aim := ⟨0#u64, 1#u64⟩
  let a : Aims := ⟨.from [one] (by simp; scalar_tac), 1#usize⟩
  have list : a.list = [one] := rfl
  have sound : a.Sound := by
    refine ⟨by rw [list]; simp, ?_, by rw [list]; exact Nat.le_refl 1⟩
    rw [list]; intro x hx; rw [List.mem_singleton.mp hx]; decide
  obtain ⟨⟨found, a'⟩, did, sound', -, gone, -⟩ := answer (claim a sound 0#u64)
  -- Nobody is there any more, but one waits.
  have : a'.waiting = a.waiting := by
    unfold Aims.stop at did
    obtain ⟨p, hp, -⟩ := answer (place_spec a 0#u64)
    rw [hp] at did
    simp only [bind_ok] at did
    split at did
    · rw [← (Prod.mk.inj (Result.ok_injective did)).2]
    · rename_i there
      have there : p.val < a.all.length := by scalar_tac
      obtain ⟨⟨x, v⟩, hv, -⟩ := answer (remove_spec alloc.alloc.Global a.all p there)
      simp only [hv, bind_ok] at did
      rw [← (Prod.mk.inj (Result.ok_injective did)).2]
  have fits := sound'.waits
  rw [this, gone, list] at fits
  simp [one, a] at fits

end rules.aims
