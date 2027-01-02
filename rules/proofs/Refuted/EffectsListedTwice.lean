import Claims.EffectListing
open Aeneas Aeneas.Std Result WP

namespace rules.effects

private def armor : lasting.Effect EffectId :=
  { of := 1#i16, left := 5#i16, change := { on := 0#i8, «by» := 0#i64, flags := 0#i64 },
    lasts := .Hours, bonus := 0#i32, caster := none }

private def twice : Effects EffectId :=
  { list := .from [(1#u64, armor), (0#u64, armor)] (by scalar_tac), came := 2#u64,
    by_hand := .NONE, held_down := .NONE }

/-- We just read the first of two consecutive changes from armor. -/
private def second : Listing EffectId := ⟨twice, 1#usize, 1#i16⟩

private theorem duplicate : Listing.take_loop.body second.effects second.previous second.next
    ⦃ r => ∃ j, r = .done (some 1#i16, twice.list, twice.came, twice.by_hand,
       twice.held_down, j, 1#i16) ⦄ := by
  unfold Listing.take_loop.body
  have h : second.next < alloc.vec.Vec.len second.effects.list := by
    simp [second, twice]
  simp only [h, ite_true, alloc.vec.Vec.index_slice_index]
  step as ⟨id, one, hone⟩
  have is : one = armor := by simpa [second, twice] using congrArg Prod.snd hone
  step as ⟨j, hj⟩
  have different : (one.of != 0#i16) = true := by rw [is]; decide
  simp only [different, ite_true, spec_ok]
  exact ⟨j, by rw [is]; rfl⟩

private theorem repeats (copy : core.marker.Copy EffectId) :
    second.take copy ⦃ r => r.1 = some 1#i16 ⦄ := by
  have repeated : Listing.take_loop second.effects second.next second.previous
      ⦃ r => r.1 = some 1#i16 ⦄ := by
    unfold Listing.take_loop
    rw [loop]
    apply spec_bind duplicate
    rintro _ ⟨_, rfl⟩
    simp
  unfold Listing.take
  apply spec_bind repeated
  rintro ⟨n, v, i, f, g, j, k⟩ h
  simpa using h

theorem repeating_a_line_is_noticed : ¬ OneLinePerRun EffectId := by
  intro claim
  let copy := EffectId.Insts.CoreMarkerCopy
  obtain ⟨r, checked, first⟩ := spec_exists
    (spec_and ((claim copy).2 second (by simp [second, twice])) (repeats copy))
  have contradiction := checked.2.2
  rw [first] at contradiction
  simp [second, Listing.unread, twice, runHeads, armor] at contradiction

end rules.effects
