import Claims.AuthorityModel
open Aeneas Aeneas.Std Result

namespace rules.install.authority
open model.authority

private theorem same_version (v : FileVersion) :
    FileVersion.Insts.CoreCmpPartialEqFileVersion.eq v v = ok true := by
  cases v <;> simp [FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift]

private theorem retired {old now : FileVersion} (hne : old ≠ now) (d : DiskState) :
    is_current true true (.Offline old .Replace) (.Offline true now d) = ok false := by
  cases old <;> cases now <;> simp_all [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift]

private theorem retry_available {g : Game} {r : Retry} (h : retained g r) :
    g.held ≠ none ↔ r ≠ .NoRetry := by
  cases r <;> simp only [retained] at h
  · simp [h]
  · simp [h.1]
  · simp [h.1]
  · obtain ⟨_, _, h⟩ := h
    simp [h]

private theorem readable_again {g : Game} {r : Retry} (h : retained g r)
    (hd : g.disk = .Unreadable) : retained { g with disk := .V2 } r := by
  cases r <;> simp_all [retained]

theorem reopen_uses_the_file : ReopenUsesTheFile := by
  refine ⟨?_, fun next => ⟨?_, ?_⟩⟩ <;>
    simp [reachReopened, reopened, Game.start, Game.does, Game.fromFile, Game.attempt,
      Game.written, is_current, observe, same_version, after_attempt]

private theorem shows_iff {s : State} {g : Game} :
    Shows s g ↔ s.disk = g.disk ∧ s.highest = g.highest ∧
      s.cached = cached g.version ∧ s.regressed = g.regressed ∧ retained g s.retry :=
  ⟨fun ⟨d, hi, c, lo, r⟩ => ⟨d, hi, c, lo, r⟩, fun ⟨d, hi, c, lo, r⟩ => ⟨d, hi, c, lo, r⟩⟩

theorem each_step_is_one_of_the_model : EachStepIsOneOfTheModel := by
  refine ⟨⟨rfl, rfl, rfl, rfl, rfl⟩, ?_⟩
  intro s g seen act
  have kept := seen.retry
  constructor
  · cases act <;> simp [Game.May, State.enabled, seen.disk, retry_available kept]
  intro next fresh may
  cases act with
  | reopen => exact ⟨_, rfl, seen.disk, seen.highest, rfl, seen.regressed, rfl⟩
  | disk_unreadable => exact ⟨_, rfl, rfl, seen.highest, seen.cached, seen.regressed, rfl⟩
  | disk_readable_v2 =>
    exact ⟨_, rfl, rfl, seen.highest, seen.cached, seen.regressed, readable_again kept may⟩
  | retry =>
    obtain ⟨readable, present⟩ := (show g.disk ≠ .Unreadable ∧ g.held ≠ none from may)
    cases hr : s.retry <;> rw [hr] at kept <;> simp only [retained] at kept
    · exact (present kept).elim
    · have hd := kept.2.resolve_right readable
      simp [Game.does, kept.1, Game.attempt, State.step, hr, hd, observe, is_current, same_version,
        shows_iff, State.publish, Game.written, cached, retained, seen.highest, seen.regressed]
    · simp [Game.does, kept.1, Game.attempt, State.step, hr, kept.2, observe, is_current, same_version,
        shows_iff, State.publish, Game.written, cached, retained, seen.highest, seen.regressed]
    · obtain ⟨old, stale, held⟩ := kept
      simp [Game.does, held, Game.attempt, State.step, hr, retired stale, after_attempt,
        shows_iff, State.result, retained, seen.highest, seen.regressed, seen.cached, seen.disk]
  | fail_before | fail_after | uncertain_old | uncertain_new =>
    have hd : g.disk = .V2 := may
    simp [Game.does, Game.fromFile, Game.attempt, hd, observe, is_current, same_version,
      after_attempt, State.step, State.result, State.publish, Game.written, shows_iff, cached, retained,
      seen.highest, seen.regressed, seen.cached, seen.disk, fresh]
  | create_v1 | replace_from_v1_to_v2 | replace_stale_v1 | replace_current_v2 | replace_from_v2_to_v3 =>
    cases hd : g.disk <;>
      simp [Game.does, Game.fromFile, Game.attempt, hd, observe, is_current, same_version,
        after_attempt, State.step, State.result, State.publish, Game.written, shows_iff, cached, retained,
        seen.highest, seen.regressed, seen.cached, seen.disk]

end rules.install.authority
