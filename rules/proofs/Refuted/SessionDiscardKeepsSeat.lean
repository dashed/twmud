import Claims.Control
open Aeneas Aeneas.Std Result

namespace rules.session.ownership.seats
open admission

/-- A purge reports the body that was there, but leaves the private playing
table unchanged so the discarded connection still looks like the controller. -/
theorem leaving_the_old_controller_on_discard_is_noticed : ¬ SessionControl := by
  intro law
  obtain ⟨_, _, s, _, _, _, _, _, run, _, before⟩ :=
    (law.1 Unit single).1 0#u64 () (.created false false true) (.inr (.inr rfl))
  obtain ⟨_, t, did, _, gone, _⟩ :=
    (law.2 Unit single _ _ _ run).2 0#u64
  have held : Links.body single.same s.playing 0#u64 = ok (some ()) := before
  simp [Seats.discard, held, single.copies] at did
  obtain ⟨_, rfl⟩ := did
  simp [Seats.body, held] at gone

end rules.session.ownership.seats
