import Proofs.EffectsList
open Aeneas Aeneas.Std Result WP
open rules.table (answer remove_spec)

/-! Steps that go through all effects, and time. -/

namespace rules.effects

variable {W : Type} (copy : core.marker.Copy W)

/-! ## A loop that takes some of them out -/

/-- One is taken out at a place: what is still to be looked at begins there. -/
theorem one_goes {T : Type} (q : T → Bool) (l : List T) (i : Nat) (there : i < l.length)
    (goes : q l[i] = false) :
    (l.eraseIdx i).take i ++ ((l.eraseIdx i).drop i).filter q = l.take i ++ (l.drop i).filter q := by
  have first : (l.eraseIdx i).take i = l.take i := by
    rw [List.eraseIdx_eq_take_drop_succ, List.take_append_of_le_length (by simp; omega)]
    simp
  have rest : (l.eraseIdx i).drop i = l.drop (i + 1) := by
    rw [List.eraseIdx_eq_take_drop_succ, List.drop_append_of_le_length (by simp; omega)]
    simp
  rw [first, rest, List.drop_eq_getElem_cons there, List.filter_cons, goes]
  simp

/-- One stays. -/
theorem one_stays {T : Type} (q : T → Bool) (l : List T) (i : Nat) (there : i < l.length)
    (stays : q l[i] = true) :
    l.take (i + 1) ++ (l.drop (i + 1)).filter q = l.take i ++ (l.drop i).filter q := by
  rw [List.drop_eq_getElem_cons there, List.filter_cons, stays, List.take_succ_eq_append_getElem there,
    List.append_assoc]
  rfl

theorem Effects.end_all_of_spec (e : Effects W) (o : e.Ordered) (of : I16) :
    e.end_all_of copy of ⦃ e' => e'.Ordered ∧
      e'.list.val = e.list.val.filter (fun one => one.2.of ≠ of) ⦄ := by
  unfold Effects.end_all_of
  have all : Effects.end_all_of_loop e of 0#usize ⦃ r => r.2.1 = e.came ∧
      r.1.val = e.list.val.filter (fun one => one.2.of ≠ of) ⦄ := by
    unfold Effects.end_all_of_loop
    apply loop.spec_decr_nat (measure := fun (now, i) => now.list.val.length - i.val)
      (inv := fun (now, i) => i.val ≤ now.list.val.length ∧ now.came = e.came ∧
        now.list.val.take i.val ++ (now.list.val.drop i.val).filter (fun one => one.2.of ≠ of) =
          e.list.val.filter (fun one => one.2.of ≠ of))
    · rintro ⟨now, i⟩ ⟨low, came, is⟩
      unfold Effects.end_all_of_loop.body
      by_cases h : i < alloc.vec.Vec.len now.list
      · simp only [h, ite_true, alloc.vec.Vec.index_slice_index]
        have there : i.val < now.list.val.length := by scalar_tac
        step as ⟨its, one, hone⟩
        by_cases goes : one.of = of
        · simp only [goes, ite_true]
          step as ⟨gone, v, hgone, hv⟩
          have shorter : v.val.length = now.list.val.length - 1 := by
            rw [hv, List.length_eraseIdx_of_lt there]
          refine ⟨by omega, came, ?_, by omega⟩
          rw [hv, one_goes _ _ _ there (by simp [← hone, goes])]
          exact is
        · simp only [goes, ite_false]
          step as ⟨next, hnext⟩
          refine ⟨by scalar_tac, came, ?_, by scalar_tac⟩
          rw [hnext, one_stays _ _ _ there (by simp [← hone, goes])]
          exact is
      · simp only [h, ite_false, spec_ok]
        refine ⟨came, ?_⟩
        have : i.val = now.list.val.length := by scalar_tac
        rw [← is, this]
        simp
    · simp
  apply spec_bind all
  rintro ⟨v, came, hand, down⟩ ⟨h1, h2⟩
  refine (spec_ok _).mpr ⟨?_, h2⟩
  refine o.fewer h1 ?_
  dsimp only at h2 ⊢
  rw [h2]
  exact List.filter_sublist

/-! ## Flags that have a name -/

