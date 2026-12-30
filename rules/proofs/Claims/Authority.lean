import Rules.Funs
open Aeneas Aeneas.Std Result

namespace rules.install.authority

/-- A prepared save is authorized if and only if it belongs to the same world
and canonical file name, matches the live actor (with its exact revision and
kept inventory) or the offline file (with the player absent, exact file version,
and matching input provenance). Pre-swap refusals keep draft authority intact,
post-swap publication advances only the returned draft (never reviving earlier
revisions or versions), and uncertain swaps keep the old draft so advancing the
world retires both the uncertain draft and every earlier one. World identity,
live item membership, and offline file digest checks are observed inputs from
`game`. -/
def OnlyCurrentDraftIsAuthorized : Prop :=
  (∀ same_world same_name draft current,
    is_current same_world same_name draft current = ok true ↔
      same_world = true ∧ same_name = true ∧
        ((∃ rev, draft = .Live rev ∧ current = .Live true rev true) ∨
         (∃ ver, draft = .Offline ver ∧ current = .Offline true ver true))) ∧
  (∀ draft,
    after_attempt draft .Unchanged = ok draft ∧
    after_attempt draft .Uncertain = ok draft) ∧
  (∀ old_rev next_ver next_rev,
    after_attempt (.Live old_rev) (.Published next_ver (some next_rev)) =
      ok (.Live next_rev) ∧
    after_attempt (.Live old_rev) (.Published next_ver none) =
      ok (.Live old_rev)) ∧
  (∀ old_ver next_ver next_rev,
    after_attempt (.Offline old_ver) (.Published next_ver next_rev) =
      ok (.Offline next_ver))

end rules.install.authority
