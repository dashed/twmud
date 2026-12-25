import Proofs.TimersShared
import Claims.Timers
open Aeneas Aeneas.Std Result WP

/-! The code with the numbers in their own order in the keys: of two timers that are due together, the one
that was asked for first goes off first. Players would read what happens in a pulse the other way round. -/

namespace rules.timers
open rules.table (Table answer)

/-- The keys of the first two timers that anybody asks for, both for pulse 0. -/
private def first_key : U128 := 340282366920938463463374607431768211455#u128
private def second_key : U128 := 340282366920938463463374607431768211454#u128

private theorem key_is (number : U64) (k : U128)
    (h : k.val + number.val = 340282366920938463463374607431768211455) : key 0#u64 number = ok k := by
  suffices key 0#u64 number ⦃ r => r = k ⦄ by
    obtain ⟨r, hr, rfl⟩ := answer this
    exact hr
  unfold key
  have h2 := number.hBounds
  have h3 : number.val ≤ core.num.U64.MAX.val := by rw [u64_max]; scalar_tac
  step as ⟨i, hi⟩
  apply spec_bind (UScalar.cast_inBounds_spec .U128 i (by scalar_tac))
  intro i1 hi1
  apply spec_bind numbers
  intro i2 hi2
  simp only [U64.rMax] at hi
  step as ⟨i3, hi3⟩
  step as ⟨i4, hi4⟩
  apply spec_bind (UScalar.cast_inBounds_spec .U128 i4 (by scalar_tac))
  intro i5 hi5
  simp only [U64.rMax] at hi4
  step as ⟨r, hr⟩
  apply UScalar.eq_of_val_eq
  rw [hr, hi3, hi5, hi4, hi1, hi, hi2]
  scalar_tac

