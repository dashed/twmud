import Proofs.LiveSeatFacts
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.seats
open admission
open rules.table (answer)

variable {N : Type} {a : Names N} {s : Seats N} {owners : Owners N}

/-- Search goes through real stored names. Absence means following the entire
list and finding no equal name, including differently capitalised spellings. -/
theorem locate (a : Names N) (s : Seats N) (n : N) :
    Seats.place a.same a.copy s n ⦃ r => match r with
      | none => a.key n ∉ drift s a
      | some i => ∃ lt : i.val < s.adrift.val.length, a.key s.adrift.val[i.val] = a.key n ⦄ := by
  unfold Seats.place Seats.place_loop
  apply loop.spec_decr_nat (measure := fun i => s.adrift.val.length - i.val)
    (inv := fun i => i.val ≤ s.adrift.val.length ∧
      ∀ j (hj : j < s.adrift.val.length), j < i.val → a.key s.adrift.val[j] ≠ a.key n)
  · rintro i ⟨limit, passed⟩
    unfold Seats.place_loop.body
    by_cases inside : i < alloc.vec.Vec.len s.adrift
    · simp only [inside, ite_true]
      have lt : i.val < s.adrift.val.length := by scalar_tac
      step as ⟨x, hx⟩
      apply spec_bind (a.compares x n)
      intro b check
      cases b
      · simp only [Bool.false_eq_true, ite_false]
        step as ⟨next, hx'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj less
        rcases Nat.lt_or_eq_of_le (show j ≤ i.val by scalar_tac) with before | rfl
        · exact passed j hj before
        · rw [← hx]
          exact fun equal => Bool.false_ne_true (check.mpr equal)
      · simp only [ite_true, spec_ok]
        exact ⟨lt, by rw [← hx]; exact check.mp rfl⟩
    · simp only [inside, ite_false, spec_ok]
      intro mem
      obtain ⟨x, here, same⟩ := List.mem_map.mp mem
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem here
      exact passed j hj (by scalar_tac) same
  · simp

theorem has (a : Names N) (s : Seats N) (n : N) :
    ∃ b, Seats.has_adrift a.same a.copy s n = ok b ∧ (b = true ↔ a.key n ∈ drift s a) := by
  obtain ⟨r, did, what⟩ := answer (locate a s n)
  cases r with
  | none => exact ⟨false, by simp [Seats.has_adrift, did], by simp [what]⟩
  | some i =>
    obtain ⟨lt, key⟩ := what
    have mem : a.key n ∈ drift s a := key ▸ List.mem_map_of_mem (List.getElem_mem lt)
    exact ⟨true, by simp [Seats.has_adrift, did], by simp [mem]⟩

theorem find_controller (h : Stable a s owners) (n : N) :
    ∃ found, Seats.controller a.same a.copy s n = ok found ∧
      ∀ i, found.map (fun id => id.val) = some i ↔ Holds a s.playing i (a.key n) :=
  h.observed.2 n

theorem no_controller {n : N} {found : Option U64}
    (seen : ∀ i, found.map (fun id => id.val) = some i ↔ Holds a s.playing i (a.key n)) :
    found = none ↔ ∀ i, ¬ Holds a s.playing i (a.key n) := by
  cases found with
  | none => simp [← seen]
  | some id => exact iff_of_false (by simp) (fun nope => nope id.val ((seen _).mp rfl))

theorem observations (h : Stable a s owners) : Observations a s owners := by
  refine ⟨h.sound, h.account, ?_, find_controller h, ?_, has a s⟩
  · intro id
    simp [Seats.body, h.observed.1, h.account.1]
  · exact ⟨_, rfl, by simp [alloc.vec.Vec.deref, alloc.vec.Vec.val]⟩

/-- Start with a real, successful load into a previously empty world. A second
load, and taking this body back, are checked against this same premise. -/
theorem one_waiting (law : OneLiveSeat) :
    ∃ s : Seats Unit, Stable single s (fun _ => none) ∧ Vacancy s ∧ s.adrift.val = [()] := by
  obtain ⟨⟨s, _, h, empty, room⟩, step⟩ := law Unit single
  have absent : Absent single s () :=
    ⟨by simp [drift, empty], by simp [Holds, h.account.1]⟩
  obtain ⟨r, t, _, what⟩ := (step _ _ h).2.2.1 () false room
  cases r with
  | Err why =>
    cases why
    · exact (what.2 absent).elim
    · exact (Bool.false_ne_true what.2.2).elim
  | Ok _ =>
    obtain ⟨_, _, stable, playing, list, _⟩ := what
    have one : t.adrift.val = [()] := by simp [list, empty]
    have fits : t.adrift.val.length < Usize.max := by rw [one]; scalar_tac
    exact ⟨t, stable, ⟨by rw [playing]; exact room.1, fits⟩, one⟩

end rules.session.ownership.seats
