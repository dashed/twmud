import Claims.AuthorityModel
open Aeneas Aeneas.Std Result

namespace rules.install.authority
open model.authority

/-- If `is_current` accepts `DiskState::Unknown` for an offline replacement
(a failed disk read), an unverified stale
draft is accepted, violating `OnlyCurrentDraftIsAuthorized`. -/
theorem trusting_an_unknown_disk_is_noticed : ¬ OnlyCurrentDraftIsAuthorized := by
  intro h
  have hcur :=
    (h.1 true true (.Offline (.Absent 0#u64) .Replace) (.Offline true (.Absent 0#u64) .Unknown)).mp
  have hok :
      is_current true true (.Offline (.Absent 0#u64) .Replace)
        (.Offline true (.Absent 0#u64) .Unknown) = ok true := by
    simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
      FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift]
  rcases hcur hok with ⟨_, _, ⟨_, h1, _⟩ | ⟨_, h1, _⟩ | ⟨_, _, h2⟩⟩
  · cases h1
  · cases h1
  · cases h2


/-- A missing read result is a separate failure from different readable bytes. -/
theorem trusting_an_unknown_disk_is_not_in_the_model : ¬ EachStepIsOneOfTheModel := by
  intro claim
  let s : State := ⟨.Unreadable, 2, false, false, .Idle, .NoRetry⟩
  let g : Game := { reopened with disk := .Unreadable }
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
