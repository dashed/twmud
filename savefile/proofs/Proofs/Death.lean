import Proofs.Copies
import Proofs.Records
open Aeneas Aeneas.Std Result WP

/-! The last death: a byte before it says whether there is one. -/

namespace savefile

theorem Death.default : ∃ d, record.Death.Insts.CoreDefaultDefault.default = ok d := by
  unfold record.Death.Insts.CoreDefaultDefault.default
  exact ⟨_, rfl⟩

/-- What there is before the file is asked. -/
theorem Death.before (t : Option record.Death) :
    (match t with
      | none => do
        let d ← record.Death.Insts.CoreDefaultDefault.default
        ok (false, d)
      | some death1 => do
        let d ← record.Death.Insts.CoreCloneClone.clone death1
        ok (true, d)) ⦃ x => x.1 = t.isSome ∧ ∀ d, t = some d → x.2 = d ⦄ := by
  obtain ⟨d, default⟩ := Death.default
  cases t with
  | none => simp [default]
  | some d => simp [Death.clone]

theorem MaybeDeath.safe : Safe core.option.OptionDeath.Insts.SavefilePassPart Any := by
  intro t r _ fine
  simp only [core.option.OptionDeath.Insts.SavefilePassPart.pass]
  refine spec_bind (Death.before t) ?_
  rintro ⟨any, d⟩ -
  work_out
  refine spec_bind (Bool.safe any r trivial fine) ?_
  rintro ⟨result, any', r'⟩ ⟨near, ok'⟩
  dsimp only at near ok'
  cases result with
  | Err e => work_out; simpa using near
  | Ok u =>
    have less := (ok' rfl).2
    work_out
    cases any' with
    | false => simpa using ⟨near, less⟩
    | true =>
      simp only [ite_true]
      refine spec_bind (Death.good.safe d r' trivial (near.fine fine)) ?_
      rintro ⟨result, d', r''⟩ ⟨near', ok''⟩
      dsimp only at near' ok''
      cases result with
      | Err e => work_out; simpa using near.trans near'
      | Ok u =>
        work_out
        exact (spec_ok _).mpr ⟨near.trans near', fun _ => ⟨trivial, Nat.lt_trans (ok'' rfl).2 less⟩⟩

theorem MaybeDeath.same (t : Option record.Death) :
    Same core.option.OptionDeath.Insts.SavefilePassPart t (fun _ => t) Any 7 := by
  obtain ⟨one, few1, writes, reads⟩ := Bool.same t.isSome
  cases t with
  | none =>
    refine ⟨one, by omega, fun w short => ?_, fun s _ r has => ?_⟩
    · simp only [core.option.OptionDeath.Insts.SavefilePassPart.pass]
      refine spec_bind (Death.before none) ?_
      rintro ⟨any, d⟩ ⟨h, -⟩
      dsimp only at h
      subst h
      work_out
      refine spec_bind (writes w short) ?_
      rintro ⟨result, any, w'⟩ h
      cases result with
      | Err e => no_room h.2
      | Ok u =>
        obtain ⟨its, file, short'⟩ := h.1 rfl
        dsimp only at its file short'
        subst its
        work_out
        simp only [Option.isSome_none, Bool.false_eq_true, ite_false]
        exact (spec_ok _).mpr ⟨fun _ => ⟨rfl, file, short'⟩, by simp⟩
    · simp only [core.option.OptionDeath.Insts.SavefilePassPart.pass]
      refine spec_bind (Death.before s) ?_
      rintro ⟨any, d⟩ -
      work_out
      refine spec_bind (reads any trivial r has) ?_
      rintro ⟨result, any, r'⟩ ⟨h, h', after⟩
      dsimp only at h h' after
      subst h h'
      work_out
      simp only [Option.isSome_none, Bool.false_eq_true, ite_false]
      exact (spec_ok _).mpr ⟨rfl, rfl, after⟩
  | some d =>
    obtain ⟨bytes, few2, puts, gets⟩ := Death.good.same d trivial
    refine ⟨one ++ bytes, by simp only [List.length_append]; omega, fun w short => ?_, fun s _ r has => ?_⟩
    · simp only [core.option.OptionDeath.Insts.SavefilePassPart.pass]
      refine spec_bind (Death.before (some d)) ?_
      rintro ⟨any, d'⟩ ⟨h, h'⟩
      have is := h' d rfl
      dsimp only at h is
      subst h is
      work_out
      refine spec_bind (writes w short) ?_
      rintro ⟨result, any, w'⟩ h
      cases result with
      | Err e => no_room h.2
      | Ok u =>
        obtain ⟨its, file, short'⟩ := h.1 rfl
        dsimp only at its file short'
        subst its
        work_out
        simp only [Option.isSome_some, ite_true]
        refine spec_bind (puts w' short') ?_
        rintro ⟨result, d'', w''⟩ h
        cases result with
        | Err e => no_room h.2 as_in file
        | Ok u =>
          obtain ⟨its, file', short''⟩ := h.1 rfl
          dsimp only at its file' short''
          subst its
          work_out
          exact (spec_ok _).mpr ⟨fun _ => ⟨rfl, by rw [file', file]; simp, short''⟩, by simp⟩
    · simp only [core.option.OptionDeath.Insts.SavefilePassPart.pass]
      refine spec_bind (Death.before s) ?_
      rintro ⟨any, d'⟩ -
      work_out
      refine spec_bind (reads any trivial r has.first) ?_
      rintro ⟨result, any, r'⟩ ⟨h, h', after⟩
      dsimp only at h h' after
      subst h h'
      work_out
      simp only [Option.isSome_some, ite_true]
      refine spec_bind (gets d' trivial r' (has.next after)) ?_
      rintro ⟨result, d'', r''⟩ ⟨h, h', after'⟩
      dsimp only at h h' after'
      subst h h'
      work_out
      exact (spec_ok _).mpr ⟨rfl, rfl, by rw [List.length_append]; exact after.trans after'⟩

theorem MaybeDeath.good : Good core.option.OptionDeath.Insts.SavefilePassPart Any Any fun _ => 7 :=
  ⟨MaybeDeath.safe, fun t _ => MaybeDeath.same t⟩

end savefile
