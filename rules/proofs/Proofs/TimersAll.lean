import Proofs.TimersSteps
import Claims.TimersInTheGame
open Aeneas Aeneas.Std Result WP

namespace rules.timers
open rules.table (Table answer one_more fewer)

variable {T : Type}

/-! ## All that wait -/

/-- The timer that an entry of the first table is, with what it is for. -/
noncomputable def pulse_of (e : table.Entry T) : Timer × T :=
  let of := Classical.choose (answer (parts_spec e.key))
  (⟨.Pulse of.1, of.2⟩, e.value)

theorem pulse_of_spec (e : table.Entry T) : ∃ due number : U64, parts e.key = ok (due, number) ∧
    pulse_of e = (⟨.Pulse due, number⟩, e.value) ∧ e.key.val = K due.val number.val := by
  obtain ⟨h, hk⟩ := Classical.choose_spec (answer (parts_spec e.key))
  exact ⟨_, _, h, rfl, hk⟩

theorem time_of_key (e : table.Entry T) : ∃ due : I64 × U64 × U64, parts e.key = ok (due.2.1, due.2.2) ∧
    time due.2.1 = ok due.1 ∧ e.key.val = K (since due.1) due.2.2.val := by
  obtain ⟨⟨seconds, number⟩, h, hk⟩ := answer (parts_spec e.key)
  obtain ⟨due, h', hd⟩ := answer (time_spec seconds)
  have : since due = seconds.val := by unfold since; omega
  exact ⟨(due, seconds, number), h, h', by rw [this]; exact hk⟩

/-- And one of the second. -/
noncomputable def time_of (e : table.Entry T) : Timer × T :=
  let of := Classical.choose (time_of_key e)
  (⟨.Time of.1, of.2.2⟩, e.value)

theorem time_of_spec (e : table.Entry T) : ∃ (seconds : U64) (due : I64) (number : U64),
    parts e.key = ok (seconds, number) ∧ time seconds = ok due ∧
    time_of e = (⟨.Time due, number⟩, e.value) ∧ e.key.val = K (since due) number.val := by
  obtain ⟨h, h', hk⟩ := Classical.choose_spec (time_of_key e)
  exact ⟨_, _, _, h, h', rfl, hk⟩

noncomputable def Timers.all (t : Timers T) : List (Timer × T) :=
  t.pulses.entries.val.reverse.map pulse_of ++ t.times.entries.val.reverse.map time_of

