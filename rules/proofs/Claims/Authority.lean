import Rules.Funs
open Aeneas Aeneas.Std Result

namespace rules.install.authority

/-- A prepared save is authorized if and only if it belongs to the same world
and canonical file name, matches the live actor (with its exact revision and
kept inventory) or the offline file (with the player absent, exact file version,
and either create-if-absent against an absent file or replacement against a
file whose on-disk bytes match the expected source — never trusting an unknown
or different file state). Pre-swap refusals keep draft authority intact,
post-swap publication advances only the returned draft (switching offline
creations to replacements and never reviving earlier revisions or versions),
and uncertain swaps keep the old draft so advancing the world retires both the
uncertain draft and every earlier one. -/
def OnlyCurrentDraftIsAuthorized : Prop :=
  (∀ same_world same_name draft current,
    is_current same_world same_name draft current = ok true ↔
      same_world = true ∧ same_name = true ∧
        ((∃ rev, draft = .Live rev ∧ current = .Live true rev true) ∨
         (∃ ver, draft = .Offline ver .CreateIfAbsent ∧ current = .Offline true ver .Absent) ∨
         (∃ ver, draft = .Offline ver .Replace ∧ current = .Offline true ver .MatchesExpected))) ∧
  (∀ draft,
    after_attempt draft .Unchanged = ok draft ∧
    after_attempt draft .Uncertain = ok draft) ∧
  (∀ old_rev next_ver next_rev,
    after_attempt (.Live old_rev) (.Published next_ver (some next_rev)) =
      ok (.Live next_rev) ∧
    after_attempt (.Live old_rev) (.Published next_ver none) =
      ok (.Live old_rev)) ∧
  (∀ old_ver old_kind next_ver next_rev,
    after_attempt (.Offline old_ver old_kind) (.Published next_ver next_rev) =
      ok (.Offline next_ver .Replace))

end rules.install.authority
