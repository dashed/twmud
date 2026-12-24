import Proofs.Item
import Proofs.Lists
import Proofs.Numbered
import Proofs.Several
open Aeneas Aeneas.Std Result WP

/-! The items: as many as the file says, each in one before it or in none. -/

namespace savefile

abbrev Entry := items.Holder items.ItemIndex × record.Item

/-- Each is in one before it, if in any, and its texts fit. -/
def Entries.Valid (l : List Entry) : Prop := ∀ k, ∀ h : k < l.length, Goes k l[k].1 ∧ Item.Valid l[k].2

/-- And there are no more than the file can count. -/
def Items.Valid (t : items.Items) : Prop := t.val.length ≤ 32767 ∧ Entries.Valid t.val

theorem Entries.set {l : List Entry} (valid : Entries.Valid l) {n : Nat} {e : Entry} (goes : Goes n e.1)
    (its : Item.Valid e.2) : Entries.Valid (l.set n e) := by
  intro k h
  simp only [List.length_set] at h
  rw [List.getElem_set]
  split
  · rename_i h; subst h; exact ⟨goes, its⟩
  · exact valid k h

theorem Entries.append {l : List Entry} (valid : Entries.Valid l) {e : Entry} (goes : Goes l.length e.1)
    (its : Item.Valid e.2) : Entries.Valid (l ++ [e]) := by
  intro k h
  simp only [List.length_append, List.length_singleton] at h
  rcases Nat.lt_or_ge k l.length with h' | h'
  · rw [List.getElem_append_left h']; exact valid k h'
  · obtain rfl : k = l.length := by omega
    rw [List.getElem_concat_length rfl]; exact ⟨goes, its⟩

theorem Item.default : ∃ d, record.Item.Insts.CoreDefaultDefault.default = ok d ∧ Item.Valid d := by
  simp only [record.Item.Insts.CoreDefaultDefault.default, core.default.DefaultArray.default,
    text.Bounded.Insts.CoreDefaultDefault.default, alloc.vec.Vec.Insts.CoreDefaultDefault.default,
    record.ItemEffect.Insts.CoreDefaultDefault.default]
  work_out
  refine ⟨_, rfl, ?_⟩
  simp [Item.Valid, Fits]

/-- What holds when the first `n` have been read. -/
def Passing.Good (n : Nat) (p : items.Passing) : Prop := n ≤ p.all.val.length ∧ p.all.val.length ≤ 32767 ∧
  Entries.Valid p.all.val ∧ Numbered.Below n p.numbered

theorem index_val (n : Usize) (small : n.val < 32767) : (UScalar.cast .U16 n).val = n.val := by
  simp [UScalar.cast_val_eq, UScalarTy.numBits]
  omega

/-- One more, if there was none. -/
theorem Passing.grown (all : alloc.vec.Vec Entry) (n : Usize) (d : record.Item) (small : n.val < 32767) :
    (if n = alloc.vec.Vec.len all then alloc.vec.Vec.push all (.Carried, d) else ok all) ⦃ v =>
      v.val = if n.val = all.val.length then all.val ++ [(.Carried, d)] else all.val ⦄ := by
  by_cases h : n = alloc.vec.Vec.len all
  · have : n.val = all.val.length := by rw [h]; simp
    simp only [h, ite_true]
    refine spec_mono (alloc.vec.Vec.push_spec all _ (by scalar_tac)) fun w hw => ?_
    rw [hw]
    simp
  · have : n.val ≠ all.val.length := fun is => h (UScalar.eq_of_val_eq (by simp [is]))
    simp only [h, ite_false]
    exact (spec_ok _).mpr (by simp [this])

theorem Passing.nth_safe (p : items.Passing) (n : Usize) (r : read.Reader) (good : Passing.Good n.val p)
    (small : n.val < 32767) (fine : r.Fine) :
    items.Passing.Insts.SavefilePassList.pass_nth reading p n r ⦃ x => r.To x.2.2 ∧
      (x.1 = .Ok () → Passing.Good (n.val + 1) x.2.1 ∧ x.2.2.left < r.left) ⦄ := by
  unfold items.Passing.Insts.SavefilePassList.pass_nth
  obtain ⟨there, most, valid, below⟩ := good
  obtain ⟨d, default, dv⟩ := Item.default
  have index := index_val n small
  simp only [read.Reader.Insts.SavefilePassPassDamageAt.nth, default]
  work_out
  generalize UScalar.cast .U16 n = i at index
  refine spec_bind (Passing.grown p.all n d small) ?_
  intro v hv
  have v1 : n.val < v.val.length := by rw [hv]; split <;> (try simp) <;> omega
  have v2 : v.val.length ≤ 32767 := by rw [hv]; split <;> (try simp) <;> omega
  have v3 : Entries.Valid v.val := by
    rw [hv]
    split
    · exact Entries.append valid (by simp [Goes]) dv
    · exact valid
  clear hv
  rw [alloc.vec.Vec.index_slice_index]
  refine spec_bind (alloc.vec.Vec.index_usize_spec v n v1) ?_
  rintro ⟨h, it⟩ he
  have its := v3 n.val v1
  rw [← he] at its
  obtain ⟨place, hp, -⟩ := answer (place_spec h i (by omega) (by rw [index]; exact its.1))
  work_out
  rw [hp]
  work_out
  rw [alloc.vec.Vec.index_mut_slice_index]
  refine spec_bind (alloc.vec.Vec.index_mut_usize_spec v n v1) ?_
  rintro ⟨⟨h', it'⟩, back⟩ ⟨h1, h2⟩
  rw [← he] at h1
  obtain ⟨rfl, rfl⟩ := Prod.mk.inj h1
  subst h2
  work_out
  refine spec_bind (Item.pass_safe it' place _ its.2 fine) ?_
  rintro ⟨result, it1, place1, r1⟩ ⟨near, ok'⟩
  dsimp only at near ok'
  cases result with
  | Err e => work_out; exact (spec_ok _).mpr ⟨near, by simp⟩
  | Ok mark =>
    obtain ⟨itv, less⟩ := ok' mark rfl
    have less : r1.left + 1 < r.left := less
    have room : r.left ≤ 2 ^ 31 := fine
    work_out
    refine spec_bind (Numbered.holder_safe p.numbered place1 i (by rw [index]; exact below) (by omega)) ?_
    rintro ⟨⟨holder, change⟩, n1⟩ ⟨below', goes⟩
    dsimp only at below' goes
    rw [index] at below' goes
    work_out
    rw [alloc.vec.Vec.index_mut_slice_index]
    refine spec_bind (alloc.vec.Vec.index_mut_usize_spec _ n (by simpa using v1)) ?_
    rintro ⟨⟨h2, it2⟩, back⟩ ⟨h3, h4⟩
    have : it2 = it1 := by simpa using congrArg Prod.snd h3
    subst this h4
    have good' : Passing.Good (n.val + 1) { all := (v.set n (h', it2)).set n (holder, it2), numbered := n1 } := by
      refine ⟨by simp; omega, by simpa using v2, ?_, below'⟩
      simp only [alloc.vec.Vec.set_val_eq]
      exact Entries.set (Entries.set (e := (h', it2)) v3 its.1 itv) goes itv
    cases change with
    | none =>
      work_out
      exact (spec_ok _).mpr ⟨near, fun _ => ⟨good', by dsimp only; omega⟩⟩
    | some c =>
      work_out
      refine spec_bind (read.Reader.change_spec r1 mark c (by omega)) ?_
      rintro r2 ⟨file, left⟩
      work_out
      exact (spec_ok _).mpr ⟨⟨file.trans near.1, by dsimp only; omega⟩, fun _ => ⟨good', by dsimp only; omega⟩⟩

theorem Passing.nth_same (t : items.Items) (valid : Items.Valid t) (n : Usize) (small : n.val < t.val.length) :
    ∃ bytes,
    Puts (items.Passing.Insts.SavefilePassList.pass_nth writing { all := t, numbered := numbers n.val } n)
      { all := t, numbered := numbers (n.val + 1) } bytes ∧
    Gets (items.Passing.Insts.SavefilePassList.pass_nth reading { all := first t n.val, numbered := numbers n.val } n)
      { all := first t (n.val + 1), numbered := numbers (n.val + 1) } bytes := by
  have small' : n.val < 32767 := by have := valid.1; omega
  obtain ⟨d, default, dv⟩ := Item.default
  have index := index_val n small'
  have its := valid.2 n.val small
  generalize ht : t.val[n.val] = e at its
  obtain ⟨h, it⟩ := e
  dsimp only at its
  obtain ⟨place, hp, hh⟩ := holder_again h (UScalar.cast .U16 n) (by omega) (by rw [index]; exact its.1)
  obtain ⟨place0, hp0, -⟩ := answer (place_spec .Carried (UScalar.cast .U16 n) (by omega) (by simp [Goes]))
  rw [index] at hh
  obtain ⟨bytes, puts, gets⟩ := Item.pass_same it place its.2
  refine ⟨bytes, fun w short => ?_, fun r has => ?_⟩
  · unfold items.Passing.Insts.SavefilePassList.pass_nth
    have : n ≠ alloc.vec.Vec.len t := fun h => by rw [h] at small; simp at small
    simp only [write.Writer.Insts.SavefilePassPassTooLongTuple.nth, this, ite_false]
    work_out
    rw [alloc.vec.Vec.index_slice_index]
    refine spec_bind (alloc.vec.Vec.index_usize_spec t n small) ?_
    rintro e he
    rw [ht] at he
    subst he
    work_out
    rw [hp]
    work_out
    rw [alloc.vec.Vec.index_mut_slice_index]
    refine spec_bind (alloc.vec.Vec.index_mut_usize_spec t n small) ?_
    rintro ⟨e, back⟩ ⟨h1, h2⟩
    rw [ht] at h1
    subst h1 h2
    work_out
    refine spec_bind (puts w short) ?_
    rintro ⟨result, it1, place1, w1⟩ ok'
    cases result with
    | Err e => work_out; simp
    | Ok mark =>
      obtain ⟨h1, h2, file, short'⟩ := ok' mark rfl
      dsimp only at h1 h2 file short'
      subst h1 h2
      work_out
      rw [hh]
      have same' : t.set n (h, it1) = t := by
        apply alloc.vec.Vec.ext
        rw [alloc.vec.Vec.set_val_eq, ← ht, List.set_getElem_self]
      work_out
      rw [same', alloc.vec.Vec.index_mut_slice_index]
      refine spec_bind (alloc.vec.Vec.index_mut_usize_spec t n small) ?_
      rintro ⟨e, back⟩ ⟨h1, h2⟩
      rw [ht] at h1
      subst h1 h2
      work_out
      rw [same']
      exact (spec_ok _).mpr fun _ => ⟨rfl, file, short'⟩
  · unfold items.Passing.Insts.SavefilePassList.pass_nth
    simp only [read.Reader.Insts.SavefilePassPassDamageAt.nth, default]
    work_out
    refine spec_bind (Passing.grown (first t n.val) n d small') ?_
    intro v hv
    have long : (first t n.val).val.length = n.val := by simp; omega
    rw [ite_eq_left long.symm] at hv
    have v1 : n.val < v.val.length := by rw [hv]; simp; omega
    have at' : v.val[n.val] = (.Carried, d) := by simp only [hv]; simp [show min n.val t.val.length = n.val by omega]
    rw [alloc.vec.Vec.index_slice_index]
    refine spec_bind (alloc.vec.Vec.index_usize_spec v n v1) ?_
    rintro e he
    rw [at'] at he
    subst he
    work_out
    rw [hp0]
    work_out
    rw [alloc.vec.Vec.index_mut_slice_index]
    refine spec_bind (alloc.vec.Vec.index_mut_usize_spec v n v1) ?_
    rintro ⟨e, back⟩ ⟨h1, h2⟩
    rw [at'] at h1
    subst h1 h2
    work_out
    refine spec_bind (gets d place0 _ has) ?_
    rintro ⟨result, it1, place1, r1⟩ ⟨⟨mark, h0⟩, h1, h2, after⟩
    dsimp only at h0 h1 h2 after
    subst h0 h1 h2
    work_out
    rw [hh]
    work_out
    rw [alloc.vec.Vec.index_mut_slice_index]
    refine spec_bind (alloc.vec.Vec.index_mut_usize_spec _ n (by simpa using v1)) ?_
    rintro ⟨⟨h2, it2⟩, back⟩ ⟨h3, h4⟩
    have : it2 = it1 := by simpa using congrArg Prod.snd h3
    subst this h4
    work_out
    refine (spec_ok _).mpr ⟨rfl, ?_, after⟩
    refine congrArg (fun a => ({ all := a, numbered := _ } : items.Passing)) (alloc.vec.Vec.ext _ _ ?_)
    rw [alloc.vec.Vec.set_val_eq, alloc.vec.Vec.set_val_eq, hv, first_val, first_val, List.take_add_one,
      List.getElem?_eq_getElem small, ht]
    simp [List.set_append, show min n.val t.val.length = n.val by omega]

/-- A new one has none, and no numbers. -/
theorem Passing.default : items.Passing.Insts.CoreDefaultDefault.default =
    ok { all := alloc.vec.Vec.new _, numbered := numbers 0 } := by
  unfold items.Passing.Insts.CoreDefaultDefault.default items.Numbered.Insts.CoreDefaultDefault.default
    alloc.vec.Vec.Insts.CoreDefaultDefault.default
  work_out
  congr 2

theorem Items.safe : Safe items.Items.Insts.SavefilePassPart Items.Valid := by
  intro t r valid fine
  simp only [items.Items.Insts.SavefilePassPart.pass, read.Reader.Insts.SavefilePassPassDamageAt.here,
    read.Reader.Insts.SavefilePassPassDamageAt.next, Passing.default, core.mem.swap]
  work_out
  refine spec_bind (I16.reads _ _) ?_
  rintro ⟨result, count, r1⟩ (⟨there, after, h⟩ | ⟨-, h, d, h'⟩)
  · dsimp only at h there after
    subst h
    have less1 : r1.left + 2 * 2 = r.left := after.left_eq there
    have near1 : r.To r1 := after.to
    have room : r.left ≤ 2 ^ 31 := fine
    work_out
    by_cases below : count < 0#i16
    · simp only [below, ite_true]
      work_out
      refine spec_bind (read.Reader.change_spec r1 _ _ (by omega)) ?_
      rintro r2 ⟨file, left⟩
      exact (spec_ok _).mpr ⟨⟨file.trans near1.1, by dsimp only; omega⟩, fun _ => ⟨valid, by dsimp only; omega⟩⟩
    · simp only [below, ite_false]
      have most : count.val ≤ 32767 := by scalar_tac
      have is := up count (by scalar_tac)
      work_out
      refine spec_bind (all_safe (I := items.Passing.Insts.SavefilePassList) Passing.Good _
        (fun n p r small good fine => Passing.nth_safe p n r good (by omega) fine) _ r1
        ⟨by simp, valid.1, valid.2, by simp [numbers_val], by simp [numbers_val]⟩ (near1.fine fine)) ?_
      rintro ⟨result, p, r2⟩ ⟨near2, ok2⟩
      dsimp only at near2 ok2
      work_out
      refine (spec_ok _).mpr ⟨near1.trans near2, fun h => ?_⟩
      obtain ⟨good, less2⟩ := ok2 h
      exact ⟨⟨good.2.1, good.2.2.1⟩, by dsimp only; omega⟩
  · dsimp only at h h'
    subst h h'
    work_out
    simp
    exact ⟨rfl, Nat.le_refl _⟩

theorem Items.same (t : items.Items) (valid : Items.Valid t) :
    Same items.Items.Insts.SavefilePassPart t (fun _ => t) (fun s => s.val = []) := by
  have most := valid.1
  obtain ⟨count, writes, reads⟩ := I16.good.same (UScalar.hcast .I16 (alloc.vec.Vec.len t)) trivial
  have number : (UScalar.hcast .I16 (alloc.vec.Vec.len t)).val = t.val.length := by
    obtain ⟨y, hy, is⟩ := answer (UScalar.hcast_inBounds_spec .I16 (alloc.vec.Vec.len t) (by simp; scalar_tac))
    simp only [lift, ok.injEq] at hy
    subst hy
    simpa using is
  have long := up (UScalar.hcast .I16 (alloc.vec.Vec.len t)) (by omega)
  have below : ¬ (UScalar.hcast .I16 (alloc.vec.Vec.len t) < 0#i16) := by scalar_tac
  have long : (IScalar.hcast .Usize (UScalar.hcast .I16 (alloc.vec.Vec.len t))).val = t.val.length := by omega
  obtain ⟨bytes, puts, gets⟩ := all_same (I := items.Passing.Insts.SavefilePassList) (S := Unit) (From := Any)
      (IScalar.hcast .Usize (UScalar.hcast .I16 (alloc.vec.Vec.len t)))
      (fun n => { all := t, numbered := numbers n }) (fun _ n => { all := first t n, numbered := numbers n })
      fun k small => by
    obtain ⟨bytes, puts, gets⟩ := Passing.nth_same t valid k (by omega)
    exact ⟨bytes, puts, fun _ _ => gets⟩
  refine ⟨count ++ bytes, fun w short => ?_, fun s empty r has => ?_⟩
  · simp only [items.Items.Insts.SavefilePassPart.pass, write.Writer.Insts.SavefilePassPassTooLongTuple.here,
      write.Writer.Insts.SavefilePassPassTooLongTuple.next, Passing.default, core.mem.swap]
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
      simp only [below, ite_false]
      work_out
      refine spec_bind (puts w1 short1) ?_
      rintro ⟨result, p, w2⟩ h
      work_out
      refine (spec_ok _).mpr fun is => ?_
      obtain ⟨is2, file2, short2⟩ := h is
      dsimp only at is2 file2 short2 ⊢
      exact ⟨by rw [is2], by rw [file2, file1]; simp, short2⟩
  · obtain rfl := first_none empty t
    simp only [items.Items.Insts.SavefilePassPart.pass, read.Reader.Insts.SavefilePassPassDamageAt.here,
      read.Reader.Insts.SavefilePassPassDamageAt.next, Passing.default, core.mem.swap]
    work_out
    refine spec_bind (reads _ trivial _ has.first) ?_
    rintro ⟨result, count', r1⟩ ⟨h, h', after1⟩
    dsimp only at h h' after1
    subst h h'
    work_out
    simp only [below, ite_false]
    work_out
    refine spec_bind (gets () trivial r1 (read.Reader.Has.next (r' := r1) has after1)) ?_
    rintro ⟨result, p, r2⟩ ⟨h, h', after2⟩
    dsimp only at h h' after2
    subst h h'
    work_out
    refine (spec_ok _).mpr ⟨rfl, first_all t (by omega), ?_⟩
    rw [List.length_append]
    exact after1.trans after2

theorem Items.good : Good items.Items.Insts.SavefilePassPart Items.Valid (fun s => s.val = []) :=
  ⟨Items.safe, Items.same⟩

end savefile
