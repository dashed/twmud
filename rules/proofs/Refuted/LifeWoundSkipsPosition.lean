import Claims.Life
open Aeneas Aeneas.Std Result

namespace rules.life

/-- If `Life::adjusted` updates `hit_points` without updating `state` via `position(...)`,
a standing character adjusted to -20 hit points remains `Standing` instead of `Dead`,
violating `LifeInvariants`. -/
theorem wound_without_position_update_is_noticed : ¬ LifeInvariants := by
  intro h
  let body : Body := { paralysed := false, mounted := false }
  have hadj := h.2 10#i32 .Standing (-20#i32) body
  have hbug :
      Life.adjusted { hit_points := 10#i32, state := .At .Standing } (-20#i32) body =
        ok { hit_points := -20#i32, state := .At .Standing } := by
    simp [Life.adjusted, Life.is_dead]
  rw [hbug] at hadj
  have hrule : rules.position.rule (-20#i32).val false false .Standing = .Dead := by
    simp [rules.position.rule, I32.ofInt_val_eq]
  rw [hrule] at hadj
  cases hadj

end rules.life
