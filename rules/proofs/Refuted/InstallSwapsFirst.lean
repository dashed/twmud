import Claims.InstallModel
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

private theorem model_live_may_flushed {d d' : model.install.Disk}
    (hsteps : model.install.Disk.Steps d d')
    (hinv : d.live ∈ d.live_may ∧ ∀ x ∈ d.live_may, x = 0 ∨ x ∈ d.flushed) :
    d'.live ∈ d'.live_may ∧ ∀ x ∈ d'.live_may, x = 0 ∨ x ∈ d'.flushed := by
  induction hsteps with
  | refl => exact hinv
  | tail _ hstep ih =>
    rcases ih with ⟨hlive, hmay⟩
    cases hstep with
    | open_ _ => exact ⟨hlive, hmay⟩
    | write _ _ _ => exact ⟨hlive, hmay⟩
    | flush _ _ _ =>
      refine ⟨hlive, fun x hx => ?_⟩
      rcases hmay x hx with rfl | hfl
      · exact .inl rfl
      · exact .inr (Set.mem_insert_of_mem _ hfl)
    | swap _ _ hfl =>
      refine ⟨Set.mem_insert _ _, fun x hx => ?_⟩
      rcases Set.mem_insert_iff.mp hx with rfl | hx'
      · exact .inr hfl
      · exact hmay x hx'
    | flush_folder _ _ =>
      refine ⟨Set.mem_singleton _, fun x hx => ?_⟩
      rcases Set.mem_singleton_iff.mp hx with rfl
      exact hmay _ hlive
    | lose_power _ live whole' hmem hfl _ =>
      refine ⟨Set.mem_singleton _, fun x hx => ?_⟩
      rcases Set.mem_singleton_iff.mp hx with rfl
      rcases hmay live hmem with rfl | hfl'
      · exact .inl rfl
      · exact .inr (hfl live hfl')

theorem a_name_before_the_bytes_is_not_in_the_model : ¬ EachStepIsOneOfTheModel := by
  intro claim
  let save : File := { save := [], whole := true, flushed := false, lost := false }
  let m0 : Machine := {
    files := [], live := none, tmp := none, mended := none,
    live_may := [none], tmp_may := [none], chances := [.well, .well, .well] }
  let m1 : Machine := {
    files := [save], live := some 0, tmp := none, mended := none,
    live_may := [some 0, none], tmp_may := [none, some 0, none, none], chances := [] }
  have hinstall : install (disk .tmp) m0 (alloc.vec.Vec.deref (alloc.vec.Vec.new U8)) =
      ok (.Err { step := .Flush, why := () }, m1) := by
    simp [install, stage, finish, disk, Machine.operation, Machine.change_new, Machine.set_new,
      Machine.new, m0, m1, save, alloc.vec.Vec.deref]
  have hdoes : (Event.writeSave .tmp (alloc.vec.Vec.deref (alloc.vec.Vec.new U8))).does m0 none m1 none :=
    .inr ⟨{ step := .Flush, why := () }, hinstall, rfl⟩
  obtain ⟨d', hsteps, hshows⟩ := (claim m0 none .init (.start [.well, .well, .well])).2 _ m1 none hdoes
  have hinv := model_live_may_flushed hsteps ⟨Set.mem_singleton _, fun x hx => .inl (Set.mem_singleton_iff.mp hx)⟩
  have h1_in : 1 ∈ d'.live_may := (hshows.live_may 1).mpr ⟨some 0, by simp [m1], rfl⟩
  rcases hinv.2 1 h1_in with h0 | hfl
  · cases h0
  · obtain ⟨n, f, hn, hf, hfl'⟩ := (hshows.flushed 1).mp hfl
    have hn0 : n = 0 := by omega
    subst hn0
    simp [m1, save] at hf
    subst hf
    cases hfl'

end rules.install
