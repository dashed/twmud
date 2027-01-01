import Claims.AuthorityModel
open Aeneas Aeneas.Std Result

namespace rules.install.authority

/-- If `is_current` accepts `DiskState::Unknown` for an offline replacement
(such as after reopening a world with no cached digest), an unverified stale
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

theorem trusting_an_unknown_disk_is_not_in_the_model : ¬ EachStepIsOneOfTheModel := by
  intro claim
  have walk : ∀ {done g s act allowed g'}, Alongside done g s →
      g.does act = ok (allowed, g') → g.May act →
      ∃ s', Alongside (done ++ [(act, allowed)]) g' s' ∧ act.Is s s' ∧ Shows s' g' := by
    intro done g s act allowed g' along hdoes may
    obtain ⟨a', g'', s', hdoes', his, hshows⟩ := (claim done g s along).2 act may
    rw [hdoes] at hdoes'
    cases Result.ok_injective hdoes'
    exact ⟨s', .step along may hdoes his hshows, his, hshows⟩
  have h1 : Game.start.does .create_v1 =
      ok (true, { disk := .V1, highest := 1, cached := .KnownV1, regressed := false }) := by
    simp [Game.does, Game.start, diskVersionOf, observe, is_current, after_attempt,
      FileVersion.Insts.CoreCmpPartialEqFileVersion.eq, FileVersion.read_discriminant,
      core.cmp.impls.PartialEqU64.eq, lift]
  obtain ⟨s1, a1, _, _⟩ := walk .start h1 trivial
  have h2 : ({ disk := .V1, highest := 1, cached := .KnownV1, regressed := false } : Game).does
      .replace_from_v1_to_v2 =
      ok (true, { disk := .V2, highest := 2, cached := .KnownV2, regressed := false }) := by
    simp [Game.does, diskVersionOf, observe, is_current, after_attempt,
      FileVersion.Insts.CoreCmpPartialEqFileVersion.eq, FileVersion.read_discriminant,
      core.cmp.impls.PartialEqU64.eq, lift]
  obtain ⟨s2, a2, _, _⟩ := walk a1 h2 trivial
  have h3 : ({ disk := .V2, highest := 2, cached := .KnownV2, regressed := false } : Game).does
      .disk_unreadable =
      ok (true, { disk := .Unreadable, highest := 2, cached := .KnownV2, regressed := false }) := rfl
  obtain ⟨s3, a3, _, sh3⟩ := walk a2 h3 rfl
  have h4 : ({ disk := .Unreadable, highest := 2, cached := .KnownV2, regressed := false } : Game).does
      .replace_stale_v1 =
      ok (true, { disk := .V1, highest := 2, cached := .KnownV1, regressed := true }) := by
    simp [Game.does, diskVersionOf, observe, is_current, after_attempt,
      FileVersion.Insts.CoreCmpPartialEqFileVersion.eq, FileVersion.read_discriminant,
      core.cmp.impls.PartialEqU64.eq, lift]
  obtain ⟨s4, _, his4, sh4⟩ := walk a3 h4 trivial
  have hsd : s3.disk = .Unreadable := sh3.disk
  simp [Act.Is, model.authority.State.replace_stale_v1, hsd] at his4
  rw [his4] at sh4
  have hcontra : s3.disk = .V1 := sh4.disk
  rw [hsd] at hcontra
  cases hcontra

end rules.install.authority
