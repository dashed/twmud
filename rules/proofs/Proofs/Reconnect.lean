import Proofs.LiveSeats
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.seats
open admission
open rules.table (answer)

variable {N : Type} {a : Names N} {s : Seats N} {owners : Owners N}

private theorem through_player (plays : Slice Bool) (at_ : Nat) (at_player : at_ < plays.val.length)
    (one : ∀ i (lt : i < plays.val.length), plays.val[i] = true ↔ i = at_) :
    ∃ count, how_many_end plays = ok count ∧ count.val = at_ + 1 := by
  obtain ⟨count, did, _, before, last⟩ :=
    answer (session_invariants.2.2.2.2.2.1 plays)
  refine ⟨count, did, Nat.le_antisymm ?_ ?_⟩
  · apply Nat.le_of_not_gt
    intro gt
    have no := before at_ at_player gt
    rw [(one at_ at_player).mpr rfl] at no
    cases no
  · apply Nat.le_of_not_gt
    intro lt
    obtain ⟨pos, is_last⟩ := last (by omega)
    have eq := (one _ _).mp (is_last (by omega))
    omega

private theorem left_room (h : Stable a s owners) {id : U64} {t : Seats N}
    (stable : Stable a t (replaceAt owners id none)) (room : Vacancy s) :
    t.playing.connected.entries.length < Usize.max := by
  have smaller := table.fewer (t := s.playing.connected) stable.sound.sorted fun k occupied => by
    rw [stable.account.1] at occupied
    by_cases same : k = id.val
    · simp [replaceAt, same] at occupied
    · simpa [h.account.1, replaceAt, same] using occupied
  exact Nat.lt_of_le_of_lt smaller room.1

/-- An end that has no seat does not push to the adrift list and needs no spare slot. -/
private theorem late_end (h : Stable a s owners) {id : U64} (free : owners id.val = none) :
    ∃ t, Seats.disconnect a.same a.copy s id = ok (none, t) ∧ Stable a t owners := by
  obtain ⟨r, t, did, returned, _, _⟩ :=
    (one_controller N a).2 _ _ h.played |>.2.2.2.2 id
  rw [h.account.1, free] at returned
  subst r
  have eq : replaceAt owners id none = owners := by
    funext j
    by_cases same : j = id.val <;> simp [replaceAt, same, free]
  have stable := (h.dropped (.release h.played did)).1
  rw [eq] at stable
  exact ⟨⟨t, s.adrift⟩, by simp [Seats.disconnect, did], stable⟩

theorem reclaims_seat : ReclaimsSeat := by
  intro N a s owners old next n original source grant spelling plays at_ at_player h room
    prior free issued same one
  obtain ⟨count, counted, reached⟩ := through_player plays at_ at_player one
  have ne : old.val ≠ next.val := by
    intro eq
    rw [eq, free] at prior
    cases prior
  obtain ⟨lost, detached, adrift, list⟩ := disconnect h old room.2
  rw [prior, Option.map_some] at detached list
  have waiting : a.key n ∈ drift lost a := by simp [drift, list]
  obtain ⟨was, seen, present⟩ := has a lost n
  rw [present.mpr waiting] at seen
  have vacant : replaceAt owners old none next.val = none := by simp [replaceAt, Ne.symm ne, free]
  obtain ⟨r, back, took, answer⟩ := reconnect adrift source next spelling grant issued next
    (left_room h adrift room)
  cases r with
  | Absent _ => exact (answer.2.2 (same.symm ▸ waiting)).elim
  | Refused => exact (answer.2.2 ⟨rfl, vacant⟩).elim
  | Back body =>
    obtain ⟨_, _, key, stable, l, r, all_, _⟩ := answer
    have mem : body ∈ lost.adrift.val := by rw [all_]; simp
    have exact_name : body = n := by
      rw [list] at mem
      rcases List.mem_append.mp mem with before | last
      · have member : a.key n ∈ drift s a :=
          (key.symm.trans same) ▸ List.mem_map_of_mem before
        exact (h.separate _ _ (h.holds prior) member).elim
      · exact List.mem_singleton.mp last
    subst body
    have now := stable.holds (i := next.val) (n := n) (g := source) (by simp [replaceAt])
    obtain ⟨b, off, there⟩ := has a back n
    have no : b = false := by
      cases b
      · rfl
      · exact (stable.separate _ _ now (there.mp rfl)).elim
    subst b
    have gone : replaceAt (replaceAt owners old none) next (some (n, source)) old.val = none :=
      by simp [replaceAt, ne]
    obtain ⟨late, ended, final_⟩ := late_end stable gone
    obtain ⟨found, lookup, reads⟩ := find_controller final_ spelling
    have identifies := (reads next.val).mpr (by simp [Holds, final_.account.1, replaceAt, same])
    have kept : found = some next := by
      cases found with
      | none => cases identifies
      | some id => exact congrArg some (UScalar.eq_of_val_eq (Option.some.inj identifies))
    rw [kept] at lookup
    exact ⟨count, lost, back, late, counted, reached, detached, seen, took, off,
      by simp [Seats.body, stable.observed.1, stable.account.1, gone], ended,
      by simp [Seats.body, final_.observed.1, final_.account.1, replaceAt], lookup, final_⟩

end rules.session.ownership.seats
