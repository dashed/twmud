import Claims.Control
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.seats
open admission

/-- An end is reported for the right body, which goes adrift exactly as
usual. The private controller lookup still finds the old connection. -/
theorem leaving_the_old_controller_on_disconnect_is_noticed : ¬ EverySession := by
  intro law
  obtain ⟨_, _, s, p, _, _, _, _, run, room, before⟩ :=
    (law Unit single).1 0#u64 () (.created false false true) (.inr (.inr rfl))
  obtain ⟨returned, t, did, _, gone, _⟩ :=
    ((law Unit single).2 _ _ _ run).2.2.2 0#u64 room.2
  have held : Links.body single.same s.playing 0#u64 = ok (some ()) := before
  have fits : s.adrift.val.length < Usize.max := room.2
  have push : alloc.vec.Vec.push s.adrift () ⦃ v => v.val = s.adrift.val ++ [()] ⦄ := by
    step as ⟨_, pushed⟩
    exact pushed
  obtain ⟨d, saved, _⟩ := rules.table.answer push
  simp [Seats.disconnect, held, single.copies, saved] at did
  obtain ⟨_, rfl⟩ := did
  simp [Seats.body, held] at gone

end rules.session.ownership.seats
