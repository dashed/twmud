import Claims.Admission
import Proofs.Ownership
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.admission

/-- Even a successful quit can strand a character if its grant is lost. -/
theorem losing_the_menu_grant_is_noticed : ¬ ReturnsToPlay := by
  intro claim
  obtain ⟨s, history, _, account, _, length⟩ :=
    (one_controller Unit single).1 0#u64 () (.created false false true) rfl
  have room : s.connected.entries.length < Usize.max := by scalar_tac
  obtain ⟨g, waiting, _, _, returned, _⟩ :=
    claim Unit single s _ 0#u64 () (.created false false true) () history
      (by simp [replaceAt]) rfl room
  obtain ⟨seat, t, did, _, _⟩ := (one_controller Unit single).2 s _ history |>.2.2.2.2 0#u64
  cases seat <;> simp [Links.to_menu, did] at returned

end rules.session.ownership.admission
