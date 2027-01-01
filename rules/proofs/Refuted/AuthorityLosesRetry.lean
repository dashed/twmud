import Claims.AuthorityModel
open Aeneas Aeneas.Std Result

namespace rules.install.authority
open model.authority

/-- A directory flush failure returns the published draft for retry. The reply and
bytes are right, but returning the old authority alone violates the simulation. -/
theorem losing_the_returned_revision_is_not_in_the_model : ¬ EachStepIsOneOfTheModel := by
  intro claim
  let s : State := ⟨.V2, 2, false, false, .Idle, .NoRetry⟩
  let g : Game := reopened
  have seen : Shows s g := ⟨rfl, rfl, rfl, rfl, rfl⟩
  obtain ⟨g', step, after⟩ :=
    (claim.2 s g seen .fail_after).2 1#u64 (by simp [g, reopened]) rfl
  have actual : g.does 1#u64 .fail_after =
      ok (.Published, ⟨.V3, .Revision 1#u64,
        some ⟨.Offline (.Absent 0#u64) .Replace, .V3⟩, 3, false⟩) := by
    simp [g, reopened, Game.does, Game.attempt, Game.fromFile, Game.written, observe,
      is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq, FileVersion.read_discriminant,
      core.cmp.impls.PartialEqU64.eq, lift, after_attempt]
  rw [actual] at step
  have eq := congrArg Prod.snd (Result.ok_injective step)
  simp only at eq
  rw [← eq] at after
  have bad := after.retry
  simp [s, State.step, State.result, retained] at bad

end rules.install.authority
