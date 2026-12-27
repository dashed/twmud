import Claims.Install
import Proofs.Table
open Aeneas Aeneas.Std Result WP
open rules.table (answer)

/-! What the names say after a loss of power is never worse than what they say now: every file that NAME may
be then has reached the disk with all its bytes, and none of them is older than the last save of which
somebody was told. All that can happen keeps this (`Sound`). -/

namespace rules.install

theorem of_ok {α : Type} {p : α → Prop} {a : α} (h : spec (ok a) p) : p a :=
  (spec_ok a).mp h

theorem at_the_end (l : List File) (f : File) (change : File → File) :
    (l ++ [f]).modify l.length change = l ++ [change f] := by
  induction l with
  | nil => rfl
  | cons a l ih => simp [ih]

/-- NAME may be this file. -/
def Rests (files : List File) (told : Option Nat) (n : Nat) : Prop :=
  (∃ file, files[n]? = some file ∧ file.whole ∧ file.flushed) ∧ ∀ last, told = some last → last ≤ n

structure Sound (m : Machine) (told : Option Nat) : Prop where
  live : m.live ∈ m.live_may
  nobody : none ∈ m.live_may → told = none
  rests : ∀ n, some n ∈ m.live_may → Rests m.files told n

theorem Rests.there {files : List File} {told : Option Nat} {n : Nat} (h : Rests files told n) : n < files.length := by
  obtain ⟨⟨file, is, -⟩, -⟩ := h
  exact (List.getElem?_eq_some_iff.mp is).1

/-- Every file that there is comes after the last of which somebody was told. -/
theorem Sound.next {m : Machine} {told : Option Nat} (h : Sound m told) :
    ∀ last, told = some last → last < m.files.length := by
  intro last is
  have live := h.live
  cases which : m.live with
  | none => rw [which] at live; have := h.nobody live; simp [is] at this
  | some n =>
    rw [which] at live
    exact Nat.lt_of_le_of_lt ((h.rests n live).2 last is) (h.rests n live).there

theorem Rests.more {files : List File} {told : Option Nat} {k : Nat} (h : Rests files told k) (file : File) :
    Rests (files ++ [file]) told k := by
  have there := h.there
  obtain ⟨⟨f, is, all⟩, late⟩ := h
  exact ⟨⟨f, by rw [List.getElem?_append_left there]; exact is, all⟩, late⟩

/-- One operation. -/
theorem Machine.operation_spec (m : Machine) (change part : Machine → Machine) :
    m.operation change part ⦃ x => (x.1 = .Ok () ∧ ∃ chances, x.2 = change { m with chances }) ∨
      (x.1 = .Err () ∧ ∃ chances, x.2 = { m with chances } ∨ x.2 = change { m with chances } ∨
        x.2 = part { m with chances }) ⦄ := by
  unfold Machine.operation
  split
  · rename_i h
    exact (spec_ok _).mpr (.inr ⟨rfl, [], .inl (by rw [← h])⟩)
  · rename_i next _
    exact (spec_ok _).mpr (.inl ⟨rfl, next, rfl⟩)
  · rename_i next _
    exact (spec_ok _).mpr (.inr ⟨rfl, next, .inr (.inl rfl)⟩)
  · rename_i next _
    exact (spec_ok _).mpr (.inr ⟨rfl, next, .inr (.inr rfl)⟩)
  · rename_i next _
    exact (spec_ok _).mpr (.inr ⟨rfl, next, .inl rfl⟩)

