import Claims.Custody
import Proofs.FollowPair
open Aeneas Aeneas.Std Result

namespace rules.install.handover

-- Stop immediately after publishing the receiver. A recovery that
-- only retires the receipt would leave the item in both public files.
theorem skipping_the_source_change_is_noticed : ¬ EveryAttemptKeepsTheOwner := by
  intro keeps
  let both : View := ⟨⟨true, true, .active⟩, .blocked⟩
  have start : History [.begin .decide true] both := by
    refine .later .first ?_
    simp only [View.next, atRest, Images.publish, both]
    follow_pair
    rfl
  have wrong : both.next (.recover .none false) =
      ok (⟨⟨true, true, .absent⟩, .newOwner⟩ : View) := by
    simp [View.next, both, Images.restore, Images.answer]
    follow_pair
    rfl
  have bad := wrong.symm.trans (keeps _ both start).2.2.1
  have impossible := Result.ok_injective bad
  cases impossible

end rules.install.handover
