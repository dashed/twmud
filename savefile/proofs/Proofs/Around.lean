import Proofs.Written
open Aeneas Aeneas.Std Result WP

/-! What the reader does around the parts: the header, where each part begins, in which order they are,
what no part has read, and whether we would write the same file. -/

namespace savefile

/-- A part may begin anywhere, also before the end of the last one. So for each there are as many
notes as for a whole file. -/
theorem section_safe {T : Type} {I : pass.Part T} {V : T → Prop} (safe : Safe I V) (r : read.Reader)
    (which : note.Section) (offset : I32) (t : T) (valid : V t)
    (room : r.notes.val.length + 2 * r.file.val.length ≤ 2 ^ 31) :
    read.Reader.section I r which offset t ⦃ x => x.2.1.file = r.file ∧
      x.2.1.notes.val.length ≤ r.notes.val.length + 2 * r.file.val.length ∧ ∀ s, x.1 = .Ok s → V x.2.2 ⦄ := by
  unfold read.Reader.section note.At.start
  work_out
  generalize IScalar.hcast .Usize offset = offset
  refine spec_bind (safe t _ valid (by simp only [read.Reader.Fine, read.Reader.left]; omega)) ?_
  rintro ⟨result, t', r'⟩ ⟨⟨file, near⟩, ok'⟩
  dsimp only at file near ok'
  have notes : r'.notes.val.length ≤ r.notes.val.length + 2 * r.file.val.length := by
    simp only [read.Reader.left] at near
    omega
  cases result with
  | Err e => work_out; exact (spec_ok _).mpr ⟨file, notes, by simp⟩
  | Ok u => work_out; exact (spec_ok _).mpr ⟨file, notes, fun _ _ => (ok' rfl).1⟩

theorem header_safe (r : read.Reader) (fine : r.Fine) : read.header r ⦃ x => r.To x.2 ∧
    ∀ h, x.1 = .Ok h → x.2.left < r.left ⦄ := by
  have in_header (before : Usize) (field : Str) (problem : note.Problem) (small : before.val ≤ 4) :
      read.in_header before field problem ⦃ _ => True ⦄ := by
    unfold read.in_header note.At.header note.At.start
    step as ⟨i, hi⟩
  have begins (before : Usize) (field : Str) (offset : I32) (small : before.val ≤ 4) :
      read.begins before field offset ⦃ _ => True ⦄ := by
    unfold read.begins
    split
    · refine spec_bind (in_header before field _ small) ?_
      intro d _
      exact (spec_ok _).mpr trivial
    · exact (spec_ok _).mpr trivial
  unfold read.header Header.Insts.CoreDefaultDefault.default
  work_out
  refine spec_bind (Header.good.safe _ r trivial fine) ?_
  rintro ⟨result, h, r1⟩ ⟨near, less⟩
  dsimp only at near less
  cases result with
  | Err e => work_out; exact (spec_ok _).mpr ⟨near, by simp⟩
  | Ok u =>
    replace less := (less rfl).2
    work_out
    split
    · refine spec_bind (in_header _ _ _ (by simp)) fun d _ => (spec_ok _).mpr ⟨near, by simp⟩
    · split
      · refine spec_bind (in_header _ _ _ (by simp)) fun d _ => (spec_ok _).mpr ⟨near, by simp⟩
      · refine spec_bind (begins _ _ _ (by simp)) ?_
        rintro (_ | _) -
        · work_out
          refine spec_bind (begins _ _ _ (by simp)) ?_
          rintro (_ | _) -
          · work_out
            refine spec_bind (begins _ _ _ (by simp)) ?_
            rintro (_ | _) - <;> work_out <;> exact (spec_ok _).mpr ⟨near, fun _ _ => less⟩
          · work_out; exact (spec_ok _).mpr ⟨near, by simp⟩
        · work_out; exact (spec_ok _).mpr ⟨near, by simp⟩

theorem parts_safe (r : read.Reader) (h : Header) (s : Save) (valid : Save.Valid s)
    (short : r.file.val.length ≤ 16777216) (room : r.notes.val.length ≤ 2 ^ 26) :
    read.parts r h s ⦃ x => x.2.1.notes.val.length ≤ 2 ^ 28 ∧ ∀ a, x.1 = .Ok a → Save.Valid x.2.2 ⦄ := by
  unfold read.parts
  refine spec_bind (section_safe Character.good.safe r _ _ _ valid.1 (by omega)) ?_
  rintro ⟨result, r1, c⟩ ⟨file1, notes1, ok1⟩
  dsimp only at file1 notes1 ok1
  cases result with
  | Err e => work_out; exact (spec_ok _).mpr ⟨by dsimp only; omega, by simp⟩
  | Ok s1 =>
    work_out
    refine spec_bind (section_safe Items.good.safe r1 _ _ _ valid.2.1 (by rw [file1]; omega)) ?_
    rintro ⟨result, r2, i⟩ ⟨file2, notes2, ok2⟩
    dsimp only at file2 notes2 ok2
    rw [file1] at file2 notes2
    cases result with
    | Err e => work_out; exact (spec_ok _).mpr ⟨by dsimp only; omega, by simp⟩
    | Ok s2 =>
      work_out
      refine spec_bind (section_safe Aliases.good.safe r2 _ _ _ valid.2.2 (by rw [file2]; omega)) ?_
      rintro ⟨result, r3, a⟩ ⟨file3, notes3, ok3⟩
      dsimp only at file3 notes3 ok3
      rw [file2] at notes3
      cases result with
      | Err e => work_out; exact (spec_ok _).mpr ⟨by dsimp only; omega, by simp⟩
      | Ok s3 =>
        work_out
        exact (spec_ok _).mpr ⟨by dsimp only; omega, fun _ _ => ⟨ok1 _ rfl, ok2 _ rfl, ok3 _ rfl⟩⟩

/-- They are put in order in three rounds of three steps. -/
theorem in_order_safe (parts : Array read.Stretch 4#usize) : read.in_order parts ⦃ _ => True ⦄ := by
  have round (parts : Array read.Stretch 4#usize) (n : Usize) :
      read.in_order_loop0_loop0 parts n ⦃ _ => True ⦄ := by
    unfold read.in_order_loop0_loop0
    apply loop.spec_decr_nat (measure := fun (_, n) => 3 - n.val) (inv := fun _ => True)
    · rintro ⟨parts, n⟩ -
      dsimp only
      unfold read.in_order_loop0_loop0.body
      by_cases h : n < 3#usize
      · simp only [h, ite_true]
        have h : n.val < 3 := by scalar_tac
        step as ⟨i, hi⟩
        refine spec_bind (Array.index_usize_spec parts i (by simp; omega)) ?_
        intro s _
        refine spec_bind (Array.index_usize_spec parts n (by simp; omega)) ?_
        intro s1 _
        refine spec_bind (Pₘ := fun _ => True) ?_ ?_
        · split
          · work_out
            simp only [Array.to_slice_mut]
            work_out
            have : Inhabited read.Stretch := ⟨s⟩
            refine spec_bind (core.slice.Slice.swap_spec _ n i (by simp; omega) (by simp; omega)) ?_
            intro s3 _
            exact (spec_ok _).mpr trivial
          · exact (spec_ok _).mpr trivial
        · intro parts1 _
          exact (spec_ok _).mpr (by dsimp only; omega)
      · simp only [h, ite_false]
        exact (spec_ok _).mpr trivial
    · trivial
  unfold read.in_order read.in_order_loop0
  apply loop.spec_decr_nat (measure := fun (_, n) => (3 - n.val).toNat) (inv := fun _ => True)
  · rintro ⟨parts, n⟩ -
    dsimp only
    unfold read.in_order_loop0.body
    by_cases h : n < 3#i32
    · simp only [h, ite_true]
      have h : n.val < 3 := by scalar_tac
      refine spec_bind (round parts 0#usize) ?_
      intro parts1 _
      step as ⟨i, hi⟩
      omega
    · simp only [h, ite_false]
      exact (spec_ok _).mpr trivial
  · trivial

/-- Each of them can say once that something before it was not read. -/
theorem gap_safe (which : note.Section) (last start : Usize) (notes : alloc.vec.Vec note.Note)
    (room : notes.val.length < 2 ^ 31) :
    read.gap which last start notes ⦃ v => v.val.length ≤ notes.val.length + 1 ⦄ := by
  unfold read.gap note.At.start
  split
  · work_out
    step as ⟨i, hi⟩
    refine spec_mono (alloc.vec.Vec.push_spec notes _ (by scalar_tac)) fun v hv => ?_
    rw [hv]
    simp
  · exact (spec_ok _).mpr (by omega)

theorem not_read_safe (parts : Array read.Stretch 4#usize) (all : Usize) (notes : alloc.vec.Vec note.Note)
    (room : notes.val.length ≤ 2 ^ 28) : read.not_read parts all notes ⦃ _ => True ⦄ := by
  unfold read.not_read read.not_read_loop
  have ends : loop (fun (notes1, end1, n1) => read.not_read_loop.body parts notes1 end1 n1)
      (notes, 0#usize, 0#usize) ⦃ x => x.1.val.length ≤ notes.val.length + 4 ⦄ := by
    apply loop.spec_decr_nat (measure := fun (_, _, n) => 4 - n.val)
      (inv := fun (v, _, n) => n.val ≤ 4 ∧ v.val.length ≤ notes.val.length + n.val)
    · rintro ⟨v, last, n⟩ ⟨small, long⟩
      dsimp only
      unfold read.not_read_loop.body
      by_cases h : n < 4#usize
      · simp only [h, ite_true]
        have h : n.val < 4 := by scalar_tac
        refine spec_bind (Array.index_usize_spec parts n (by simp; omega)) ?_
        intro part _
        refine spec_bind (gap_safe _ _ _ v (by omega)) ?_
        intro v' long'
        refine spec_bind (Pₘ := fun _ => True) (by split <;> exact (spec_ok _).mpr trivial) ?_
        intro last' _
        step as ⟨n', hn⟩
        refine ⟨by omega, by omega, by omega⟩
      · simp only [h, ite_false]
        exact (spec_ok _).mpr (by dsimp only; omega)
    · exact ⟨by simp, by simp⟩
  refine spec_bind ends ?_
  rintro ⟨v, last⟩ long
  exact spec_mono (gap_safe _ _ _ v (by dsimp only at long; omega)) fun _ _ => trivial

theorem section_at_safe (parts : Array read.Stretch 4#usize) (offset : Usize) :
    read.section_at parts offset ⦃ _ => True ⦄ := by
  unfold read.section_at read.section_at_loop
  apply loop.spec_decr_nat (measure := fun (_, n) => 4 - n.val) (inv := fun _ => True)
  · rintro ⟨which, n⟩ -
    dsimp only
    unfold read.section_at_loop.body
    by_cases h : n < 4#usize
    · simp only [h, ite_true]
      have h : n.val < 4 := by scalar_tac
      refine spec_bind (Array.index_usize_spec parts n (by simp; omega)) ?_
      intro s _
      refine spec_bind (Pₘ := fun _ => True) (by split <;> exact (spec_ok _).mpr trivial) ?_
      intro which' _
      step as ⟨n', hn⟩
      omega
    · simp only [h, ite_false]
      exact (spec_ok _).mpr trivial
  · trivial

/-- So many bytes are the same, and if all are, then it is all. -/
theorem same_spec (one other : Slice U8) : read.same one other ⦃ n => n.val ≤ one.val.length ∧
    n.val ≤ other.val.length ∧ one.val.take n.val = other.val.take n.val ∧
    (one.val = other.val → n.val = one.val.length) ⦄ := by
  unfold read.same read.same_loop
  apply loop.spec_decr_nat (measure := fun n => one.val.length - n.val)
    (inv := fun n => n.val ≤ one.val.length ∧ n.val ≤ other.val.length ∧
      one.val.take n.val = other.val.take n.val)
  · rintro n ⟨there, there', is⟩
    unfold read.same_loop.body
    by_cases h : n < Slice.len one
    · have h1 : n.val < one.val.length := by simp at h; scalar_tac
      by_cases h' : n < Slice.len other
      · simp only [h, h', ite_true]
        have h2 : n.val < other.val.length := by simp at h'; scalar_tac
        refine spec_bind (Slice.index_usize_spec one n h1) ?_
        rintro a ha
        refine spec_bind (Slice.index_usize_spec other n h2) ?_
        rintro b hb
        split
        · rename_i ab
          step as ⟨n', hn⟩
          refine ⟨by omega, by omega, ?_, by omega⟩
          rw [hn, List.take_add_one, List.take_add_one, is, List.getElem?_eq_getElem h1,
            List.getElem?_eq_getElem h2]
          try simp only [getElem!_pos, h1, h2] at ha hb
          simp_all
        · rename_i ab
          refine (spec_ok _).mpr ⟨there, there', is, fun all => ?_⟩
          refine absurd ?_ ab
          try simp only [getElem!_pos, h1, h2] at ha hb
          simp_all
      · simp only [h, h', ite_true, ite_false]
        refine (spec_ok _).mpr ⟨there, there', is, fun all => ?_⟩
        have : ¬ n.val < other.val.length := by simp at h'; scalar_tac
        rw [all] at h1
        exact absurd h1 this
    · simp only [h, ite_false]
      exact (spec_ok _).mpr ⟨there, there', is, fun _ => by simp at h; scalar_tac⟩
  · exact ⟨by simp, by simp, by simp⟩

/-- There is a note, unless what we write of the save is this file. -/
theorem unusual_spec (file : Slice U8) (save : Save) (parts : Array read.Stretch 4#usize)
    (notes : alloc.vec.Vec note.Note) (valid : Save.Valid save) (none : notes.val.length = 0)
    (some : 0 < file.val.length) : read.unusual file save parts notes ⦃ v =>
      ((∃ again, write.write save = ok (.Ok again) ∧ again.val = file.val) → v = notes) ∧
      (v.val = [] → ∃ again, write.write save = ok (.Ok again) ∧ again.val = file.val) ⦄ := by
  obtain ⟨r, is, -⟩ := answer (write_answers save valid)
  unfold read.unusual
  rw [is]
  work_out
  refine spec_bind (Pₘ := fun x => ((∃ again, r = .Ok again ∧ again.val = file.val) → x.1.val = file.val.length ∧
      x.2.val = file.val.length) ∧ (file.val.length ≤ x.1.val → x.2.val ≤ x.1.val →
      ∃ again, r = .Ok again ∧ again.val = file.val)) ?_ ?_
  · cases r with
    | Err e =>
    refine (spec_ok _).mpr ⟨by simp, fun h => ?_⟩
    have h : file.val.length ≤ 0 := by simpa using h
    omega
    | Ok again =>
      dsimp only
      refine spec_bind (same_spec _ _) ?_
      rintro n ⟨most, most', begin, all⟩
      simp only [deref_val] at most begin all
      refine (spec_ok _).mpr ⟨?_, fun h h' => ⟨again, rfl, ?_⟩⟩
      · rintro ⟨_, h, h'⟩
        injection h with h
        subst h
        exact ⟨by rw [all h', h'], by simp [h']⟩
      · simp only [alloc.vec.Vec.len_val] at h h'
        rwa [List.take_of_length_le (by omega), List.take_of_length_le (by omega)] at begin
  · rintro ⟨kept, length⟩ ⟨usual, back⟩
    dsimp only at usual back
    have say : (do
        let s ← read.section_at parts kept
        let «at» ← note.At.start s kept
        alloc.vec.Vec.push notes ({ «at», change := note.Change.Unusual } : note.Note)) ⦃ v => v.val ≠ [] ⦄ := by
      refine spec_bind (section_at_safe parts kept) ?_
      intro s _
      unfold note.At.start
      work_out
      exact spec_mono (alloc.vec.Vec.push_spec notes _ (by rw [none]; scalar_tac)) fun v hv => by simp [hv]
    simp only [ok.injEq]
    work_out
    split
    · rename_i less
      exact spec_mono say fun v hv => ⟨fun h => by have := usual h; scalar_tac, fun h => absurd h hv⟩
    · split
      · rename_i less
        exact spec_mono say fun v hv => ⟨fun h => by have := usual h; scalar_tac, fun h => absurd h hv⟩
      · refine (spec_ok _).mpr ⟨fun _ => rfl, fun _ => back (by scalar_tac) (by scalar_tac)⟩

end savefile
