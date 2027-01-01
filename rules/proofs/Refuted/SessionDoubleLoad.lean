import Proofs.LiveSeatQueries
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.seats
open admission
open rules.table (answer)

/-- A loaded character is present even without a controller. The second
request is made with an empty menu and the same character. -/
theorem loading_an_adrift_body_twice_is_noticed : ¬ OneLiveSeat := by
  intro law
  obtain ⟨s, h, room, one⟩ := one_waiting law
  obtain ⟨r, t, did, what⟩ := ((law Unit single).2 _ _ h).2.2.1 () false room
  have mem : single.key () ∈ drift s single := by simp [drift, one]
  cases r with
  | Ok _ => exact (what.1.1 mem).elim
  | Err why =>
    obtain ⟨c, seen, who⟩ := find_controller h ()
    have clear := (no_controller who).mpr (h.unheld mem)
    subst c
    have fits : s.adrift.val.length < Usize.max := room.2
    have push : alloc.vec.Vec.push s.adrift () ⦃ v => v.val = s.adrift.val ++ [()] ⦄ := by
      step as ⟨_, pushed⟩
      exact pushed
    obtain ⟨v, pushed, _⟩ := answer push
    simp [Seats.load, Seats.may_load, seen, may_load, Permit.issue, single.copies, pushed] at did

end rules.session.ownership.seats
