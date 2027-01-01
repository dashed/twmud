import Proofs.LiveSeatQueries
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.seats
open admission
open rules.table (answer)

variable {N : Type} {a : Names N} {s : Seats N} {owners : Owners N}

theorem entry (h : Stable a s owners) : Entry a s owners := by
  intro source i n g issued id body menu room
  obtain ⟨b, found, where_⟩ := has a s body
  obtain ⟨r, t, did, reply⟩ :=
    (controls_entry N a _ _ h.played).2.1 source i n g issued id body b menu room.1
  refine ⟨r, ⟨t, s.adrift⟩, by simp [Seats.enter, found, did], ?_⟩
  have when_ : b = false ↔ a.key body ∉ drift s a := by cases b <;> simp [← where_]
  cases r with
  | none =>
    refine ⟨by rw [reply.1], ?_⟩
    exact fun ready => reply.2 ⟨when_.mpr ready.2.1, ready.1, ready.2.2⟩
  | some p =>
    obtain ⟨⟨no, at_menu, free⟩, placed, right, used⟩ := reply
    have away := when_.mp no
    exact ⟨at_menu, away, free, h.moved placed.1 h.distinct (fun _ mem => mem) away,
      rfl, right, used⟩

private theorem load_choice (h : Stable a s owners) (n : N) (menu : Bool) :
    ∃ r, Seats.may_load a.same a.copy s n menu = ok r ∧
      match r with
      | .Err .IsInTheWorld => ¬ Absent a s n
      | .Err .IsAtTheMenu => Absent a s n ∧ menu = true
      | .Ok () => Absent a s n ∧ menu = false := by
  obtain ⟨b, found, present⟩ := has a s n
  obtain ⟨c, did, who⟩ := find_controller h n
  have clear := no_controller who
  cases b
  · cases c with
    | none =>
      have away : Absent a s n := ⟨fun mem => Bool.false_ne_true (present.mpr mem), clear.mp rfl⟩
      cases menu
      · exact ⟨.Ok (), by simp [Seats.may_load, found, did, may_load], away, rfl⟩
      · exact ⟨.Err .IsAtTheMenu, by simp [Seats.may_load, found, did, may_load], away, rfl⟩
    | some id =>
      exact ⟨.Err .IsInTheWorld, by simp [Seats.may_load, found, did, may_load],
        fun away => by cases clear.mpr away.2⟩
  · exact ⟨.Err .IsInTheWorld, by simp [Seats.may_load, found, may_load],
      fun away => away.1 (present.mp rfl)⟩

theorem load (h : Stable a s owners) : Load a s owners := by
  intro body menu room
  obtain ⟨r, did, reply⟩ := load_choice h body menu
  cases r with
  | Err why =>
    refine ⟨.Err why, s, by simp [Seats.load, did], rfl, ?_⟩
    cases why <;> exact reply
  | Ok u =>
    cases u
    have issued : Permit.issue a.copy a.same body = ok (body, ⟨some body⟩) := by
      simp [Permit.issue, a.copies]
    have fits : s.adrift.val.length < Usize.max := room.2
    have push : alloc.vec.Vec.push s.adrift body ⦃ v => v.val = s.adrift.val ++ [body] ⦄ := by
      step as ⟨_, pushed⟩
      exact pushed
    obtain ⟨d, saved, pushed⟩ := answer push
    exact ⟨.Ok ⟨some body⟩, ⟨s.playing, d⟩, by simp [Seats.load, did, issued, saved],
      reply.1, reply.2, h.extra reply.1 pushed, rfl, pushed, rfl, .issue rfl issued⟩

theorem disconnect (h : Stable a s owners) : Disconnect a s owners := by
  intro id room
  obtain ⟨r, t, did, returned, _, _⟩ :=
    (one_controller N a).2 _ _ h.played |>.2.2.2.2 id
  obtain ⟨stable, gone⟩ := h.dropped (.release h.played did)
  rw [h.account.1] at returned
  cases own : owners id.val with
  | none =>
    rw [own] at returned
    subst r
    exact ⟨⟨t, s.adrift⟩, by simp [Seats.disconnect, did], stable, by simp⟩
  | some p =>
    rcases p with ⟨n, source⟩
    rw [own] at returned
    subst r
    have fits : s.adrift.val.length < Usize.max := room
    have push : alloc.vec.Vec.push s.adrift n ⦃ v => v.val = s.adrift.val ++ [n] ⦄ := by
      step as ⟨_, pushed⟩
      exact pushed
    obtain ⟨d, saved, pushed⟩ := answer push
    exact ⟨⟨t, d⟩, by simp [Seats.disconnect, did, a.copies, saved],
      stable.extra (gone _ _ own) pushed, pushed⟩

