import Claims.AuthorityModel
open Aeneas Aeneas.Std Result

namespace rules.install.authority
open model.authority

theorem trusting_the_empty_cache_ignores_the_file : ¬ ReopenUsesTheFile := by
  intro claim
  have bad := (claim.2 1#u64).1
  simp [reopened, Game.does, Game.attempt, Game.fromFile, observe, is_current,
    FileVersion.Insts.CoreCmpPartialEqFileVersion.eq, FileVersion.read_discriminant,
    core.cmp.impls.PartialEqU64.eq, lift] at bad

/-- Both world revisions are Absent 0. Readable V2 differs from the V1 source. -/
theorem trusting_the_empty_cache_is_not_in_the_model : ¬ EachStepIsOneOfTheModel := by
  intro claim
  let s : State := ⟨.V2, 2, false, false, .Idle, .NoRetry⟩
  let g : Game := reopened
  have seen : Shows s g := ⟨rfl, rfl, rfl, rfl, rfl⟩
  obtain ⟨g', step, after⟩ :=
    (claim.2 s g seen .replace_stale_v1).2 1#u64 (by simp [g, reopened]) trivial
  have actual : g.does 1#u64 .replace_stale_v1 =
      ok (.Installed, ⟨.V1, .Revision 1#u64, none, 2, true⟩) := by
    simp [g, reopened, Game.does, Game.attempt, Game.fromFile, Game.written, observe,
      is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq, FileVersion.read_discriminant,
      core.cmp.impls.PartialEqU64.eq, lift, after_attempt]
  rw [actual] at step
  have bad := congrArg Prod.fst (Result.ok_injective step)
  simp [s, State.step, State.result] at bad

end rules.install.authority
