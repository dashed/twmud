import Claims.Install
open Aeneas Aeneas.Std Result

/-! The code that puts a NAME.tmp in place although it was cut off. -/

namespace rules.recovery
open rules.install

theorem a_cut_save_that_is_taken_is_noticed : ¬ TheRestIsFinished := by
  intro claim
  -- The server was killed when the file was made, and there was nothing in it.
  let m : Machine := {
    files := [{ save := [], whole := false, flushed := false, lost := false }]
    live := none
    tmp := some 0
    mended := none
    live_may := [none]
    tmp_may := [some 0, none, none]
    chances := [] }
  have made := (Happens.new [.well]).failed (at' := .tmp) (save := alloc.vec.Vec.deref (alloc.vec.Vec.new U8))
    (why := { step := .Write, why := () }) (m' := m)
    (by simp [install.install, install.stage, disk, Machine.operation, Machine.set_new, Machine.new, Machine.change_new, m,
      alloc.vec.Vec.deref])
  let copy (found : Found) : recovery.Copy := { found, older_than_crash := false }
  let files : recovery.Files := {
    live := copy .Absent
    tmp := copy .Cut
    bak := copy .Absent
    crash := .Absent
    gods := .Absent
    mended := false }
  have finds : FindsAll m files :=
    ⟨by simp [Finds, m, files, copy], by simp [Finds, m, files, copy], rfl, rfl⟩
  obtain ⟨plan, is, -, tmp⟩ := claim m none files made finds
  have := (tmp rfl).1
  simp [recovery.plan, files, copy] at is
  simp [← is, files, copy] at this

end rules.recovery