theorem at_spec (t : Timers T) (place : Usize) : t.at place ⦃ found => found = t.all[place.val]? ⦄ := by
  unfold Timers.at Timers.all
  apply spec_bind (last_spec t.pulses place)
  intro found hfound
  cases found with
  | some e =>
    obtain ⟨due, number, h, hp, -⟩ := pulse_of_spec e
    have hlt := (List.getElem?_eq_some_iff.mp hfound.symm).1
    simp only [h, bind_ok, uncurry_apply_pair, spec_ok]
    rw [List.getElem?_append_left (by simpa using hlt), List.getElem?_map, ← hfound]
    simp [hp]
  | none =>
    have hge : t.pulses.entries.val.reverse.length ≤ place.val := by
      simpa using List.getElem?_eq_none_iff.mp hfound.symm
    simp only []
    apply spec_bind (table.len_counts_all t.pulses)
    intro len hlen
    have hlen : len.val = t.pulses.entries.val.length := by simpa [Table.keys] using hlen
    step as ⟨left, hleft⟩
    apply spec_bind (last_spec t.times left)
    intro found hfound'
    rw [List.getElem?_append_right (by simpa using hge), List.getElem?_map]
    have : place.val - (t.pulses.entries.val.reverse.map (pulse_of (T := T))).length = left.val := by
      simp; omega
    rw [this, ← hfound']
    cases found with
    | none => simp
    | some e =>
      obtain ⟨seconds, due, number, h, h', hp, -⟩ := time_of_spec e
      simp [h, h', hp]

theorem len_spec (t : Timers T) (fits : t.pulses.entries.length + t.times.entries.length ≤ Usize.max) :
    t.len ⦃ len => len.val = t.all.length ⦄ := by
  unfold Timers.len
  apply spec_bind (table.len_counts_all t.pulses)
  intro a ha
  apply spec_bind (table.len_counts_all t.times)
  intro b hb
  simp only [Table.keys, List.length_map] at ha hb
  step as ⟨len, hlen⟩
  simp [Timers.all, hlen, ha, hb]

theorem all_in_order {t : Timers T} {steps : Nat} (sound : t.Sound steps) :
    t.all.Pairwise fun one other => one.1.is_before other.1 := by
  have down : ∀ {tb : Table T}, tb.Ordered →
      tb.entries.val.reverse.Pairwise fun a b => b.key.val < a.key.val := by
    intro tb ordered
    rw [List.pairwise_reverse]
    unfold Table.Ordered Table.keys at ordered
    exact List.pairwise_map.mp ordered
  unfold Timers.all
  rw [List.pairwise_append, List.pairwise_map, List.pairwise_map]
  refine ⟨(down sound.pulses).imp ?_, (down sound.times).imp ?_, ?_⟩
  · intro a b h
    obtain ⟨d, n, -, ha, ka⟩ := pulse_of_spec a
    obtain ⟨d', n', -, hb, kb⟩ := pulse_of_spec b
    rw [ka, kb] at h
    rw [ha, hb]
    exact lower_key (Nat.le_of_lt h) (by rintro ⟨rfl, rfl⟩; exact Nat.lt_irrefl _ h)
  · intro a b h
    obtain ⟨-, d, n, -, -, ha, ka⟩ := time_of_spec a
    obtain ⟨-, d', n', -, -, hb, kb⟩ := time_of_spec b
    obtain ⟨s, -, hs⟩ := answer (since_spec d)
    obtain ⟨s', -, hs'⟩ := answer (since_spec d')
    rw [ka, kb, ← hs, ← hs'] at h
    rw [ha, hb]
    have := lower_key (Nat.le_of_lt h) (by rintro ⟨rfl, rfl⟩; omega)
    rw [hs, hs'] at this
    simp only [Timer.is_before]
    have h1 := d.hBounds; have h2 := d'.hBounds
    unfold since at this
    scalar_tac
  · intro a ha b hb
    obtain ⟨x, -, rfl⟩ := List.mem_map.mp ha
    obtain ⟨y, -, rfl⟩ := List.mem_map.mp hb
    obtain ⟨d, n, -, hx, -⟩ := pulse_of_spec x
    obtain ⟨-, d', n', -, -, hy, -⟩ := time_of_spec y
    rw [hx, hy]
    trivial

theorem all_that_wait {t : Timers T} {steps : Nat} (sound : t.Sound steps) (timer : Timer) (what : T) :
    (timer, what) ∈ t.all ↔ t.book.waits timer = some what := by
  unfold Timers.all
  rw [List.mem_append, List.mem_map, List.mem_map]
  constructor
  · rintro (⟨e, he, h⟩ | ⟨e, he, h⟩) <;> rw [List.mem_reverse] at he
    · obtain ⟨d, n, -, hx, hk⟩ := pulse_of_spec e
      rw [hx] at h
      injection h with h1 h2
      subst h1 h2
      simp only [Timers.book, Timers.wants, ← hk]
      exact sound.pulses.has_entry e he
    · obtain ⟨-, d, n, -, -, hx, hk⟩ := time_of_spec e
      rw [hx] at h
      injection h with h1 h2
      subst h1 h2
      simp only [Timers.book, Timers.wants, ← hk]
      exact sound.times.has_entry e he
  · obtain ⟨d, n⟩ := timer
    intro h
    cases d with
    | Pulse d =>
      obtain ⟨e, he, hk, rfl⟩ := table.Table.entry_of_has h
      refine .inl ⟨e, List.mem_reverse.mpr he, ?_⟩
      obtain ⟨d', n', -, hx, hk'⟩ := pulse_of_spec e
      obtain ⟨rfl, rfl⟩ := same_key (hk'.symm.trans hk)
      exact hx
    | Time d =>
      obtain ⟨e, he, hk, rfl⟩ := table.Table.entry_of_has h
      refine .inr ⟨e, List.mem_reverse.mpr he, ?_⟩
      obtain ⟨-, d', n', -, -, hx, hk'⟩ := time_of_spec e
      obtain ⟨s, -, hs⟩ := answer (since_spec d)
      obtain ⟨s', -, hs'⟩ := answer (since_spec d')
      have := hk'.symm.trans hk
      rw [← hs, ← hs'] at this
      obtain ⟨h1, rfl⟩ := same_key this
      rw [hx, same_time (hs'.symm.trans ((congrArg _ h1).trans hs))]

theorem a_place (k : Nat) (h : k ≤ Usize.max) : ∃ place : Usize, place.val = k :=
  ⟨Usize.ofNatCore k (Nat.lt_of_le_of_lt h (by simp [Usize.max, Usize.numBits])), Usize.ofNatCore_val_eq _⟩

theorem waits_iff {t : Timers T} {n : Nat} (sound : t.Sound n) (few : n ≤ Usize.max) {timer : Timer}
    {what : T} : t.Waits timer what ↔ t.book.waits timer = some what := by
  rw [← all_that_wait sound]
  constructor
  · rintro ⟨place, h⟩
    obtain ⟨found, h', rfl⟩ := answer (at_spec t place)
    rw [h] at h'
    have h' := Result.ok_injective h'
    exact List.mem_of_getElem? h'.symm
  · intro h
    obtain ⟨k, hk⟩ := List.getElem?_of_mem h
    have lt : k < t.all.length := (List.getElem?_eq_some_iff.mp hk).1
    have all : t.all.length = t.pulses.entries.length + t.times.entries.length := by simp [Timers.all]
    have := sound.few
    obtain ⟨place, rfl⟩ := a_place k (by omega)
    obtain ⟨found, h', rfl⟩ := answer (at_spec t place)
    exact ⟨place, by rw [h', hk]⟩

end rules.timers
