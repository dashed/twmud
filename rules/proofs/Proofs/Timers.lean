import Proofs.TimersShared
import Claims.Timers
open Aeneas Aeneas.Std Result WP

namespace rules.timers
open rules.table (Table answer one_more fewer)

variable {T : Type}

/-! ## The keys -/

/-- The key of a timer: the higher, the sooner it goes off. -/
def K (due number : Nat) : Nat :=
  (18446744073709551615 - due) * 18446744073709551616 + number

@[step]
theorem key_spec (due number : U64) : key due number ⦃ k => k.val = K due.val number.val ⦄ := by
  unfold key K
  have h1 := due.hBounds
  have h2 := number.hBounds
  have h3 : due.val ≤ core.num.U64.MAX.val := by rw [u64_max]; scalar_tac
  step as ⟨i, hi⟩
  apply spec_bind (UScalar.cast_inBounds_spec .U128 i (by scalar_tac))
  intro i1 hi1
  apply spec_bind numbers
  intro i2 hi2
  step as ⟨i3, hi3⟩
  apply spec_bind (UScalar.cast_inBounds_spec .U128 number (by scalar_tac))
  intro i4 hi4
  simp only [U64.rMax] at hi
  step as ⟨k, hk⟩
  rw [hk, hi3, hi4, hi1, hi, hi2]

@[step]
theorem parts_spec (k : U128) : parts k ⦃ (d, n) => k.val = K d.val n.val ⦄ := by
  unfold parts K
  have h1 := k.hBounds
  apply spec_bind numbers
  intro i hi
  step as ⟨i1, hi1⟩
  rw [hi] at hi1
  have small : i1.val ≤ 18446744073709551615 := by scalar_tac
  apply spec_bind (UScalar.cast_inBounds_spec .U64 i1 (by scalar_tac))
  intro i2 hi2
  have : i2.val ≤ core.num.U64.MAX.val := by rw [u64_max, hi2]; exact small
  step as ⟨i3, hi3⟩
  step as ⟨i4, hi4⟩
  rw [hi] at hi4
  apply spec_bind (UScalar.cast_inBounds_spec .U64 i4 (by scalar_tac))
  intro i5 hi5
  simp only [U64.rMax] at hi3
  simp only [spec_ok]
  show k.val = (18446744073709551615 - i3.val) * 18446744073709551616 + i5.val
  rw [hi3, hi5, hi4, hi2, hi1]
  scalar_tac

@[step]
theorem seconds_spec (t : I64) : seconds t ⦃ s => (s.val : Int) = t.val + 9223372036854775808 ⦄ := by
  unfold seconds
  apply spec_bind (IScalar.cast_inBounds_spec .I128 t (by scalar_tac))
  intro i hi
  apply spec_bind (IScalar.cast_inBounds_spec .I128 core.num.I64.MIN (by rw [i64_min]; scalar_tac))
  intro i1 hi1
  rw [i64_min] at hi1
  step as ⟨i2, hi2⟩
  have h := IScalar.hcast_inBounds_spec .U64 i2 (by scalar_tac)
  simp only [lift, spec_ok] at h ⊢
  rw [h, hi2, hi, hi1]
  scalar_tac

@[step]
theorem time_spec (s : U64) : time s ⦃ t => (s.val : Int) = t.val + 9223372036854775808 ⦄ := by
  unfold time
  apply spec_bind (UScalar.hcast_inBounds_spec .I128 s (by scalar_tac))
  intro i hi
  apply spec_bind (IScalar.cast_inBounds_spec .I128 core.num.I64.MIN (by rw [i64_min]; scalar_tac))
  intro i1 hi1
  rw [i64_min] at hi1
  step as ⟨i2, hi2⟩
  have h := IScalar.cast_inBounds_spec .I64 i2 (by scalar_tac)
  simp only [lift, spec_ok] at h ⊢
  rw [h, hi2, hi, hi1]
  scalar_tac

theorem same_key {d n d' n' : U64} (h : K d.val n.val = K d'.val n'.val) : d = d' ∧ n = n' := by
  have h1 := d.hBounds; have h2 := n.hBounds; have h3 := d'.hBounds; have h4 := n'.hBounds
  unfold K at h
  constructor <;> apply UScalar.eq_of_val_eq <;> scalar_tac

