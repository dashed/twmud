import Claims.HandoverModel
import Proofs.FollowPair
open Aeneas Aeneas.Std Result

namespace rules.install.handover

-- Even a refused source change must follow the recipient.
theorem changing_the_giver_first_is_noticed : ¬ ThePairKeepsItsDecision := by
  intro agrees
  have wrong : collection.finish (actual true false .giverStep) [] true =
      (ok (.Err (.Action ()), [.giverStep, .readGiver, .readDecision]) : Answer) := by
    follow_pair
  have bad := wrong.symm.trans (agrees.2.1 true false true .giverStep)
  have impossible := Result.ok_injective bad
  cases impossible

theorem changing_the_giver_first_is_not_in_the_model : ¬ EachStepIsOneOfTheModel := by
  intro claim
  obtain ⟨res, log, s', hfin, htr, _⟩ := claim.2.1 true false true .giverStep
  have wrong : collection.finish (actual true false .giverStep) [] true =
      (ok (.Err (.Action ()), [.giverStep, .readGiver, .readDecision]) : Answer) := by
    follow_pair
  rw [wrong] at hfin
  cases Result.ok_injective hfin
  simp only [List.reverse_cons, List.reverse_nil, List.nil_append, List.cons_append] at htr
  cases htr with
  | failed heq _ => cases heq
  | ok _ hs1 htr1 =>
    cases hs1
    cases htr1 with
    | failed heq _ => cases heq
    | ok _ hs2 htr2 =>
      cases hs2
      cases htr2 with
      | failed _ hs3 => cases hs3
      | ok hne _ _ => exact hne rfl

end rules.install.handover
