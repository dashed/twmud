import Claims.Zones
open Aeneas Aeneas.Std Result

namespace rules.zones

/-- If `is_monster_wanted` uses `<=` instead of `<`, a monster is allowed when `count == limit`,
exceeding the zone's limit and violating `ZoneInvariants`. -/
theorem monster_over_limit_is_noticed : ¬ ZoneInvariants := by
  intro h
  have hm := h.2.2.2.1 1#i32 1#i32
  have hbug : is_monster_wanted 1#i32 1#i32 = ok true := by
    simp [is_monster_wanted]
  rw [hbug] at hm
  have hfalse : decide ((1#i32).val < (1#i32).val) = false := by decide
  rw [hfalse] at hm
  cases Result.ok_injective hm

end rules.zones
