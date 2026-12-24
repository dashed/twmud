import Claims.Effects
import Proofs.Table
open Aeneas Aeneas.Std Result WP
open rules.table (answer)

/-! Flags as bits: what `with`, `without` and `with_all` make of them, and what a list of effects gives. -/

namespace rules.effects

/-! ## One bit -/

theorem bit_or {ty : UScalarTy} (x y : UScalar ty) (bit : Nat) :
    (x ||| y).val.testBit bit = (x.val.testBit bit || y.val.testBit bit) := by
  rw [UScalar.val_or, Nat.testBit_or]

theorem bit_and_not {ty : UScalarTy} (x y : UScalar ty) (bit : Nat) :
    (x &&& ~~~y).val.testBit bit = (x.val.testBit bit && !y.val.testBit bit) := by
  have h : ∀ z : UScalar ty, z.val.testBit bit = z.bv.getLsbD bit := fun z => rfl
  rw [h, h, h, UScalar.bv_and, UScalar.bv_not, BitVec.getLsbD_and, BitVec.getLsbD_not]
  by_cases b : bit < ty.numBits
  · simp [b]
  · simp [b, BitVec.getLsbD_of_ge x.bv bit (by omega)]

/-! ## Sets of flags -/

namespace change.Flags

theorem has_none (flag : Flag) : ¬ NONE.has flag := by
  cases flag <;> simp [has, NONE]

@[step]
theorem with_spec (a b : change.Flags) :
    a.with b ⦃ c => ∀ flag, c.has flag ↔ a.has flag ∨ b.has flag ⦄ := by
  simp [change.Flags.with, lift, -Nat.testBit_or]
  intro flag
  cases flag <;> simp only [has, bit_or, Bool.or_eq_true]

