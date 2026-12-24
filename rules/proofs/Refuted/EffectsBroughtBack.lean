import Proofs.EffectsList
open Aeneas Aeneas.Std Result WP
open rules.table (answer)

/-! An end that forgets what was taken away. So whoever was invisible, and has been seen since an attack,
vanishes again when something else is over. -/

namespace rules.effects

private def lasts (flags : I64) : lasting.Effect EffectId :=
  { of := 1#i16, left := 5#i16, change := { on := 0#i8, «by» := 0#i64, flags }, lasts := .Hours,
    bonus := 0#i32, caster := none }

/-- One effect makes them invisible, an attack took that away, and another effect gives nothing. -/
private def seen_again : Effects EffectId :=
  { list := .from [(1#u64, lasts 0#i64), (0#u64, lasts 2#i64)] (by scalar_tac), came := 2#u64,
    by_hand := .NONE, held_down := { change.Flags.NONE with affected := 2#u64 } }

private theorem list : seen_again.list.val = [(1#u64, lasts 0#i64), (0#u64, lasts 2#i64)] := by simp [seen_again]

private theorem invisible : (lasts 2#i64).change.gives (.affected 1) := by
  have nothing : change.On.of 0#i8 = ok .Nothing := by unfold change.On.of; rfl
  refine ⟨{ change.Flags.NONE with affected := 2#u64 }, ?_, by simp [change.Flags.has]; decide⟩
  simp [change.Change.impl.flags, nothing, lasts, change.Flags.impl.affected, lift]
  rfl

/-- The other effect ends, and nothing is held down any more. -/
private theorem ended (copy : core.marker.Copy EffectId) : seen_again.«end» copy 1#u64 ⦃ r => r.1 = true ∧
    r.2.list.val = [(0#u64, lasts 2#i64)] ∧ r.2.held_down = .NONE ⦄ := by
  unfold Effects.end
  step as ⟨found, is⟩
  cases found with
  | none => simp [Effects.ids, list] at is
  | some p =>
    obtain ⟨there, at_p⟩ := is
    have : p.val = 0 := by
      have : p.val < 2 := by simpa [list] using there
      by_contra other
      have : p.val = 1 := by omega
      simp [list, this] at at_p
    step as ⟨x, v, hx, hv⟩
    rw [hv, list, this]; rfl

theorem whoever_brings_it_back_is_noticed : ¬ WhoeverGoesTakesOnlyTheirOwn EffectId := by
  intro claim
  have copy := EffectId.Insts.CoreMarkerCopy
  let nothing : Besides := { own := .NONE, worn := .from [] (by simp) }
  have ordered : seen_again.Ordered := by simp [Effects.Ordered, Effects.ids, list]; simp [seen_again]
  have room : seen_again.list.length + nothing.worn.length ≤ Usize.max := by simp [list, nothing]; scalar_tac
  obtain ⟨⟨_, after⟩, ends, rfl, left, down⟩ := answer (ended copy)
  dsimp only at left down
  obtain ⟨seen, sees, is⟩ := answer (the_flag_has_a_cause copy seen_again nothing room)
  obtain ⟨seen', sees', is'⟩ := answer (the_flag_has_a_cause copy after nothing (by simp [left, nothing]; scalar_tac))
  have before : ¬ seen.has (.affected 1) := fun h => ((is _).mp h).2 (by
    simp [seen_again, change.Flags.has]; decide)
  have now : seen'.has (.affected 1) := (is' _).mpr
    ⟨.inr ⟨(lasts 2#i64).change, by simp [Effects.all, left], invisible⟩, by rw [down]; exact change.Flags.has_none _⟩
  -- The claim says that whatever is seen now was seen before.
  exact before ((claim copy seen_again after nothing 1#u64 seen seen' ordered room ends sees sees' (.affected 1)).1 now)

end rules.effects