/-- What `install` can leave: of the files, of NAME, and of what NAME may be. -/
inductive Left (m : Machine) (save : List U8) : core.result.Result Installed (Failed Unit) → Machine → Prop
  /-- It has not even begun. -/
  | nothing (m') (files : m'.files = m.files) (live : m'.live = m.live) (may : m'.live_may = m.live_may) :
      Left m save (.Err { step := .Create, why := () }) m'
  /-- There is a new file, and NAME is as it was. -/
  | begun (said) (m') (file) (well : ∃ step why, said = .Err { step, why })
      (files : m'.files = m.files ++ [file]) (live : m'.live = m.live) (may : m'.live_may = m.live_may) :
      Left m save said m'
  /-- It is NAME, but the disk may still have another. -/
  | in_place (step) (late : step = .Swap ∨ step = .FlushFolder) (m')
      (files : m'.files = m.files ++ [{ save, whole := true, flushed := true, lost := false }])
      (live : m'.live = some m.files.length) (may : m'.live_may = some m.files.length :: m.live_may) :
      Left m save (.Err { step, why := () }) m'
  /-- It is NAME for good. -/
  | for_good (said) (well : said = .Ok () ∨ said = .Err { step := .FlushFolder, why := () }) (m')
      (files : m'.files = m.files ++ [{ save, whole := true, flushed := true, lost := false }])
      (live : m'.live = some m.files.length) (may : m'.live_may = [some m.files.length]) : Left m save said m'

private theorem then_finish {α β : Type} {m : Result α} {k : α → Result β} {post : β → Prop}
    (staged : m ⦃ x => k x ⦃ post ⦄ ⦄) : Aeneas.Std.bind m k ⦃ post ⦄ :=
  spec_bind staged (fun _ done => done)

/-- `install` leaves one of these, and whoever makes another file than NAME.tmp does nothing to NAME.tmp. -/
theorem install_leaves (m : Machine) (at' : Beside) (save : Slice U8) :
    install (disk at') m save ⦃ x => Left m save.val x.1 x.2 ∧ (at' = .mended → x.2.tmp = m.tmp) ⦄ := by
  obtain ⟨files, live, tmp, mended, live_may, tmp_may, chances⟩ := m
  cases at'
  all_goals
    unfold install
    apply then_finish
    simp only [stage, disk, Machine.set_new]
    refine spec_bind (Machine.operation_spec _ _ _) ?_
    rintro ⟨r1, m1⟩ (⟨h, chances, h'⟩ | ⟨h, chances, h' | h' | h'⟩) <;> dsimp only at h h' <;> subst h h'
    rotate_left
    · exact (spec_ok _).mpr ((spec_ok _).mpr ⟨.nothing _ rfl rfl rfl, by simp⟩)
    · exact (spec_ok _).mpr ((spec_ok _).mpr ⟨.begun _ _ _ ⟨_, _, rfl⟩ rfl rfl rfl, by simp⟩)
    · exact (spec_ok _).mpr ((spec_ok _).mpr ⟨.nothing _ rfl rfl rfl, by simp⟩)
    simp only [uncurry_apply_pair]
    refine spec_bind (Machine.operation_spec _ _ _) ?_
    rintro ⟨r2, m2⟩ (⟨h, chances, h'⟩ | ⟨h, chances, h' | h' | h'⟩) <;> dsimp only at h h' <;> subst h h'
    rotate_left
    · exact (spec_ok _).mpr ((spec_ok _).mpr ⟨.begun _ _ _ ⟨_, _, rfl⟩ rfl rfl rfl, by simp⟩)
    · simp only [Machine.change_new, Machine.new, at_the_end]
      exact (spec_ok _).mpr ((spec_ok _).mpr ⟨.begun _ _ _ ⟨_, _, rfl⟩ rfl rfl rfl, by simp⟩)
    · simp only [Machine.change_new, Machine.new, at_the_end]
      exact (spec_ok _).mpr ((spec_ok _).mpr ⟨.begun _ _ _ ⟨_, _, rfl⟩ rfl rfl rfl, by simp⟩)
    simp only [Machine.change_new, Machine.new, at_the_end, uncurry_apply_pair, spec_ok, finish]
    refine spec_bind (Machine.operation_spec _ _ _) ?_
    rintro ⟨r3, m3⟩ (⟨h, chances, h'⟩ | ⟨h, chances, h' | h' | h'⟩) <;> dsimp only at h h' <;> subst h h'
    rotate_left
    · exact (spec_ok _).mpr ⟨.begun _ _ _ ⟨_, _, rfl⟩ rfl rfl rfl, by simp⟩
    · simp only [at_the_end]
      exact (spec_ok _).mpr ⟨.begun _ _ _ ⟨_, _, rfl⟩ rfl rfl rfl, by simp⟩
    · simp only [at_the_end]
      exact (spec_ok _).mpr ⟨.begun _ _ _ ⟨_, _, rfl⟩ rfl rfl rfl, by simp⟩
    simp only [at_the_end, uncurry_apply_pair, Bool.false_or, Bool.not_false, Bool.and_true]
    refine spec_bind (Machine.operation_spec _ _ _) ?_
    rintro ⟨r4, m4⟩ (⟨h, chances, h'⟩ | ⟨h, chances, h' | h' | h'⟩) <;> dsimp only [id] at h h' <;> subst h h'
    rotate_left
    · exact (spec_ok _).mpr ⟨.begun _ _ _ ⟨_, _, rfl⟩ rfl rfl rfl, by simp⟩
    · exact (spec_ok _).mpr ⟨.in_place _ (.inl rfl) _ rfl rfl rfl, by simp⟩
    · exact (spec_ok _).mpr ⟨.begun _ _ _ ⟨_, _, rfl⟩ rfl rfl rfl, by simp⟩
    simp only [uncurry_apply_pair]
    refine spec_bind (Machine.operation_spec _ _ _) ?_
    rintro ⟨r5, m5⟩ (⟨h, chances, h'⟩ | ⟨h, chances, h' | h' | h'⟩) <;> dsimp only [id] at h h' <;> subst h h'
    · exact (spec_ok _).mpr ⟨.for_good _ (.inl rfl) _ rfl rfl rfl, by simp⟩
    · exact (spec_ok _).mpr ⟨.in_place _ (.inr rfl) _ rfl rfl rfl, by simp⟩
    · exact (spec_ok _).mpr ⟨.for_good _ (.inr rfl) _ rfl rfl rfl, by simp⟩
    · exact (spec_ok _).mpr ⟨.in_place _ (.inr rfl) _ rfl rfl rfl, by simp⟩

/-- All that `install` leaves is sound. -/
theorem Sound.after_install {m m' : Machine} {told : Option Nat} (h : Sound m told) {save : List U8} {said}
    (left : Left m save said m') : Sound m' told ∧ (said = .Ok () → Sound m' m'.live) := by
  have new : Rests (m.files ++ [{ save, whole := true, flushed := true, lost := false }]) told m.files.length :=
    ⟨⟨{ save, whole := true, flushed := true, lost := false }, by simp, rfl, rfl⟩,
      fun last is => Nat.le_of_lt (h.next last is)⟩
  cases left with
  | nothing _ files live may =>
    exact ⟨⟨by rw [live, may]; exact h.live, by rw [may]; exact h.nobody, by rw [may, files]; exact h.rests⟩, by simp⟩
  | begun _ _ file well files live may =>
    obtain ⟨step, why, rfl⟩ := well
    exact ⟨⟨by rw [live, may]; exact h.live, by rw [may]; exact h.nobody,
      by rw [may, files]; exact fun k in_it => (h.rests k in_it).more file⟩, by simp⟩
  | in_place step late _ files live may =>
    refine ⟨⟨by rw [live, may]; simp, fun in_it => h.nobody (by simpa [may] using in_it), ?_⟩, by simp⟩
    rw [may, files]
    intro k in_it
    rcases List.mem_cons.mp in_it with same | in_it
    · obtain rfl : k = m.files.length := by simpa using same
      exact new
    · exact (h.rests k in_it).more _
  | for_good _ well _ files live may =>
    refine ⟨⟨by rw [live, may]; simp, by rw [may]; simp, ?_⟩, fun _ => ⟨by rw [live, may]; simp, by rw [may]; simp, ?_⟩⟩ <;>
      (rw [may, files]
       intro k in_it
       obtain rfl : k = m.files.length := by simpa using in_it
       first
       | exact new
       | exact ⟨new.1, by simp [live]⟩)

theorem Sound.stops {m m' : Machine} {told : Option Nat} (h : Sound m told) (stops : Stops m m') : Sound m' told := by
  cases stops with
  | killed => exact ⟨h.live, h.nobody, h.rests⟩
  | power_lost chances files live tmp mended left is is' =>
    refine ⟨by simp, fun may => h.nobody ?_, fun k may => ?_⟩
    · obtain rfl : none = live := by simpa using may
      exact is
    · obtain rfl : some k = live := by simpa using may
      obtain ⟨⟨file, there, whole, sure⟩, late⟩ := h.rests k is
      refine ⟨?_, late⟩
      obtain ⟨small, same⟩ := List.getElem?_eq_some_iff.mp there
      have small' : k < files.length := left.length_eq ▸ small
      have now := List.forall₂_iff_get.mp left |>.2 k small small'
      simp only [List.get_eq_getElem, same] at now
      have whole' := now.2.1 sure
      exact ⟨files[k], List.getElem?_eq_getElem small', whole', by rw [now.2.2.2.1]; exact whole'⟩

theorem sound {m : Machine} {told : Option Nat} (h : Happens m told) : Sound m told := by
  induction h with
  | new chances => exact ⟨by simp, by simp, by simp⟩
  | @installed m told at' save m' _ is ih =>
    have left := install_leaves m at' save
    rw [is] at left
    exact (ih.after_install (of_ok left).1).2 rfl
  | @failed m told at' save why m' _ is ih =>
    have left := install_leaves m at' save
    rw [is] at left
    exact (ih.after_install (of_ok left).1).1
  | stops _ stops ih => exact ih.stops stops
  | cleared _ ih => exact ⟨ih.live, ih.nobody, ih.rests⟩

theorem there_is_always_a_whole_save : ThereIsAlwaysAWholeSave := by
  intro m told h
  have h := sound h
  refine ⟨fun n is => ?_, fun last is => ?_⟩
  · obtain ⟨⟨file, there, whole, -⟩, -⟩ := h.rests n (is ▸ h.live)
    exact ⟨file, there, whole⟩
  · have live := h.live
    cases which : m.live with
    | none => rw [which] at live; have := h.nobody live; simp [is] at this
    | some n => rw [which] at live; exact ⟨n, rfl, (h.rests n live).2 last is⟩

theorem installed_is_true : InstalledIsTrue := by
  intro m told at' save m' _ is
  have left := install_leaves m at' save
  rw [is] at left
  cases (of_ok left).1 with
  | begun _ _ file well => obtain ⟨step, why, h⟩ := well; cases h
  | for_good _ well _ files live may =>
    exact ⟨m.files.length, { save := save.val, whole := true, flushed := true, lost := false }, live,
      by rw [files]; simp, rfl, rfl, rfl, may⟩

theorem failed_says_how_far : FailedSaysHowFar := by
  intro m told at' save why m' _ is
  have left := install_leaves m at' save
  rw [is] at left
  cases (of_ok left).1 with
  | nothing _ files live => exact .inl live
  | begun _ _ file well files live => exact .inl live
  | in_place step late _ files live =>
    exact .inr ⟨late, _, { save := save.val, whole := true, flushed := true, lost := false }, live,
      by rw [files]; simp, rfl, rfl⟩
  | for_good _ well _ files live =>
    rcases well with h | h
    · cases h
    · injection h with h
      subst h
      exact .inr ⟨.inr rfl, _, { save := save.val, whole := true, flushed := true, lost := false }, live,
        by rw [files]; simp, rfl, rfl⟩

theorem what_is_read_stays : WhatIsReadStays := by
  intro m save said m' is
  have left := install_leaves m .mended save
  rw [is] at left
  obtain ⟨left, tmp⟩ := of_ok left
  refine ⟨tmp rfl, fun n file there => ?_⟩
  have small := (List.getElem?_eq_some_iff.mp there).1
  cases left with
  | nothing _ files => rw [files]; exact there
  | begun _ _ _ _ files => rw [files, List.getElem?_append_left small]; exact there
  | in_place _ _ _ files => rw [files, List.getElem?_append_left small]; exact there
  | for_good _ _ _ files => rw [files, List.getElem?_append_left small]; exact there

theorem planned (files : recovery.Files) (bak : files.bak.found = .Absent) (crash : files.crash = .Absent)
    (live : files.live.found = .Absent ∨ files.live.found = .Exact) :
    recovery.plan files ⦃ plan => (plan.restored = .Tmp ↔ files.live.found = .Absent ∧ files.tmp.found = .Exact) ∧
      (plan.restored = .Nothing ∨ plan.restored = .Tmp) ∧
      (files.live.found = .Exact ∨ files.tmp.found = .Exact → plan.outcome = .Readable) ⦄ := by
  unfold recovery.plan
  rcases live with live | live <;> cases files.tmp.found <;> cases files.gods <;> cases files.mended <;>
    simp [live, bak, crash]

theorem the_rest_is_finished : TheRestIsFinished := by
  intro m told files h finds
  have live := finds.live
  unfold Finds at live
  have found : (m.live = none ∧ files.live.found = .Absent) ∨ (m.live ≠ none ∧ files.live.found = .Exact) := by
    cases is : m.live with
    | none => left; simpa [is] using live
    | some n =>
      right
      obtain ⟨file, there, whole⟩ := (there_is_always_a_whole_save m told h).1 n is
      simpa [is, there, whole] using live
  obtain ⟨plan, is, tmp, one, readable⟩ :=
    answer (planned files finds.bak finds.crash (by rcases found with h | h <;> simp [h.2]))
  refine ⟨plan, is, fun there => ?_, fun absent => ⟨?_, fun whole => readable (.inr whole)⟩⟩
  · rcases found with h | h
    · exact absurd h.1 there
    · refine ⟨one.resolve_right fun t => ?_, readable (.inl h.2)⟩
      have := (tmp.mp t).1
      rw [h.2] at this
      cases this
  · rcases found with h | h
    · exact ⟨fun t => (tmp.mp t).2, fun whole => tmp.mpr ⟨h.2, whole⟩⟩
    · exact absurd absent h.1

theorem always_answers : AlwaysAnswers := by
  intro m at' save
  obtain ⟨x, is, -⟩ := answer (install_leaves m at' save)
  exact ⟨x, is⟩

end rules.install