/-- The higher key goes off first. -/
theorem lower_key {d n d' n' : U64} (h : K d'.val n'.val ≤ K d.val n.val) (other : ¬ (d' = d ∧ n' = n)) :
    d.val < d'.val ∨ d.val = d'.val ∧ n'.val < n.val := by
  have h1 := d.hBounds; have h2 := n.hBounds; have h3 := d'.hBounds; have h4 := n'.hBounds
  have : ¬ (d'.val = d.val ∧ n'.val = n.val) := fun x =>
    other ⟨UScalar.eq_of_val_eq x.1, UScalar.eq_of_val_eq x.2⟩
  unfold K at h
  scalar_tac

/-! ## One of the two tables -/

/-- The first that is due by now, if there is one: of all in the table, the one with the highest key. -/
theorem first_spec (t : Table T) (ordered : t.Ordered) (now : U64) :
    first t now ⦃ found t' => match found with
      | none => t' = t ∧ ∀ d n : U64, t.has (K d.val n.val) ≠ none → now.val < d.val
      | some (d, n, what) => d.val ≤ now.val ∧ t.has (K d.val n.val) = some what ∧ t'.Ordered ∧
          (∀ k, t'.has k = if k = K d.val n.val then none else t.has k) ∧
          t'.entries.length < t.entries.length ∧
          ∀ d' n' : U64, t.has (K d'.val n'.val) ≠ none → K d'.val n'.val ≤ K d.val n.val ⦄ := by
  unfold first
  apply spec_bind (last_spec t 0#usize)
  intro found hfound
  rcases List.eq_nil_or_concat t.entries.val with nothing | ⟨l, e, whole⟩
  · have : found = none := by simp [hfound, nothing]
    subst this
    simp only [spec_ok]
    refine ⟨rfl, fun d n h => ?_⟩
    simp [Table.has, nothing] at h
  · have : found = some e := by simp [hfound, whole]
    subst this
    have here := ordered.has_entry e (by simp [whole])
    have highest : ∀ k, t.has k ≠ none → k ≤ e.key.val := by
      intro k hk
      obtain ⟨value, hv⟩ := Option.ne_none_iff_exists'.mp hk
      obtain ⟨x, hx, rfl, -⟩ := table.Table.entry_of_has hv
      have := ordered
      unfold Table.Ordered Table.keys at this
      rw [whole] at hx this
      simp only [List.map_append, List.pairwise_append, List.mem_map, List.mem_append,
        List.concat_eq_append, List.mem_singleton] at hx this
      rcases hx with hx | rfl
      · exact Nat.le_of_lt (this.2.2 _ ⟨x, hx, rfl⟩ _ ⟨e, rfl, rfl⟩)
      · exact Nat.le_refl _
    simp only []
    apply spec_bind (parts_spec e.key)
    rintro ⟨d, n⟩ hk
    simp only [uncurry_apply_pair] at hk ⊢
    rw [hk] at here highest
    by_cases late : d > now
    · simp only [late, ite_true, spec_ok]
      refine ⟨rfl, fun d' n' h => ?_⟩
      have := highest _ h
      have h1 := d.hBounds; have h2 := n.hBounds; have h3 := d'.hBounds; have h4 := n'.hBounds
      unfold K at this
      scalar_tac
    · simp only [late, ite_false]
      apply spec_bind (key_spec d n)
      intro k hk'
      apply spec_bind (table.remove_changes_one_key t ordered k)
      rintro ⟨gone, t'⟩ ⟨hgone, ordered', rest⟩
      rw [hk'] at hgone rest
      rw [here] at hgone
      subst hgone
      simp only [uncurry_apply_pair, spec_ok]
      refine ⟨by scalar_tac, here, ordered', rest, ?_, fun d' n' h => highest _ h⟩
      have few := table.no_more_than ordered' (l.map fun x => x.key.val) (fun k hk => by
        rw [rest] at hk
        split at hk
        · exact absurd rfl hk
        · next ne =>
          obtain ⟨value, hv⟩ := Option.ne_none_iff_exists'.mp hk
          obtain ⟨x, hx, rfl, -⟩ := table.Table.entry_of_has hv
          rw [whole, List.concat_eq_append, List.mem_append, List.mem_singleton] at hx
          rcases hx with hx | rfl
          · exact List.mem_map.mpr ⟨x, hx, rfl⟩
          · exact absurd ‹_› ne)
      have total : t.entries.length = l.length + 1 := by simp [whole]
      simp at few
      scalar_tac

/-! ## Both of them -/

/-- The seconds of the clock from the lowest number that there is. -/
def since (time : I64) : Nat := (time.val + 9223372036854775808).toNat

theorem same_time {a b : I64} (h : since a = since b) : a = b := by
  have h1 := a.hBounds; have h2 := b.hBounds
  unfold since at h
  apply IScalar.eq_of_val_eq
  scalar_tac

/-- What a timer is for that waits, as the code has it. -/
def Timers.wants (t : Timers T) (timer : Timer) : Option T := match timer.due with
  | .Pulse due => t.pulses.has (K due.val timer.number.val)
  | .Time due => t.times.has (K (since due) timer.number.val)

def Timers.book (t : Timers T) : Book T := ⟨t.asked.val, t.wants⟩

/-- What the code keeps, after so many steps at most. -/
structure Timers.Sound (t : Timers T) (steps : Nat) : Prop where
  pulses : t.pulses.Ordered
  times : t.times.Ordered
  known : ∀ timer, t.wants timer ≠ none → timer.number.val < t.asked.val
  asked : t.asked.val ≤ steps
  few : t.pulses.entries.length + t.times.entries.length ≤ steps

theorem Timers.Sound.later {t : Timers T} {n m : Nat} (sound : t.Sound n) (h : n ≤ m) : t.Sound m :=
  ⟨sound.pulses, sound.times, sound.known, Nat.le_trans sound.asked h,
    Nat.le_trans sound.few h⟩

theorem sets_pulse {t t' : Timers T} {timer : Timer} {due : U64} {what : Option T}
    (h : timer.due = .Pulse due)
    (own : ∀ k, t'.pulses.has k = if k = K due.val timer.number.val then what else t.pulses.has k)
    (times : t'.times = t.times) : t.book.Sets t'.book timer what := by
  obtain ⟨d, n⟩ := timer
  subst h
  refine ⟨by simp [Timers.book, Timers.wants, own], ?_⟩
  rintro ⟨d', n'⟩ ne
  cases d' with
  | Pulse d' =>
    simp only [Timers.book, Timers.wants, own]
    rw [ite_eq_right]
    intro same
    obtain ⟨rfl, rfl⟩ := same_key same
    exact ne rfl
  | Time d' => simp only [Timers.book, Timers.wants, times]

/-- The seconds as the code counts them, which are a number of 64 bits. -/
theorem since_spec (time : I64) : seconds time ⦃ s => s.val = since time ⦄ := by
  apply spec_mono (seconds_spec time)
  intro s hs
  unfold since
  scalar_tac

theorem sets_time {t t' : Timers T} {timer : Timer} {due : I64} {what : Option T}
    (h : timer.due = .Time due)
    (own : ∀ k, t'.times.has k = if k = K (since due) timer.number.val then what else t.times.has k)
    (pulses : t'.pulses = t.pulses) : t.book.Sets t'.book timer what := by
  obtain ⟨d, n⟩ := timer
  subst h
  refine ⟨by simp [Timers.book, Timers.wants, own], ?_⟩
  rintro ⟨d', n'⟩ ne
  cases d' with
  | Pulse d' => simp only [Timers.book, Timers.wants, pulses]
  | Time d' =>
    simp only [Timers.book, Timers.wants, own]
    rw [ite_eq_right]
    intro same
    obtain ⟨s, -, hs⟩ := answer (since_spec due)
    obtain ⟨s', -, hs'⟩ := answer (since_spec d')
    rw [← hs, ← hs'] at same
    obtain ⟨h1, rfl⟩ := same_key same
    have : since d' = since due := by rw [← hs, ← hs', h1]
    exact ne (by rw [same_time this])

/-- After a change of one timer that was known, all is still in order. -/
theorem known_still {t t' : Timers T} {timer : Timer} {what : Option T} (asked : t.asked.val ≤ t'.asked.val)
    (known : ∀ timer, t.wants timer ≠ none → timer.number.val < t.asked.val)
    (sets : t.book.Sets t'.book timer what) (own : what ≠ none → timer.number.val < t'.asked.val) :
    ∀ timer, t'.wants timer ≠ none → timer.number.val < t'.asked.val := by
  intro other h
  by_cases same : other = timer
  · subst same
    have : t'.wants other = what := sets.1
    exact own (by rw [← this]; exact h)
  · have : t'.wants other = t.wants other := sets.2 other same
    exact Nat.lt_of_lt_of_le (known other (by rw [← this]; exact h)) asked

/-! ## The steps -/

theorem ask_spec {t : Timers T} {steps : Nat} (sound : t.Sound steps) (room : steps < Usize.max) (due : Due)
    (what : T) : t.ask due what ⦃ timer t' => t'.Sound (steps + 1) ∧
      t.book.Does (.ask due what) (.asked timer) t'.book ⦄ := by
  have most : Usize.max ≤ 18446744073709551615 := by
    rcases Usize.bounds_eq with h | h <;> rw [h] <;> simp [U32.max, U64.max, U32.numBits, U64.numBits]
  have := sound.asked
  have few := sound.few
  unfold Timers.ask
  step as ⟨asked, hasked⟩
  cases due with
  | Pulse due =>
    simp only []
    apply spec_bind (key_spec due t.asked)
    intro k hk
    apply spec_bind (table.insert_changes_one_key t.pulses sound.pulses k what (by scalar_tac))
    rintro ⟨before, pulses⟩ ⟨-, ordered, rest⟩
    rw [hk] at rest
    simp only [uncurry_apply_pair, spec_ok]
    have sets : t.book.Sets ({ t with pulses, asked } : Timers T).book ⟨.Pulse due, t.asked⟩ (some what) :=
      sets_pulse rfl rest rfl
    refine ⟨⟨ordered, sound.times, ?_, by simp; omega, ?_⟩,
      _, rfl, rfl, rfl, by simp [Timers.book, hasked], sets⟩
    · exact known_still (by simp; omega) sound.known sets (fun _ => by simp; omega)
    · have := one_more ordered (K due.val t.asked.val) (t := t.pulses) (fun k hk => by
        rw [rest] at hk; split at hk
        · next h => exact .inl h
        · exact .inr hk)
      simp only
      omega
  | Time due =>
    simp only []
    apply spec_bind (since_spec due)
    intro s hs
    apply spec_bind (key_spec s t.asked)
    intro k hk
    apply spec_bind (table.insert_changes_one_key t.times sound.times k what (by scalar_tac))
    rintro ⟨before, times⟩ ⟨-, ordered, rest⟩
    rw [hk, hs] at rest
    simp only [uncurry_apply_pair, spec_ok]
    have sets : t.book.Sets ({ t with times, asked } : Timers T).book ⟨.Time due, t.asked⟩ (some what) :=
      sets_time rfl rest rfl
    refine ⟨⟨sound.pulses, ordered, ?_, by simp; omega, ?_⟩,
      _, rfl, rfl, rfl, by simp [Timers.book, hasked], sets⟩
    · exact known_still (by simp; omega) sound.known sets (fun _ => by simp; omega)
    · have := one_more ordered (K (since due) t.asked.val) (t := t.times) (fun k hk => by
        rw [rest] at hk; split at hk
        · next h => exact .inl h
        · exact .inr hk)
      simp only
      omega

theorem cancel_spec {t : Timers T} {steps : Nat} (sound : t.Sound steps) (timer : Timer) :
    t.cancel timer ⦃ what t' => t'.Sound steps ∧
      t.book.Does (.cancel timer) (.cancelled what) t'.book ⦄ := by
  have few := sound.few
  unfold Timers.cancel
  cases h : timer.due with
  | Pulse due =>
    simp only []
    apply spec_bind (key_spec due timer.number)
    intro k hk
    apply spec_bind (table.remove_changes_one_key t.pulses sound.pulses k)
    rintro ⟨gone, pulses⟩ ⟨hgone, ordered, rest⟩
    rw [hk] at rest hgone
    simp only [uncurry_apply_pair, spec_ok]
    have sets : t.book.Sets ({ t with pulses } : Timers T).book timer none := sets_pulse h rest rfl
    refine ⟨⟨ordered, sound.times, ?_, sound.asked, ?_⟩,
      by simp [Timers.book, Timers.wants, h, hgone], rfl, sets⟩
    · exact known_still (t := t) (Nat.le_refl _) sound.known sets (fun x => absurd rfl x)
    · refine Nat.le_trans (Nat.add_le_add_right (fewer ordered fun k hk => ?_) _) few
      rw [rest] at hk; split at hk
      · exact absurd rfl hk
      · exact hk
  | Time due =>
    simp only []
    apply spec_bind (since_spec due)
    intro s hs
    apply spec_bind (key_spec s timer.number)
    intro k hk
    apply spec_bind (table.remove_changes_one_key t.times sound.times k)
    rintro ⟨gone, times⟩ ⟨hgone, ordered, rest⟩
    rw [hk, hs] at rest hgone
    simp only [uncurry_apply_pair, spec_ok]
    have sets : t.book.Sets ({ t with times } : Timers T).book timer none := sets_time h rest rfl
    refine ⟨⟨sound.pulses, ordered, ?_, sound.asked, ?_⟩,
      by simp [Timers.book, Timers.wants, h, hgone], rfl, sets⟩
    · exact known_still (t := t) (Nat.le_refl _) sound.known sets (fun x => absurd rfl x)
    · refine Nat.le_trans (Nat.add_le_add_left (fewer ordered fun k hk => ?_) _) few
      rw [rest] at hk; split at hk
      · exact absurd rfl hk
      · exact hk

theorem get_mut_spec {t : Timers T} {steps : Nat} (sound : t.Sound steps) (timer : Timer) (what : T) :
    t.get_mut timer ⦃ found back => ∀ given, (given = none ↔ found = none) →
      (∀ w, given = some w → w = what) → (back given).Sound steps ∧
        t.book.Does (.change timer what) .changed (back given).book ⦄ := by
  have few := sound.few
  unfold Timers.get_mut
  -- What `get_mut` of the table gives back is the table with another value at this key.
  have one : ∀ (all : Table T) (ordered : all.Ordered) (key : U128), all.get_mut key ⦃ found back =>
      found = all.has key.val ∧ ∀ given, (given = none ↔ found = none) → (∀ w, given = some w → w = what) →
        (back given).Ordered ∧ (back given).entries.length ≤ all.entries.length ∧
        ∀ k, (back given).has k =
          if k = key.val then (all.has key.val).map fun _ => what else all.has k ⦄ := by
    intro all ordered key
    apply spec_mono (table.get_mut_changes_one_key all ordered key)
    rintro ⟨found, back⟩ ⟨hfound, some_, none_⟩
    refine ⟨hfound, fun given both same => ?_⟩
    rcases given with _ | w
    · have nothing := hfound ▸ both.mp rfl
      rw [none_ nothing]
      refine ⟨ordered, Nat.le_refl _, fun k => ?_⟩
      split
      · next h => rw [h, nothing]; rfl
      · rfl
    · have there : all.has key.val ≠ none := fun x => by
        have := both.mpr (hfound.trans x)
        cases this
      obtain ⟨h1, h2⟩ := some_ w there
      obtain rfl := same w rfl
      refine ⟨h1, fewer h1 fun k hk => ?_, fun k => ?_⟩
      · rw [h2] at hk
        split at hk
        · next h => rw [h]; exact there
        · exact hk
      · rw [h2]
        split
        · obtain ⟨v, hv⟩ := Option.ne_none_iff_exists'.mp there
          simp [hv]
        · rfl
  cases h : timer.due with
  | Pulse due =>
    simp only []
    apply spec_bind (key_spec due timer.number)
    intro k hk
    apply spec_bind (one t.pulses sound.pulses k)
    rintro ⟨found, back⟩ ⟨hfound, rest⟩
    rw [hk] at rest hfound
    have finish : ∀ given, (given = none ↔ found = none) → (∀ w, given = some w → w = what) →
        ({ t with pulses := back given } : Timers T).Sound steps ∧ t.book.Does (.change timer what) .changed
          ({ t with pulses := back given } : Timers T).book := by
      intro given both same
      obtain ⟨ordered, fits, rest⟩ := rest given both same
      have sets := sets_pulse (t := t) (t' := { t with pulses := back given }) h rest rfl
      have own : t.book.waits timer = t.pulses.has (K due.val timer.number.val) := by
        simp [Timers.book, Timers.wants, h]
      refine ⟨⟨ordered, sound.times, ?_, sound.asked, Nat.le_trans (Nat.add_le_add_right fits _) few⟩, rfl, rfl, ?_⟩
      · refine known_still (t := t) (Nat.le_refl _) sound.known sets fun x => sound.known timer ?_
        intro y
        have : t.pulses.has (K due.val timer.number.val) = none := own.symm.trans y
        exact x (by rw [this]; rfl)
      · rw [own]; exact sets
    simp only [uncurry_apply_pair, spec_ok]
    exact finish
  | Time due =>
    simp only []
    apply spec_bind (since_spec due)
    intro s hs
    apply spec_bind (key_spec s timer.number)
    intro k hk
    apply spec_bind (one t.times sound.times k)
    rintro ⟨found, back⟩ ⟨hfound, rest⟩
    rw [hk, hs] at rest hfound
    have finish : ∀ given, (given = none ↔ found = none) → (∀ w, given = some w → w = what) →
        ({ t with times := back given } : Timers T).Sound steps ∧ t.book.Does (.change timer what) .changed
          ({ t with times := back given } : Timers T).book := by
      intro given both same
      obtain ⟨ordered, fits, rest⟩ := rest given both same
      have sets := sets_time (t := t) (t' := { t with times := back given }) h rest rfl
      have own : t.book.waits timer = t.times.has (K (since due) timer.number.val) := by
        simp [Timers.book, Timers.wants, h]
      refine ⟨⟨sound.pulses, ordered, ?_, sound.asked, Nat.le_trans (Nat.add_le_add_left fits _) few⟩, rfl, rfl, ?_⟩
      · refine known_still (t := t) (Nat.le_refl _) sound.known sets fun x => sound.known timer ?_
        intro y
        have : t.times.has (K (since due) timer.number.val) = none := own.symm.trans y
        exact x (by rw [this]; rfl)
      · rw [own]; exact sets
    simp only [uncurry_apply_pair, spec_ok]
    exact finish

theorem change_spec {t : Timers T} {steps : Nat} (sound : t.Sound steps) (timer : Timer) (what : T) :
    t.step (.change timer what) ⦃ answer t' => t'.Sound steps ∧
      t.book.Does (.change timer what) answer t'.book ⦄ := by
  unfold Timers.step
  apply spec_bind (get_mut_spec sound timer what)
  rintro ⟨found, back⟩ rest
  cases found with
  | none => simpa using rest none (by simp) (by simp)
  | some w => simpa using rest (some what) (by simp) (by simp)

/-! ## The next one -/

theorem since_le {due now : I64} : since due ≤ since now ↔ due.val ≤ now.val := by
  have h1 := due.hBounds; have h2 := now.hBounds
  unfold since
  scalar_tac

/-- Takes out the first of all that are due. Whatever else is due would go off after it. -/
theorem Timers.first_spec {t : Timers T} {steps : Nat} (sound : t.Sound steps) (pulse : U64) (now : I64) :
    t.first pulse now ⦃ found t' => t'.Sound steps ∧ t'.asked = t.asked ∧ match found with
      | none => t'.book = t.book ∧ ∀ other, t.book.waits other ≠ none → ¬ other.due.has_come pulse now
      | some (timer, what) => t.book.waits timer = some what ∧ timer.due.has_come pulse now ∧
          t.book.Sets t'.book timer none ∧
          t'.pulses.entries.length + t'.times.entries.length <
            t.pulses.entries.length + t.times.entries.length ∧
          ∀ other, t.book.waits other ≠ none → other.due.has_come pulse now → other ≠ timer →
            timer.is_before other ⦄ := by
  have few := sound.few
  unfold Timers.first
  apply spec_bind (timers.first_spec t.pulses sound.pulses pulse)
  rintro ⟨found, pulses⟩ h
  rcases found with _ | ⟨due, number, what⟩
  · obtain ⟨rfl, late⟩ := h
    apply spec_bind (since_spec now)
    intro s hs
    apply spec_bind (timers.first_spec t.times sound.times s)
    rintro ⟨found, times⟩ h
    rcases found with _ | ⟨due, number, what⟩
    · obtain ⟨rfl, late'⟩ := h
      simp only [uncurry_apply_pair, spec_ok]
      refine ⟨sound, rfl, rfl, ?_⟩
      rintro ⟨d, n⟩ waits come
      cases d with
      | Pulse d =>
        have := late d n waits
        simp only [Due.has_come] at come
        omega
      | Time d =>
        obtain ⟨s', -, hs'⟩ := answer (since_spec d)
        have := late' s' n (by rw [hs']; exact waits)
        rw [hs, hs'] at this
        exact absurd (since_le.mpr come) (by omega)
    · obtain ⟨come, here, ordered, rest, less, highest⟩ := h
      simp only [uncurry_apply_pair]
      apply spec_bind (time_spec due)
      intro time htime
      have hd : since time = due.val := by unfold since; omega
      simp only [spec_ok]
      rw [← hd] at here rest highest
      have sets := sets_time (t := t) (t' := { t with times }) (timer := ⟨.Time time, number⟩) (what := none)
        rfl rest rfl
      refine ⟨⟨sound.pulses, ordered, ?_, sound.asked, by simp only; omega⟩, rfl, here, ?_, sets,
        by simp only; omega, ?_⟩
      · exact known_still (t := t) (Nat.le_refl _) sound.known sets (fun x => absurd rfl x)
      · rw [← hd, hs] at come; exact since_le.mp come
      · rintro ⟨d, n⟩ waits come' ne
        cases d with
        | Pulse d =>
          have := late d n waits
          simp only [Due.has_come] at come'
          omega
        | Time d =>
          obtain ⟨s', -, hs'⟩ := answer (since_spec d)
          have := highest s' n (by rw [hs']; exact waits)
          rw [hd] at this
          have := lower_key this (by
            rintro ⟨rfl, rfl⟩
            exact ne (by rw [same_time (hs'.symm.trans hd.symm)]))
          rw [hs', ← hd] at this
          simp only [Timer.is_before]
          have h1 := d.hBounds; have h2 := time.hBounds
          unfold since at this
          scalar_tac
  · obtain ⟨come, here, ordered, rest, less, highest⟩ := h
    simp only [uncurry_apply_pair, spec_ok]
    have sets := sets_pulse (t := t) (t' := { t with pulses }) (timer := ⟨.Pulse due, number⟩) (what := none)
      rfl rest rfl
    refine ⟨⟨ordered, sound.times, ?_, sound.asked, by simp only; omega⟩, rfl, here, come, sets,
      by simp only; omega, ?_⟩
    · exact known_still (t := t) (Nat.le_refl _) sound.known sets (fun x => absurd rfl x)
    · rintro ⟨d, n⟩ waits come' ne
      cases d with
      | Pulse d =>
        exact lower_key (highest d n waits) (by rintro ⟨rfl, rfl⟩; exact ne rfl)
      | Time d => trivial

theorem Timer.not_both {one other : Timer} (h : one.is_before other) : ¬ other.is_before one := by
  obtain ⟨d, n⟩ := one
  obtain ⟨d', n'⟩ := other
  cases d <;> cases d' <;> simp only [Timer.is_before] at h ⊢ <;> first | omega | exact id

/-- What was first is forgotten, as it was for the gone. What comes next is what would have come. -/
theorem Book.Does.after_the_gone {book between after : Book T} {pulse : U64} {now : I64} {there : T → Bool}
    {timer : Timer} {what : T} {found : Option (Timer × T)} (waits : book.waits timer = some what)
    (come : timer.due.has_come pulse now) (gone : there what = false)
    (sets : book.Sets between timer none) (asked : between.asked = book.asked)
    (first : ∀ other, book.waits other ≠ none → other.due.has_come pulse now → other ≠ timer →
      timer.is_before other)
    (does : between.Does (.next pulse now there) (.next found) after) :
    book.Does (.next pulse now there) (.next found) after := by
  obtain ⟨found', h, asked', does⟩ := does
  obtain rfl : found = found' := by injection h
  refine ⟨found, rfl, asked'.trans asked, ?_⟩
  -- Whoever else waits did so before.
  have still : ∀ {other w}, book.waits other = some w → other ≠ timer → between.waits other = some w :=
    fun h ne => (sets.2 _ ne).trans h
  rcases found with _ | ⟨last, w⟩
  · obtain ⟨none_, rest⟩ := does
    refine ⟨fun other g h1 h2 => ?_, fun other => ⟨(rest other).1, fun late => ?_⟩⟩
    · by_cases x : other = timer
      · subst x
        obtain rfl : what = g := by rw [waits] at h1; injection h1
        exact gone
      · exact none_ other g (still h1 x) h2
    · rw [(rest other).2 late, sets.2 other (by rintro rfl; exact late come)]
  · obtain ⟨h1, h2, h3, h4, h5⟩ := does
    have ne : last ≠ timer := by
      rintro rfl
      rw [sets.1] at h1; cases h1
    have before : book.waits last = some w := by rw [← sets.2 last ne]; exact h1
    refine ⟨before, h2, h3, fun other g w1 w2 w3 => ?_, fun other => ⟨(h5 other).1, fun x y => ?_⟩⟩
    · by_cases x : other = timer
      · subst x
        obtain rfl : what = g := by rw [waits] at w1; injection w1
        exact gone
      · exact h4 other g (still w1 x) w2 w3
    · rw [(h5 other).2 x y, sets.2 other]
      rintro rfl
      exact y ⟨come, first last (by rw [before]; simp) h2 ne⟩

/-- What goes off, or that nothing does, with those that are forgotten on the way. -/
theorem next_spec {t : Timers T} {steps : Nat} (sound : t.Sound steps) (pulse : U64) (now : I64)
    (there : T → Bool) : t.next asks pulse now there ⦃ found t' => t'.Sound steps ∧
      t.book.Does (.next pulse now there) (.next found) t'.book ⦄ := by
  unfold Timers.next Timers.next_loop
  apply loop.spec_decr_nat
    (measure := fun u : Timers T => u.pulses.entries.length + u.times.entries.length)
    (inv := fun u : Timers T => u.Sound steps ∧ ∀ found (t' : Timers T),
      u.book.Does (.next pulse now there) (.next found) t'.book →
      t.book.Does (.next pulse now there) (.next found) t'.book)
  · rintro u ⟨sound, goes_on⟩
    unfold Timers.next_loop.body
    apply spec_bind (u.first_spec sound pulse now)
    rintro ⟨found, u'⟩ ⟨sound', asked, h⟩
    have same : u'.book.asked = u.book.asked := by simp [Timers.book, asked]
    rcases found with _ | ⟨timer, what⟩
    · obtain ⟨hbook, none_⟩ := h
      simp only [uncurry_apply_pair, spec_ok]
      refine ⟨sound', goes_on none u' ⟨none, rfl, same, fun other gone waits come => ?_, fun other => ⟨?_, ?_⟩⟩⟩
      · exact absurd come (none_ other (by rw [waits]; simp))
      · intro come
        rw [hbook]
        exact Classical.byContradiction fun x => none_ other x come
      · intro _; rw [hbook]
    · obtain ⟨waits, come, sets, less, first⟩ := h
      simp only [uncurry_apply_pair, bind_ok]
      by_cases here : there what
      · simp only [here, ite_true, spec_ok]
        -- Nothing that is due is before it.
        have none_ : ∀ other, u.book.waits other ≠ none → other.due.has_come pulse now →
            ¬ other.is_before timer := by
          intro other w c before
          by_cases x : other = timer
          · subst x; exact Timer.not_both before before
          · exact Timer.not_both before (first other w c x)
        refine ⟨sound', goes_on (some (timer, what)) u' ⟨_, rfl, same, waits, come, here,
          fun other gone w c before => absurd before (none_ other (by rw [w]; simp) c),
          fun other => ⟨?_, fun ne _ => sets.2 other ne⟩⟩⟩
        intro h
        by_cases x : other = timer
        · rw [x]; exact sets.1
        · rw [sets.2 other x]
          rcases h with h | ⟨c, before⟩
          · exact absurd h x
          · exact Classical.byContradiction fun w => none_ other w c before
      · have gone : there what = false := by simpa using here
        simp only [gone, Bool.false_eq_true, ite_false, spec_ok]
        exact ⟨⟨sound', fun found t' does => goes_on found t'
          (does.after_the_gone waits come gone sets same first)⟩, less⟩
  · exact ⟨sound, fun _ _ h => h⟩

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

end rules.timers
