import Proofs.EffectsAnyOrder
open Aeneas Aeneas.Std Result WP
open rules.table (answer)

/-! All changes together. -/

namespace rules.effects.numbers

/-- The numbers so far, and the steps of strength. -/
abbrev SoFar := Numbers × I64

noncomputable def onOf (c : change.Change) : change.On := (change.On.of_is c.on).choose
noncomputable def stepsOf (c : change.Change) : I64 := (steps_is c).choose

noncomputable def SoFar.next (now : SoFar) (c : change.Change) : SoFar :=
  ((Step.of (onOf c) c.by).on now.1, core.num.I64.wrapping_add now.2 (stepsOf c))

/-- The loop goes from each change to the next. -/
theorem all_steps (own : Numbers) (changes : Slice change.Change) :
    Numbers.changed_loop changes own 0#i64 0#usize ⦃ r => r = changes.val.foldl SoFar.next (own, 0#i64) ⦄ := by
  unfold Numbers.changed_loop
  apply loop.spec_decr_nat (measure := fun (_, _, i) => changes.val.length - i.val)
    (inv := fun (now, strength, i) => i.val ≤ changes.val.length ∧
      (now, strength) = (changes.val.take i.val).foldl SoFar.next (own, 0#i64))
  · rintro ⟨now, strength, i⟩ ⟨low, is⟩
    unfold Numbers.changed_loop.body
    by_cases h : i < Slice.len changes
    · simp only [h, ite_true]
      have there : i.val < changes.val.length := by scalar_tac
      step as ⟨c, hc⟩
      have on : change.On.of c.on = ok (onOf c) := (change.On.of_is c.on).choose_spec
      have steps : steps c = ok (stepsOf c) := (steps_is c).choose_spec
      have five : ∀ which, onOf c = .SavingThrow which → which.val < 5 :=
        fun which h => saving_throw_is c.on which (by rw [on, h])
      simp only [on, bind_ok, add_is _ _ _ five, steps, lift]
      step as ⟨next, hnext⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hnext, List.take_succ_eq_append_getElem there, List.foldl_append, ← is, ← hc]
      rfl
    · simp only [h, ite_false, spec_ok]
      have whole : changes.val.take i.val = changes.val := List.take_of_length_le (by scalar_tac)
      rw [is, whole]
  · simp

/-- What is seen depends only on what all steps come to. -/
theorem changed_is (own : Numbers) (changes : Slice change.Change) :
    own.changed changes = (do
      let now := changes.val.foldl SoFar.next (own, 0#i64)
      let s ← now.1.strength.by now.2
      ok { now.1 with strength := s }) := by
  obtain ⟨r, h, rfl⟩ := answer (all_steps own changes)
  unfold Numbers.changed
  rw [h]
  simp only [bind_ok]
  rfl

end rules.effects.numbers

namespace rules.effects

open numbers

theorem changed_answers : ChangedAnswers := by
  intro own changes
  rw [changed_is]
  obtain ⟨s, h⟩ := Strength.by_is (changes.val.foldl SoFar.next (own, 0#i64)).1.strength
    (changes.val.foldl SoFar.next (own, 0#i64)).2
  dsimp only
  rw [h]
  exact ⟨_, bind_ok ..⟩

theorem no_order_matters : NoOrderMatters := by
  intro own a b same one
  have both : a.val.foldl SoFar.next (own, 0#i64) = b.val.foldl SoFar.next (own, 0#i64) := by
    apply same.foldl_eq'
    intro x hx y hy now
    by_cases eq : x = y
    · rw [eq]
    · have : Std.Symm fun c d : change.Change => ¬ (c.isOfGuild ∧ d.isOfGuild) :=
        ⟨fun _ _ h h' => h ⟨h'.2, h'.1⟩⟩
      have apart : ¬ (x.isOfGuild ∧ y.isOfGuild) := one.forall hx hy eq
      have guild : ∀ c : change.Change, ¬ c.isOfGuild → (Step.of (onOf c) c.by).guild = none := by
        intro c other
        apply Step.guild_of
        intro is
        apply other
        have : change.On.of c.on = ok (onOf c) := (change.On.of_is c.on).choose_spec
        rw [change.Change.isOfGuild, this, is]
      have free : (Step.of (onOf y) y.by).guild = none ∨ (Step.of (onOf x) x.by).guild = none := by
        by_cases h : x.isOfGuild
        · exact .inl (guild y fun h' => apart ⟨h, h'⟩)
        · exact .inr (guild x h)
      unfold SoFar.next
      dsimp only
      rw [Step.swap _ _ _ free]
      congr 1
      exact up_swap now.2 _ _
  rw [changed_is, changed_is, both]

end rules.effects
