import Proofs.Aliases
import Proofs.Character
import Proofs.Copies
import Proofs.Header
import Proofs.Items
open Aeneas Aeneas.Std Result WP

/-! What has been read can be written: the writer never panics on it. -/

namespace savefile

def Save.Valid (s : Save) : Prop := Character.Valid s.character ∧ Items.Valid s.items ∧ Aliases.Valid s.aliases

/-- Of a part, only how long the file gets. -/
theorem written {T : Type} {I : pass.Part T} {V From : T → Prop} (g : Good I V From) (t : T) (valid : V t)
    (w : write.Writer) (short : w.file.val.length ≤ 16777216) : I.pass writing t w ⦃ x => x.1 = .Ok () →
      w.file.val.length ≤ x.2.2.file.val.length ∧ x.2.2.file.val.length ≤ 16777216 ⦄ := by
  obtain ⟨bytes, h, -⟩ := g.same t valid
  refine spec_mono (h w short) fun x hx is => ?_
  obtain ⟨-, file, short'⟩ := hx is
  exact ⟨by rw [file]; simp, short'⟩

theorem write_answers (save : Save) (valid : Save.Valid save) : write.write save ⦃ _ => True ⦄ := by
  unfold write.write write.Writer.Insts.CoreDefaultDefault.default Header.Insts.CoreDefaultDefault.default
    alloc.vec.Vec.Insts.CoreDefaultDefault.default
  simp only [Save.clone, write.Writer.offset, Header.new]
  work_out
  refine spec_bind (Header.adds _ _ (by simp)) ?_
  rintro ⟨result, h0, w1⟩ ok1
  cases result with
  | Err e => work_out; exact (spec_ok _).mpr trivial
  | Ok u =>
    obtain ⟨long1, short1⟩ := ok1 rfl
    dsimp only at long1 short1
    simp at long1
    work_out
    refine spec_bind (written Character.good save.character valid.1 w1 short1) ?_
    rintro ⟨result, c, w2⟩ ok2
    cases result with
    | Err e => work_out; exact (spec_ok _).mpr trivial
    | Ok u =>
      obtain ⟨long2, short2⟩ := ok2 rfl
      dsimp only at long2 short2
      work_out
      refine spec_bind (written Items.good save.items valid.2.1 w2 short2) ?_
      rintro ⟨result, i, w3⟩ ok3
      cases result with
      | Err e => work_out; exact (spec_ok _).mpr trivial
      | Ok u =>
        obtain ⟨long3, short3⟩ := ok3 rfl
        dsimp only at long3 short3
        work_out
        refine spec_bind (written Aliases.good save.aliases valid.2.2 w3 short3) ?_
        rintro ⟨result, a, w4⟩ ok4
        cases result with
        | Err e => work_out; exact (spec_ok _).mpr trivial
        | Ok u =>
          obtain ⟨long4, short4⟩ := ok4 rfl
          dsimp only at long4 short4
          work_out
          refine spec_bind (Header.adds _ _ (by simp)) ?_
          rintro ⟨result, h5, w5⟩ ok5
          cases result with
          | Err e => work_out; exact (spec_ok _).mpr trivial
          | Ok u =>
            obtain ⟨long5, short5⟩ := ok5 rfl
            dsimp only at long5 short5
            simp at long5
            work_out
            refine spec_bind (alloc.vec.Vec.index_mut_RangeTo_spec w4.file { «end» := alloc.vec.Vec.len w5.file }
              (by simp; omega)) ?_
            rintro ⟨s, back⟩ ⟨-, long, -⟩
            dsimp only at long
            work_out
            refine spec_bind (core.slice.Slice.copy_from_slice.step_spec _ s _ (by simp at long ⊢; omega)) ?_
            intro s' _
            exact (spec_ok _).mpr trivial

end savefile
