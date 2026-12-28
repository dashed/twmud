import Claims.EffectsKept
open Aeneas Aeneas.Std Result WP

namespace rules.effects

private def spell (n : Std.I16) : lasting.Effect EffectId :=
  { of := n, left := 0#i16, change := { on := 0#i8, «by» := 0#i64, flags := 0#i64 },
    lasts := .Hours, bonus := 0#i32, caster := none }

private def record (n : Std.I16) : lasting.Kept :=
  { of := n, left := 0#i16,
    change := { on := 0#i8, «by» := signed_word 0#i64, flags := signed_word 0#i64 } }

private def two : Effects EffectId :=
  { list := .from [(1#u64, spell 2#i16), (0#u64, spell 1#i16)] (by scalar_tac), came := 2#u64,
    by_hand := .NONE, held_down := .NONE }

/-- With the defect, each record comes before all the earlier ones. -/
private theorem before (copy : core.marker.Copy EffectId) (v : alloc.vec.Vec lasting.Kept)
    (i : Std.Usize) (n : Std.I16) (there : i.val < two.list.val.length)
    (at_i : two.list.val[i.val].2 = spell n) (short : v.val.length ≤ i.val) :
    Effects.kept_loop.body copy two v i ⦃ next => ∃ w j, next = .cont (w, j) ∧
      w.val = record n :: v.val ∧ j.val = i.val + 1 ⦄ := by
  unfold Effects.kept_loop.body
  have h : i < alloc.vec.Vec.len two.list := by scalar_tac
  simp only [h, ite_true, alloc.vec.Vec.index_slice_index]
  step as ⟨id, one, hone⟩
  have is : one = spell n := (congrArg Prod.snd hone).trans at_i
  have kept : one.kept copy = ok (some (record n)) := by
    simp [is, spell, lasting.Effect.kept, lasting.Lasts.upkeep, record, signed_word, lift]
  rw [kept]
  simp only [bind_ok]
  step as ⟨w, hw⟩
  step as ⟨j, hj⟩
  exact ⟨w, j, rfl, by simpa using hw, hj⟩

private theorem reversed (copy : core.marker.Copy EffectId) :
    two.kept copy ⦃ v => v.val = [record 1#i16, record 2#i16] ⦄ := by
  unfold Effects.kept Effects.kept_loop
  rw [loop]
  apply spec_bind (before copy _ 0#usize 2#i16 (by simp [two]) (by simp [two]) (by simp))
  rintro _ ⟨v, i, rfl, hv, hi⟩
  have one : i = 1#usize := UScalar.eq_of_val_eq (by simpa using hi)
  subst i
  simp only
  rw [loop]
  apply spec_bind (before copy v 1#usize 1#i16 (by simp [two]) (by simp [two]) (by simp [hv]))
  rintro _ ⟨w, j, rfl, hw, hj⟩
  have done : ¬ j < alloc.vec.Vec.len two.list := by
    have length : two.list.val.length = 2 := by simp [two]
    scalar_tac
  simp only
  rw [loop]
  simp [Effects.kept_loop.body, done, hw, hv]

theorem reversing_the_effects_in_a_save_is_noticed : ¬ OnlyEffectsWithoutUpkeepAreWrittenInOrder EffectId := by
  intro claim
  let copy := EffectId.Insts.CoreMarkerCopy
  obtain ⟨v, saved, bad⟩ := spec_exists (spec_and (claim copy two) (reversed copy))
  rw [saved] at bad
  have wrong : 2#i16 = 1#i16 := congrArg lasting.Kept.of (List.cons.inj bad).1
  exact absurd wrong (by decide)

end rules.effects
