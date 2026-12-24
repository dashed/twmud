import Claims.Save
import Proofs.Numbers
open Aeneas Aeneas.Std Result WP

/-! What is yes or no, and texts. -/

namespace savefile

/-! ## Yes or no -/

theorem Bool.safe : Safe Bool.Insts.SavefilePassPart Any := by
  intro t r _ fine
  simp only [Bool.Insts.SavefilePassPart.pass, read.Reader.Insts.SavefilePassPassDamageAt.here]
  work_out
  refine spec_bind (U8.reads _ r) ?_
  rintro ⟨result, byte, r'⟩ (⟨there, after, h⟩ | ⟨-, h, d, h'⟩)
  · dsimp only at h there after ⊢
    subst h
    work_out
    have two := after.left_eq there
    by_cases odd : byte > 1#u8
    · simp only [odd, ite_true]
      have := read.Reader.change_spec r' r.at (note.Change.OddYes byte)
        (Nat.lt_of_lt_of_le (by omega) fine)
      refine spec_bind this ?_
      rintro r'' ⟨file, left⟩
      exact (spec_ok _).mpr ⟨⟨file.trans after.1, by dsimp only; omega⟩, fun _ => ⟨trivial, by dsimp only; omega⟩⟩
    · simp only [odd, ite_false]
      exact (spec_ok _).mpr ⟨after.to, fun _ => ⟨trivial, by dsimp only; omega⟩⟩
  · dsimp only at h h' ⊢
    subst h h'
    work_out
    simp [read.Reader.To.refl]

