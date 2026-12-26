import Proofs.EffectsNumbers
open Aeneas Aeneas.Std Result WP
open rules.table (answer)

/-! The code makes the steps of `EffectsNumbers`, one for each change. So their order does not matter. -/

namespace rules.effects.numbers

theorem year_is : ∃ year, YEAR = ok year := by
  have : YEAR ⦃ _ => True ⦄ := by
    unfold YEAR
    step as ⟨i, hi⟩
    step as ⟨i1, hi1⟩
    step as ⟨i2, hi2⟩
  obtain ⟨r, h, -⟩ := answer this
  exact ⟨r, h⟩

noncomputable def year : I64 := year_is.choose

/-- What each change is a step of. -/
noncomputable def Step.of (on : change.On) (much : I64) : Step :=
  let byte := (IScalar.cast .I8 much).bv
  let word := (IScalar.cast .I16 much).bv
  let long := (IScalar.cast .I32 much).bv
  match on with
  | .Dexterity => { dexterity := byte }
  | .Intelligence => { intelligence := byte }
  | .Wisdom => { wisdom := byte }
  | .Constitution => { constitution := byte }
  | .Charisma => { charisma := byte }
  | .Sex => { turns := true }
  | .Age => { born := -(much.bv * year.bv) }
  | .Weight => { weight := long }
  | .Height => { height := long }
  | .MostMana => { more_mana := word }
  | .MostHitPoints => { most_hit_points := long }
  | .MostMovement => { more_movement := word }
  | .Armor => { armor := word }
  | .HitBonus => { hit_bonus := word }
  | .DamageBonus => { damage_bonus := word }
  | .HitAndDamage => { hit_bonus := word, damage_bonus := word }
  | .SavingThrow which => { saving_throws := fun i => if i = which.val then word else 0 }
  | .SavingThrows => { saving_throws := fun _ => word }
  | .Dice => { dice := byte }
  | .Sides => { sides := byte }
  | .DiceAndSides => { dice := byte, sides := byte }
  | .Guild => { guild := some (IScalar.cast .I32 much) }
  | _ => {}

/-- Only a change about the guild sets the guild. -/
theorem Step.guild_of (on : change.On) (much : I64) (other : on ≠ .Guild) : (Step.of on much).guild = none := by
  cases on <;> first | rfl | exact absurd rfl other

/-- There are five saving throws, and `On::of` knows no other. -/
theorem saving_throw_is (number : I8) (which : Usize) (h : change.On.of number = ok (.SavingThrow which)) :
    which.val < 5 := by
  have : change.On.of number ⦃ on => ∀ which, on = .SavingThrow which → which.val < 5 ⦄ := by
    unfold change.On.of
    split <;> try simp
    split
    · split
      · obtain ⟨i, hi, is⟩ := answer (IScalar.hcast_inBounds_spec .Usize number (by scalar_tac))
        obtain ⟨its, h, h'⟩ := answer (UScalar.sub_spec (x := i) (y := 20#usize) (by scalar_tac))
        simp only [hi, h, bind_ok, spec_ok]
        intro which same
        cases same
        scalar_tac
      · simp
    · simp
  rw [h, spec_ok] at this
  exact this which rfl

