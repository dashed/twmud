import Proofs.Seats
open Aeneas Aeneas.Std Result WP

/-! The code that lets somebody go to a holder without taking them away from the one before. They are with
the new one then, and on the lists of both. -/

namespace rules.within
open rules.handles (Birth)
open rules.table (answer Entry put_at)

/-- Somebody goes on the seats of a holder, and nobody else leaves theirs. -/
private theorem goes {w : Within} (ordered : w.holders.Ordered)
    (sorted : (w.seats.val.map (fun s => s.key.val)).Pairwise (· ≤ ·))
    (room : w.holders.entries.length < Usize.max) (room' : w.seats.val.length < Usize.max)
    (m : Birth) (kind : U8) (b : Birth) :
    w.put m (.Other kind b) ⦃ _ w' => w'.holders.Ordered ∧ w'.hold m = some (.Other kind b) ∧
      (w'.seats.val.map (fun s => s.key.val)).Pairwise (· ≤ ·) ∧
      w'.holders.entries.length ≤ w.holders.entries.length + 1 ∧
      w'.seats.val.length = w.seats.val.length + 1 ∧
      ∀ s, s ∈ w'.seats.val ↔ (s.key.val = Holder.num (.Other kind b) ∧ s.value = m) ∨ s ∈ w.seats.val ⦄ := by
  unfold Within.put
  simp only [bind_ok, Bool.false_eq_true, ite_false, holder_is ordered]
  step as ⟨k, hk⟩
  apply spec_bind (table.insert_changes_one_key _ ordered k (.Other kind b) room)
  rintro ⟨before, t⟩ ⟨-, ordered', now⟩
  step as ⟨key, hkey⟩
  apply spec_bind (begin_spec sorted key)
  rintro place ⟨a, c, whole, at_, low, high, -⟩
  have total : w.seats.val.length = a.length + c.length := by simp [whole]
  step as ⟨v, hv⟩
  rw [whole, at_, put_at] at hv
  refine ⟨ordered', by simp [Within.hold, now, hk], ?_, ?_, by simp [hv, whole]; omega, fun s => ?_⟩
  · rw [whole, List.map_append, List.pairwise_append] at sorted
    simp only [hv]
    rw [List.map_append, List.map_cons, List.pairwise_append, List.pairwise_cons]
    refine ⟨sorted.1, ⟨?_, sorted.2.1⟩, ?_⟩
    · intro x hx
      obtain ⟨s, hs, rfl⟩ := List.mem_map.mp hx
      exact high s hs
    · intro x hx y hy
      rcases List.mem_cons.mp hy with rfl | hy
      · obtain ⟨s, hs, rfl⟩ := List.mem_map.mp hx
        exact Nat.le_of_lt (low s hs)
      · exact sorted.2.2 x hx y hy
  · refine table.one_more ordered' k.val fun k' hk' => ?_
    rw [now] at hk'
    by_cases y : k' = k.val
    · exact .inl y
    · rw [if_neg y] at hk'; exact .inr hk'
  · simp only [hv, whole, List.mem_append, List.mem_cons, ← hkey]
    constructor
    · rintro (h | rfl | h)
      · exact .inr (.inl h)
      · exact .inl ⟨rfl, rfl⟩
      · exact .inr (.inr h)
    · rintro (⟨h, h'⟩ | h | h)
      · right; left
        cases s; simp only at h h'; subst h'; rw [UScalar.eq_of_val_eq h]
      · exact .inl h
      · exact .inr (.inr h)

private theorem step_put {w w' : Within} {m : Birth} {h : Holder} {answer} (did : w.put m h = ok (answer, w')) :
    w.step (.put m h) = ok w' := by
  simp [Within.step, did]

theorem who_stays_with_the_old_holder_is_noticed : ¬ BothEndsAgree := by
  intro claim
  have many : 2 < Usize.max := by scalar_tac
  obtain ⟨w, new, good⟩ := answer new_is_good
  have none := good.fits
  have none' := good.as_many
  -- 0 goes to one holder, and then to another.
  obtain ⟨⟨_, w1⟩, did1, h1⟩ := answer (goes good.ordered good.sorted (by scalar_tac) (by scalar_tac)
    0#u64 0#u8 0#u64)
  obtain ⟨ordered1, -, sorted1, fits1, fits1', seats1⟩ := h1
  obtain ⟨⟨_, w2⟩, did2, h2⟩ := answer (goes ordered1 sorted1 (by scalar_tac) (by scalar_tac)
    0#u64 1#u8 0#u64)
  obtain ⟨ordered2, now, sorted2, -, -, seats2⟩ := h2
  have after : After [.put 0#u64 (.Other 0#u8 0#u64), .put 0#u64 (.Other 1#u8 0#u64)] w2 := by
    simp only [After, new, bind_ok, Within.run, step_put did1, step_put did2]
  obtain ⟨holder, members, told, -, agree⟩ := claim _ w2 (by simp; scalar_tac) after
  -- They are on the list of the first, and with the second.
  have on : 0#u64 ∈ members (.Other 0#u8 0#u64) := by
    obtain ⟨found, h, list⟩ := told.members (.Other 0#u8 0#u64)
    have := members_are sorted2 (.Other 0#u8 0#u64)
    rw [h] at this
    rw [← list, (spec_ok _).mp this]
    obtain ⟨key, -, hkey⟩ := answer (holder_key_spec (.Other 0#u8 0#u64))
    exact mem_sit.mpr ⟨⟨key, 0#u64⟩, (seats2 _).mpr (.inr ((seats1 _).mpr (.inl ⟨hkey, rfl⟩))), rfl, hkey⟩
  have with_ := told.holder 0#u64
  rw [holder_is ordered2, now] at with_
  rw [agree, ← Result.ok_injective with_] at on
  cases on

end rules.within
