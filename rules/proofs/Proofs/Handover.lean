import Proofs.FollowPair

namespace rules.install.handover

-- Reduce the Rust translation on each branch. There is one first refused operation,
-- or none. The reads, including reads on a later recovery, are independent.
theorem the_pair_keeps_its_decision : ThePairKeepsItsDecision := by
  have finish : ∀ marked saved installed stop,
      collection.finish (actual marked saved stop) [] installed = settle marked saved installed stop := by
    intro marked saved installed stop
    cases marked <;> cases saved <;> cases installed <;> cases stop <;> follow_pair <;> rfl
  refine ⟨?_, finish, ?_⟩
  · intro stop
    cases stop <;> follow_pair
  · intro marked saved installed stop why
    cases why with
    | Receipt owner e => cases stop <;> follow_pair <;> rfl
    | _ => exact finish marked saved installed stop

end rules.install.handover
