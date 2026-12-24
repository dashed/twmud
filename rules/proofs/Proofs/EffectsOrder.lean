import Proofs.Effects
open Aeneas Aeneas.Std Result WP
open rules.table (answer remove_spec)

/-! Every step keeps the order of the effects. -/

namespace rules.effects

variable {W : Type} (copy : core.marker.Copy W)

theorem new_is_ordered : Effects.new copy ⦃ e => e.Ordered ⦄ := by
  unfold Effects.new
  simp [Effects.Ordered, Effects.ids]

theorem passes_keeps (e : Effects W) (o : e.Ordered) (id : EffectId) (caster : Option lasting.Caster)
    (saves : Bool) : e.passes copy id caster saves ⦃ r => r.2.Ordered ⦄ := by
  by_cases has : id.val ∈ e.ids
  · obtain ⟨⟨its, effect⟩, hone, is⟩ := List.mem_map.mp has
    obtain rfl : its = id := UScalar.eq_of_val_eq is
    apply spec_mono (Effects.passes_spec copy e o its effect hone caster saves)
    rintro ⟨over, e'⟩ ⟨came, passed, now, -, -, -, -, list⟩
    dsimp only at came list ⊢
    cases ends : passed.ends
    · refine o.same came ?_
      rw [ends] at list
      rw [Effects.ids, list]
      simp only [Bool.false_eq_true, ite_false, List.map_map]
      apply List.map_congr_left
      intro one _
      by_cases h : one.1.val = its.val <;> simp [h]
    · refine o.fewer came ?_
      rw [ends] at list
      rw [list]
      exact List.filter_sublist
  · rw [(what_has_ended_does_nothing copy e id has).2 caster saves, spec_ok]
    exact o

