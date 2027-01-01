import Claims.Ownership
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership

/-- An unrelated end asks for Id 1. Always releasing Id 0 hands out the current
player's seat and leaves that player unable to command the body. -/
theorem disconnecting_the_wrong_seat_is_noticed : ¬ OneController := by
  intro claim
  obtain ⟨first, always⟩ := claim Unit single
  obtain ⟨s, started, _⟩ := first 0#u64 () (.created false false true) rfl
  obtain ⟨safe, account, _, _, release⟩ := always _ _ started
  obtain ⟨reply, later, answer, expected, _⟩ := release 1#u64
  obtain ⟨⟨taken, after_⟩, removed, actual, _⟩ := table.answer
    (table.remove_changes_one_key s.connected safe.sorted 0#u128)
  have zero : taken = some () := by simpa [account.1, replaceAt] using actual
  have one : reply = none := by simpa [account.1, replaceAt] using expected
  simp [Links.release, removed, zero, one] at answer

/-- An unrelated removal leaves the old connection attached when the new
player tries to take over. The first handoff cannot return the old seat. -/
theorem failing_to_release_on_takeover_is_noticed : ¬ TakesOver := by
  intro claim
  obtain ⟨first, switch⟩ := claim Unit single
  obtain ⟨s, started, safe, account, _, length⟩ := first 1#u64 () (.created false false true) rfl
  have room : s.connected.entries.length < Usize.max := by scalar_tac
  have old : s.connected.has 1 = some () := by simpa [replaceAt] using account.1 1
  have free : s.connected.has 0 = none := by simpa [replaceAt] using account.1 0
  obtain ⟨_, _, _, _, release, _⟩ := switch _ _ 1#u64 0#u64 () (.created false false true) started rfl old free room
  obtain ⟨⟨took, t⟩, did, actual, _, change⟩ := table.answer
    (table.remove_changes_one_key s.connected safe.sorted 0#u128)
  have missed : took = none := actual.trans free
  have retained : t.has 1 = some () := by simp [change, old]
  simp [Links.release, did, missed] at release

end rules.session.ownership
