import Proofs.LiveSeatQueries
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.seats
open admission
open rules.table (answer)

/-- One successful return should take the sole name out of the adrift list.
A clone hands it back while retaining it there. -/
theorem leaving_the_seat_adrift_is_noticed : ¬ OneLiveSeat := by
  intro law
  obtain ⟨s, h, room, one⟩ := one_waiting law
  let g : Grant Unit := ⟨0#u64, ()⟩
  have issued : request (.created false false true) 0#u64 () = ok (some g) := by
    simp [request, Grant.newcomer, g]
  obtain ⟨r, t, did, what⟩ :=
    (law Unit single).2 _ _ h |>.2.2.2.2.1 (.created false false true) 0#u64 () g issued 0#u64 room.1
  cases r with
  | Absent _ => exact (what.2.2 (by simp [drift, one])).elim
  | Refused => exact (what.2.2 ⟨rfl, rfl⟩).elim
  | Back n =>
    have held := what.2.2.2.1.holds (n := n) (i := 0) (g := .created false false true)
      (by simp [replaceAt])
    have not_there := what.2.2.2.1.separate _ _ held
    obtain ⟨p, found, where_⟩ := answer (locate single s ())
    cases p with
    | none => exact (where_ (by simp [drift, one])).elim
    | some i =>
      obtain ⟨lt, _⟩ := where_
      obtain ⟨x, read, _⟩ := answer (alloc.vec.Vec.index_usize_spec s.adrift i lt)
      obtain ⟨reply, new, reserved, _⟩ := (controls_entry Unit single _ _ h.played).1
        (.created false false true) 0#u64 () g issued 0#u64 x room.1
      have right : Grant.impl.confirmed g = ok () := rfl
      cases reply with
      | Err _ => simp [Seats.back, right, found, read, single.copies, reserved] at did
      | Ok u =>
        cases u
        simp [Seats.back, right, found, read, single.copies, reserved] at did
        obtain ⟨_, rfl⟩ := did
        exact not_there (by simp [drift, one, single])

end rules.session.ownership.seats