/-- Two are made one, whatever they are. -/
theorem joined_is (effect other : lasting.Effect W) (joining : lasting.Joining) :
    ∃ r, effect.joined copy other joining = ok r := by
  have : effect.joined copy other joining ⦃ _ => True ⦄ := by
    unfold lasting.Effect.joined
    simp only [lift, bind_ok]
    generalize core.num.I64.wrapping_add effect.change.by other.change.by = both
    step as ⟨left, hleft⟩
    generalize IScalar.cast IScalarTy.I16 left = i2
    have half : ∃ i3, (if joining.half_the_time = true then i2 / 2#i16 else ok i2) = ok i3 := by
      by_cases h : joining.half_the_time = true
      · obtain ⟨i3, hi3, -⟩ := answer (I16.div_spec (x := i2) (y := 2#i16) (by simp) (by simp))
        exact ⟨i3, by simp [h, hi3]⟩
      · exact ⟨i2, by simp [h]⟩
    obtain ⟨i3, h⟩ := half
    rw [h]
    simp only [bind_ok]
    by_cases h : joining.half_the_strength = true
    · obtain ⟨less, hless, -⟩ := answer (I64.div_spec (x := both) (y := 2#i64) (by simp) (by simp))
      simp [h, hless]
    · simp [h]
  obtain ⟨r, h, -⟩ := answer this
  exact ⟨r, h⟩

theorem is_like_is (effect other : lasting.Effect W) : ∃ b, effect.is_like copy other = ok b := by
  unfold lasting.Effect.is_like
  by_cases h : effect.of = other.of
  · exact ⟨_, by simp only [h, ite_true]; rfl⟩
  · exact ⟨false, by simp [h]⟩

theorem join_keeps (e : Effects W) (o : e.Ordered) (room : e.HasRoom) (effect : lasting.Effect W)
    (joining : lasting.Joining) : e.join copy effect joining ⦃ r => r.2.Ordered ⦄ := by
  unfold Effects.join
  have search : Effects.join_loop copy e effect 0#usize ⦃ r => r.1 = e.list ∧ r.2.1 = e.came ∧
      r.2.2.1 = e.by_hand ∧ r.2.2.2.1 = e.held_down ⦄ := by
    unfold Effects.join_loop
    apply loop.spec_decr_nat (measure := fun p => e.list.val.length - p.val) (inv := fun _ => True)
    · intro p _
      unfold Effects.join_loop.body
      by_cases h : p < alloc.vec.Vec.len e.list
      · simp only [h, ite_true, alloc.vec.Vec.index_slice_index]
        have there : p.val < e.list.val.length := by scalar_tac
        step as ⟨its, one, hone⟩
        obtain ⟨b, like⟩ := is_like_is copy one effect
        rw [like]
        cases b
        · simp only [bind_ok, Bool.false_eq_true, ite_false]
          step as ⟨next, hnext⟩
          scalar_tac
        · simp
      · simp [h]
    · trivial
  apply spec_bind search
  rintro ⟨v, came, hand, down, p⟩ ⟨rfl, rfl, rfl, rfl⟩
  change spec (if p < alloc.vec.Vec.len e.list then (do
      let ((_, other), v1) ← alloc.vec.Vec.remove alloc.alloc.Global e.list p
      let both ← effect.joined copy other joining
      Effects.begin copy { e with list := v1 } both)
    else Effects.begin copy e effect) _
  by_cases h : p < alloc.vec.Vec.len e.list
  · simp only [h, ite_true]
    have there : p.val < e.list.val.length := by scalar_tac
    apply spec_bind (remove_spec alloc.alloc.Global e.list p there)
    rintro ⟨⟨its, other⟩, v⟩ ⟨-, hv⟩
    obtain ⟨both, joined⟩ := joined_is copy effect other joining
    change spec (do
      let both ← effect.joined copy other joining
      Effects.begin copy { e with list := v } both) _
    simp only [joined, bind_ok]
    have fewer : v.val.length ≤ e.list.val.length := by rw [hv]; exact List.length_eraseIdx_le ..
    have o' : ({ e with list := v } : Effects W).Ordered :=
      o.fewer rfl (by dsimp only; rw [hv]; exact List.eraseIdx_sublist ..)
    have room' : ({ e with list := v } : Effects W).HasRoom := by
      obtain ⟨few, young⟩ := room
      exact ⟨by simp only [alloc.vec.Vec.length] at few ⊢; omega, young⟩
    exact spec_mono (Effects.begin_spec copy _ o' room' both) fun r h => h.2.1
  · simp only [h, ite_false]
    exact spec_mono (Effects.begin_spec copy e o room effect) fun r h => h.2.1

/-- Whatever a hand takes away, the list is the same. -/
theorem clear_keeps (e : Effects W) (o : e.Ordered) (f : change.Flags) :
    e.clear copy f ⦃ e' => e'.Ordered ⦄ :=
  spec_mono (what_is_taken_is_held_down copy e f) fun _ h => o.same h.2.1 (by rw [Effects.ids, h.1]; rfl)

theorem free_keeps (e : Effects W) (o : e.Ordered) : e.free copy ⦃ e' => e'.Ordered ⦄ := by
  unfold Effects.free
  have all : Effects.free_loop copy e 0#usize ⦃ r => r.2.1 = e.came ∧ r.1.val.Sublist e.list.val ⦄ := by
    unfold Effects.free_loop
    apply loop.spec_decr_nat (measure := fun (now, i) => now.list.val.length - i.val)
      (inv := fun (now, _) => now.came = e.came ∧ now.list.val.Sublist e.list.val)
    · rintro ⟨now, i⟩ ⟨came, some⟩
      unfold Effects.free_loop.body
      by_cases h : i < alloc.vec.Vec.len now.list
      · simp only [h, ite_true, alloc.vec.Vec.index_slice_index]
        have there : i.val < now.list.val.length := by scalar_tac
        step as ⟨its, one, hone⟩
        obtain ⟨b, charms⟩ := one.charms_is copy
        rw [charms one rfl]
        cases b
        · simp only [bind_ok, Bool.false_eq_true, ite_false]
          step as ⟨next, hnext⟩
          exact ⟨came, some, by scalar_tac⟩
        · simp only [bind_ok, ite_true]
          step as ⟨gone, v, hgone, hv⟩
          have shorter : v.val.length = now.list.val.length - 1 := by
            rw [hv, List.length_eraseIdx_of_lt there]
          exact ⟨came, by rw [hv]; exact (List.eraseIdx_sublist ..).trans some, by omega⟩
      · simp only [h, ite_false, spec_ok]
        exact ⟨came, some⟩
    · simp
  apply spec_bind all
  rintro ⟨v, came, hand, down⟩ ⟨h1, h2⟩
  obtain ⟨charm, h⟩ := charm_is
  obtain ⟨group, h'⟩ := group_is
  simp only [h, bind_ok, change.Flags.impl.affected]
  have o' : ({ list := v, came, by_hand := hand, held_down := down } : Effects W).Ordered := o.fewer h1 h2
  apply spec_bind (clear_keeps copy _ o' _)
  intro e' o''
  unfold Effects.leave_group
  simp only [h', bind_ok, change.Flags.impl.affected]
  exact clear_keeps copy _ o'' _

theorem slap_keeps (e : Effects W) (o : e.Ordered) :
    e.slap copy ⦃ e' => e'.Ordered ∧ e'.ids = e.ids ⦄ := by
  unfold Effects.slap
  obtain ⟨paralysis, hp⟩ := paralysis_is
  have all : Effects.slap_loop e 0#usize ⦃ r => r.2.1 = e.came ∧
      r.1.val.map (fun one => one.1.val) = e.ids ⦄ := by
    unfold Effects.slap_loop
    apply loop.spec_decr_nat (measure := fun (now, i) => now.list.val.length - i.val)
      (inv := fun (now, _) => now.came = e.came ∧ now.ids = e.ids)
    · rintro ⟨now, i⟩ ⟨came, ids⟩
      unfold Effects.slap_loop.body
      by_cases h : i < alloc.vec.Vec.len now.list
      · simp only [h, ite_true, alloc.vec.Vec.index_mut_slice_index]
        have there : i.val < now.list.val.length := by scalar_tac
        step as ⟨its, one, back, hone, hback⟩
        simp only [lift, bind_ok, hp, rules.flags.AffectFlags.has]
        have less : ∃ left, (if (IScalar.hcast UScalarTy.U64 one.change.flags &&& paralysis != 0#u64) = true
            then ok (core.num.I16.wrapping_sub one.left 1#i16) else ok one.left) = ok left := by
          split <;> exact ⟨_, rfl⟩
        obtain ⟨left, hleft⟩ := less
        rw [hleft]
        simp only [bind_ok]
        step as ⟨next, hnext⟩
        refine ⟨came, ?_, ?_⟩
        · rw [← ids, hback]
          simp only [Effects.ids, alloc.vec.Vec.set_val_eq, List.map_set]
          apply List.ext_getElem (by simp)
          intro j hj hj'
          rw [List.getElem_set]
          split
          · rename_i same; subst same; simp [← hone]
          · rfl
        · rw [hback]; simp only [alloc.vec.Vec.set_val_eq, List.length_set]; scalar_tac
      · simp only [h, ite_false, spec_ok]
        exact ⟨came, ids⟩
    · simp
  apply spec_bind all
  rintro ⟨v, came, hand, down⟩ ⟨h1, h2⟩
  exact (spec_ok _).mpr ⟨o.same h1 h2, h2⟩

theorem saved_keeps (e : Effects W) (worn : Slice change.Change)
    (room : e.list.length + worn.length ≤ Usize.max) :
    e.saved copy worn ⦃ e' => e'.list = e.list ∧ e'.came = e.came ∧ e'.by_hand = e.by_hand ⦄ := by
  unfold Effects.saved Effects.put_on
  step as ⟨v, hv⟩
  step as ⟨given, hgiven⟩
  step as ⟨down, hdown⟩

theorem every_step_keeps_the_order : EveryStepKeepsTheOrder W := by
  intro copy
  refine ⟨new_is_ordered copy, fun e o => ⟨?_, ?_, ?_, ?_, free_keeps copy e o, slap_keeps copy e o, ?_⟩⟩
  · intro id caster saves
    exact spec_mono (passes_keeps copy e o id caster saves) fun ⟨_, _⟩ h => h
  · intro effect joining room
    exact spec_mono (join_keeps copy e o room effect joining) fun ⟨_, _⟩ h => h
  · exact Effects.end_all_of_spec copy e o
  · simp [Effects.end_all, Effects.Ordered, Effects.ids]
  · exact saved_keeps copy e

end rules.effects
