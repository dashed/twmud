import Proofs.LiveSeatQueries
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.seats
open admission
open rules.table (answer)

/-- Start with a player at the first connection. If finding a disconnected body
returns the menu grant instead of the seat, a proper takeover is impossible. -/
theorem missing_the_waiting_body_is_noticed : ¬ ReclaimsSeat := by
  intro law
  let source := Admission.created false false true
  let g : Grant Unit := ⟨1#u64, ()⟩
  let plays : Slice Bool := .from [true] (by scalar_tac)
  obtain ⟨links, h, _, _, _, length⟩ :=
    (one_controller Unit single).1 0#u64 () source rfl
  let s : Seats Unit := ⟨links, alloc.vec.Vec.new Unit⟩
  have stable : Stable single s (replaceAt (fun _ => none) 0#u64 (some ((), source))) :=
    ⟨h, by simp [drift, s], by simp [drift, s]⟩
  have room : Vacancy s := by
    refine ⟨?_, ?_⟩
    · change links.connected.entries.length < Usize.max
      scalar_tac
    · change 0 < Usize.max
      scalar_tac
  have one : ∀ i (lt : i < plays.val.length), plays.val[i] = true ↔ i = 0 := by
    intro i lt
    have below : i < 1 := lt
    have zero : i = 0 := by omega
    subst i
    simp [plays]
  obtain ⟨_, lost, back, _, _, _, _, _, took, _⟩ := law Unit single s _
    0#u64 1#u64 () source source g () plays 0 (by simp [plays]) stable room
    (by simp [replaceAt]) (by simp [replaceAt]) (by simp [source, request, Grant.newcomer, g])
    rfl one
  obtain ⟨p, found, _⟩ := answer (locate single lost ())
  have nameRead : Grant.impl.confirmed g = ok () := rfl
  cases p <;> simp [Seats.back, nameRead, found] at took

end rules.session.ownership.seats
