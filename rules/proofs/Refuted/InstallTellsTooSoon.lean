import Claims.Install
open Aeneas Aeneas.Std Result

/-! The code that does not look at whether the folder was flushed. It says that the save is in place, and
after a loss of power there is no file with that name. -/

namespace rules.install

theorem whoever_tells_before_the_folder_is_flushed_is_noticed : ¬ ThereIsAlwaysAWholeSave := by
  intro claim
  let save : File := { save := [], whole := true, flushed := true, lost := false }
  have made := (Happens.new [.well, .well, .well, .well, .failed]).installed
    (at' := .tmp) (save := alloc.vec.Vec.deref (alloc.vec.Vec.new U8))
    (m' := { files := [save], live := some 0, tmp := none, mended := none, live_may := [some 0, none],
             tmp_may := [none, some 0, none, none], chances := [] })
    (by simp [install, stage, finish, disk, Machine.operation, Machine.change_new, Machine.set_new, Machine.new, save,
      alloc.vec.Vec.deref])
  have after := made.stops (.power_lost _ [] [save] none none none
    (.cons (by simp [File.Left, save]) .nil) (by simp) (by simp))
  obtain ⟨n, is, -⟩ := (claim _ _ after).2 0 rfl
  cases is

end rules.install
