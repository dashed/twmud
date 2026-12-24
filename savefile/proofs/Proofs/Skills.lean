import Proofs.Copies
import Proofs.Several
open Aeneas Aeneas.Std Result WP

/-! The skills: as many as the file says, but no more than there are, and none at the end that is
not there. -/

namespace savefile

/-- At most as many as there are, and the last one is one. -/
def Skills.Valid (t : record.Skills) : Prop := t.val.length ≤ 490 ∧
  ∀ k, t.val.getLast? = some k → ¬ (k.learned = 0#u8 ∧ k.recognised = false)

theorem Skill.default : ∃ d, record.Skill.Insts.CoreDefaultDefault.default = ok d := by
  unfold record.Skill.Insts.CoreDefaultDefault.default core.default.DefaultBool.default
  work_out
  exact ⟨_, rfl⟩

theorem Skill.is_none_spec (k : record.Skill) :
    record.Skill.is_none k ⦃ b => b = true ↔ k.learned = 0#u8 ∧ k.recognised = false ⦄ := by
  unfold record.Skill.is_none
  by_cases h : k.learned = 0#u8 <;> simp [h]

theorem Skills.ends (t : record.Skills) :
    record.Skills.end_with_the_last t ⦃ u => Skills.Valid u ∧ (Skills.Valid t → u = t) ⦄ := by
  obtain ⟨d, default⟩ := Skill.default
  unfold record.Skills.end_with_the_last
  have first : (if alloc.vec.Vec.len t > record.Skills.MOST then ok record.Skills.MOST
      else ok (alloc.vec.Vec.len t)) ⦃ l => l.val = min t.val.length 490 ⦄ := by
    simp only [record.Skills.MOST]
    split
    · refine (spec_ok _).mpr ?_
      simp at *
      scalar_tac
    · refine (spec_ok _).mpr ?_
      simp at *
      scalar_tac
  refine spec_bind first ?_
  intro l hl
  have last : record.Skills.end_with_the_last_loop t l ⦃ l => l.val ≤ min t.val.length 490 ∧
      (Skills.Valid t → l.val = t.val.length) ∧
      ∀ k, t.val[l.val - 1]? = some k → 0 < l.val → ¬ (k.learned = 0#u8 ∧ k.recognised = false) ⦄ := by
    unfold record.Skills.end_with_the_last_loop
    apply loop.spec_decr_nat (measure := fun l => l.val)
      (inv := fun l => l.val ≤ min t.val.length 490 ∧ (Skills.Valid t → l.val = t.val.length))
    · intro l ⟨there, all⟩
      unfold record.Skills.end_with_the_last_loop.body
      by_cases some : l > 0#usize
      · simp only [some, ite_true]
        have some : 0 < l.val := by scalar_tac
        step as ⟨i, hi⟩
        refine spec_bind (alloc.vec.Vec.index_usize_spec t i (by scalar_tac)) ?_
        intro k hk
        have hk : t.val[l.val - 1]? = Option.some k := by
          rw [hk, ← hi]
          exact List.getElem?_eq_getElem _
        refine spec_bind (Skill.is_none_spec k) ?_
        intro b hb
        cases b with
        | true =>
          simp only [ite_true]
          refine (spec_ok _).mpr ⟨by omega, fun valid => ?_, by omega⟩
          refine absurd (hb.mp rfl) (valid.2 k ?_)
          rw [List.getLast?_eq_getElem?, ← all valid]
          exact hk
        | false =>
          simp only [Bool.false_eq_true, ite_false]
          refine (spec_ok _).mpr ⟨there, all, fun k' hk' _ h => ?_⟩
          rw [hk] at hk'
          injection hk' with hk'
          subst hk'
          exact absurd (hb.mpr h) (by simp)
      · simp only [some, ite_false]
        exact (spec_ok _).mpr ⟨there, all, fun _ _ h => absurd h (by scalar_tac)⟩
    · refine ⟨by omega, fun valid => ?_⟩
      have := valid.1
      omega
  refine spec_bind last ?_
  intro l ⟨there, all, good⟩
  rw [default]
  work_out
  refine spec_bind (alloc.vec.Vec.resize_spec _ t l d (Skill.clone d)) ?_
  intro u hu
  have is : u.val = t.val.take l.val := by
    rw [hu, List.resize]
    simp
    omega
  refine (spec_ok _).mpr ⟨⟨by rw [is]; simp; omega, fun k hk => ?_⟩, fun valid => ?_⟩
  · have some : 0 < l.val := by
      rcases Nat.eq_zero_or_pos l.val with h | h
      · rw [is, h] at hk; simp at hk
      · exact h
    refine good k ?_ some
    rw [is, List.getLast?_eq_getElem?, List.length_take, List.getElem?_take] at hk
    rw [show min l.val t.val.length = l.val by omega] at hk
    simpa [show l.val - 1 < l.val by omega] using hk
  · apply alloc.vec.Vec.ext
    rw [is, all valid, List.take_length]

theorem Skills.safe : Safe record.Skills.Insts.SavefilePassPart Skills.Valid := by
  intro t r valid fine
  obtain ⟨d, default⟩ := Skill.default
  simp only [record.Skills.Insts.SavefilePassPart.pass, read.Reader.Insts.SavefilePassPassDamageAt.here]
  work_out
  refine spec_bind (U16.reads _ r) ?_
  rintro ⟨result, count, r'⟩ (⟨there, after, h⟩ | ⟨-, h, d, h'⟩)
  · dsimp only at h there after ⊢
    subst h
    have left := after.left_eq there
    work_out
    refine spec_bind (all_safe (I := record.Skills.Insts.SavefilePassList)
      (fun n l => l.val.length ≤ 490 ∧ min n 490 ≤ l.val.length) (core.convert.num.FromUsizeU16.from count)
      ?_ t r' ⟨valid.1, by simp⟩ (after.to.fine fine)) ?_
    · intro n l r _ ⟨most, all⟩ fine
      simp only [record.Skills.Insts.SavefilePassList.pass_nth, record.Skills.MOST]
      by_cases small : n < 490#usize
      · simp only [small, ite_true]
        have small : n.val < 490 := by scalar_tac
        refine spec_bind (nth_safe Skill.good default trivial l n r (fun _ _ => trivial) (by omega)
          (by scalar_tac) fine) ?_
        rintro ⟨result, l', r'⟩ ⟨near, ok'⟩
        refine (spec_ok _).mpr ⟨near, fun h => ?_⟩
        obtain ⟨less, long, -⟩ := ok' h
        dsimp only at long
        exact ⟨⟨by dsimp only; omega, by dsimp only; omega⟩, less⟩
      · simp only [small, ite_false]
        have small : 490 ≤ n.val := by scalar_tac
        rw [default]
        work_out
        refine spec_bind (Skill.good.safe d r trivial fine) ?_
        rintro ⟨result, d', r'⟩ ⟨near, ok'⟩
        exact (spec_ok _).mpr ⟨near, fun h => ⟨⟨most, by dsimp only; omega⟩, (ok' h).2⟩⟩
    · rintro ⟨result, t', r''⟩ ⟨near, ok'⟩
      dsimp only at near ok'
      cases result with
      | Err e => work_out; simpa using after.to.trans near
      | Ok u =>
        have := near.2
        work_out
        by_cases many : core.convert.num.FromUsizeU16.from count > record.Skills.MOST
        · simp only [many, ite_true]
          step as ⟨count', _left⟩
          refine spec_bind (read.Reader.change_spec r'' r.at (note.Change.LeftOut count')
            (Nat.lt_of_lt_of_le (by omega) fine)) ?_
          rintro r3 ⟨file, left'⟩
          refine spec_bind (Skills.ends t') ?_
          rintro t'' ⟨valid', -⟩
          refine (spec_ok _).mpr ⟨⟨file.trans (after.to.trans near).1, by dsimp only; omega⟩, fun _ =>
            ⟨valid', by dsimp only; omega⟩⟩
        · simp only [many, ite_false]
          work_out
          refine spec_bind (Skills.ends t') ?_
          rintro t'' ⟨valid', -⟩
          exact (spec_ok _).mpr ⟨after.to.trans near, fun _ => ⟨valid', by dsimp only; omega⟩⟩
  · dsimp only at h h' ⊢
    subst h h'
    work_out
    simp [read.Reader.To.refl]

theorem Skills.same (t : record.Skills) (valid : Skills.Valid t) :
    Same record.Skills.Insts.SavefilePassPart t (fun _ => t) (fun s => s.val = []) := by
  obtain ⟨d, default⟩ := Skill.default
  have most := valid.1
  obtain ⟨count, writes, reads⟩ := U16.good.same (UScalar.cast .U16 (alloc.vec.Vec.len t)) trivial
  have long : (core.convert.num.FromUsizeU16.from (UScalar.cast .U16 (alloc.vec.Vec.len t))).val = t.val.length := by
    simp [UScalar.cast_val_eq, UScalarTy.numBits]
    omega
  obtain ⟨bytes, puts, gets⟩ := all_same (I := record.Skills.Insts.SavefilePassList) (S := Unit) (From := Any)
      (core.convert.num.FromUsizeU16.from (UScalar.cast .U16 (alloc.vec.Vec.len t))) (fun _ => t)
      (fun _ => first t) fun k small => by
    have small' : k < 490#usize := by scalar_tac
    have is {P Stop Mark : Type} (I : pass.Pass P Stop Mark) (s : record.Skills) :
        record.Skills.Insts.SavefilePassList.pass_nth I s k = fun p => (do
          let (r, v, p) ← alloc.vec.Vec.Insts.SavefilePassList.pass_nth record.Skill.Insts.SavefilePassPart
            record.Skill.Insts.CoreDefaultDefault I s k p
          ok (r, v, p)) := by
      funext p
      simp only [record.Skills.Insts.SavefilePassList.pass_nth, record.Skills.MOST, small', ite_true]
    dsimp only
    simp only [is]
    obtain ⟨bytes, puts, gets⟩ := nth_same Skill.good default trivial t k (by omega) trivial
    refine ⟨bytes, fun w short => ?_, fun _ _ r has => ?_⟩
    · refine spec_bind (puts w short) ?_
      rintro ⟨_, _, _⟩ h
      exact (spec_ok _).mpr h
    · exact spec_bind (gets _ _ (first_val _ _) (first_val _ _) r has) fun ⟨_, _, _⟩ h => (spec_ok _).mpr h
  have few : ¬ (core.convert.num.FromUsizeU16.from (UScalar.cast .U16 (alloc.vec.Vec.len t)) > 490#usize) := by
    scalar_tac
  refine ⟨count ++ bytes, fun w short => ?_, fun s empty r has => ?_⟩
  · simp only [record.Skills.Insts.SavefilePassPart.pass,
      write.Writer.Insts.SavefilePassPassTooLongTuple.here, record.Skills.MOST]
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
      refine spec_bind (puts w1 short1) ?_
      rintro ⟨result, t', w2⟩ h
      cases result with
      | Err e => work_out; simp
      | Ok u =>
        obtain ⟨is2, file2, short2⟩ := h rfl
        dsimp only at is2 file2 short2
        subst is2
        work_out
        simp only [few, ite_false]
        work_out
        refine spec_bind (Skills.ends t') ?_
        rintro t'' ⟨-, h⟩
        exact (spec_ok _).mpr fun _ => ⟨h valid, by rw [file2, file1]; simp, short2⟩
  · obtain rfl := first_none empty t
    simp only [record.Skills.Insts.SavefilePassPart.pass, read.Reader.Insts.SavefilePassPassDamageAt.here,
      record.Skills.MOST]
    work_out
    refine spec_bind (reads _ trivial _ has.first) ?_
    rintro ⟨result, count', r1⟩ ⟨h, h', after1⟩
    dsimp only at h h' after1
    subst h h'
    work_out
    refine spec_bind (gets () trivial r1 (read.Reader.Has.next (r' := r1) has after1)) ?_
    rintro ⟨result, t', r2⟩ ⟨h, h', after2⟩
    dsimp only at h h' after2
    rw [first_all t (by omega)] at h'
    subst h h'
    work_out
    simp only [few, ite_false]
    work_out
    refine spec_bind (Skills.ends t') ?_
    rintro t'' ⟨-, h⟩
    refine (spec_ok _).mpr ⟨rfl, h valid, ?_⟩
    rw [List.length_append]
    exact after1.trans after2

theorem Skills.good : Good record.Skills.Insts.SavefilePassPart Skills.Valid (fun s => s.val = []) :=
  ⟨Skills.safe, Skills.same⟩

end savefile