theorem plus_at (a : Array I16 5#usize) (f : Nat → BitVec 16) (i : Nat) (h : i < (plus a f).val.length)
    (h' : i < a.val.length) : (plus a f).val[i] = up a.val[i] (f i) := by
  simp only [plus, Array.from_val, List.getElem_mapIdx]

/-- One of the five gets more. -/
theorem one_more (a : Array I16 5#usize) (which : Usize) (word : I16) (few : which.val < 5) :
    (do let i ← Array.index_usize a which
        Array.update a which (core.num.I16.wrapping_add i word)) =
      ok (plus a fun i => if i = which.val then word.bv else 0) := by
  have there : which.val < a.val.length := by simpa using few
  obtain ⟨x, hx, is⟩ := answer (Array.index_usize_spec a which (by simpa using few))
  obtain ⟨b, hb, now⟩ := answer (Array.update_spec a which (core.num.I16.wrapping_add x word) (by simpa using few))
  simp only [hx, bind_ok, hb]
  congr 1
  apply (Array.eq_iff _ _).mpr
  rw [now, Array.set_val_eq]
  apply List.ext_getElem (by simp)
  intro i h h'
  rw [plus_at _ _ _ h' (by simpa using h), List.getElem_set]
  by_cases same : which.val = i
  · subst same
    simp only [ite_true, is]
    rfl
  · simp only [same, Ne.symm same, ite_false]
    exact (up_nothing _).symm

/-- The loop over the five. -/
theorem all_five (n : Numbers) (word : I16) :
    n.add_loop word 0#usize ⦃ r => r = (n.strength, n.dexterity, n.intelligence, n.wisdom, n.constitution,
      n.charisma, n.sex, n.born, n.weight, n.height, n.more_mana, n.more_movement, n.most_hit_points,
      n.armor, n.hit_bonus, n.damage_bonus, plus n.saving_throws (fun _ => word.bv), n.dice, n.sides, n.guild) ⦄ := by
  unfold Numbers.add_loop
  apply loop.spec_decr_nat (measure := fun (_, i) => 5 - i.val)
    (inv := fun (now, i) => i.val ≤ 5 ∧
      now = { n with saving_throws := plus n.saving_throws (fun at_ => if at_ < i.val then word.bv else 0) })
  · rintro ⟨now, i⟩ ⟨low, rfl⟩
    unfold Numbers.add_loop.body
    simp only [lift, bind_ok]
    by_cases h : i < Slice.len (Array.to_slice (plus n.saving_throws fun j => if j < i.val then word.bv else 0))
    · have few : i.val < 5 := by simpa using h
      simp only [h, ite_true]
      have := one_more (plus n.saving_throws fun j => if j < i.val then word.bv else 0) i word few
      obtain ⟨x, hx, -⟩ := answer (Array.index_usize_spec
        (plus n.saving_throws fun j => if j < i.val then word.bv else 0) i (by simpa using few))
      simp only [hx, bind_ok] at this ⊢
      rw [this]
      simp only [bind_ok]
      step as ⟨next, hnext⟩
      refine ⟨by omega, ?_, by omega⟩
      congr 1
      apply (Array.eq_iff _ _).mpr
      apply List.ext_getElem (by simp [plus])
      intro j hj hj'
      have there : j < n.saving_throws.val.length := by simpa [plus] using hj
      rw [plus_at _ _ _ hj (by simpa [plus] using hj), plus_at _ _ _ _ there, plus_at _ _ _ hj' there, hnext]
      rcases Nat.lt_trichotomy j i.val with lt | eq | gt
      · simp only [lt, ite_true, Nat.ne_of_lt lt, ite_false, show j < i.val + 1 by omega]
        exact up_nothing _
      · subst eq
        simp only [Nat.lt_irrefl, ite_false, ite_true, show i.val < i.val + 1 by omega, up_nothing]
      · simp only [show ¬ j < i.val by omega, show ¬ j = i.val by omega, show ¬ j < i.val + 1 by omega, ite_false]
        exact up_nothing _
    · have : i.val = 5 := by have : ¬ i.val < 5 := by simpa using h
                             omega
      simp only [h, ite_false, spec_ok]
      have same : plus n.saving_throws (fun j => if j < 5 then word.bv else 0) =
          plus n.saving_throws (fun _ => word.bv) := by
        apply (Array.eq_iff _ _).mpr
        apply List.ext_getElem (by simp [plus])
        intro j hj hj'
        have there : j < n.saving_throws.val.length := by simpa [plus] using hj
        rw [plus_at _ _ _ hj there, plus_at _ _ _ hj' there]
        simp only [show j < 5 by simpa using there, ite_true]
      simp only [this, same]
  · refine ⟨by simp, ?_⟩
    simp only [show ((0#usize : Usize).val) = 0 from rfl, Nat.not_lt_zero, ite_false, plus_nothing]

theorem add_is (n : Numbers) (on : change.On) (much : I64)
    (five : ∀ which, on = .SavingThrow which → which.val < 5) : n.add on much = ok ((Step.of on much).on n) := by
  have nothing : ∀ {ty : IScalarTy} (x : IScalar ty), up x 0 = x := up_nothing
  unfold Numbers.add
  simp only [lift, bind_ok]
  cases on <;> simp only [Step.of, Step.on, nothing, plus_nothing, ite_true, Bool.false_eq_true, ite_false, Option.getD]
  all_goals try rfl
  case Sex =>
    have same : other_sex n.sex = ok (otherSex n.sex) := by
      unfold other_sex otherSex
      split
      · rename_i h
        have h : n.sex = 1#i8 := h
        simp only [h, ite_true]
      · rename_i h
        have h : n.sex = 2#i8 := h
        simp only [h, show ¬ (2#i8 : I8) = 1#i8 by decide, ite_true, ite_false]
      · rename_i h h'
        have h : ¬ n.sex = 1#i8 := h
        have h' : ¬ n.sex = 2#i8 := h'
        simp only [h, h', ite_false]
    simp only [same, bind_ok]
  case Age =>
    rw [year_is.choose_spec]
    simp only [bind_ok]
    congr 2
    show (⟨_⟩ : I64) = ⟨_⟩
    congr 1
    exact BitVec.sub_eq_add_neg ..
  case SavingThrow which =>
    have := one_more n.saving_throws which (IScalar.cast IScalarTy.I16 much) (five which rfl)
    obtain ⟨x, hx, -⟩ := answer (Array.index_usize_spec n.saving_throws which (by simpa using five which rfl))
    simp only [hx, bind_ok] at this ⊢
    rw [this]
    simp only [bind_ok]
  case SavingThrows =>
    obtain ⟨r, h, rfl⟩ := answer (all_five n (IScalar.cast IScalarTy.I16 much))
    rw [h]
    simp only [bind_ok]
    rfl

end rules.effects.numbers