theorem Bool.same (t : Bool) : Same Bool.Insts.SavefilePassPart t (fun _ => t) Any 1 := by
  obtain ⟨bytes, few, writes, reads⟩ := U8.good.same (core.convert.num.FromU8Bool.from t) trivial
  have small : ¬ core.convert.num.FromU8Bool.from t > 1#u8 := by cases t <;> decide
  have is : (core.convert.num.FromU8Bool.from t != 0#u8) = t := by cases t <;> decide
  refine ⟨bytes, few, ?_, ?_⟩
  · intro w short
    simp only [Bool.Insts.SavefilePassPart.pass, write.Writer.Insts.SavefilePassPassTooLongTuple.here]
    work_out
    refine spec_bind (writes w short) ?_
    rintro ⟨result, byte, w'⟩ h
    cases result with
    | Err e => no_room h.2
    | Ok u =>
      obtain ⟨rfl, file, short'⟩ := h.1 rfl
      work_out
      simp only [small, ite_false]
      exact (spec_ok _).mpr ⟨fun _ => ⟨is, file, short'⟩, by simp⟩
  · intro s _ r has
    simp only [Bool.Insts.SavefilePassPart.pass, read.Reader.Insts.SavefilePassPassDamageAt.here]
    work_out
    refine spec_bind (reads _ trivial r has) ?_
    rintro ⟨result, byte, r'⟩ ⟨rfl, rfl, after⟩
    work_out
    simp only [small, ite_false]
    exact (spec_ok _).mpr ⟨rfl, is, after⟩

theorem Bool.good : Good Bool.Insts.SavefilePassPart Any Any fun _ => 1 := ⟨Bool.safe, fun t _ => Bool.same t⟩

/-! ## Texts -/

theorem fitting_spec (bytes : Slice U8) (most : Usize) :
    text.fitting bytes most ⦃ k => k.val ≤ bytes.val.length ∧ Fits most.val (bytes.val.take k.val) ∧
      (Fits most.val bytes.val → k.val = bytes.val.length) ⦄ := by
  unfold text.fitting text.fitting_loop
  apply loop.spec_decr_nat (measure := fun k => bytes.val.length - k.val)
    (inv := fun k => k.val ≤ bytes.val.length ∧ Fits most.val (bytes.val.take k.val))
  · intro k ⟨there, fits⟩
    unfold text.fitting_loop.body
    by_cases h : k < most
    · by_cases h' : k < Slice.len bytes
      · simp only [h, h', ite_true]
        step as ⟨b, hb⟩
        have at' : k.val < bytes.val.length := by scalar_tac
        by_cases zero : b = 0#u8
        · simp only [zero, bne_self_eq_false, Bool.false_eq_true, ite_false]
          refine (spec_ok _).mpr ⟨there, fits, fun all => ?_⟩
          exact absurd (by rw [← hb, zero]) (all.2 _ (List.getElem_mem at'))
        · simp only [bne_iff_ne, ne_eq, zero, not_false_eq_true, ite_true]
          step as ⟨k', hk⟩
          refine ⟨by scalar_tac, ⟨by simp; scalar_tac, ?_⟩, by scalar_tac⟩
          rw [hk, List.take_add_one, List.getElem?_eq_getElem at']
          intro x hx
          rcases List.mem_append.mp hx with hx | hx
          · exact fits.2 x hx
          · simp at hx; rw [hx, ← hb]; exact zero
      · simp only [h, h', ite_true, ite_false]
        exact (spec_ok _).mpr ⟨there, fits, fun _ => by scalar_tac⟩
    · simp only [h, ite_false]
      exact (spec_ok _).mpr ⟨there, fits, fun all => by have := all.1; scalar_tac⟩
  · exact ⟨by simp, by simp [Fits]⟩

theorem cut_spec (MOST : Usize) (bytes : Slice U8) :
    text.Bounded.cut MOST bytes ⦃ x => Fits MOST.val x.1.val ∧ x.2.val ≤ bytes.val.length ∧
      (Fits MOST.val bytes.val → x.1.val = bytes.val ∧ x.2 = 0#usize) ⦄ := by
  unfold text.Bounded.cut
  refine spec_bind (fitting_spec bytes MOST) ?_
  rintro k ⟨there, fits, all⟩
  step as ⟨s, hs⟩
  step as ⟨v, hv⟩
  step as ⟨lost, hl⟩
  have is : v.val = bytes.val.take k.val := by
    rw [hv] at hs
    simp [List.slice] at hs
    exact hs
  rw [is]
  refine ⟨fits, by scalar_tac, fun h => ?_⟩
  have := all h
  exact ⟨by rw [this, List.take_length], by scalar_tac⟩

/-- What comes after the length, for both kinds of texts. -/
theorem bounded_safe {MOST : Usize} (t : text.Bounded MOST) (n : Usize) (r : read.Reader)
    (fine : r.Fine) : pass.bounded reading t n r ⦃ x => r.To x.2.2 ∧
      (x.1 = .Ok () → Fits MOST.val x.2.1.val) ⦄ := by
  unfold pass.bounded text.Bounded.as_bytes
  simp only [read.Reader.Insts.SavefilePassPassDamageAt.here]
  work_out
  step as ⟨old, _ho⟩
  refine spec_bind (read.Reader.run_spec r n old) ?_
  rintro ⟨result, r', v⟩ (⟨there, after, h, is⟩ | ⟨-, h, d, h'⟩)
  · dsimp only at h there after is ⊢
    subst h
    work_out
    refine spec_bind (cut_spec MOST (alloc.vec.Vec.deref v)) ?_
    rintro ⟨kept, lost⟩ ⟨fits, some, -⟩
    simp only [deref_val] at fits some
    work_out
    have left := after.left_eq there
    have long : v.val.length = n.val := by rw [is]; simp; omega
    by_cases cut : lost > 0#usize
    · simp only [cut, ite_true]
      have : 1 ≤ n.val := by scalar_tac
      refine spec_bind (read.Reader.change_spec r' r.at (note.Change.TextCut lost)
        (Nat.lt_of_lt_of_le (by omega) fine)) ?_
      rintro r'' ⟨file, left'⟩
      exact (spec_ok _).mpr ⟨⟨file.trans after.1, by dsimp only; omega⟩, fun _ => fits⟩
    · simp only [cut, ite_false]
      exact (spec_ok _).mpr ⟨after.to, fun _ => fits⟩
  · dsimp only at h h' ⊢
    subst h h'
    work_out
    exact (spec_ok _).mpr ⟨.refl _, by simp⟩

theorem bounded_reads {MOST : Usize} (s t : text.Bounded MOST) (n : Usize) (fits : Fits MOST.val t.val)
    (long : n.val = t.val.length) (r : read.Reader) (has : r.Has t.val) :
    pass.bounded reading s n r ⦃ x => x.1 = .Ok () ∧ x.2.1 = t ∧ r.After t.val.length x.2.2 ⦄ := by
  unfold pass.bounded text.Bounded.as_bytes
  simp only [read.Reader.Insts.SavefilePassPassDamageAt.here]
  work_out
  step as ⟨old, _ho⟩
  obtain ⟨there, is'⟩ := has.is
  refine spec_bind (read.Reader.run_spec r n old) ?_
  rintro ⟨result, r', v⟩ (⟨-, after, h, is⟩ | ⟨far, -⟩)
  · dsimp only at h after is ⊢
    subst h
    work_out
    rw [long, is'] at is
    refine spec_bind (cut_spec MOST (alloc.vec.Vec.deref v)) ?_
    rintro ⟨kept, lost⟩ ⟨-, -, all⟩
    simp only [deref_val, is] at all
    work_out
    obtain ⟨same, none⟩ := all fits
    have : ¬ lost > 0#usize := by rw [none]; decide
    simp only [this, ite_false]
    exact (spec_ok _).mpr ⟨rfl, alloc.vec.Vec.ext _ _ same, by rw [← long]; exact after⟩
  · omega

theorem bounded_writes {MOST : Usize} (t : text.Bounded MOST) (n : Usize) (fits : Fits MOST.val t.val)
    (long : n.val = t.val.length) (w : write.Writer) (short : w.file.val.length ≤ 16777216) :
    pass.bounded writing t n w ⦃ x => (x.1 = .Ok () →
      x.2.1 = t ∧ x.2.2.file.val = w.file.val ++ t.val ∧ x.2.2.file.val.length ≤ 16777216) ∧
      (x.1 ≠ .Ok () → 16777216 < w.file.val.length + t.val.length) ⦄ := by
  unfold pass.bounded text.Bounded.as_bytes
  simp only [write.Writer.Insts.SavefilePassPassTooLongTuple.here,
    write.Writer.Insts.SavefilePassPassTooLongTuple.run]
  work_out
  step as ⟨old, ho⟩
  have is : old.val = t.val := by simpa using (congrArg (fun s : Slice U8 => s.val) ho).symm
  have : n = old.len := by
    apply UScalar.eq_of_val_eq
    rw [long, ← is]
    simp
  simp only [this, massert, ite_true]
  work_out
  refine spec_bind (write.Writer.add_spec w _ short) ?_
  rintro ⟨result, w'⟩ ⟨h, full⟩
  cases result with
  | Err e => work_out; exact (spec_ok _).mpr ⟨by simp, fun _ => by simpa [is] using full (by simp)⟩
  | Ok u =>
    obtain ⟨file, short'⟩ := h rfl
    work_out
    refine spec_bind (cut_spec MOST (alloc.vec.Vec.deref old)) ?_
    rintro ⟨kept, lost⟩ ⟨-, -, all⟩
    simp only [deref_val] at all
    work_out
    obtain ⟨same, none⟩ := all (by simpa [is] using fits)
    have : ¬ lost > 0#usize := by rw [none]; decide
    simp only [this, ite_false]
    refine (spec_ok _).mpr ⟨fun _ => ⟨?_, ?_, short'⟩, by simp⟩
    · apply alloc.vec.Vec.ext
      rw [same]
      simpa using is
    · dsimp only at file ⊢
      rw [file]
      simp [is]

theorem into8 (x : U8) : core.convert.IntoFrom.into core.convert.FromUsizeU8 x ⦃ n => n.val = x.val ⦄ := by
  simp [core.convert.IntoFrom.into]

theorem into16 (x : U16) :
    core.convert.IntoFrom.into core.convert.FromUsizeU16 x ⦃ n => n.val = x.val ⦄ := by
  simp [core.convert.IntoFrom.into]

/-! ### Short ones: one byte says how long it is -/

theorem ShortText.safe : Safe text.Bounded255.Insts.SavefilePassPart (fun t => Fits 255 t.val) := by
  intro t r _ fine
  simp only [text.Bounded255.Insts.SavefilePassPart.pass, text.Bounded.as_bytes]
  work_out
  refine spec_bind (length_byte_spec _) ?_
  rintro byte -
  refine spec_bind (U8.reads byte r) ?_
  rintro ⟨result, byte', r'⟩ (⟨there, after, h⟩ | ⟨-, h, d, h'⟩)
  · dsimp only at h there after ⊢
    subst h
    work_out
    refine spec_bind (into8 byte') ?_
    rintro n -
    have left := after.left_eq there
    refine spec_mono (bounded_safe t n r' (after.to.fine fine)) ?_
    rintro x ⟨to', fits⟩
    exact ⟨after.to.trans to', fun h => ⟨fits h, by have := to'.2; omega⟩⟩
  · dsimp only at h h' ⊢
    subst h h'
    work_out
    simp [read.Reader.To.refl]

theorem ShortText.same (t : text.Bounded 255#usize) (fits : Fits 255 t.val) :
    Same text.Bounded255.Insts.SavefilePassPart t (fun _ => t) Any 256 := by
  obtain ⟨byte, hb, long⟩ := answer (length_byte_spec (Slice.len (alloc.vec.Vec.deref t)))
  have long : byte.val = t.val.length := by have := fits.1; simp at long; omega
  obtain ⟨n, hn, is⟩ := answer (into8 byte)
  obtain ⟨bytes, few, writes, reads⟩ := U8.good.same byte trivial
  refine ⟨bytes ++ t.val, by have := fits.1; simp only [List.length_append]; omega, ?_, ?_⟩
  · intro w short
    simp only [text.Bounded255.Insts.SavefilePassPart.pass, text.Bounded.as_bytes]
    work_out
    rw [hb]
    work_out
    refine spec_bind (writes w short) ?_
    rintro ⟨result, byte', w'⟩ h
    cases result with
    | Err e => no_room h.2
    | Ok u =>
      obtain ⟨rfl, file, short'⟩ := h.1 rfl
      work_out
      rw [hn]
      work_out
      refine spec_mono (bounded_writes t n fits (is.trans long) w' short') ?_
      rintro x ⟨h, full⟩
      dsimp only at file
      refine ⟨fun ok' => ?_, full_next (r := .Ok ()) (fun _ => file) (fun h => absurd rfl h) fun h _ => full h⟩
      obtain ⟨its, file', short''⟩ := h ok'
      exact ⟨its, by rw [file', file]; simp, short''⟩
  · intro s _ r has
    obtain ⟨other, ho, -⟩ := answer (length_byte_spec (Slice.len (alloc.vec.Vec.deref s)))
    simp only [text.Bounded255.Insts.SavefilePassPart.pass, text.Bounded.as_bytes]
    work_out
    rw [ho]
    work_out
    refine spec_bind (reads other trivial r has.first) ?_
    rintro ⟨result, byte', r'⟩ ⟨h, h', after⟩
    dsimp only at h h' after
    subst h h'
    work_out
    rw [hn]
    work_out
    refine spec_mono (bounded_reads s t n fits (is.trans long) r' (has.next after)) ?_
    rintro x ⟨ok', its, after'⟩
    exact ⟨ok', its, by rw [List.length_append]; exact after.trans after'⟩

theorem ShortText.good : Good text.Bounded255.Insts.SavefilePassPart (fun t => Fits 255 t.val) Any fun _ => 256 :=
  ⟨ShortText.safe, ShortText.same⟩

theorem Private.good : Good text.Private.Insts.SavefilePassPart (fun t => Fits 255 t.val) Any fun _ => 256 := by
  refine ⟨fun t r v fine => ?_, fun t v => ?_⟩
  · exact spec_bind (ShortText.safe t r v fine) fun ⟨_, _, _⟩ h => (spec_ok _).mpr h
  · obtain ⟨bytes, few, writes, reads⟩ := ShortText.same t v
    exact ⟨bytes, few, fun w short => spec_bind (writes w short) fun ⟨_, _, _⟩ h => (spec_ok _).mpr h,
      fun s a r has => spec_bind (reads s a r has) fun ⟨_, _, _⟩ h => (spec_ok _).mpr h⟩

/-! ### Long ones: one byte, or a 255 and then two -/

theorem LongText.safe : Safe text.Bounded4095.Insts.SavefilePassPart (fun t => Fits 4095 t.val) := by
  intro t r _ fine
  simp only [text.Bounded4095.Insts.SavefilePassPart.pass, text.Bounded.as_bytes]
  work_out
  refine spec_bind (length_byte_spec _) ?_
  rintro byte -
  refine spec_bind (U8.reads byte r) ?_
  rintro ⟨result, byte', r'⟩ (⟨there, after, h⟩ | ⟨-, h, d, h'⟩)
  · dsimp only at h there after ⊢
    subst h
    work_out
    have left := after.left_eq there
    by_cases long : byte' = pass.LENGTH_FOLLOWS
    · simp only [long, ite_true]
      refine spec_bind (U16.reads _ r') ?_
      rintro ⟨result, length, r''⟩ (⟨there', after', h⟩ | ⟨-, h, d, h'⟩)
      · dsimp only at h there' after' ⊢
        subst h
        work_out
        refine spec_bind (into16 length) ?_
        rintro n -
        have left' := after'.left_eq there'
        have near := after.to.trans after'.to
        refine spec_mono (bounded_safe t n r'' (near.fine fine)) ?_
        rintro x ⟨to', fits⟩
        exact ⟨near.trans to', fun h => ⟨fits h, by have := to'.2; omega⟩⟩
      · dsimp only at h h' ⊢
        subst h h'
        work_out
        exact (spec_ok _).mpr ⟨after.to, by simp⟩
    · simp only [long, ite_false]
      refine spec_bind (into16 _) ?_
      rintro n -
      refine spec_mono (bounded_safe t n r' (after.to.fine fine)) ?_
      rintro x ⟨to', fits⟩
      exact ⟨after.to.trans to', fun h => ⟨fits h, by have := to'.2; omega⟩⟩
  · dsimp only at h h' ⊢
    subst h h'
    work_out
    simp [read.Reader.To.refl]

theorem LongText.same (t : text.Bounded 4095#usize) (fits : Fits 4095 t.val) :
    Same text.Bounded4095.Insts.SavefilePassPart t (fun _ => t) Any 4098 := by
  obtain ⟨byte, hb, long⟩ := answer (length_byte_spec (Slice.len (alloc.vec.Vec.deref t)))
  obtain ⟨bytes, few, writes, reads⟩ := U8.good.same byte trivial
  by_cases follows : byte = pass.LENGTH_FOLLOWS
  · have small := fits.1
    obtain ⟨more, few', writes', reads'⟩ := U16.good.same (UScalar.cast .U16 (Slice.len (alloc.vec.Vec.deref t))) trivial
    obtain ⟨n, hn, is⟩ := answer (into16 (UScalar.cast .U16 (Slice.len (alloc.vec.Vec.deref t))))
    have is : n.val = t.val.length := by
      rw [is, UScalar.cast_val_eq]
      simp [UScalarTy.numBits]
      omega
    refine ⟨bytes ++ (more ++ t.val), by simp only [List.length_append]; omega, ?_, ?_⟩
    · intro w short
      simp only [text.Bounded4095.Insts.SavefilePassPart.pass, text.Bounded.as_bytes]
      work_out
      rw [hb]
      work_out
      refine spec_bind (writes w short) ?_
      rintro ⟨result, byte', w'⟩ h
      cases result with
      | Err e => no_room h.2
      | Ok u =>
        obtain ⟨rfl, file, short'⟩ := h.1 rfl
        work_out
        dsimp only at follows
        simp only [follows, ite_true]
        refine spec_bind (writes' w' short') ?_
        rintro ⟨result, length, w''⟩ h
        cases result with
        | Err e => no_room h.2 as_in file
        | Ok u =>
          obtain ⟨rfl, file', short''⟩ := h.1 rfl
          work_out
          rw [hn]
          work_out
          refine spec_mono (bounded_writes t n fits is w'' short'') ?_
          rintro x ⟨h, full⟩
          dsimp only at file file'
          refine ⟨fun ok' => ?_, fun bad => ?_⟩
          · obtain ⟨its, file'', short3⟩ := h ok'
            exact ⟨its, by rw [file'', file', file]; simp, short3⟩
          · have := full bad
            rw [file', file] at this
            simp only [List.length_append] at this ⊢
            omega
    · intro s _ r has
      obtain ⟨other, ho, -⟩ := answer (length_byte_spec (Slice.len (alloc.vec.Vec.deref s)))
      simp only [text.Bounded4095.Insts.SavefilePassPart.pass, text.Bounded.as_bytes]
      work_out
      rw [ho]
      work_out
      refine spec_bind (reads other trivial r has.first) ?_
      rintro ⟨result, byte', r'⟩ ⟨h, h', after⟩
      dsimp only at h h' after
      subst h h'
      work_out
      simp only [follows, ite_true]
      refine spec_bind (reads' _ trivial r' (has.next after).first) ?_
      rintro ⟨result, length, r''⟩ ⟨h, h', after'⟩
      dsimp only at h h' after'
      subst h h'
      work_out
      rw [hn]
      work_out
      refine spec_mono (bounded_reads s t n fits is r'' ((has.next after).next after')) ?_
      rintro x ⟨ok', its, after''⟩
      refine ⟨ok', its, ?_⟩
      rw [List.length_append, List.length_append]
      exact after.trans (after'.trans after'')
  · have short : byte.val = t.val.length := by
      have : byte.val ≠ 255 := fun h => follows (UScalar.eq_of_val_eq (by simp [h, pass.LENGTH_FOLLOWS]))
      simp at long
      omega
    obtain ⟨n, hn, is⟩ := answer (into16 (core.convert.num.FromU16U8.from byte))
    have len : n.val = t.val.length := by rw [is, ← short]; simp
    refine ⟨bytes ++ t.val, by have := fits.1; simp only [List.length_append]; omega, ?_, ?_⟩
    · intro w short
      simp only [text.Bounded4095.Insts.SavefilePassPart.pass, text.Bounded.as_bytes]
      work_out
      rw [hb]
      work_out
      refine spec_bind (writes w short) ?_
      rintro ⟨result, byte', w'⟩ h
      cases result with
      | Err e => no_room h.2
      | Ok u =>
        obtain ⟨rfl, file, short'⟩ := h.1 rfl
        work_out
        dsimp only at follows hn
        simp only [follows, ite_false]
        rw [hn]
        work_out
        refine spec_mono (bounded_writes t n fits len w' short') ?_
        rintro x ⟨h, full⟩
        dsimp only at file
        refine ⟨fun ok' => ?_, full_next (r := .Ok ()) (fun _ => file) (fun h => absurd rfl h) fun h _ => full h⟩
        obtain ⟨its, file', short''⟩ := h ok'
        exact ⟨its, by rw [file', file]; simp, short''⟩
    · intro s _ r has
      obtain ⟨other, ho, -⟩ := answer (length_byte_spec (Slice.len (alloc.vec.Vec.deref s)))
      simp only [text.Bounded4095.Insts.SavefilePassPart.pass, text.Bounded.as_bytes]
      work_out
      rw [ho]
      work_out
      refine spec_bind (reads other trivial r has.first) ?_
      rintro ⟨result, byte', r'⟩ ⟨h, h', after⟩
      dsimp only at h h' after
      subst h h'
      work_out
      simp only [follows, ite_false]
      rw [hn]
      work_out
      refine spec_mono (bounded_reads s t n fits len r' (has.next after)) ?_
      rintro x ⟨ok', its, after'⟩
      exact ⟨ok', its, by rw [List.length_append]; exact after.trans after'⟩

theorem LongText.good : Good text.Bounded4095.Insts.SavefilePassPart (fun t => Fits 4095 t.val) Any fun _ => 4098 :=
  ⟨LongText.safe, LongText.same⟩

end savefile