private theorem grant_name {source : Admission} {i : U64} {n : N} {g : Grant N}
    (issued : request source i n = ok (some g)) : Grant.impl.confirmed g = ok n := by
  obtain ⟨r, eq, _, right⟩ := grants N source i n
  rw [issued] at eq
  have good := (right g).mp (Result.ok_injective eq).symm
  simp [Grant.impl.confirmed, good.2.2]

theorem reconnect (h : Stable a s owners) : Reconnect a s owners := by
  intro source i n g issued id room
  obtain ⟨where_, found, what⟩ := answer (locate a s n)
  have nameRead := grant_name issued
  cases where_ with
  | none => exact ⟨.Absent g, s, by simp [Seats.back, nameRead, found], rfl, rfl, what⟩
  | some p =>
    obtain ⟨lt, same⟩ := what
    let x := s.adrift.val[p.val]
    have mem : a.key x ∈ drift s a := List.mem_map_of_mem (List.getElem_mem lt)
    obtain ⟨r, t, did, reply⟩ := (controls_entry N a _ _ h.played).1 source i n g issued id x room
    have access : Available a s.playing i n id x ↔ i = id ∧ owners id.val = none := by
      have unheld := h.unheld mem
      simp [Available, Free, h.account.1, unheld, show a.key n = a.key x from same.symm]
    obtain ⟨_, read, rfl⟩ := answer (alloc.vec.Vec.index_usize_spec s.adrift p lt)
    have read_x : alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice N) s.adrift p = ok x :=
      read
    simp only [Seats.back, nameRead, bind_ok, found, read_x, a.copies, did]
    cases r with
    | Err rejected =>
      exact ⟨.Refused, ⟨t, s.adrift⟩, rfl, by rw [reply.2.1], same ▸ mem,
        fun ready => reply.2.2 (access.mpr ready)⟩
    | Ok u =>
      cases u
      obtain ⟨⟨old, d⟩, erased, val, rest⟩ := answer (table.remove_spec alloc.alloc.Global s.adrift p lt)
      obtain ⟨l, r, whole, index⟩ := split_at _ _ lt
      have taken : d.val = l ++ r := by
        rw [rest, whole]
        exact (congrArg (fun j => (l ++ _ :: r).eraseIdx j) index).trans (remove_at _ _ _)
      obtain ⟨distinct, keep, apart⟩ := h.without whole
      have stable : Stable a ⟨t, d⟩ (replaceAt owners id (some (x, source))) :=
        h.moved reply.2.1 (by rw [taken]; exact distinct) (by rw [taken]; exact keep)
          (by rw [taken]; exact apart)
      obtain ⟨eq, free⟩ := access.mp reply.1
      exact ⟨.Back x, ⟨t, d⟩, by simp [erased, val, x], eq, free, same.symm,
        stable, l, r, whole, taken⟩

theorem leave (h : Stable a s owners) : Leave a s owners := by
  intro id
  constructor
  · obtain ⟨r, t, did, tracked, what⟩ := (controls_entry N a _ _ h.played).2.2.2 id
    obtain ⟨stable, gone⟩ := h.dropped tracked
    refine ⟨r, ⟨t, s.adrift⟩, by simp [Seats.to_menu, did], stable, rfl, ?_⟩
    cases own : owners id.val with
    | none => rw [own] at what; exact what
    | some p =>
      rcases p with ⟨n, source⟩
      rw [own] at what
      exact ⟨what.1, what.2.1, gone _ _ own⟩
  · obtain ⟨r, t, did, returned, _, _⟩ := (one_controller N a).2 _ _ h.played |>.2.2.2.2 id
    rw [h.account.1] at returned
    exact ⟨⟨t, s.adrift⟩, by simp [Seats.discard, did, returned],
      (h.dropped (.release h.played did)).1, rfl⟩

theorem remove (h : Stable a s owners) : Remove a s owners := by
  intro n
  obtain ⟨p, found, what⟩ := answer (locate a s n)
  cases p with
  | none => exact ⟨false, s, by simp [Seats.gone, found], h, rfl, by simp [what]⟩
  | some i =>
    obtain ⟨lt, same⟩ := what
    obtain ⟨⟨old, d⟩, erased, val, rest⟩ :=
      answer (table.remove_spec alloc.alloc.Global s.adrift i lt)
    obtain ⟨l, r, whole, index⟩ := split_at _ _ lt
    have taken : d.val = l ++ r := by
      rw [rest, whole]
      exact (congrArg (fun j => (l ++ _ :: r).eraseIdx j) index).trans (remove_at _ _ _)
    obtain ⟨distinct, keep, _⟩ := h.without whole
    refine ⟨true, ⟨s.playing, d⟩, by simp [Seats.gone, found, erased], ?_, rfl, ?_⟩
    · refine ⟨h.played, by simp only [drift, taken]; exact distinct, ?_⟩
      intro j k held mem
      exact h.separate j _ held (keep _ (by simpa only [drift, taken] using mem))
    · simp only [ite_true]
      exact ⟨l, _, r, whole, same, taken⟩

end rules.session.ownership.seats
