import Proofs.Table
import Claims.Timers
open Aeneas Aeneas.Std Result WP

/-! The code that gives the newest number again once its timer is taken back. Then two who ask get the same
timer, and one of them can take back what the other one asked for. -/

namespace rules.timers
open rules.table (answer)

/-- The key can be worked out for a timer in pulse 0. -/
private theorem key_is_there (number : U64) : ∃ k, key 0#u64 number = ok k := by
  suffices h : key 0#u64 number ⦃ _ => True ⦄ by
    obtain ⟨k, hk, -⟩ := answer h
    exact ⟨k, hk⟩
  unfold key NUMBERS
  have := number.hBounds
  step*

/-- Whoever asks for pulse 0 gets the number that is next. -/
private theorem comes {t : Timers Nat} (ordered : t.pulses.Ordered) (short : t.pulses.entries.length < 9)
    (next : t.asked = 0#u64) (what : Nat) : ∃ t', t.ask (.Pulse 0#u64) what = ok (⟨.Pulse 0#u64, 0#u64⟩, t') ∧
      t'.pulses.Ordered ∧ t'.pulses.entries.length ≤ t.pulses.entries.length + 1 ∧ t'.asked = 1#u64 := by
  obtain ⟨k, hk⟩ := key_is_there 0#u64
  have : t.ask (.Pulse 0#u64) what ⦃ timer t' => timer = ⟨.Pulse 0#u64, 0#u64⟩ ∧
      t'.pulses.Ordered ∧ t'.pulses.entries.length ≤ t.pulses.entries.length + 1 ∧ t'.asked = 1#u64 ⦄ := by
    unfold Timers.ask
    rw [next]
    step as ⟨asked, hasked⟩
    simp only [hk, bind_ok]
    apply spec_bind (table.insert_changes_one_key t.pulses ordered k what (by scalar_tac))
    rintro ⟨before, pulses⟩ ⟨-, ordered', rest⟩
    have := table.one_more ordered' k.val (t := t.pulses) (fun k' hk => by
      rw [rest] at hk; split at hk
      · next h => exact .inl h
      · exact .inr hk)
    simp only [uncurry_apply_pair, spec_ok]
    exact ⟨rfl, ordered', this, UScalar.eq_of_val_eq (by simpa using hasked)⟩
  obtain ⟨⟨timer, t'⟩, h, rfl, h'⟩ := answer this
  exact ⟨t', h, h'⟩

theorem a_timer_that_is_given_again_is_noticed : ¬ EachTimerIsNew Nat := by
  intro claim
  obtain ⟨empty, hempty, ordered, none_⟩ := table.new_is_empty (T := Nat)
  have nothing : empty.entries.length = 0 := by
    have : empty.keys = [] :=
      List.eq_nil_iff_forall_not_mem.mpr fun k hk => table.has_iff_key.mp hk (none_ k)
    simpa [table.Table.keys] using this
  have new_ : Timers.new Nat = ok { pulses := empty, times := empty, asked := 0#u64 } := by
    simp [Timers.new, hempty]
  obtain ⟨t1, asks1, ordered1, short1, asked1⟩ := comes (t := { pulses := empty, times := empty, asked := 0#u64 })
    ordered (by simp only; omega) rfl 7
  obtain ⟨k, hk⟩ := key_is_there 0#u64
  obtain ⟨⟨gone, pulses⟩, hremove, -, ordered2, rest⟩ :=
    answer (table.remove_changes_one_key t1.pulses ordered1 k)
  have back : t1.cancel ⟨.Pulse 0#u64, 0#u64⟩ = ok (gone, { t1 with pulses, asked := 0#u64 }) := by
    have : (1#u64 - 1#u64 : Result U64) = ok 0#u64 := by rfl
    simp [Timers.cancel, asked1, this, hk, hremove]
  have short2 := table.fewer ordered2 (t := t1.pulses) (fun k' h => by
    rw [rest] at h; split at h
    · exact absurd rfl h
    · exact h)
  obtain ⟨t3, asks3, -⟩ := comes (t := { t1 with pulses, asked := 0#u64 }) ordered2
    (by simp only at *; omega) rfl 8
  have := claim [.ask (.Pulse 0#u64) 7, .cancel ⟨.Pulse 0#u64, 0#u64⟩, .ask (.Pulse 0#u64) 8]
    [.asked ⟨.Pulse 0#u64, 0#u64⟩, .cancelled gone, .asked ⟨.Pulse 0#u64, 0#u64⟩] t3
    (by simp; scalar_tac) (by simp [After, new_, Timers.run, Timers.step, asks1, back, asks3])
  simp at this

end rules.timers
