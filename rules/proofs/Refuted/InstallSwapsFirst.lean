import Claims.Install
open Aeneas Aeneas.Std Result

/-! The code that gives a new save its name before its bytes have reached the disk. The power is lost
between the two, and the character's file has not all its bytes. -/

namespace rules.install

theorem a_name_before_the_bytes_is_noticed : ¬ ThereIsAlwaysAWholeSave := by
  intro claim
  let save : File := { save := [], whole := true, flushed := false, lost := false }
  have made := (Happens.new [.well, .well, .well]).failed (at' := .tmp)
    (save := alloc.vec.Vec.deref (alloc.vec.Vec.new U8))
    (why := { step := .Flush, why := () })
    (m' := { files := [save], live := some 0, tmp := none, mended := none, live_may := [some 0, none],
             tmp_may := [none, some 0, none, none], chances := [] })
    (by simp [install, stage, finish, disk, Machine.operation, Machine.change_new, Machine.set_new, Machine.new, save,
      alloc.vec.Vec.deref])
  have after := made.stops (.power_lost _ [] [{ save with whole := false }] (some 0) none none
    (.cons (by simp [File.Left, save]) .nil) (by simp) (by simp))
  obtain ⟨file, is, whole⟩ := (claim _ _ after).1 0 rfl
  simp at is
  simp [← is] at whole

end rules.install
