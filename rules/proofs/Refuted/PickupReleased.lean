import Claims.Pickup
import Proofs.FollowPair
open Aeneas Aeneas.Std Result

namespace rules.install.handover

-- Cleanup returned an error after removing the old source. The wrong
-- operation pins the files even though there is nothing left to clean.
theorem retaining_a_released_source_is_noticed : ¬ OnlyAPendingPickupCanContinue := by
  intro keeps
  have wrong : retain_pickup (rechecked true true .clear () ()) [] ⟨.Checking (), .Action ()⟩ true =
      (ok (.Ok (some ()), [.pin, .source, .player]) : Checked Unit Unit) := by
    simp only [retain_pickup, rechecked, checkAt]
    follow_pair <;> rfl
  have bad := wrong.symm.trans (keeps.1 Unit Unit (.Checking ()) (.Action ()) true true true .clear () ())
  have impossible := Result.ok_injective bad
  cases impossible

end rules.install.handover
