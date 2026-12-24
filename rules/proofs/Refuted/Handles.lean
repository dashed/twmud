import Proofs.Table
import Claims.Handles
open Aeneas Aeneas.Std Result WP

/-! The code that gives the newest number again once its thing is gone. An old handle finds then what
came later: something is made and taken away, something else is made, and the first handle finds it. -/

namespace rules.handles
open rules.table (answer has_iff_key)

/-- What there is after a step: things only at these numbers, and the number that comes next. -/
structure Now (h : Handles Nat) (has : Nat → Option Nat) (next : Nat) : Prop where
  ordered : h.things.Ordered
  has : ∀ k, h.things.has k = has k
  next : h.next.val = next

private theorem key_is (birth : Birth) : birth.key ⦃ k => k.val = birth.val ⦄ := by
  simp only [Birth.key, spec_ok]
  exact UScalar.cast_val_mod_pow_greater_numBits_eq .U128 birth (by simp)

/-- The first that comes into an empty world gets 0. -/
private theorem comes {h : Handles Nat} (now : Now h (fun _ => none) 0) (thing : Nat) :
    ∃ h', h.insert thing = ok (.Ok 0#u64, h') ∧ Now h' (fun k => if k = 0 then some thing else none) 1 := by
  have empty : h.things.entries.length = 0 := by
    have : h.things.keys = [] := List.eq_nil_iff_forall_not_mem.mpr fun k hk =>
      has_iff_key.mp hk (now.has k)
    simpa [table.Table.keys] using this
  have zero : h.next = 0#u64 := UScalar.eq_of_val_eq now.next
  have : h.insert thing ⦃ given h' => given = .Ok 0#u64 ∧
      Now h' (fun k => if k = 0 then some thing else none) 1 ⦄ := by
    unfold Handles.insert
    rw [zero, if_neg (by decide)]
    apply spec_bind (key_is 0#u64)
    intro k hk
    apply spec_bind (table.insert_changes_one_key h.things now.ordered k thing (by scalar_tac))
    rintro ⟨before, t⟩ ⟨-, ordered, is⟩
    step as ⟨n, hn⟩
    refine ⟨ordered, fun b => ?_, by simpa using hn⟩
    rw [is, hk, now.has]; rfl
  obtain ⟨⟨given, h'⟩, did, rfl, now'⟩ := answer this
  exact ⟨h', did, now'⟩

/-- When it goes, 0 is the next number again. -/
private theorem goes {h : Handles Nat} {thing : Nat} (now : Now h (fun k => if k = 0 then some thing else none) 1) :
    ∃ gone h', h.remove 0#u64 = ok (gone, h') ∧ Now h' (fun _ => none) 0 := by
  have one : h.next = 1#u64 := UScalar.eq_of_val_eq now.next
  have : h.remove 0#u64 ⦃ _ h' => Now h' (fun _ => none) 0 ⦄ := by
    unfold Handles.remove
    rw [one, if_pos (by decide)]
    step as ⟨last, hlast⟩
    have : last = 0#u64 := UScalar.eq_of_val_eq (by simp [hlast])
    subst this
    simp only [ite_true, bind_ok]
    apply spec_bind (key_is 0#u64)
    intro k hk
    apply spec_bind (table.remove_changes_one_key h.things now.ordered k)
    rintro ⟨gone, t⟩ ⟨-, ordered, is⟩
    change spec (ok (gone, ({ things := t, next := 0#u64 } : Handles Nat))) _
    simp only [spec_ok, uncurry'_pair]
    refine ⟨ordered, fun b => ?_, rfl⟩
    rw [is, hk, now.has]
    simp
  obtain ⟨⟨gone, h'⟩, did, now'⟩ := answer this
  exact ⟨gone, h', did, now'⟩

private theorem finds {h : Handles Nat} {has : Nat → Option Nat} {next : Nat} (now : Now h has next) :
    h.get 0#u64 = ok (has 0) := by
  have : h.get 0#u64 ⦃ found => found = has 0 ⦄ := by
    unfold Handles.get
    apply spec_bind (key_is 0#u64)
    intro k hk
    apply spec_mono (table.get_gives_what_is_there h.things now.ordered k)
    rintro _ rfl
    rw [now.has, hk]; rfl
  obtain ⟨found, h1, rfl⟩ := answer this
  exact h1

theorem a_number_that_is_given_again_is_noticed : ¬ WhatIsGoneStaysGone Nat := by
  intro claim
  have start : Handles.limited Nat core.num.U64.MAX ⦃ h => Now h (fun _ => none) 0 ⦄ := by
    unfold Handles.limited
    obtain ⟨t, ht, ordered, empty⟩ := table.new_is_empty (T := Nat)
    simp only [ht, bind_ok]
    step as ⟨n, hn⟩
    exact ⟨ordered, empty, by simpa using hn⟩
  obtain ⟨h, began, now⟩ := answer start
  obtain ⟨h1, came, now1⟩ := comes now 7
  obtain ⟨gone, h2, went, now2⟩ := goes now1
  obtain ⟨h3, came', now3⟩ := comes now2 8
  have := claim core.num.U64.MAX [] [.remove 0#u64] [.insert 8] 7 h 0#u64 h1 h2 h3 (by simp; scalar_tac)
    (by simp [After, began, Handles.run]) came (by simp [Handles.run, Handles.step, went])
    (finds now2) (by simp [Handles.run, Handles.step, came'])
  rw [finds now3] at this
  simp at this

end rules.handles
