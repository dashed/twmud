import Claims.InstallModel
import Proofs.Install
open Aeneas Aeneas.Std Result WP

namespace rules.install

private abbrev MDisk := model.install.Disk

private theorem shows_start (chances : List Chance) :
    Shows .init
      { files := [], live := none, tmp := none, mended := none,
        live_may := [none], tmp_may := [none], chances }
      none := by
  refine ⟨rfl, rfl, rfl, fun x => ?_, fun x => ?_, fun x => ?_⟩
  · simp [model.install.Disk.init, encode]
  · simp [model.install.Disk.init]
  · simp [model.install.Disk.init]

private theorem then_finish' {α β : Type} {m : Result α} {k : α → Result β} {post : β → Prop}
    (staged : m ⦃ x => k x ⦃ post ⦄ ⦄) : Aeneas.Std.bind m k ⦃ post ⦄ :=
  spec_bind staged (fun _ done => done)

/-- Every newly appended file produced by `install` only has `flushed = true` when `whole = true`. -/
private theorem install_appended_flushed_whole (m : Machine) (at' : Beside) (save : Slice U8) :
    install (disk at') m save ⦃ x =>
      ∀ file, x.2.files = m.files ++ [file] → file.flushed = true → file.whole = true ⦄ := by
  have hlast : ∀ (l : List File) (a b : File), l ++ [a] = l ++ [b] → a = b := by
    intro l a b h
    have := List.append_cancel_left h
    exact (List.cons.inj this).1
  obtain ⟨files, live, tmp, mended, live_may, tmp_may, chances⟩ := m
  cases at'
  all_goals
    unfold install
    apply then_finish'
    simp only [stage, disk, Machine.set_new]
    refine spec_bind (Machine.operation_spec _ _ _) ?_
    rintro ⟨r1, m1⟩ (⟨h, chances, h'⟩ | ⟨h, chances, h' | h' | h'⟩) <;> dsimp only at h h' <;> subst h h'
    rotate_left
    · exact (spec_ok _).mpr ((spec_ok _).mpr (fun file heq _ => by
        have := congrArg List.length heq; simp at this))
    · exact (spec_ok _).mpr ((spec_ok _).mpr (fun file heq hfl => by
        have := hlast files _ file heq; subst this; cases hfl))
    · exact (spec_ok _).mpr ((spec_ok _).mpr (fun file heq _ => by
        have := congrArg List.length heq; simp at this))
    simp only [uncurry_apply_pair]
    refine spec_bind (Machine.operation_spec _ _ _) ?_
    rintro ⟨r2, m2⟩ (⟨h, chances, h'⟩ | ⟨h, chances, h' | h' | h'⟩) <;> dsimp only at h h' <;> subst h h'
    rotate_left
    · exact (spec_ok _).mpr ((spec_ok _).mpr (fun file heq hfl => by
        have := hlast files _ file heq; subst this; cases hfl))
    · simp only [Machine.change_new, Machine.new, at_the_end]
      exact (spec_ok _).mpr ((spec_ok _).mpr (fun file heq hfl => by
        have := hlast files _ file heq; subst this; cases hfl))
    · simp only [Machine.change_new, Machine.new, at_the_end]
      exact (spec_ok _).mpr ((spec_ok _).mpr (fun file heq hfl => by
        have := hlast files _ file heq; subst this; cases hfl))
    simp only [Machine.change_new, Machine.new, at_the_end, uncurry_apply_pair, spec_ok, finish]
    refine spec_bind (Machine.operation_spec _ _ _) ?_
    rintro ⟨r3, m3⟩ (⟨h, chances, h'⟩ | ⟨h, chances, h' | h' | h'⟩) <;> dsimp only at h h' <;> subst h h'
    rotate_left
    · exact (spec_ok _).mpr (fun file heq hfl => by
        have := hlast files _ file heq; subst this; cases hfl)
    · simp only [at_the_end]
      exact (spec_ok _).mpr (fun file heq _ => by
        have := hlast files _ file heq; subst this; rfl)
    · simp only [at_the_end]
      exact (spec_ok _).mpr (fun file heq hfl => by
        have := hlast files _ file heq; subst this; cases hfl)
    simp only [at_the_end, uncurry_apply_pair, Bool.false_or, Bool.not_false, Bool.and_true]
    refine spec_bind (Machine.operation_spec _ _ _) ?_
    rintro ⟨r4, m4⟩ (⟨h, chances, h'⟩ | ⟨h, chances, h' | h' | h'⟩) <;> dsimp only [id] at h h' <;> subst h h'
    rotate_left
    · exact (spec_ok _).mpr (fun file heq _ => by
        have := hlast files _ file heq; subst this; rfl)
    · exact (spec_ok _).mpr (fun file heq _ => by
        have := hlast files _ file heq; subst this; rfl)
    · exact (spec_ok _).mpr (fun file heq _ => by
        have := hlast files _ file heq; subst this; rfl)
    simp only [uncurry_apply_pair]
    refine spec_bind (Machine.operation_spec _ _ _) ?_
    rintro ⟨r5, m5⟩ (⟨h, chances, h'⟩ | ⟨h, chances, h' | h' | h'⟩) <;> dsimp only [id] at h h' <;> subst h h'
    all_goals
      exact (spec_ok _).mpr (fun file heq _ => by
        have := hlast files _ file heq; subst this; rfl)

private theorem append_getElem?_iff {l : List File} {file : File} {n : Nat} {f : File} :
    (l ++ [file])[n]? = some f ↔
      (n < l.length ∧ l[n]? = some f) ∨ (n = l.length ∧ f = file) := by
  constructor
  · intro h
    by_cases hlt : n < l.length
    · rw [List.getElem?_append_left hlt] at h
      exact .inl ⟨hlt, h⟩
    · by_cases heq : n = l.length
      · subst heq
        simp only [List.getElem?_append_right (Nat.le_refl _), Nat.sub_self,
          List.getElem?_cons_zero, Option.some.injEq] at h
        exact .inr ⟨rfl, h.symm⟩
      · rw [List.getElem?_append_right (by omega)] at h
        have hnone : ([file] : List File)[n - l.length]? = none :=
          List.getElem?_eq_none (by simp; omega)
        rw [hnone] at h; cases h
  · rintro (⟨hlt, h⟩ | ⟨rfl, rfl⟩)
    · rwa [List.getElem?_append_left hlt]
    · simp

private theorem append_mem_pred {dset : Set Nat} {l : List File} {file : File} {pred : File → Bool}
    (hbefore : ∀ x, x ∈ dset ↔ ∃ n f, x = n + 1 ∧ l[n]? = some f ∧ pred f = true) :
    ∀ x, (x ∈ if pred file then insert (l.length + 1) dset else dset) ↔
      ∃ n f, x = n + 1 ∧ (l ++ [file])[n]? = some f ∧ pred f = true := by
  intro x
  cases hp : pred file
  · simp only [Bool.false_eq_true, ite_false, hbefore]
    constructor
    · rintro ⟨n, f, rfl, hf, hpf⟩
      have hlt : n < l.length := (List.getElem?_eq_some_iff.mp hf).1
      exact ⟨n, f, rfl, append_getElem?_iff.mpr (.inl ⟨hlt, hf⟩), hpf⟩
    · rintro ⟨n, f, rfl, hf, hpf⟩
      rcases append_getElem?_iff.mp hf with ⟨_, h⟩ | ⟨rfl, rfl⟩
      · exact ⟨n, f, rfl, h, hpf⟩
      · rw [hp] at hpf; cases hpf
  · simp only [ite_true, Set.mem_insert_iff, hbefore]
    constructor
    · rintro (rfl | ⟨n, f, rfl, hf, hpf⟩)
      · exact ⟨l.length, file, rfl, by simp, hp⟩
      · have hlt : n < l.length := (List.getElem?_eq_some_iff.mp hf).1
        exact ⟨n, f, rfl, append_getElem?_iff.mpr (.inl ⟨hlt, hf⟩), hpf⟩
    · rintro ⟨n, f, rfl, hf, hpf⟩
      rcases append_getElem?_iff.mp hf with ⟨_, h⟩ | ⟨rfl, rfl⟩
      · exact .inr ⟨n, f, rfl, h, hpf⟩
      · exact .inl rfl

private theorem step_begun {d : MDisk} {m m' : Machine} {told : Option Nat} {file : File}
    (shows : Shows d m told)
    (hfiles : m'.files = m.files ++ [file])
    (hlive : m'.live = m.live)
    (hmay : m'.live_may = m.live_may)
    (hfw : file.flushed = true → file.whole = true) :
    ∃ d', model.install.Disk.Steps d d' ∧ Shows d' m' told := by
  let d1 : MDisk := { d with count := d.count + 1 }
  have s1 : model.install.Disk.Step d d1 := .open_ d
  have hpos : 0 < d1.count := Nat.succ_pos _
  let d2 : MDisk := { d1 with whole := if file.whole then insert d1.count d1.whole else d1.whole }
  have s2 : model.install.Disk.Step d1 d2 := .write d1 file.whole hpos
  have hcount : d1.count = m.files.length + 1 := by simp [d1, shows.count]
  have hwhole2 : ∀ x, x ∈ d2.whole ↔ ∃ n f, x = n + 1 ∧ m'.files[n]? = some f ∧ f.whole = true := by
    intro x
    rw [hfiles]
    simpa [d2, d1, shows.count] using append_mem_pred (file := file) (pred := File.whole) shows.whole x
  cases hfl : file.flushed
  · refine ⟨d2, Relation.ReflTransGen.tail (Relation.ReflTransGen.single s1) s2,
      ⟨by simp [d2, d1, hfiles, shows.count], by rw [hlive]; exact shows.live, shows.told,
       fun x => by rw [hmay]; exact shows.live_may x, hwhole2, fun x => ?_⟩⟩
    rw [hfiles]
    simpa [d2, d1, hfl] using append_mem_pred (file := file) (pred := File.flushed) shows.flushed x
  · have hw : file.whole = true := hfw hfl
    let d3 : MDisk := { d2 with flushed := insert d1.count d2.flushed }
    have hmem : d2.count ∈ d2.whole := by simp [d2, hw]
    have s3 : model.install.Disk.Step d2 d3 := .flush d2 hpos hmem
    refine ⟨d3, Relation.ReflTransGen.tail (Relation.ReflTransGen.tail (Relation.ReflTransGen.single s1) s2) s3,
      ⟨by simp [d3, d2, d1, hfiles, shows.count], by rw [hlive]; exact shows.live, shows.told,
       fun x => by rw [hmay]; exact shows.live_may x, hwhole2, fun x => ?_⟩⟩
    rw [hfiles]
    simpa [d3, d2, d1, shows.count, hfl] using append_mem_pred (file := file) (pred := File.flushed) shows.flushed x

private theorem step_flushed_file {d : MDisk} {m : Machine} {told : Option Nat} {save : List U8}
    (shows : Shows d m told) :
    let file : File := { save, whole := true, flushed := true, lost := false }
    let d3 : MDisk := { d with
      count := d.count + 1
      whole := insert (d.count + 1) d.whole
      flushed := insert (d.count + 1) d.flushed }
    model.install.Disk.Steps d d3 ∧
    d.count + 1 = m.files.length + 1 ∧
    d3.count ∈ d3.flushed ∧
    (∀ x, x ∈ d3.whole ↔ ∃ n f, x = n + 1 ∧ (m.files ++ [file])[n]? = some f ∧ f.whole = true) ∧
    (∀ x, x ∈ d3.flushed ↔ ∃ n f, x = n + 1 ∧ (m.files ++ [file])[n]? = some f ∧ f.flushed = true) := by
  intro file d3
  let d1 : MDisk := { d with count := d.count + 1 }
  let d2 : MDisk := { d1 with whole := insert d1.count d1.whole }
  have s1 : model.install.Disk.Step d d1 := .open_ d
  have s2 : model.install.Disk.Step d1 d2 := by simpa [d2] using model.install.Disk.Step.write d1 true (Nat.succ_pos _)
  have s3 : model.install.Disk.Step d2 d3 := model.install.Disk.Step.flush d2 (Nat.succ_pos _) (by simp [d2])
  have hcount : d.count + 1 = m.files.length + 1 := by simp [shows.count]
  refine ⟨Relation.ReflTransGen.tail (Relation.ReflTransGen.tail (Relation.ReflTransGen.single s1) s2) s3,
    hcount, by simp [d3], fun x => ?_, fun x => ?_⟩
  · simpa [d3, hcount, file] using append_mem_pred (file := file) (pred := File.whole) shows.whole x
  · simpa [d3, hcount, file] using append_mem_pred (file := file) (pred := File.flushed) shows.flushed x

private theorem alongside_shows {m told d} (along : Alongside m told d) : Shows d m told := by
  cases along with
  | start chances => exact shows_start chances
  | step _ _ _ shows => exact shows

theorem each_step_is_one_of_the_model : EachStepIsOneOfTheModel := by
  intro m told d along
  have shows := alongside_shows along
  refine ⟨shows, fun ev m' told' hdoes => ?_⟩
  cases ev with
  | writeSave at' save =>
    have hleaves := install_leaves m at' save
    have hfw_spec := install_appended_flushed_whole m at' save
    rcases hdoes with ⟨hok, rfl⟩ | ⟨why, herr, rfl⟩
    · rw [hok] at hleaves
      have hleft := (of_ok hleaves).1
      dsimp only at hleft
      cases hleft with
      | begun _ _ _ well _ _ _ =>
        obtain ⟨_, _, hcontra⟩ := well; cases hcontra
      | for_good _ _ _ hfiles hlive hmay =>
        obtain ⟨s123, hcnt, hmem, hwh, hfl⟩ := step_flushed_file (save := save.val) shows
        let d3 : MDisk := { d with
          count := d.count + 1
          whole := insert (d.count + 1) d.whole
          flushed := insert (d.count + 1) d.flushed }
        let d4 : MDisk := { d3 with live := d3.count, live_may := insert d3.count d3.live_may }
        let d5 : MDisk := { d4 with live_may := {d4.live}, told := d4.live }
        have s4 : model.install.Disk.Step d3 d4 := .swap d3 (Nat.succ_pos _) hmem
        have s5 : model.install.Disk.Step d4 d5 := by simpa [d5] using model.install.Disk.Step.flush_folder d4 true
        refine ⟨d5, Relation.ReflTransGen.tail (Relation.ReflTransGen.tail s123 s4) s5,
          ⟨by simp [d5, d4, d3, hcnt, hfiles], by simp [d5, d4, d3, hcnt, hlive, encode],
           by simp [d5, d4, d3, hcnt, hlive, encode], fun x => ?_, by rw [hfiles]; exact hwh,
           by rw [hfiles]; exact hfl⟩⟩
        simp [d5, d4, d3, hcnt, hmay, encode, eq_comm]
    · rw [herr] at hleaves hfw_spec
      have hleft := (of_ok hleaves).1
      have hfw := of_ok hfw_spec
      dsimp only at hleft hfw
      cases hleft with
      | nothing _ hfiles hlive hmay =>
        refine ⟨d, .refl, ⟨by rw [hfiles]; exact shows.count, by rw [hlive]; exact shows.live,
          shows.told, fun x => by rw [hmay]; exact shows.live_may x,
          fun x => by rw [hfiles]; exact shows.whole x,
          fun x => by rw [hfiles]; exact shows.flushed x⟩⟩
      | begun _ _ file _ hfiles hlive hmay =>
        exact step_begun shows hfiles hlive hmay (hfw file hfiles)
      | in_place _ _ _ hfiles hlive hmay =>
        obtain ⟨s123, hcnt, hmem, hwh, hfl⟩ := step_flushed_file (save := save.val) shows
        let d3 : MDisk := { d with
          count := d.count + 1
          whole := insert (d.count + 1) d.whole
          flushed := insert (d.count + 1) d.flushed }
        let d4 : MDisk := { d3 with live := d3.count, live_may := insert d3.count d3.live_may }
        have s4 : model.install.Disk.Step d3 d4 := .swap d3 (Nat.succ_pos _) hmem
        refine ⟨d4, Relation.ReflTransGen.tail s123 s4,
          ⟨by simp [d4, d3, hcnt, hfiles], by simp [d4, d3, hcnt, hlive, encode], shows.told,
           fun x => ?_, by rw [hfiles]; exact hwh, by rw [hfiles]; exact hfl⟩⟩
        simp only [d4, d3, hcnt, hmay, Set.mem_insert_iff, List.mem_cons, shows.live_may x]
        constructor
        · rintro (rfl | ⟨o, ho, rfl⟩)
          · exact ⟨some m.files.length, .inl rfl, rfl⟩
          · exact ⟨o, .inr ho, rfl⟩
        · rintro ⟨o, rfl | ho, rfl⟩
          · exact .inl rfl
          · exact .inr ⟨o, ho, rfl⟩
      | for_good _ _ _ hfiles hlive hmay =>
        obtain ⟨s123, hcnt, hmem, hwh, hfl⟩ := step_flushed_file (save := save.val) shows
        let d3 : MDisk := { d with
          count := d.count + 1
          whole := insert (d.count + 1) d.whole
          flushed := insert (d.count + 1) d.flushed }
        let d4 : MDisk := { d3 with live := d3.count, live_may := insert d3.count d3.live_may }
        let d5 : MDisk := { d4 with live_may := {d4.live}, told := d4.told }
        have s4 : model.install.Disk.Step d3 d4 := .swap d3 (Nat.succ_pos _) hmem
        have s5 : model.install.Disk.Step d4 d5 := by simpa [d5] using model.install.Disk.Step.flush_folder d4 false
        refine ⟨d5, Relation.ReflTransGen.tail (Relation.ReflTransGen.tail s123 s4) s5,
          ⟨by simp [d5, d4, d3, hcnt, hfiles], by simp [d5, d4, d3, hcnt, hlive, encode], shows.told,
           fun x => ?_, by rw [hfiles]; exact hwh, by rw [hfiles]; exact hfl⟩⟩
        simp [d5, d4, d3, hcnt, hmay, encode, eq_comm]
  | stops after =>
    rcases hdoes with ⟨hstops, rfl, rfl⟩
    cases hstops with
    | killed chances =>
      exact ⟨d, .refl, ⟨shows.count, shows.live, shows.told, shows.live_may, shows.whole, shows.flushed⟩⟩
    | power_lost chances files live tmp mended hleft hlive_mem _ =>
      let whole' : Set Nat := { x | ∃ n f, x = n + 1 ∧ files[n]? = some f ∧ f.whole = true }
      have hlive_in : encode live ∈ d.live_may := (shows.live_may (encode live)).mpr ⟨live, hlive_mem, rfl⟩
      have hfl_sub : ∀ x, x ∈ d.flushed → x ∈ whole' := by
        intro x hx
        obtain ⟨n, f, rfl, hf, hfl⟩ := (shows.flushed x).mp hx
        obtain ⟨hn, hfn⟩ := List.getElem?_eq_some_iff.mp hf
        have hn' : n < files.length := hleft.length_eq ▸ hn
        have hrel := (List.forall₂_iff_get.mp hleft).2 n hn hn'
        simp only [List.get_eq_getElem, hfn] at hrel
        exact ⟨n, files[n], rfl, List.getElem?_eq_getElem hn', hrel.2.1 hfl⟩
      have hwh_sub : ∀ x, x ∈ whole' → x ∈ d.whole := by
        rintro x ⟨n, f, rfl, hf, hwh⟩
        obtain ⟨hn', hfn'⟩ := List.getElem?_eq_some_iff.mp hf
        have hn : n < m.files.length := hleft.length_eq.symm ▸ hn'
        have hrel := (List.forall₂_iff_get.mp hleft).2 n hn hn'
        simp only [List.get_eq_getElem, hfn'] at hrel
        exact (shows.whole (n + 1)).mpr ⟨n, m.files[n], rfl, List.getElem?_eq_getElem hn, hrel.2.2.1 hwh⟩
      let d' : MDisk := { d with live := encode live, whole := whole', flushed := whole', live_may := {encode live} }
      refine ⟨d', Relation.ReflTransGen.single (.lose_power d (encode live) whole' hlive_in hfl_sub hwh_sub),
        ⟨shows.count.trans hleft.length_eq, rfl, shows.told, fun x => ?_, fun x => Iff.rfl, fun x => ?_⟩⟩
      · simp [d', eq_comm]
      · simp only [d', whole', Set.mem_ofPred_eq]
        constructor
        · rintro ⟨n, f, rfl, hf, hwh⟩
          obtain ⟨hn', hfn'⟩ := List.getElem?_eq_some_iff.mp hf
          have hn : n < m.files.length := hleft.length_eq.symm ▸ hn'
          have hrel := (List.forall₂_iff_get.mp hleft).2 n hn hn'
          simp only [List.get_eq_getElem, hfn'] at hrel
          exact ⟨n, f, rfl, hf, hrel.2.2.2.1.trans hwh⟩
        · rintro ⟨n, f, rfl, hf, hfl⟩
          obtain ⟨hn', hfn'⟩ := List.getElem?_eq_some_iff.mp hf
          have hn : n < m.files.length := hleft.length_eq.symm ▸ hn'
          have hrel := (List.forall₂_iff_get.mp hleft).2 n hn hn'
          simp only [List.get_eq_getElem, hfn'] at hrel
          exact ⟨n, f, rfl, hf, hrel.2.2.2.1.symm.trans hfl⟩
  | cleared =>
    rcases hdoes with ⟨rfl, rfl⟩
    exact ⟨d, .refl, ⟨shows.count, shows.live, shows.told, shows.live_may, shows.whole, shows.flushed⟩⟩

end rules.install