@[step]
theorem without_spec (a b : change.Flags) :
    a.without b ⦃ c => ∀ flag, c.has flag ↔ a.has flag ∧ ¬ b.has flag ⦄ := by
  simp [change.Flags.without, lift]
  intro flag
  cases flag <;> simp only [has, bit_and_not, Bool.and_eq_true, Bool.not_eq_true', Bool.not_eq_true]

end change.Flags

/-! ## What one change gives -/

/-- Every number is about something: `On::of` has an answer for each. -/
theorem change.On.of_is (number : I8) : ∃ on, change.On.of number = ok on := by
  unfold change.On.of
  split <;> try exact ⟨_, rfl⟩
  split
  · split
    · obtain ⟨i, hi, is⟩ := answer (IScalar.hcast_inBounds_spec .Usize number (by scalar_tac))
      obtain ⟨which, h, -⟩ := answer (UScalar.sub_spec (x := i) (y := 20#usize) (by scalar_tac))
      exact ⟨.SavingThrow which, by simp [hi, h]⟩
    · exact ⟨_, rfl⟩
  · exact ⟨_, rfl⟩

theorem change.Change.flags_is (c : change.Change) : ∃ flags, change.Change.impl.flags c = ok flags := by
  obtain ⟨on, h⟩ := change.On.of_is c.on
  have : change.Change.impl.flags c ⦃ _ => True ⦄ := by
    unfold change.Change.impl.flags
    rw [h]
    cases on <;> simp [lift, change.Flags.impl.affected, change.Flags.impl.more]
  obtain ⟨flags, h, -⟩ := answer this
  exact ⟨flags, h⟩

@[step]
theorem change.Change.flags_spec (c : change.Change) :
    change.Change.impl.flags c ⦃ flags => ∀ flag, flags.has flag ↔ c.gives flag ⦄ := by
  obtain ⟨flags, h⟩ := change.Change.flags_is c
  rw [h, spec_ok]
  intro flag
  constructor
  · exact fun has => ⟨flags, h, has⟩
  · rintro ⟨its, h', has⟩
    have : its = flags := by simpa [h] using h'.symm
    rwa [← this]

/-! ## What many changes give -/

@[step]
theorem change.Flags.with_all_spec (flags : change.Flags) (changes : Slice change.Change) :
    flags.with_all changes ⦃ all =>
      ∀ flag, all.has flag ↔ flags.has flag ∨ ∃ c ∈ changes.val, c.gives flag ⦄ := by
  unfold change.Flags.with_all change.Flags.with_all_loop
  apply loop.spec_decr_nat (measure := fun (_, i) => changes.val.length - i.val)
    (inv := fun (now, i) => i.val ≤ changes.val.length ∧
      ∀ flag, now.has flag ↔ flags.has flag ∨ ∃ c ∈ changes.val.take i.val, c.gives flag)
  · rintro ⟨now, i⟩ ⟨low, is⟩
    unfold change.Flags.with_all_loop.body
    by_cases h : i < Slice.len changes
    · simp only [h, ite_true]
      have there : i.val < changes.val.length := by scalar_tac
      step as ⟨c, hc⟩
      step as ⟨its, hits⟩
      step as ⟨both, hboth⟩
      step as ⟨next, hnext⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      intro flag
      rw [hboth, hits, is, hnext, List.take_succ_eq_append_getElem there]
      simp only [List.mem_append, List.mem_singleton, hc]
      constructor
      · rintro ((h | ⟨c, h, g⟩) | g)
        · exact .inl h
        · exact .inr ⟨c, .inl h, g⟩
        · exact .inr ⟨_, .inr rfl, g⟩
      · rintro (h | ⟨c, h | rfl, g⟩)
        · exact .inl (.inl h)
        · exact .inl (.inr ⟨c, h, g⟩)
        · exact .inr g
    · simp only [h, ite_false, spec_ok]
      have whole : changes.val.take i.val = changes.val := List.take_of_length_le (by scalar_tac)
      rwa [whole] at is
  · simp

/-! ## The changes of all effects -/

variable {W : Type} (copy : core.marker.Copy W)

@[step]
theorem Effects.changes_spec (e : Effects W) (worn : Slice change.Change)
    (room : e.list.length + worn.length ≤ Usize.max) :
    e.changes copy worn ⦃ v => v.val = e.all ++ worn.val ⦄ := by
  unfold Effects.changes
  have own : Effects.changes_loop e (alloc.vec.Vec.new change.Change) 0#usize ⦃ v => v.val = e.all ⦄ := by
    unfold Effects.changes_loop
    apply loop.spec_decr_nat (measure := fun (_, i) => e.list.val.length - i.val)
      (inv := fun (v, i) => i.val ≤ e.list.val.length ∧ v.val = e.all.take i.val)
    · rintro ⟨v, i⟩ ⟨low, is⟩
      unfold Effects.changes_loop.body
      by_cases h : i < alloc.vec.Vec.len e.list
      · simp only [h, ite_true, alloc.vec.Vec.index_slice_index]
        have there : i.val < e.list.val.length := by scalar_tac
        have there' : i.val < e.all.length := by simpa [Effects.all] using there
        step as ⟨id, one, hone⟩
        step as ⟨v', hv⟩
        step as ⟨next, hnext⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hv, hnext, List.take_succ_eq_append_getElem there', is]
        simp [Effects.all, ← hone]
      · simp only [h, ite_false, spec_ok]
        rw [is]
        exact List.take_of_length_le (by simp [Effects.all]; scalar_tac)
    · simp
  apply spec_bind own
  intro v hv
  unfold alloc.vec.Vec.extend_from_slice
  have fits : v.length + worn.length ≤ Usize.max := by
    have : v.length = e.list.length := by simp [alloc.vec.Vec.length, hv, Effects.all]
    omega
  simp only [fits, _root_.dite_true]
  apply spec_bind (List.clone_spec (by intro x _; rfl))
  intro l hl
  simp [hl, hv]

/-! ## The claims -/

theorem the_flag_has_a_cause : TheFlagHasACause W := by
  intro copy e besides room
  unfold Effects.flags
  step as ⟨v, hv⟩
  step as ⟨given, hgiven⟩
  step as ⟨all, hall⟩
  step as ⟨seen, hseen⟩
  rename_i flag
  rw [hseen, hall, hgiven, show (alloc.vec.Vec.deref v).val = v.val from by simp [alloc.vec.Vec.deref, alloc.vec.Vec.val], hv]
  simp only [List.mem_append, Effects.givenBesides]
  constructor
  · rintro ⟨(h | ⟨c, h | h, g⟩) | h, free⟩
    · exact ⟨.inl (.inl h), free⟩
    · exact ⟨.inr ⟨c, h, g⟩, free⟩
    · exact ⟨.inl (.inr (.inl ⟨c, h, g⟩)), free⟩
    · exact ⟨.inl (.inr (.inr h)), free⟩
  · rintro ⟨(h | ⟨c, h, g⟩ | h) | ⟨c, h, g⟩, free⟩
    · exact ⟨.inl (.inl h), free⟩
    · exact ⟨.inl (.inr ⟨c, .inr h, g⟩), free⟩
    · exact ⟨.inr h, free⟩
    · exact ⟨.inl (.inr ⟨c, .inl h, g⟩), free⟩

theorem a_hand_gives : AHandGives W := by
  intro copy e flags
  unfold Effects.set
  step as ⟨a, ha⟩
  step as ⟨b, hb⟩
  exact fun flag => ⟨ha flag, hb flag⟩

theorem what_is_taken_is_held_down : WhatIsTakenIsHeldDown W := by
  intro copy e flags
  unfold Effects.clear
  step as ⟨a, ha⟩
  step as ⟨b, hb⟩
  exact fun flag => ⟨ha flag, hb flag⟩

end rules.effects
