import Proofs.Copies
import Proofs.Several
open Aeneas Aeneas.Std Result WP

/-! The aliases: at most 20, and one that is no alias is left out. -/

namespace savefile

theorem Bounded.default (MOST : Usize) : ∃ t : text.Bounded MOST,
    text.Bounded.Insts.CoreDefaultDefault.default MOST = ok t ∧ t.val = [] :=
  ⟨alloc.vec.Vec.new U8, by simp [text.Bounded.Insts.CoreDefaultDefault.default,
    alloc.vec.Vec.Insts.CoreDefaultDefault.default], by simp⟩

theorem Fits.none (most : Nat) : Fits most [] := by simp [Fits]

/-- What an alias is: the word is there and is not the mark, and the line is there. -/
def Alias.Valid (a : record.Alias) : Prop := Fits 255 a.word.val ∧ Fits 255 a.line.val ∧
  a.word.val ≠ [] ∧ a.word.val ≠ [33#u8] ∧ a.line.val ≠ []

/-- Two texts are an alias if both are there and the word is not the mark. -/
theorem Alias.new_is (word line : text.Bounded 255#usize) :
    record.Alias.new word line ⦃ o => o = if word.val = [] ∨ word.val = [33#u8] ∨ line.val = [] then none
      else some { word, line } ⦄ := by
  have mark : (do
      let s ← text.Bounded.as_bytes word
      let i := Slice.len s
      if i = 1#usize then do
        let i1 ← Slice.index_usize s 0#usize
        ok (decide (i1 = 33#u8))
      else ok false) ⦃ b => b = decide (word.val = [33#u8]) ⦄ := by
    simp only [text.Bounded.as_bytes]
    work_out
    split
    · rename_i one
      have one : word.val.length = 1 := by simpa using congrArg UScalar.val one
      obtain ⟨b, hb⟩ := List.length_eq_one_iff.mp one
      step as ⟨b', hb'⟩
      simp [hb', hb]
    · rename_i one
      refine (spec_ok _).mpr ?_
      symm
      simp only [decide_eq_false_iff_not]
      intro is
      exact one (UScalar.eq_of_val_eq (by simp [is]))
  unfold record.Alias.new
  simp only [alloc.vec.Vec.is_empty, text.Bounded.is_empty]
  refine spec_bind (Pₘ := fun s => s = alloc.vec.Vec.deref word) (by simp [text.Bounded.as_bytes]) ?_
  rintro s rfl
  simp only [text.Bounded.as_bytes, bind_ok] at mark
  refine spec_bind mark ?_
  rintro b rfl
  by_cases h1 : word.val = []
  · simp [h1]
  by_cases h2 : word.val = [33#u8]
  · simp [h2]
  by_cases h3 : line.val = []
  · simp [h1, h2, h3]
  simp [h1, h2, h3]

theorem Alias.new_spec (word line : text.Bounded 255#usize) (h : Fits 255 word.val) (h' : Fits 255 line.val) :
    record.Alias.new word line ⦃ o => ∀ a, o = some a → Alias.Valid a ⦄ := by
  refine spec_mono (Alias.new_is word line) ?_
  rintro o rfl a is
  split at is
  · cases is
  · rename_i none
    injection is with is
    subst is
    simp only [not_or] at none
    exact ⟨h, h', none.1, none.2.1, none.2.2⟩

/-- And of what an alias has it makes it again. -/
theorem Alias.again (a : record.Alias) (valid : Alias.Valid a) : record.Alias.new a.word a.line = ok (some a) := by
  obtain ⟨-, -, h1, h2, h3⟩ := valid
  obtain ⟨o, ho, is⟩ := answer (Alias.new_is a.word a.line)
  rw [ho, is, ite_eq_right (by simp [h1, h2, h3])]

/-- At most as many as there may be, and each is one. -/
def Aliases.Valid (t : record.Aliases) : Prop := t.val.length ≤ 20 ∧ ∀ a ∈ t.val, Alias.Valid a

/-- What there is before the file is asked. -/
theorem Alias.before (t : record.Aliases) (n : Usize) (valid : ∀ a ∈ t.val, Alias.Valid a) : ∀ word : text.Bounded 255#usize,
    word.val = [] → (if n ≥ alloc.vec.Vec.len t then ok (word, word) else do
      let a ← alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice record.Alias) t n
      let word2 ← text.Bounded.Insts.CoreCloneClone.clone a.word
      let line1 ← text.Bounded.Insts.CoreCloneClone.clone a.line
      ok (word2, line1)) ⦃ x => Fits 255 x.1.val ∧ Fits 255 x.2.val ∧
        ∀ h : n.val < t.val.length, x = (t.val[n.val].word, t.val[n.val].line) ⦄ := by
  intro word empty
  split
  · rename_i h
    refine (spec_ok _).mpr ⟨by rw [empty]; exact .none _, by rw [empty]; exact .none _, fun h' => ?_⟩
    simp at h
    scalar_tac
  · rename_i h
    have h : n.val < t.val.length := by simp at h; scalar_tac
    refine spec_bind (alloc.vec.Vec.index_usize_spec t n h) ?_
    rintro a rfl
    have := valid _ (List.getElem_mem h)
    simp only [Bounded.clone]
    work_out
    exact (spec_ok _).mpr ⟨this.1, this.2.1, fun _ => rfl⟩

theorem Aliases.nth_safe (t : record.Aliases) (n : Usize) (r : read.Reader) (valid : Aliases.Valid t)
    (small : n.val < 20) (fine : r.Fine) :
    record.Aliases.Insts.SavefilePassList.pass_nth reading t n r ⦃ x => r.To x.2.2 ∧
      (x.1 = .Ok () → Aliases.Valid x.2.1 ∧ x.2.2.left < r.left) ⦄ := by
  unfold record.Aliases.Insts.SavefilePassList.pass_nth
  obtain ⟨empty, default, he⟩ := Bounded.default 255#usize
  simp only [read.Reader.Insts.SavefilePassPassDamageAt.nth, read.Reader.Insts.SavefilePassPassDamageAt.next,
    read.Reader.Insts.SavefilePassPassDamageAt.here, default]
  work_out
  refine spec_bind (Alias.before t n valid.2 empty he) ?_
  rintro ⟨word, line⟩ ⟨fw, fl, -⟩
  dsimp only at fw fl
  work_out
  refine spec_bind (ShortText.good.safe word _ fw fine) ?_
  rintro ⟨result, word', r1⟩ ⟨near1, ok1⟩
  dsimp only at near1 ok1
  cases result with
  | Err e => work_out; exact (spec_ok _).mpr ⟨near1, by simp⟩
  | Ok u =>
    obtain ⟨fw', less1⟩ := ok1 rfl
    work_out
    refine spec_bind (ShortText.good.safe line _ fl (near1.fine fine)) ?_
    rintro ⟨result, line', r2⟩ ⟨near2, ok2⟩
    dsimp only at near2 ok2
    have near : r.To r2 := near1.trans near2
    cases result with
    | Err e => work_out; exact (spec_ok _).mpr ⟨near, by simp⟩
    | Ok u =>
      obtain ⟨fl', less2⟩ := ok2 rfl
      have less : r2.left + 1 < r.left := Nat.lt_of_le_of_lt less2 less1
      have room : r.left ≤ 2 ^ 31 := fine
      work_out
      by_cases h : n ≥ alloc.vec.Vec.len t
      · simp only [h, ite_true]
        have h : t.val.length ≤ n.val := by simp at h; scalar_tac
        refine spec_bind (Alias.new_spec word' line' fw' fl') ?_
        intro o ho
        cases o with
        | none =>
          dsimp only
          refine spec_bind (read.Reader.change_spec r2 _ note.Change.NoAlias (by omega)) ?_
          rintro r3 ⟨file, left⟩
          exact (spec_ok _).mpr ⟨⟨file.trans near.1, by dsimp only; omega⟩, fun _ => ⟨valid, by dsimp only; omega⟩⟩
        | some a =>
          dsimp only
          refine spec_bind (alloc.vec.Vec.push_spec t a (by scalar_tac)) ?_
          intro t' ht
          refine (spec_ok _).mpr ⟨near, fun _ => ⟨⟨by simp [ht]; omega, fun b hb => ?_⟩, by dsimp only; omega⟩⟩
          dsimp only at hb
          rw [ht] at hb
          rcases List.mem_append.mp hb with hb | hb
          · exact valid.2 b hb
          · rw [List.mem_singleton.mp hb]
            exact ho a rfl
      · simp only [h, ite_false]
        exact (spec_ok _).mpr ⟨near, fun _ => ⟨valid, by dsimp only; omega⟩⟩

theorem Aliases.safe : Safe record.Aliases.Insts.SavefilePassPart Aliases.Valid := by
  intro t r valid fine
  simp only [record.Aliases.Insts.SavefilePassPart.pass, read.Reader.Insts.SavefilePassPassDamageAt.here,
    read.Reader.Insts.SavefilePassPassDamageAt.next, record.Aliases.MOST]
  work_out
  refine spec_bind (U8.good.safe _ _ trivial fine) ?_
  rintro ⟨result, count, r1⟩ ⟨near1, ok1⟩
  dsimp only at near1 ok1
  cases result with
  | Err e => work_out; exact (spec_ok _).mpr ⟨near1, by simp⟩
  | Ok u =>
    have less1 : r1.left < r.left := (ok1 rfl).2
    have near1 : r.To r1 := near1
    have room : r.left ≤ 2 ^ 31 := fine
    work_out
    have some (count : Usize) (small : count.val ≤ 20) :=
      all_safe (I := record.Aliases.Insts.SavefilePassList) (fun _ t => Aliases.Valid t) count
        (fun n l r h valid fine => Aliases.nth_safe l n r valid (by omega) fine) t r1 valid (near1.fine fine)
    split
    · rename_i few
      refine spec_mono (some _ (by scalar_tac)) ?_
      rintro ⟨result, t', r2⟩ ⟨near2, ok2⟩
      exact ⟨near1.trans near2, fun h => ⟨(ok2 h).1, by have := (ok2 h).2; dsimp only at this ⊢; omega⟩⟩
    · rename_i many
      refine spec_bind (some 20#usize (by simp)) ?_
      rintro ⟨result, t', r2⟩ ⟨near2, ok2⟩
      dsimp only at near2 ok2
      cases result with
      | Err e => work_out; exact (spec_ok _).mpr ⟨near1.trans near2, by simp⟩
      | Ok u =>
        obtain ⟨valid', less2⟩ := ok2 rfl
        simp at less2
        work_out
        step as ⟨more, _more⟩
        refine spec_bind (read.Reader.change_spec r2 _ (note.Change.LeftOut more) (by omega)) ?_
        rintro r3 ⟨file, left⟩
        exact (spec_ok _).mpr ⟨⟨file.trans (near1.trans near2).1, by dsimp only; omega⟩,
          fun _ => ⟨valid', by dsimp only; omega⟩⟩

theorem Aliases.nth_same (t : record.Aliases) (n : Usize) (small : n.val < t.val.length)
    (valid : Aliases.Valid t) : ∃ bytes,
    Puts (record.Aliases.Insts.SavefilePassList.pass_nth writing t n) t bytes ∧
    Gets (record.Aliases.Insts.SavefilePassList.pass_nth reading (first t n.val) n) (first t (n.val + 1)) bytes := by
  have its := valid.2 _ (List.getElem_mem small)
  obtain ⟨b1, w1, g1⟩ := ShortText.good.same _ its.1
  obtain ⟨b2, w2, g2⟩ := ShortText.good.same _ its.2.1
  obtain ⟨empty, default, he⟩ := Bounded.default 255#usize
  refine ⟨b1 ++ b2, fun w short => ?_, fun r has => ?_⟩
  · unfold record.Aliases.Insts.SavefilePassList.pass_nth
    simp only [write.Writer.Insts.SavefilePassPassTooLongTuple.nth,
      write.Writer.Insts.SavefilePassPassTooLongTuple.next,
      write.Writer.Insts.SavefilePassPassTooLongTuple.here, default]
    work_out
    refine spec_bind (Alias.before t n valid.2 empty he) ?_
    rintro ⟨word, line⟩ ⟨-, -, is⟩
    obtain ⟨rfl, rfl⟩ := Prod.mk.inj (is small)
    work_out
    refine spec_bind (w1 w short) ?_
    rintro ⟨result, word', wr1⟩ h
    cases result with
    | Err e => work_out; simp
    | Ok u =>
      obtain ⟨is1, file1, short1⟩ := h rfl
      dsimp only at is1 file1 short1
      subst is1
      work_out
      refine spec_bind (w2 wr1 short1) ?_
      rintro ⟨result, line', wr2⟩ h
      cases result with
      | Err e => work_out; simp
      | Ok u =>
        obtain ⟨is2, file2, short2⟩ := h rfl
        dsimp only at is2 file2 short2
        subst is2
        have : ¬ (n ≥ alloc.vec.Vec.len t) := by simp; scalar_tac
        work_out
        simp only [this, ite_false]
        exact (spec_ok _).mpr fun _ => ⟨rfl, by rw [file2, file1]; simp, short2⟩
  · unfold record.Aliases.Insts.SavefilePassList.pass_nth
    simp only [read.Reader.Insts.SavefilePassPassDamageAt.nth, read.Reader.Insts.SavefilePassPassDamageAt.next,
      read.Reader.Insts.SavefilePassPassDamageAt.here, default]
    work_out
    refine spec_bind (Alias.before (first t n.val) n (fun a h => valid.2 a (by
      rw [first_val] at h; exact List.mem_of_mem_take h)) empty he) ?_
    rintro ⟨word, line⟩ -
    work_out
    refine spec_bind (g1 word trivial _ has.first) ?_
    rintro ⟨result, word', r1⟩ ⟨h, h', after1⟩
    dsimp only at h h' after1
    subst h h'
    work_out
    refine spec_bind (g2 line trivial _ (read.Reader.Has.next (r' := r1) has after1)) ?_
    rintro ⟨result, line', r2⟩ ⟨h, h', after2⟩
    dsimp only at h h' after2
    subst h h'
    have : n ≥ alloc.vec.Vec.len (first t n.val) := by simp
    work_out
    simp only [this, ite_true, Alias.again _ its]
    work_out
    refine spec_bind (alloc.vec.Vec.push_spec (first t n.val) _ (by simp; scalar_tac)) ?_
    intro t' ht
    refine (spec_ok _).mpr ⟨rfl, ?_, ?_⟩
    · apply alloc.vec.Vec.ext
      rw [ht, first_val, first_val, List.take_add_one, List.getElem?_eq_getElem small]
      rfl
    · rw [List.length_append]
      exact after1.trans after2

theorem Aliases.same (t : record.Aliases) (valid : Aliases.Valid t) :
    Same record.Aliases.Insts.SavefilePassPart t (fun _ => t) (fun s => s.val = []) := by
  have most := valid.1
  obtain ⟨count, writes, reads⟩ := U8.good.same (UScalar.cast .U8 (alloc.vec.Vec.len t)) trivial
  have long : (core.convert.num.FromUsizeU8.from (UScalar.cast .U8 (alloc.vec.Vec.len t))).val = t.val.length := by
    simp [UScalar.cast_val_eq, UScalarTy.numBits]
    omega
  obtain ⟨bytes, puts, gets⟩ := all_same (I := record.Aliases.Insts.SavefilePassList) (S := Unit) (From := Any)
      (core.convert.num.FromUsizeU8.from (UScalar.cast .U8 (alloc.vec.Vec.len t))) (fun _ => t)
      (fun _ => first t) fun k small => by
    obtain ⟨bytes, puts, gets⟩ := Aliases.nth_same t k (by omega) valid
    exact ⟨bytes, puts, fun _ _ => gets⟩
  have few : core.convert.num.FromUsizeU8.from (UScalar.cast .U8 (alloc.vec.Vec.len t)) ≤ 20#usize := by
    scalar_tac
  refine ⟨count ++ bytes, fun w short => ?_, fun s empty r has => ?_⟩
  · simp only [record.Aliases.Insts.SavefilePassPart.pass,
      write.Writer.Insts.SavefilePassPassTooLongTuple.next,
      write.Writer.Insts.SavefilePassPassTooLongTuple.here, record.Aliases.MOST]
    work_out
    refine spec_bind (writes w short) ?_
    rintro ⟨result, count', w1⟩ h
    cases result with
    | Err e => work_out; simp
    | Ok u =>
      obtain ⟨is1, file1, short1⟩ := h rfl
      dsimp only at is1 file1 short1
      subst is1
      work_out
      simp only [few, ite_true]
      refine spec_mono (puts w1 short1) ?_
      rintro ⟨result, t', w2⟩ h is
      obtain ⟨is2, file2, short2⟩ := h is
      exact ⟨is2, by rw [file2, file1]; simp, short2⟩
  · obtain rfl := first_none empty t
    simp only [record.Aliases.Insts.SavefilePassPart.pass, read.Reader.Insts.SavefilePassPassDamageAt.here,
      read.Reader.Insts.SavefilePassPassDamageAt.next, record.Aliases.MOST]
    work_out
    refine spec_bind (reads _ trivial _ has.first) ?_
    rintro ⟨result, count', r1⟩ ⟨h, h', after1⟩
    dsimp only at h h' after1
    subst h h'
    work_out
    simp only [few, ite_true]
    refine spec_mono (gets () trivial r1 (read.Reader.Has.next (r' := r1) has after1)) ?_
    rintro ⟨result, t', r2⟩ ⟨h, h', after2⟩
    refine ⟨h, h'.trans (first_all t (by omega)), ?_⟩
    rw [List.length_append]
    exact after1.trans after2

theorem Aliases.good : Good record.Aliases.Insts.SavefilePassPart Aliases.Valid (fun s => s.val = []) :=
  ⟨Aliases.safe, Aliases.same⟩

end savefile
