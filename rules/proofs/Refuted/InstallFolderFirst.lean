import Claims.InstallOrder
open Aeneas Aeneas.Std Result

/-! Flushing the folder both before and after the rename has the same successful result and
visible and durable file contents as the clean witness. Only the order check should object. -/

namespace rules.install.order

private theorem premature (save : Slice U8) :
    Success save [] [.Create, .Write, .Flush, .FlushFolder, .Swap, .FlushFolder] := by
  simp [Success, first, written, install, stage, finish, observed, record, disk,
    Machine.operation, Machine.change_new, Machine.new, Machine.set_new]

private theorem impossible (save : Slice U8) : ¬ EachStepIsOneOfTheModel := by
  intro claim
  obtain ⟨reply, after, calls, last, plain, recorded, legal⟩ := claim first save .tmp trivial
  obtain ⟨installed, _, _, _⟩ := premature save
  rw [installed] at plain
  simp at plain
  obtain ⟨rfl, rfl⟩ := plain
  simp [first, written, install, stage, finish, observed, record, disk,
    Machine.operation, Machine.change_new, Machine.new, Machine.set_new] at recorded
  subst calls
  -- The fourth guard is FlushFolder at Flushed, before Swap.
  simp [Trace, Enabled, start, advance] at legal

theorem flushing_before_swap_is_not_in_the_model : ¬ EachStepIsOneOfTheModel :=
  impossible (alloc.vec.Vec.deref (alloc.vec.Vec.new U8))

end rules.install.order