theorem charm_is : ∃ f, rules.flags.AffectFlags.CHARM = ok f := by
  unfold rules.flags.AffectFlags.CHARM
  obtain ⟨i, h, -⟩ := answer (U64.ShiftLeft_IScalar_spec 1#u64 22#i32 (by simp) (by simp))
  exact ⟨i, by simp [h]⟩

theorem group_is : ∃ f, rules.flags.AffectFlags.GROUP = ok f := by
  unfold rules.flags.AffectFlags.GROUP
  obtain ⟨i, h, -⟩ := answer (U64.ShiftLeft_IScalar_spec 1#u64 8#i32 (by simp) (by simp))
  exact ⟨i, by simp [h]⟩

theorem paralysis_is : ∃ f, rules.flags.AffectFlags.PARALYSIS = ok f := by
  unfold rules.flags.AffectFlags.PARALYSIS
  obtain ⟨i, h, -⟩ := answer (U64.ShiftLeft_IScalar_spec 1#u64 14#i32 (by simp) (by simp))
  exact ⟨i, by simp [h]⟩

/-- Whether something charms depends on what it changes, and on nothing else. -/
theorem lasting.Effect.charms_is (effect : lasting.Effect W) : ∃ b, ∀ other : lasting.Effect W,
    other.change = effect.change → other.charms copy = ok b := by
  obtain ⟨c, h⟩ := charm_is
  have : effect.charms copy ⦃ _ => True ⦄ := by
    simp [lasting.Effect.charms, h, rules.flags.AffectFlags.has, lift]
  obtain ⟨b, h, -⟩ := answer this
  refine ⟨b, fun other same => ?_⟩
  rw [← h]
  unfold lasting.Effect.charms
  rw [same]

/-! ## Time -/

theorem lasting.Effect.after_an_hour_is (effect : lasting.Effect W) (caster : Option lasting.Caster) :
    ∃ r, effect.after_an_hour copy caster = ok r := by
  have : effect.after_an_hour copy caster ⦃ _ => True ⦄ := by
    unfold lasting.Effect.after_an_hour lasting.Caster.can_pay
    cases effect.lasts <;> cases caster <;>
      simp [lasting.Lasts.upkeep, lift] <;> (repeat' split) <;> simp
    split <;> simp
  obtain ⟨r, h, -⟩ := answer this
  exact ⟨r, h⟩

theorem lasting.Effect.asks_is (effect : lasting.Effect W) (caster : Option lasting.Caster) :
    ∃ r, effect.asks copy caster = ok r := by
  obtain ⟨⟨left, paid⟩, h⟩ := effect.after_an_hour_is copy caster
  obtain ⟨charms, c⟩ := effect.charms_is copy
  have : effect.asks copy caster ⦃ _ => True ⦄ := by
    unfold lasting.Effect.asks
    rw [h, c effect rfl]
    cases effect.lasts <;> cases charms <;> cases caster <;>
      simp only [bind_ok, core.option.Option.is_some, Bool.false_eq_true, ite_false, ite_true] <;>
      (repeat' split) <;> simp <;> (repeat' split) <;> simp
  obtain ⟨r, h, -⟩ := answer this
  exact ⟨r, h⟩

/-- Whatever an hour or a round brings, there is an answer. -/
theorem lasting.Effect.passes_is (effect : lasting.Effect W) (caster : Option lasting.Caster) (saves : Bool) :
    ∃ r, effect.passes copy caster saves = ok r := by
  obtain ⟨⟨left, paid⟩, h⟩ := effect.after_an_hour_is copy caster
  obtain ⟨asks, a⟩ := effect.asks_is copy caster
  obtain ⟨charms, c⟩ := effect.charms_is copy
  have : effect.passes copy caster saves ⦃ _ => True ⦄ := by
    unfold lasting.Effect.passes
    rw [h, a]
    cases hl : effect.lasts with
    | Rounds =>
      by_cases m : effect.left ≤ 0#i16
      · have m' : effect.left.val ≤ 0 := by scalar_tac
        cases saves <;> cases caster <;> simp [m', core.option.Option.is_none]
      · have m' : ¬ effect.left.val ≤ 0 := by scalar_tac
        obtain ⟨less, hless, -⟩ := answer (I16.sub_spec (x := effect.left) (y := 1#i16) (by scalar_tac) (by scalar_tac))
        cases saves <;> cases caster <;> cases asks <;>
          simp [m', hless, lift, core.option.Option.is_none, core.option.Option.is_some]
    | _ =>
      by_cases l : left.val ≤ 0 <;> cases saves <;> cases charms <;> cases caster <;> cases asks <;>
        simp [l, c, lift, core.option.Option.is_none, core.option.Option.is_some]
  obtain ⟨r, h, -⟩ := answer this
  exact ⟨r, h⟩

/-- One that is there is found at its place. -/
theorem Effects.found {e : Effects W} (o : e.Ordered) {id : EffectId} {effect : lasting.Effect W}
    (has : (id, effect) ∈ e.list.val) :
    ∃ p, e.place copy id = ok (some p) ∧ ∃ there : p.val < e.list.val.length, e.list.val[p.val] = (id, effect) := by
  obtain ⟨found, h, is⟩ := answer (Effects.place_spec copy e id)
  cases found with
  | none => exact absurd (List.mem_map_of_mem (f := fun one => one.1.val) has) is
  | some p =>
    obtain ⟨there, at_p⟩ := is
    exact ⟨p, h, there, (Effects.at_place o there has (by rw [at_p])).symm⟩

end rules.effects
