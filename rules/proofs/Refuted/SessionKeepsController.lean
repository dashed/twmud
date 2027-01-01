import Claims.Ownership
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership

/-- A new connection takes over before the old one has let go. Omitting the
reverse check allows both to be seated even though their Ids differ. -/
theorem keeping_the_old_controller_is_noticed : ¬ OneController := by
  intro claim
  obtain ⟨first, always⟩ := claim Unit single
  obtain ⟨s, started, safe, account, observed, length⟩ := first 0#u64 () (.created false false true) rfl
  have room : s.connected.entries.length < Usize.max := by scalar_tac
  have old : s.connected.has 0 = some () := by simpa [replaceAt] using account.1 0
  have free : Links.body single.same s 1#u64 = ok none := by
    rw [observed.1, account.1]
    simp [replaceAt]
  obtain ⟨⟨_, t⟩, inserted, _, _, changed⟩ := table.answer
    (table.insert_changes_one_key s.connected safe.sorted (UScalar.cast .U128 1#u64) () room)
  have did : Links.attach single.same s 1#u64 () = ok (.Ok (), ⟨t⟩) := by
    simp [Links.attach, free, core.option.Option.is_some, lift, inserted]
  have two := (always _ _ (.attach started (grant := (.created false false true)) rfl room did)).1
  have ids := two.unique 0 1 (single.key ())
    (by change (t.has 0).map _ = _; simp [changed, old, UScalar.cast_val_eq])
    (by change (t.has 1).map _ = _; simp [changed, UScalar.cast_val_eq])
  cases ids

/-- The order matters even when taking over an occupied seat is permitted:
switching before releasing the first link would leave both players in control. -/
theorem attaching_before_release_is_noticed : ¬ TakesOver := by
  intro claim
  obtain ⟨first, switch⟩ := claim Unit single
  obtain ⟨s, started, safe, account, observed, length⟩ := first 0#u64 () (.created false false true) rfl
  have room : s.connected.entries.length < Usize.max := by scalar_tac
  have old : s.connected.has 0 = some () := by simpa [replaceAt] using account.1 0
  have free : s.connected.has 1 = none := by simpa [replaceAt] using account.1 1
  obtain ⟨_, _, _, early, _⟩ := switch _ _ 0#u64 1#u64 () (.created false false true) started rfl old free room
  obtain ⟨⟨_, t⟩, inserted, _⟩ := table.answer
    (table.insert_changes_one_key s.connected safe.sorted (UScalar.cast .U128 1#u64) () room)
  have link : Links.body single.same s 1#u64 = ok none := by rw [observed.1]; exact congrArg ok free
  simp [Links.attach, link, core.option.Option.is_some, lift, inserted] at early

end rules.session.ownership