private theorem parts_are (number : U64) (k : U128)
    (h : k.val + number.val = 340282366920938463463374607431768211455) : parts k = ok (0#u64, number) := by
  suffices parts k ⦃ r => r = (0#u64, number) ⦄ by
    obtain ⟨r, hr, rfl⟩ := answer this
    exact hr
  unfold parts
  have h1 := k.hBounds
  have h2 := number.hBounds
  apply spec_bind numbers
  intro i hi
  step as ⟨i1, hi1⟩
  rw [hi] at hi1
  apply spec_bind (UScalar.cast_inBounds_spec .U64 i1 (by scalar_tac))
  intro i2 hi2
  have : i2.val ≤ core.num.U64.MAX.val := by rw [u64_max, hi2]; scalar_tac
  step as ⟨i3, hi3⟩
  step as ⟨i4, hi4⟩
  rw [hi] at hi4
  apply spec_bind (UScalar.cast_inBounds_spec .U64 i4 (by scalar_tac))
  intro i5 hi5
  have : i5.val ≤ core.num.U64.MAX.val := by rw [u64_max, hi5]; scalar_tac
  step as ⟨i6, hi6⟩
  simp only [U64.rMax] at hi3 hi6
  obtain rfl : i6 = number := UScalar.eq_of_val_eq (by scalar_tac)
  have : i3 = 0#u64 := UScalar.eq_of_val_eq (by simp only [hi3, hi2, hi1]; scalar_tac)
  subst this
  exact ⟨rfl, rfl⟩

private theorem the_first : key 0#u64 0#u64 = ok first_key := key_is _ _ (by rfl)
private theorem the_second : key 0#u64 1#u64 = ok second_key := key_is _ _ (by rfl)
private theorem parts_of_the_first : parts first_key = ok (0#u64, 0#u64) := parts_are _ _ (by rfl)
private theorem parts_of_the_second : parts second_key = ok (0#u64, 1#u64) := parts_are _ _ (by rfl)

/-- What is known of the timers after a step. -/
private structure Now (t : Timers Nat) (has : Nat → Option Nat) (asked : U64) : Prop where
  ordered : t.pulses.Ordered
  has : ∀ k, t.pulses.has k = has k
  short : t.pulses.entries.length ≤ asked.val
  asked : t.asked = asked

/-- Whoever asks for pulse 0 is in the table by their key. -/
private theorem comes {t : Timers Nat} {has : Nat → Option Nat} {number after : U64} {k : U128}
    (now : Now t has number) (is : key 0#u64 number = ok k) (few : number.val < 9)
    (more : after.val = number.val + 1) (what : Nat) :
    ∃ t', t.ask (.Pulse 0#u64) what = ok (⟨.Pulse 0#u64, number⟩, t') ∧
      Now t' (fun k' => if k' = k.val then some what else has k') after := by
  have short := now.short
  have : t.ask (.Pulse 0#u64) what ⦃ timer t' => timer = ⟨.Pulse 0#u64, number⟩ ∧
      Now t' (fun k' => if k' = k.val then some what else has k') after ⦄ := by
    unfold Timers.ask
    rw [now.asked]
    step as ⟨asked, hasked⟩
    simp only [is, bind_ok]
    apply spec_bind (table.insert_changes_one_key t.pulses now.ordered k what (by scalar_tac))
    rintro ⟨before, pulses⟩ ⟨-, ordered, rest⟩
    have := table.one_more ordered k.val (t := t.pulses) (fun k' hk => by
      rw [rest] at hk; split at hk
      · next h => exact .inl h
      · exact .inr hk)
    simp only [uncurry_apply_pair, spec_ok]
    refine ⟨rfl, ordered, fun k' => ?_, by simp only; omega,
      UScalar.eq_of_val_eq (by simp only; omega)⟩
    rw [rest, now.has]
  obtain ⟨⟨timer, t'⟩, h, rfl, h'⟩ := answer this
  exact ⟨t', h, h'⟩

/-- The one with the highest key goes off. -/
private theorem goes {t : Timers Nat} {has : Nat → Option Nat} {number : U64} {k : U128} {what : Nat}
    (ordered : t.pulses.Ordered) (now : ∀ k, t.pulses.has k = has k) (is : key 0#u64 number = ok k)
    (back : parts k = ok (0#u64, number)) (here : has k.val = some what)
    (highest : ∀ k', has k' ≠ none → k' ≤ k.val) :
    ∃ t', t.next asks 0#u64 0#i64 (fun _ => true) = ok (some (⟨.Pulse 0#u64, number⟩, what), t') ∧
      t'.pulses.Ordered ∧ ∀ k', t'.pulses.has k' = if k' = k.val then none else has k' := by
  obtain ⟨found, hlast, hfound⟩ := answer (last_spec t.pulses 0#usize)
  obtain ⟨e, he, hk, hv⟩ := the_highest_is_last ordered (k := k.val) (what := what) (by rw [now, here])
    (fun k' h => highest k' (by rw [← now]; exact h))
  have hk : e.key = k := UScalar.eq_of_val_eq hk
  have : found = some e := by rw [hfound]; exact he
  subst this
  obtain ⟨⟨gone, pulses⟩, hremove, hgone, ordered', rest⟩ :=
    answer (table.remove_changes_one_key t.pulses ordered k)
  have hgone : gone = some what := by rw [hgone, now, here]
  subst hgone
  have first_ : timers.first t.pulses 0#u64 = ok (some (0#u64, number, what), pulses) := by
    unfold timers.first
    simp [hlast, hk, back, is, hremove]
  refine ⟨{ t with pulses }, ?_, ordered', fun k' => by simp only [rest, now]⟩
  unfold Timers.next Timers.next_loop
  rw [loop]
  simp [Timers.next_loop.body, Timers.first, first_]

theorem the_oldest_first_is_noticed : ¬ TheNewestGoesFirst Nat := by
  intro claim
  obtain ⟨empty, hempty, ordered, none_⟩ := table.new_is_empty (T := Nat)
  have nothing : empty.entries.length = 0 := by
    have : empty.keys = [] :=
      List.eq_nil_iff_forall_not_mem.mpr fun k hk => table.has_iff_key.mp hk (none_ k)
    simpa [Table.keys] using this
  have new_ : Timers.new Nat = ok { pulses := empty, times := empty, asked := 0#u64 } := by
    simp [Timers.new, hempty]
  have now : Now { pulses := empty, times := empty, asked := 0#u64 } (fun _ => none) 0#u64 :=
    ⟨ordered, none_, by simp [nothing], rfl⟩
  obtain ⟨t1, asks1, now1⟩ := comes now the_first (by decide) (after := 1#u64) (by decide) 7
  obtain ⟨t2, asks2, now2⟩ := comes now1 the_second (by decide) (after := 2#u64) (by decide) 8
  have one : first_key.val = 340282366920938463463374607431768211455 := by rfl
  have two : second_key.val = 340282366920938463463374607431768211454 := by rfl
  obtain ⟨t3, goes1, ordered3, has3⟩ := goes now2.ordered now2.has the_first parts_of_the_first
    (what := 7) (by simp [one, two]) (by
      intro k' h
      rw [one, two] at *
      by_cases x : k' = 340282366920938463463374607431768211454
      · omega
      · by_cases y : k' = 340282366920938463463374607431768211455
        · omega
        · simp [x, y] at h)
  obtain ⟨t4, goes2, -⟩ := goes ordered3 has3 the_second parts_of_the_second
    (what := 8) (by simp [one, two]) (by
      intro k' h
      rw [one, two] at *
      by_cases x : k' = 340282366920938463463374607431768211454
      · omega
      · by_cases y : k' = 340282366920938463463374607431768211455
        · simp [y] at h
        · simp [x, y] at h)
  have := claim [.ask (.Pulse 0#u64) 7, .ask (.Pulse 0#u64) 8] []
    [.asked ⟨.Pulse 0#u64, 0#u64⟩, .asked ⟨.Pulse 0#u64, 1#u64⟩] [] t4 0#u64 0#i64 (fun _ => true) (fun _ => true) (⟨.Pulse 0#u64, 0#u64⟩, 7) (⟨.Pulse 0#u64, 1#u64⟩, 8)
    (by simp; scalar_tac) (by simp)
    (by simp [After, new_, Timers.run, Timers.step, asks1, asks2, goes1, goes2])
  simp [Timer.is_before] at this

end rules.timers
