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

end rules.install.handover
