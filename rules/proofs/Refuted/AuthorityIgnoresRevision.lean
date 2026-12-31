import Claims.Authority
open Aeneas Aeneas.Std Result

namespace rules.install.authority

/-- If `is_current` omits the live revision check, an outdated draft at revision
0 is accepted against a world at revision 1, violating
`OnlyCurrentDraftIsAuthorized`. -/
theorem ignoring_the_revision_is_noticed : ¬ OnlyCurrentDraftIsAuthorized := by
  intro h
  have hcur := (h.1 true true (.Live 0#u64) (.Live true 1#u64 true)).mp
  have hok : is_current true true (.Live 0#u64) (.Live true 1#u64 true) = ok true := by
    simp [is_current]
  rcases hcur hok with ⟨_, _, ⟨rev, h1, h2⟩ | ⟨_, h1, _⟩ | ⟨_, h1, _⟩⟩
  · cases h1
    cases h2
  · cases h1
  · cases h1

end rules.install.authority
