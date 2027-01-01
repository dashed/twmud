import Proofs.LiveSeatChanges
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.seats
open admission
open rules.table (answer)

variable {N : Type} {a : Names N} {s : Seats N} {owners : Owners N}

theorem can_rename (h : Stable a s owners) (old new : N) (used : Bool) :
    ∃ b, Seats.may_rename a.same a.copy s old new used = ok b ∧
      (b = true ↔ Target a s old new used) := by
  obtain ⟨eq, compared, same⟩ := answer (a.compares old new)
  obtain ⟨away, seen, present⟩ := has a s new
  obtain ⟨found, did, holds⟩ := find_controller h new
  have clear := no_controller holds
  refine ⟨eq || (!(used || found.isSome) && !away), ?_, ?_⟩
  · cases used <;> cases found <;>
      simp [Seats.may_rename, compared, did, seen, session_invariants.2.2.2.2.2.2.2,
        core.option.Option.is_some]
  · simp [Target, Absent, ← same, ← present, ← clear, and_comm, and_left_comm, and_assoc]

private theorem wide (i : U64) : (UScalar.cast .U128 i).val = i.val :=
  UScalar.cast_val_mod_pow_greater_numBits_eq .U128 i (by simp)

theorem rename (h : Stable a s owners) : Rename a s owners := by
  intro old new used room
  obtain ⟨b, checked, right⟩ := can_rename h old new used
  cases b
  · exact ⟨false, none, s, checked, right, by simp [Seats.rename, checked], rfl, .inl rfl⟩
  have target := right.mp rfl
  obtain ⟨found, did, holds⟩ := find_controller h old
  cases found with
  | some id =>
    have held := (holds id.val).mp rfl
    have own : ∃ n source, owners id.val = some (n, source) ∧ a.key n = a.key old := by
      cases prior : owners id.val with
      | none => simp [Holds, h.account.1, prior] at held
      | some p =>
        rcases p with ⟨n, source⟩
        exact ⟨n, source, rfl, by simpa [Holds, h.account.1, prior] using held⟩
    obtain ⟨n, source, prior, key⟩ := own
    have available : (∀ j, j ≠ id.val → ¬ Holds a s.playing j (a.key new)) ∧
        a.key new ∉ drift s a := by
      rcases target with same | ⟨_, absent⟩
      · rw [← same]
        exact ⟨fun j other also => other (h.sound.unique _ _ _ also held), h.separate _ _ held⟩
      · exact ⟨fun j _ => absent.2 j, absent.1⟩
    obtain ⟨⟨before, t⟩, inserted, was, _, _⟩ :=
      answer (table.insert_changes_one_key s.playing.connected h.sound.sorted
        (UScalar.cast .U128 id) new room.1)
    have old_value : before = some n := by simp [was, wide, h.account.1, prior]
    subst before
    have changed := History.rename h.played prior available.1 room.1 inserted
    have stable := h.moved (d := s.adrift) changed h.distinct (fun _ mem => mem) available.2
    exact ⟨true, some n, ⟨⟨t⟩, s.adrift⟩, checked, right,
      by simp [Seats.rename, checked, did, lift, inserted], rfl, key, .inl ⟨id, source, prior, rfl, stable⟩⟩
  | none =>
    have clear := (no_controller holds).mp rfl
    obtain ⟨where_, place, what⟩ := answer (locate a s old)
    cases where_ with
    | none =>
      exact ⟨true, none, s, checked, right, by simp [Seats.rename, checked, did, place],
        rfl, .inr ⟨what, clear⟩⟩
    | some i =>
      obtain ⟨lt, same⟩ := what
      obtain ⟨l, r, whole, index⟩ := split_at _ _ lt
      have ok_ : Target a s s.adrift.val[i.val] new used := by simpa [Target, same] using target
      have change : Seats.rename a.same a.copy s old new used ⦃ r t =>
          r = some s.adrift.val[i.val] ∧ t.playing = s.playing ∧
          t.adrift.val = l ++ new :: r ⦄ := by
        unfold Seats.rename
        simp only [checked, bind_ok, ite_true, did, place]
        step as ⟨x, back, val, set⟩
        refine ⟨val, rfl, ?_⟩
        simp [set, whole, index, replace_at]
      obtain ⟨⟨answer_, t⟩, wrote, rfl, playing, written⟩ := answer change
      have now := written
      have stable : Stable a t owners := by
        have := h.renamed whole ok_ now
        simpa [← playing] using this
      exact ⟨true, _, t, checked, right, wrote, rfl, same, .inr ⟨l, r, whole, now, playing, stable⟩⟩

theorem one_live_seat : OneLiveSeat := by
  intro N a
  constructor
  · obtain ⟨t, made, ordered, empty⟩ := table.new_is_empty (T := N)
    let s : Links N := ⟨t⟩
    let d := alloc.vec.Vec.new N
    have first : Links.new a.same = ok s := by simp [Links.new, made, s]
    have zero := table.no_more_than ordered [] (by simp [empty])
    have room : s.connected.entries.length < Usize.max := by
      change t.entries.length < Usize.max
      simp only [List.length_nil] at zero
      scalar_tac
    exact ⟨⟨s, d⟩, by simp [Seats.new, first, d],
      ⟨.start first, by simp [drift, d], by simp [drift, d]⟩, rfl, room,
      by change 0 < Usize.max; scalar_tac⟩
  · intro s owners h
    exact ⟨observations h, entry h, load h, disconnect h, reconnect h, leave h,
      remove h, rename h⟩

end rules.session.ownership.seats
