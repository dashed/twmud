import Proofs.Around
open Aeneas Aeneas.Std Result WP

/-! What the crate makes for others keeps the rules of Claims/Save.lean. -/

namespace savefile

theorem text_new (most : Usize) (bytes : alloc.vec.Vec U8) : ∃ answer,
    text.Bounded.new most (core.convert.IntoFrom (core.convert.FromSame (alloc.vec.Vec U8))) bytes = ok answer ∧
      ∀ it, answer = .Ok it → it.val = bytes.val ∧ Fits most.val it.val := by
  apply answer
  unfold text.Bounded.new
  simp only [core.convert.IntoFrom.into, core.convert.FromSame.from, bind_ok]
  refine spec_bind (fitting_spec _ most) ?_
  rintro k ⟨there, fits, -⟩
  simp only [deref_val] at there fits
  split
  · rename_i whole
    refine (spec_ok _).mpr fun it is => ?_
    injection is with is
    subst is
    have whole : k.val = bytes.val.length := by simpa using congrArg UScalar.val whole
    rw [whole, List.take_length] at fits
    exact ⟨rfl, fits⟩
  · split <;> exact (spec_ok _).mpr (by simp)

theorem aliases_add (t : record.Aliases) (a : record.Alias) (valid : Aliases.Valid t) (one : Alias.Valid a) :
    record.Aliases.add t a ⦃ x => Aliases.Valid x.2 ⦄ := by
  unfold record.Aliases.add record.Aliases.MOST
  dsimp only
  split
  · exact (spec_ok _).mpr valid
  · rename_i more
    have more : t.val.length ≠ 20 := fun h => more (UScalar.eq_of_val_eq (by simpa using h))
    have := valid.1
    refine spec_bind (alloc.vec.Vec.push_spec t a (by scalar_tac)) ?_
    intro v hv
    refine (spec_ok _).mpr ⟨by dsimp only; rw [hv]; simp; omega, ?_⟩
    dsimp only
    rw [hv]
    intro b hb
    rcases List.mem_append.mp hb with hb | hb
    · exact valid.2 b hb
    · rw [List.mem_singleton.mp hb]
      exact one

theorem items_add (t : items.Items) (holder : items.Holder items.ItemIndex) (item : record.Item)
    (valid : Items.Valid t) (one : Item.Valid item) : items.Items.add t holder item ⦃ x => Items.Valid x.2 ⦄ := by
  have most : IScalar.hcast .Usize core.num.I16.MAX = 32767#usize := by
    have max : (core.num.I16.MAX).val = 32767 := by
      first | rfl | decide | scalar_tac | simp [core.num.I16.MAX, I16.rMax]
    have := up core.num.I16.MAX (by omega)
    exact UScalar.eq_of_val_eq (by rw [this, max]; simp)
  unfold items.Items.add items.Items.MOST
  rw [most]
  work_out
  split
  · exact (spec_ok _).mpr valid
  · rename_i more
    have more : t.val.length ≠ 32767 := fun h => more (UScalar.eq_of_val_eq (by simpa using h))
    have := valid.1
    refine spec_bind (Pₘ := fun x => x.1 = holder ∧ (x.2 = false → Goes t.val.length holder)) ?_ ?_
    · cases holder with
      | Carried => exact (spec_ok _).mpr ⟨rfl, fun _ i h => by cases h⟩
      | Worn s => exact (spec_ok _).mpr ⟨rfl, fun _ i h => by cases h⟩
      | In other =>
        dsimp only [lift, bind_ok]
        by_cases far : core.convert.num.FromUsizeU16.from other ≥ alloc.vec.Vec.len t
        · simp [far]
        · simp only [far, ite_false, bind_ok]
          refine (spec_ok _).mpr ⟨rfl, fun _ i h => ?_⟩
          cases h
          simp at far
          scalar_tac
    · rintro ⟨holder', none⟩ ⟨rfl, goes⟩
      work_out
      split
      · exact (spec_ok _).mpr valid
      · rename_i there
        refine spec_bind (alloc.vec.Vec.push_spec t (holder', item) (by scalar_tac)) ?_
        intro v hv
        refine (spec_ok _).mpr ⟨by dsimp only; rw [hv]; simp; omega, ?_⟩
        dsimp only
        rw [hv]
        exact Entries.append valid.2 (goes (by simpa using there)) one

theorem made_whole : MadeWhole where
  a_save := by
    obtain ⟨s, is, valid, -⟩ := Save.default
    exact ⟨s, is, valid⟩
  a_text := text_new
  a_cut_text most bytes := by
    obtain ⟨⟨it, lost⟩, is, fits, -⟩ := answer (cut_spec most bytes)
    exact ⟨it, lost, is, fits⟩
  the_skills all := by
    obtain ⟨t, is, valid, -⟩ := answer (Skills.ends all)
    exact ⟨t, is, valid⟩
  an_alias word line h h' := answer (Alias.new_spec word line h h')
  one_more_alias t a valid one := by
    obtain ⟨⟨x, t'⟩, is, h⟩ := answer (aliases_add t a valid one)
    exact ⟨x, t', is, h⟩
  one_more_item t holder item valid one := by
    obtain ⟨⟨x, t'⟩, is, h⟩ := answer (items_add t holder item valid one)
    exact ⟨x, t', is, h⟩

end savefile
