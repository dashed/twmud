import Claims.Admission
import Proofs.Ownership
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.admission

/-- An occupied seat rejects the reservation. Returning the attempted arrival
anyway gives the second connection permission to bring the same body in. -/
theorem another_arrival_while_playing_is_noticed : ¬ ControlsEntry := by
  intro claim
  obtain ⟨s, history, _, account, _, length⟩ :=
    (one_controller Unit single).1 0#u64 () (.created false false true) rfl
  have room : s.connected.entries.length < Usize.max := by scalar_tac
  have held : Holds single s 0 (single.key ()) := by
    simp [Holds, account.1, replaceAt]
  let g : Grant Unit := ⟨1#u64, ()⟩
  have issued : request (.created false false true) 1#u64 () = ok (some g) := by
    simp [request, Grant.newcomer, g]
  obtain ⟨reserve, _, block, _⟩ := claim Unit single s _ history
  obtain ⟨r, t, did, reply⟩ :=
    reserve (.created false false true) 1#u64 () g issued 1#u64 () room
  have bad := block 1#u64 g () 0 held room
  cases r with
  | Ok _ => exact (reply.1.2.2.2 0 held).elim
  | Err _ => simp [Links.enter, may_load, Permit.issue, single.copies, did] at bad

end rules.session.ownership.admission
