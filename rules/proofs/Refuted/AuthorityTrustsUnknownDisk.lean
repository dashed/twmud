import Claims.Authority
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

end rules.install.authority
