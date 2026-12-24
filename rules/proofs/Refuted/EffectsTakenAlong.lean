import Proofs.EffectsList
open Aeneas Aeneas.Std Result WP
open rules.table (answer)

/-! An end that takes away what the effect gave, as the server did it before. So whoever is invisible
twice is seen when one of the two is over. -/

namespace rules.effects

/-- It makes somebody invisible. -/
private def hides : lasting.Effect EffectId :=
  { of := 1#i16, left := 5#i16, change := { on := 0#i8, «by» := 0#i64, flags := 2#i64 }, lasts := .Hours,
    bonus := 0#i32, caster := none }

/-- They are invisible twice. -/
private def twice : Effects EffectId :=
  { list := .from [(1#u64, hides), (0#u64, hides)] (by scalar_tac), came := 2#u64,
    by_hand := .NONE, held_down := .NONE }

private theorem list : twice.list.val = [(1#u64, hides), (0#u64, hides)] := by simp [twice]

private theorem invisible : hides.change.gives (.affected 1) := by
  have nothing : change.On.of 0#i8 = ok .Nothing := by unfold change.On.of; rfl
  refine ⟨{ change.Flags.NONE with affected := 2#u64 }, ?_, by simp [change.Flags.has]; decide⟩
  simp [change.Change.impl.flags, nothing, hides, change.Flags.impl.affected, lift]
  rfl

/-- One of them ends, and holds down what the other one gives. -/
private theorem ended (copy : core.marker.Copy EffectId) : twice.«end» copy 0#u64 ⦃ r => r.1 = true ∧
    r.2.list.val = [(1#u64, hides)] ∧ r.2.held_down.has (.affected 1) ⦄ := by
  unfold Effects.end
  step as ⟨found, is⟩
  cases found with
  | none => simp [Effects.ids, list] at is
  | some p =>
    obtain ⟨there, at_p⟩ := is
    have : p.val = 1 := by
      have : p.val < 2 := by simpa [list] using there
      by_contra other
      have : p.val = 0 := by omega
      simp [list, this] at at_p
    have effect : twice.list.val[p.val] = (0#u64, hides) := by simp [list, this]
    step as ⟨its, one, hone⟩
    rw [effect] at hone
    obtain ⟨-, rfl⟩ := Prod.mk.inj hone
    step as ⟨gone, hgone⟩
    unfold Effects.clear
    step as ⟨hand, hhand⟩
    step as ⟨down, hdown⟩
    step as ⟨x, v, hx, hv⟩
    exact ⟨by rw [hv, list, this]; rfl, (hdown _).mpr (.inr ((hgone _).mpr invisible))⟩

theorem whoever_takes_it_along_is_noticed : ¬ WhoeverGoesTakesOnlyTheirOwn EffectId := by
  intro claim
  have copy := EffectId.Insts.CoreMarkerCopy
  let nothing : Besides := { own := .NONE, worn := .from [] (by simp) }
  have ordered : twice.Ordered := by simp [Effects.Ordered, Effects.ids, list]; simp [twice]
  have room : twice.list.length + nothing.worn.length ≤ Usize.max := by simp [list, nothing]; scalar_tac
  obtain ⟨⟨_, after⟩, ends, rfl, left, down⟩ := answer (ended copy)
  dsimp only at left down
  obtain ⟨seen, sees, is⟩ := answer (the_flag_has_a_cause copy twice nothing room)
  obtain ⟨seen', sees', is'⟩ := answer (the_flag_has_a_cause copy after nothing (by simp [left, nothing]; scalar_tac))
  have before : seen.has (.affected 1) := (is _).mpr
    ⟨.inr ⟨hides.change, by simp [Effects.all, list], invisible⟩, change.Flags.has_none _⟩
  have gone : ¬ seen'.has (.affected 1) := fun h => ((is' _).mp h).2 down
  -- The other one still gives it, but the claim says that nothing does.
  have nothing_else := (claim copy twice after nothing 0#u64 seen seen' ordered room ends sees sees' (.affected 1)).2 before gone
  exact nothing_else.2.2 ⟨hides.change, by simp [Effects.all, left], invisible⟩

end rules.effects
