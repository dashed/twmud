import Proofs.EffectsSteps
open Aeneas Aeneas.Std Result WP
open rules.table (answer remove_spec)

/-! The claims about effects that need all the rest. For the numbers see `EffectsNumbers`. -/

namespace rules.effects

variable {W : Type} (copy : core.marker.Copy W)

/-! ## What ends -/

theorem end_takes_one : EndTakesOne W := by
  intro copy e o id
  unfold Effects.end
  step as ⟨found, is⟩
  cases found with
  | none =>
    simp only [spec_ok]
    refine ⟨by simpa using is, o, ?_, rfl, rfl, rfl⟩
    symm
    rw [List.filter_eq_self]
    intro one h
    have : one.1.val ∈ e.ids := List.mem_map_of_mem h
    simp only [ne_eq, decide_not, Bool.not_eq_eq_eq_not, Bool.not_true, decide_eq_false_iff_not]
    intro same
    exact is (same ▸ this)
  | some p =>
    obtain ⟨there, at_p⟩ := is
    simp only
    step as ⟨gone, v, hgone, hv⟩
    have fewer : v.val = e.list.val.filter (fun one => one.1.val ≠ id.val) := by
      rw [hv, erase_is_filter _ _ there o.1, at_p]
    have was : id.val ∈ e.ids := by
      rw [← at_p]; exact List.mem_map_of_mem (f := fun one => one.1.val) (List.getElem_mem there)
    refine ⟨by simpa using was, ?_, fewer⟩
    exact o.fewer rfl (by rw [hv]; exact List.eraseIdx_sublist ..)

theorem what_has_ended_does_nothing : WhatHasEndedDoesNothing W := by
  intro copy e id gone
  have nowhere : e.place copy id = ok none := by
    obtain ⟨found, h, is⟩ := answer (Effects.place_spec copy e id)
    cases found with
    | none => exact h
    | some p =>
      obtain ⟨there, at_p⟩ := is
      exact absurd (List.mem_map.mpr ⟨_, List.getElem_mem there, by rw [at_p]⟩) gone
  refine ⟨by simp [Effects.end, nowhere], fun caster saves => by simp [Effects.passes, nowhere]⟩

/-! ## Time -/

