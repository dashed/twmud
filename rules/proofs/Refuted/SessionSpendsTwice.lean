import Claims.Ownership
open Aeneas Aeneas.Std Result

namespace rules.session.ownership

/-- Two successful spends of one permit, with no second issue. -/
theorem spending_twice_is_noticed : ¬ ArrivalOnce := by
  intro once
  let p : Permit Unit := ⟨some ()⟩
  have issued : Uses single (.player (.created false false true)) () p [] := .issue rfl (by simp [Permit.issue, single.copies, p])
  have again : Permit.spend single.copy single.same p = ok (some (), p) := by
    simp [Permit.spend, single.copies, p]
  have two : Uses single (.player (.created false false true)) () p [(), ()] := .spend (.spend issued again) again
  have impossible := (once Unit single ()).2 _ _ _ two
  have bound := impossible.2.2.1
  simp at bound

end rules.session.ownership
