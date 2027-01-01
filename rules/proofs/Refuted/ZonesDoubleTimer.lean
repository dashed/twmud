import Claims.Zones
open Aeneas Aeneas.Std Result

namespace rules.zones

/-- If `State::after_an_hour` posts a second timer for a zone already in `State::Waits`, two hours
on a zone with lifespan 0 post two timers (`timers = 2`), violating `ZoneInvariants`. -/
theorem double_zone_timer_is_noticed : ¬ ZoneInvariants := by
  intro h
  let rules : Rules := { lifespan := (-1)#i32, mode := 1#i32, can_be_swept := false }
  rcases h.1 rules [.hour, .hour] with ⟨s0, s', n', b', h0, hrun, hacc⟩
  have h0' : State.first rules = ok (.Grows 0#i32) := by
    simp [State.first, State.after_reset, rules]
  rw [h0'] at h0
  cases Result.ok_injective h0
  have hgt : (0#i32) > (-1)#i32 := by decide
  have hrun' : runTurns rules (.Grows 0#i32) 0 false [.hour, .hour] =
      ok (.Waits, 2, false) := by
    simp [runTurns, stepTurn, State.after_an_hour, rules, hgt, bind_ok]
  rw [hrun'] at hrun
  cases Result.ok_injective hrun
  have h1 := hacc.2.1 rfl
  simp at h1

end rules.zones
