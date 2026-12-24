import Proofs.Way
open Aeneas Aeneas.Std Result WP

/-! Which item is in which: the file numbers the items, and says of each the number of the one that it
is in. -/

namespace savefile

/-- The numbers so far are those of the first `n`. -/
def Numbered.Below (n : Nat) (v : items.Numbered) : Prop := v.val.length ≤ 32768 ∧ ∀ x ∈ v.val, x.val ≤ n

theorem up (x : I16) (h : 0 ≤ x.val) : (IScalar.hcast .Usize x).val = x.val.toNat := by
  obtain ⟨y, hy, is⟩ := answer (IScalar.hcast_inBounds_spec .Usize x ⟨h, by scalar_tac⟩)
  simp only [lift, ok.injEq] at hy
  subst hy
  omega

theorem down (x : U16) (h : x.val ≤ 32767) : (UScalar.hcast .I16 x).val = x.val := by
  obtain ⟨y, hy, is⟩ := answer (UScalar.hcast_inBounds_spec .I16 x (by scalar_tac))
  simp only [lift, ok.injEq] at hy
  subst hy
  exact is

theorem resize_val (v : alloc.vec.Vec U16) (n : Usize) (more : v.val.length ≤ n.val) :
    alloc.vec.Vec.resize core.clone.CloneU16 v n 0#u16 ⦃ w =>
      w.val = v.val ++ List.replicate (n.val - v.val.length) 0#u16 ⦄ := by
  refine spec_mono (alloc.vec.Vec.resize_spec _ v n 0#u16 rfl) fun w hw => ?_
  rw [hw, List.resize]
  simp [List.take_of_length_le more]

/-- What `set` does with a number that is one. -/
theorem Numbered.set_is (v : items.Numbered) (number : I16) (index : items.ItemIndex)
    (long : v.val.length ≤ 32768) (small : index.val < 32767) (pos : 0 < number.val) :
    items.Numbered.set v number index ⦃ v' => ∃ next : U16, next.val = index.val + 1 ∧
      v'.val = (v.val ++ List.replicate (number.val.toNat + 1 - v.val.length) 0#u16).set number.val.toNat next ⦄ := by
  have most : number.val ≤ 32767 := by scalar_tac
  have some : ¬ (number ≤ 0#i16) := by scalar_tac
  have is := up number (by omega)
  unfold items.Numbered.set
  simp only [some, ite_false]
  work_out
  generalize IScalar.hcast .Usize number = at' at is
  have more : (if at' ≥ alloc.vec.Vec.len v then do
        let i1 ← at' + 1#usize
        alloc.vec.Vec.resize core.clone.CloneU16 v i1 0#u16
      else ok v) ⦃ w => w.val = v.val ++ List.replicate (number.val.toNat + 1 - v.val.length) 0#u16 ⦄ := by
    split
    · rename_i h
      have h : v.val.length ≤ at'.val := by simp at h; scalar_tac
      step as ⟨i, hi⟩
      refine spec_mono (resize_val v i (by omega)) fun w hw => ?_
      rw [hw, show i.val = number.val.toNat + 1 by omega]
    · rename_i h
      have h : at'.val < v.val.length := by simp at h; scalar_tac
      refine (spec_ok _).mpr ?_
      rw [show number.val.toNat + 1 - v.val.length = 0 by omega]
      simp
  refine spec_bind more ?_
  intro w hw
  step as ⟨next, hn⟩
  refine spec_bind (alloc.vec.Vec.index_mut_usize_spec w at' (by
    have := congrArg List.length hw
    simp at this
    scalar_tac)) ?_
  rintro ⟨x, back⟩ ⟨-, hb⟩
  subst hb
  refine (spec_ok _).mpr ⟨next, hn, ?_⟩
  rw [alloc.vec.Vec.set_val_eq, hw, is]

theorem Numbered.set_none (v : items.Numbered) (number : I16) (index : items.ItemIndex) (h : number.val ≤ 0) :
    items.Numbered.set v number index = ok v := by
  have : number ≤ 0#i16 := by scalar_tac
  unfold items.Numbered.set
  simp only [this, ite_true]

theorem Numbered.set_safe (v : items.Numbered) (number : I16) (index : items.ItemIndex)
    (below : Numbered.Below index.val v) (small : index.val < 32767) :
    items.Numbered.set v number index ⦃ v' => Numbered.Below (index.val + 1) v' ⦄ := by
  rcases lt_or_ge (0 : Int) number.val with pos | none
  · refine spec_mono (Numbered.set_is v number index below.1 small pos) ?_
    rintro v' ⟨next, hn, is⟩
    have most : number.val ≤ 32767 := by scalar_tac
    have long := below.1
    constructor
    · rw [is]; simp; omega
    · intro x hx
      rw [is] at hx
      rcases List.mem_or_eq_of_mem_set hx with hx | rfl
      · rcases List.mem_append.mp hx with hx | hx
        · exact Nat.le_succ_of_le (below.2 x hx)
        · rw [List.eq_of_mem_replicate hx]; simp
      · omega
  · rw [Numbered.set_none v number index none]
    exact (spec_ok _).mpr ⟨below.1, fun x h => Nat.le_succ_of_le (below.2 x h)⟩

/-- What `get` finds. -/
theorem Numbered.get_is (v : items.Numbered) (number : I16) (pos : 0 < number.val) :
    items.Numbered.get v number ⦃ o => (∀ x, v.val[number.val.toNat]? = some x → 0 < x.val →
      ∃ i : items.ItemIndex, o = some i ∧ i.val + 1 = x.val) ∧
      (∀ i, o = some i → ∃ x ∈ v.val, x.val = i.val + 1) ⦄ := by
  have some : ¬ (number ≤ 0#i16) := by scalar_tac
  have is := up number (by omega)
  unfold items.Numbered.get
  simp only [some, ite_false]
  work_out
  generalize IScalar.hcast .Usize number = at' at is
  split
  · rename_i h
    have h : v.val.length ≤ at'.val := by simp at h; scalar_tac
    refine (spec_ok _).mpr ⟨fun x hx => ?_, by simp⟩
    rw [List.getElem?_eq_none (by omega)] at hx
    simp at hx
  · rename_i h
    have h : at'.val < v.val.length := by simp at h; scalar_tac
    rw [alloc.vec.Vec.index_slice_index]
    refine spec_bind (alloc.vec.Vec.index_usize_spec v at' h) ?_
    intro next hn
    have there : v.val[number.val.toNat]? = Option.some next := by
      rw [← is, List.getElem?_eq_getElem h, hn]
    split
    · refine (spec_ok _).mpr ⟨fun x hx some => ?_, by simp⟩
      rw [there] at hx
      injection hx with hx
      subst hx
      exact absurd some (by decide)
    · rename_i no
      have : 0 < next.val := by
        rcases Nat.eq_zero_or_pos next.val with h | h
        · exact absurd (UScalar.eq_of_val_eq (by rw [h]; rfl)) no
        · exact h
      step as ⟨i, hi⟩
      refine ⟨fun x hx _ => ?_, fun j hj => ?_⟩
      · rw [there] at hx
        injection hx with hx
        subst hx
        exact ⟨i, rfl, by scalar_tac⟩
      · injection hj with hj
        subst hj
        exact ⟨next, List.mem_of_getElem? there, by scalar_tac⟩

theorem Numbered.get_none (v : items.Numbered) (number : I16) (h : number.val ≤ 0) :
    items.Numbered.get v number = ok none := by
  have : number ≤ 0#i16 := by scalar_tac
  unfold items.Numbered.get
  simp only [this, ite_true]

theorem Numbered.get_safe (v : items.Numbered) (number : I16) {n : Nat} (below : Numbered.Below n v) :
    items.Numbered.get v number ⦃ o => ∀ i, o = some i → i.val < n ⦄ := by
  rcases lt_or_ge (0 : Int) number.val with pos | none
  · refine spec_mono (Numbered.get_is v number pos) fun o h i hi => ?_
    obtain ⟨x, hx, is⟩ := h.2 i hi
    have := below.2 x hx
    omega
  · rw [Numbered.get_none v number none]
    exact (spec_ok _).mpr (by simp)

/-- A place on the body, or none. -/
theorem slot_safe (position : I16) : items.slot position ⦃ _ => True ⦄ := by
  unfold items.slot slot.Slot.from_number
  split
  · exact (spec_ok _).mpr trivial
  · work_out
    split
    · rename_i h
      refine spec_bind (Array.index_usize_spec slot.Slot.ALL _ (by simp at h ⊢; scalar_tac)) ?_
      intro s _
      exact (spec_ok _).mpr trivial
    · exact (spec_ok _).mpr trivial

/-- Where the item with this index goes: into one that came before it, or into none. -/
theorem Numbered.holder_safe (v : items.Numbered) (place : record.Place) (index : items.ItemIndex)
    (below : Numbered.Below index.val v) (small : index.val < 32767) :
    items.Numbered.holder v place index ⦃ x => Numbered.Below (index.val + 1) x.2 ∧
      ∀ i, x.1.1 = .In i → i.val < index.val ⦄ := by
  unfold items.Numbered.holder
  refine spec_bind (Numbered.set_safe v place.own index below small) ?_
  intro v' below'
  refine spec_bind (slot_safe place.position) ?_
  rintro (_ | worn) -
  · dsimp only
    refine spec_bind (Numbered.get_safe v' place.owner below') ?_
    intro o ho
    have goes : (match o with
        | none => ok items.Holder.Carried
        | some other => if other != index then ok (items.Holder.In other) else ok items.Holder.Carried)
        ⦃ h => ∀ i, h = .In i → i.val < index.val ⦄ := by
      cases o with
      | none => exact (spec_ok _).mpr (by simp)
      | some other =>
        have := ho other rfl
        dsimp only
        split
        · rename_i ne
          refine (spec_ok _).mpr fun i hi => ?_
          injection hi with hi
          subst hi
          have : other.val ≠ index.val := fun h => by
            simp at ne
            exact ne h
          omega
        · exact (spec_ok _).mpr (by simp)
    refine spec_bind goes ?_
    intro h hh
    split
    · exact (spec_ok _).mpr ⟨below', hh⟩
    · split
      · cases h <;> work_out <;> first | exact (spec_ok _).mpr ⟨below', hh⟩ | skip
        all_goals simp only [ite_true, ite_false, Bool.false_eq_true]; exact (spec_ok _).mpr ⟨below', hh⟩
      · exact (spec_ok _).mpr ⟨below', hh⟩
  · exact (spec_ok _).mpr ⟨below', by simp⟩

/-- 0, 1, 2 and so on. -/
def counted : List U16 := (List.range 32768).map fun n => ⟨BitVec.ofNat 16 n⟩

theorem counted_long : counted.length = 32768 := by simp [counted]

theorem counted_at {n : Nat} (h : n < 32768) : ∃ x : U16, counted[n]? = some x ∧ x.val = n := by
  refine ⟨⟨BitVec.ofNat 16 n⟩, by simp [counted, h], ?_⟩
  simp [UScalar.val]
  omega

attribute [irreducible] counted

/-- What the numbers are after the first `n` that we have written. -/
def numbers (n : Nat) : items.Numbered :=
  .from (if n = 0 then [] else counted.take (n + 1)) (by
    have : (if n = 0 then [] else counted.take (n + 1)).length ≤ 32768 := by
      split
      · simp
      · simp [counted_long]
    scalar_tac)

theorem numbers_val (n : Nat) : (numbers n).val = if n = 0 then [] else counted.take (n + 1) := by
  simp [numbers]

theorem numbers_set (n : items.ItemIndex) (own : I16) (small : n.val < 32767) (h : own.val = n.val + 1) :
    items.Numbered.set (numbers n.val) own n = ok (numbers (n.val + 1)) := by
  have long : (numbers n.val).val.length = if n.val = 0 then 0 else n.val + 1 := by
    rw [numbers_val]
    split
    · simp
    · simp [counted_long]; omega
  obtain ⟨v, h, next, hn, is⟩ := answer (Numbered.set_is (numbers n.val) own n (by rw [long]; split <;> omega)
    small (by omega))
  rw [h]
  refine congrArg ok (alloc.vec.Vec.ext _ _ ?_)
  obtain ⟨x, hx, hx'⟩ := counted_at (show n.val + 1 < 32768 by omega)
  obtain rfl : x = next := UScalar.eq_of_val_eq (by omega)
  rw [is, show own.val.toNat = n.val + 1 by omega, long, numbers_val, numbers_val]
  have next' : counted.take (n.val + 1 + 1) = counted.take (n.val + 1) ++ [x] := by
    rw [List.take_add_one, hx]
    rfl
  rw [ite_eq_right (Nat.succ_ne_zero _), next']
  rcases Nat.eq_zero_or_pos n.val with h0 | some
  · obtain ⟨y, hy, hy'⟩ := counted_at (show 0 < 32768 by omega)
    obtain rfl : y = 0#u16 := UScalar.eq_of_val_eq (by simp [hy'])
    have one : counted.take 1 = [0#u16] := by
      rw [show 1 = 0 + 1 from rfl, List.take_add_one, hy]
      simp
    simp [h0, one, List.replicate]
  · rw [ite_eq_right (by omega), ite_eq_right (by omega), show n.val + 1 + 1 - (n.val + 1) = 1 by omega]
    have : (counted.take (n.val + 1)).length = n.val + 1 := by simp [counted_long]; omega
    simp [List.set_append, this]

theorem numbers_get {n j : Nat} (owner : I16) (h : owner.val = j + 1) (before : j < n) (small : n ≤ 32767) :
    ∃ i : items.ItemIndex, items.Numbered.get (numbers n) owner = ok (some i) ∧ i.val = j := by
  obtain ⟨o, ho, found, -⟩ := answer (Numbered.get_is (numbers n) owner (by omega))
  obtain ⟨x, hx, hx'⟩ := counted_at (show j + 1 < 32768 by omega)
  obtain ⟨i, rfl, hi⟩ := found x (by
    rw [show owner.val.toNat = j + 1 by omega, numbers_val, ite_eq_right (by omega : ¬ n = 0),
      List.getElem?_take, ite_eq_left (by omega : j + 1 < n + 1)]
    exact hx) (by omega)
  exact ⟨i, ho, by omega⟩

theorem inside {T : Type} {n : Usize} (all : Array T n) (i : Usize) (h : i.val < all.val.length) :
    i < Slice.len (Array.to_slice all) := by
  simp at h ⊢
  exact h

/-- The number of a place on the body, in the file. -/
theorem slot_is (d : U8) (s : slot.Slot) (h : slot.Slot.ALL.val[d.val]? = some s) :
    items.slot (UScalar.hcast .I16 (UScalar.cast .Usize d)) = ok (some s) := by
  have e : (UScalar.cast .Usize d).val = d.val := by simp
  generalize UScalar.cast .Usize d = u at e
  obtain ⟨y, hy, is⟩ := answer (UScalar.hcast_inBounds_spec .I16 u (by scalar_tac))
  simp only [lift, ok.injEq] at hy
  subst hy
  generalize UScalar.hcast .I16 u = p at is
  have at' := up p (by omega)
  have below : ¬ (p < 0#i16) := by scalar_tac
  unfold items.slot slot.Slot.from_number
  simp only [below, ite_false]
  work_out
  generalize IScalar.hcast .Usize p = i at at'
  generalize slot.Slot.ALL = all at h ⊢
  obtain ⟨there, its⟩ := List.getElem?_eq_some_iff.mp h
  have at' : i.val = d.val := by omega
  have small : i < Slice.len (Array.to_slice all) := inside all i (by rw [at']; exact there)
  simp only [small, ite_true]
  obtain ⟨x, hx, is⟩ := answer (Array.index_usize_spec all i (by rw [at']; exact there))
  rw [hx]
  work_out
  rw [is, ← its]
  simp only [at']

/-- An item goes only into one before it. -/
def Goes (n : Nat) (h : items.Holder items.ItemIndex) : Prop := ∀ i, h = .In i → i.val < n

theorem place_spec (h : items.Holder items.ItemIndex) (n : items.ItemIndex) (small : n.val < 32767)
    (goes : Goes n.val h) : items.place h n ⦃ p => p.own.val = n.val + 1 ∧
      match h with
      | .Carried => p.position = items.NOT_WORN ∧ p.owner = 0#i16
      | .Worn w => items.slot p.position = ok (some w)
      | .In i => p.position = items.NOT_WORN ∧ p.owner.val = i.val + 1 ⦄ := by
  have number (i : items.ItemIndex) (small : i.val < 32767) : items.ItemIndex.number i ⦃ x => x.val = i.val + 1 ⦄ := by
    unfold items.ItemIndex.number
    have := down i (by omega)
    work_out
    generalize UScalar.hcast .I16 i = y at this
    step as ⟨x, hx⟩
    omega
  unfold items.place
  cases h with
  | Carried =>
    work_out
    refine spec_bind (number n small) ?_
    intro i hi
    exact (spec_ok _).mpr ⟨hi, rfl, rfl⟩
  | Worn w =>
    work_out
    have back : ∃ i, slot.Slot.number w = ok i ∧ items.slot (UScalar.hcast .I16 i) = ok (some w) := by
      cases w <;> refine ⟨_, rfl, slot_is _ _ ?_⟩ <;>
        simp [slot.Slot.ALL, slot.Slot.read_discriminant]
    obtain ⟨i, h, h'⟩ := back
    rw [h]
    work_out
    refine spec_bind (number n small) ?_
    intro i hi
    exact (spec_ok _).mpr ⟨hi, h'⟩
  | In i =>
    have := goes i rfl
    work_out
    simp only [bind_assoc_eq, Std.bind_assoc]
    refine spec_bind (number i (by omega)) ?_
    intro o ho
    work_out
    refine spec_bind (number n small) ?_
    intro i hi
    exact (spec_ok _).mpr ⟨hi, rfl, ho⟩

/-- What we write of a holder gives the same one again. -/
theorem holder_again (h : items.Holder items.ItemIndex) (n : items.ItemIndex) (small : n.val < 32767)
    (goes : Goes n.val h) : ∃ p, items.place h n = ok p ∧
      items.Numbered.holder (numbers n.val) p n = ok ((h, none), numbers (n.val + 1)) := by
  have nowhere : items.slot items.NOT_WORN = ok none := by
    unfold items.slot
    simp only [items.NOT_WORN]
    have : (-1)#i16 < 0#i16 := by decide
    simp only [this, ite_true]
  obtain ⟨p, hp, own, its⟩ := answer (place_spec h n small goes)
  refine ⟨p, hp, ?_⟩
  unfold items.Numbered.holder
  rw [numbers_set n p.own small own]
  work_out
  cases h with
  | Worn w =>
    dsimp only at its
    rw [its]
    work_out
  | Carried =>
    obtain ⟨position, owner⟩ := its
    rw [position, owner, nowhere]
    work_out
    rw [Numbered.get_none _ _ (by simp)]
    work_out
    simp
  | In i =>
    obtain ⟨position, owner⟩ := its
    have before := goes i rfl
    obtain ⟨j, hj, is⟩ := numbers_get (n := n.val + 1) p.owner owner (by omega) (by omega)
    obtain rfl : j = i := UScalar.eq_of_val_eq is
    rw [position, nowhere]
    work_out
    rw [hj]
    work_out
    have : (j != n) = true := by
      simp only [bne_iff_ne, ne_eq]
      rintro rfl
      omega
    have : (p.owner != 0#i16) = true := by
      simp only [bne_iff_ne, ne_eq]
      intro h
      rw [h] at owner
      simp at owner
      omega
    simp [*]

end savefile