/-- What the claim says, and that no number is given. -/
theorem Effects.passes_spec (e : Effects W) (o : e.Ordered) (id : EffectId) (effect : lasting.Effect W)
    (has : (id, effect) ∈ e.list.val) (caster : Option lasting.Caster) (saves : Bool) :
    e.passes copy id caster saves ⦃ r => r.2.came = e.came ∧
      ∃ passed now, effect.passes copy caster saves = ok (passed, now) ∧
        (∃ o, r.1 = some o ∧ o.effect = now ∧ o.paid = passed.paid ∧ o.ends = passed.ends) ∧
        r.2.by_hand = e.by_hand ∧ r.2.held_down = e.held_down ∧
        r.2.list.val = if passed.ends then e.list.val.filter (fun one => one.1.val ≠ id.val)
          else e.list.val.map (fun one => if one.1.val = id.val then (id, now) else one) ⦄ := by
  obtain ⟨p, place, there, at_p⟩ := Effects.found copy o has
  obtain ⟨⟨passed, now⟩, passes⟩ := effect.passes_is copy caster saves
  unfold Effects.passes
  rw [place]
  simp only [bind_ok, alloc.vec.Vec.index_slice_index, alloc.vec.Vec.index_mut_slice_index]
  step as ⟨its, one, hone⟩
  rw [at_p] at hone
  obtain ⟨rfl, rfl⟩ := Prod.mk.inj hone
  rw [passes]
  simp only [bind_ok]
  step as ⟨next, hnext⟩
  have last : ∃ last, (if next = alloc.vec.Vec.len e.list then ok (now, true)
      else do
        let (_, e) ← alloc.vec.Vec.index_usize e.list next
        ok (now, e.of != now.of)) = ok (now, last) := by
    by_cases h : next = alloc.vec.Vec.len e.list
    · exact ⟨true, by simp [h]⟩
    · obtain ⟨⟨_, other⟩, h', -⟩ := answer (alloc.vec.Vec.index_usize_spec e.list next (by scalar_tac))
      exact ⟨other.of != now.of, by simp [h, h']⟩
  obtain ⟨last, h⟩ := last
  rw [h]
  simp only [bind_ok]
  cases ends : passed.ends with
  | true =>
    simp only [ite_true]
    step as ⟨gone, v, hgone, hv⟩
    refine ⟨passed, now, rfl, rfl, ⟨_, rfl, rfl, rfl, ends.symm⟩, ?_⟩
    rw [hv, erase_is_filter _ _ there o.1, at_p, ends]
    rfl
  | false =>
    simp only [Bool.false_eq_true, ite_false]
    step as ⟨old, was, back, hold, hback⟩
    refine ⟨passed, now, rfl, rfl, ⟨_, rfl, rfl, rfl, ends.symm⟩, ?_⟩
    have := set_is_map e.list.val p.val there now o.1
    rw [at_p] at this hold
    obtain ⟨rfl, -⟩ := Prod.mk.inj hold
    rw [hback, alloc.vec.Vec.set_val_eq, ends, this]
    rfl

theorem an_hour_changes_one : AnHourChangesOne W := by
  intro copy e id effect caster saves o has
  exact spec_mono (Effects.passes_spec copy e o id effect has caster saves) fun ⟨_, _⟩ h => h.2

/-! ## A save -/

theorem usize_fits : Usize.max ≤ U64.max := by
  rcases System.Platform.numBits_eq with h | h <;>
    simp [Usize.max, Usize.numBits, U64.max, U64.numBits, h]

theorem each_effect_counts_once : EachEffectCountsOnce W := by
  intro copy kept
  unfold Effects.of_save Effects.new Effects.of_save_loop
  simp only [bind_ok]
  apply loop.spec_decr_nat (measure := fun (_, i) => kept.val.length - i.val)
    (inv := fun (back, i) => i.val ≤ kept.val.length ∧ back.Ordered ∧
      back.came.val ≤ i.val ∧ back.list.val.length ≤ i.val ∧
      back.list.val.map (fun one => (one.2.of, one.2.left, one.2.change)) =
        (((kept.val.take i.val).filter (fun k => k.left.val ≠ 0)).map
          (fun k => (k.of, k.left, k.change))).reverse ∧
      ∀ flag, ¬ back.by_hand.has flag ∧ ¬ back.held_down.has flag)
  · rintro ⟨back, i⟩ ⟨low, o, came, short, is, free⟩
    unfold Effects.of_save_loop.body
    by_cases h : i < Slice.len kept
    · simp only [h, ite_true]
      have there : i.val < kept.val.length := by scalar_tac
      have next := List.take_succ_eq_append_getElem there
      step as ⟨k, hk⟩
      by_cases lasts : k.left = 0#i16
      · simp only [lasts, bne_self_eq_false, Bool.false_eq_true, ite_false]
        step as ⟨i', hi⟩
        refine ⟨by scalar_tac, o, by scalar_tac, by scalar_tac, ?_, free, by scalar_tac⟩
        rw [is, hi, next]
        simp [← hk, lasts]
      · have lasts' : (k.left != 0#i16) = true := by simpa using lasts
        have nonzero : k.left.val ≠ 0 := fun h => lasts (IScalar.eq_of_val_eq (by simpa using h))
        simp only [lasts', ite_true]
        have := usize_fits
        step as ⟨begun, hid, o', came', is', hand', held'⟩
        · exact ⟨by scalar_tac, by scalar_tac⟩
        obtain ⟨id, back'⟩ := begun
        simp
        dsimp only at hid o' came' is' hand' held'
        step as ⟨i', hi⟩
        refine ⟨by scalar_tac, o', by scalar_tac, ?_, ?_, ?_, by scalar_tac⟩
        · rw [is']; simp; omega
        · rw [is', hi, next]
          simp [← hk, nonzero, is]
        · intro flag
          rw [hand', held' flag]
          exact ⟨(free flag).1, fun h => (free flag).2 h.1⟩
    · simp only [h, ite_false, spec_ok]
      have whole : kept.val.take i.val = kept.val := List.take_of_length_le (by scalar_tac)
      rw [whole] at is
      exact ⟨o, is, free⟩
  · refine ⟨by simp, ?_, by simp, by simp, by simp, fun flag => ⟨?_, ?_⟩⟩
    · simp [Effects.Ordered, Effects.ids]
    · exact change.Flags.has_none flag
    · exact change.Flags.has_none flag

/-! ## What is left when one goes -/

theorem whoever_goes_takes_only_their_own : WhoeverGoesTakesOnlyTheirOwn W := by
  intro copy e e' besides id seen seen' o room ends sees sees' flag
  have went := end_takes_one copy e o id
  rw [ends, spec_ok] at went
  obtain ⟨-, -, list, -, hand, down⟩ := went
  have fewer : e'.list.val.length ≤ e.list.val.length := by rw [list]; exact List.length_filter_le ..
  have before := the_flag_has_a_cause copy e besides room
  have after := the_flag_has_a_cause copy e' besides (by simp only [alloc.vec.Vec.length] at room ⊢; omega)
  rw [sees, spec_ok] at before
  rw [sees', spec_ok] at after
  have same : e'.givenBesides besides flag ↔ e.givenBesides besides flag := by
    simp only [Effects.givenBesides, hand]
  have others : ∀ c, c ∈ e'.all ↔ ∃ one ∈ e.list.val, one.1.val ≠ id.val ∧ one.2.change = c := by
    intro c
    simp [Effects.all, list, and_assoc]
  rw [before flag, after flag, same, down]
  constructor
  · rintro ⟨h | ⟨c, h, g⟩, free⟩
    · exact ⟨.inl h, free⟩
    · obtain ⟨one, hone, -, rfl⟩ := (others c).mp h
      exact ⟨.inr ⟨_, List.mem_map_of_mem hone, g⟩, free⟩
  · rintro ⟨given, free⟩ gone
    have besides_not : ¬ e.givenBesides besides flag := fun h => gone ⟨.inl h, free⟩
    have others_not : ¬ ∃ c ∈ e'.all, c.gives flag := fun h => gone ⟨.inr h, free⟩
    refine ⟨?_, besides_not, others_not⟩
    rcases given with h | ⟨c, h, g⟩
    · exact absurd h besides_not
    · obtain ⟨one, hone, rfl⟩ := List.mem_map.mp h
      refine ⟨one, hone, ?_, g⟩
      by_contra other
      have other : one.1.val ≠ id.val := fun h => other (UScalar.eq_of_val_eq h)
      exact others_not ⟨_, (others _).mpr ⟨one, hone, other, rfl⟩, g⟩

theorem ending_leaves_nothing : EndingLeavesNothing W := by
  intro copy e e' worn id own left rest o room ends hleft hrest
  have went := end_takes_one copy e o id
  rw [ends, spec_ok] at went
  obtain ⟨-, -, list, -, -, -⟩ := went
  have fewer : e'.list.val.length ≤ e.list.val.length := by rw [list]; exact List.length_filter_le ..
  obtain ⟨v, changes, hv⟩ := hleft
  have all := Effects.changes_spec copy e' worn (by simp only [alloc.vec.Vec.length] at room ⊢; omega)
  rw [changes, spec_ok] at all
  have : left = rest := by
    apply Slice.ext
    rw [← hv, all, hrest, Effects.all, list]
  rw [this]

theorem begin_and_end_leave_nothing : BeginAndEndLeaveNothing W := by
  intro copy e e' e'' worn effect id o room begins ends
  have came := Effects.begin_spec copy e o room effect
  rw [begins, spec_ok] at came
  obtain ⟨hid, o', -, list, -, -⟩ := came
  dsimp only at hid o' list
  have went := end_takes_one copy e' o' id
  rw [ends, spec_ok] at went
  obtain ⟨-, -, list', -, -, -⟩ := went
  have same : e''.list = e.list := by
    apply alloc.vec.Vec.ext
    rw [list', list, List.filter_cons]
    simp only [ne_eq, not_true_eq_false, decide_false, Bool.false_eq_true, ite_false]
    rw [List.filter_eq_self]
    intro one hone
    have := o.2 one.1.val (List.mem_map_of_mem hone)
    simp [hid]; omega
  refine ⟨same, ?_⟩
  simp only [Effects.changes, Effects.changes_loop, Effects.changes_loop.body, same]

end rules.effects
