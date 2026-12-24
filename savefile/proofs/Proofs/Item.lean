import Proofs.Records
open Aeneas Aeneas.Std Result WP

/-! An item: its fields, its place, and what it does to whoever wears it. -/

namespace savefile

theorem bind_same {α β : Type} {m : Result α} {f g : α → Result β} (h : ∀ x, f x = g x) :
    Std.bind m f = Std.bind m g := by rw [funext h]

/-- What comes before the place. -/
def Item.fields : pass.Part record.Item := ⟨fun I it p => do
  let (r1, x1, p1) ← pass.then U16.Insts.SavefilePassPart I (.Ok ()) (toStr "number") it.number p
  let (r2, x2, p2) ← pass.then I8.Insts.SavefilePassPart I r1 (toStr "kind") it.kind p1
  let (r3, x3, p3) ← pass.then I32.Insts.SavefilePassPart I r2 (toStr "wear") it.wear p2
  let (r4, x4, p4) ← pass.then (Array.Insts.SavefilePassPart 4#usize I32.Insts.SavefilePassPart) I r3
    (toStr "values") it.values p3
  match r4 with
  | .Ok _ => record.Item.pass_with.rest I { it with number := x1, kind := x2, wear := x3, values := x4 } p4
  | .Err _ => ok (r4, { it with number := x1, kind := x2, wear := x3, values := x4 }, p4)⟩

/-- What comes after it. -/
def Item.effects : pass.Part record.Item := ⟨fun I it p => do
  let (r1, x1, p1) ← pass.then (Array.Insts.SavefilePassPart 5#usize record.ItemEffect.Insts.SavefilePassPart)
    I (.Ok ()) (toStr "effects") it.effects p
  ok (r1, { it with effects := x1 }, p1)⟩

theorem Item.pass_with_is {P Stop Mark : Type} (I : pass.Pass P Stop Mark) (it : record.Item)
    (place : record.Place) (p : P) : record.Item.pass_with I it place p = (do
      let (r1, it1, p1) ← Item.fields.pass I it p
      match r1 with
      | .Err e => ok (.Err e, it1, place, p1)
      | .Ok _ => do
        let p2 ← I.next p1 (toStr "place")
        let mark ← I.here p2
        let (r2, place1, p3) ← record.Place.Insts.SavefilePassPart.pass I place p2
        match r2 with
        | .Err e => ok (.Err e, it1, place1, p3)
        | .Ok _ => do
          let (r3, it2, p4) ← Item.effects.pass I it1 p3
          match r3 with
          | .Err e => ok (.Err e, it2, place1, p4)
          | .Ok _ => ok (.Ok mark, it2, place1, p4)) := by
  unfold record.Item.pass_with Item.fields Item.effects
  simp only [bind_assoc_eq, Std.bind_assoc]
  refine bind_same ?_
  rintro ⟨r1, x1, p1⟩
  simp only [uncurry_apply_pair, bind_assoc_eq, Std.bind_assoc]
  refine bind_same ?_
  rintro ⟨r2, x2, p2⟩
  simp only [uncurry_apply_pair, bind_assoc_eq, Std.bind_assoc]
  refine bind_same ?_
  rintro ⟨r3, x3, p3⟩
  simp only [uncurry_apply_pair, bind_assoc_eq, Std.bind_assoc]
  refine bind_same ?_
  rintro ⟨r4, x4, p4⟩
  cases r4 with
  | Err e =>
    work_out
  | Ok u =>
    simp only [uncurry_apply_pair, bind_assoc_eq, Std.bind_assoc]
    refine bind_same ?_
    rintro ⟨r5, it1, p5⟩
    cases r5 with
    | Err e => work_out
    | Ok u =>
      work_out
      refine bind_same ?_
      rintro p6
      refine bind_same ?_
      rintro mark
      refine bind_same ?_
      rintro ⟨r6, place1, p7⟩
      cases r6 with
      | Err e => work_out
      | Ok u =>
        simp only [uncurry_apply_pair, bind_assoc_eq, Std.bind_assoc]
        work_out
        refine bind_same ?_
        rintro ⟨r7, x7, p8⟩
        cases r7 <;> work_out

local macro "same" : term => `(fun _ _ _ => rfl)

open record.Item.pass_with in
theorem Item.fields_good : Good Item.fields Item.Valid Any (fun _ => 16447) (fun t s => { t with effects := s.effects }) := by
  have texts : Good ⟨rest.rest.rest⟩ Item.Valid Any (fun _ => 16392) (fun t s => { s with
      «name» := t.name, short_description := t.short_description, description := t.description,
      action_description := t.action_description }) :=
    .as (.four same LongText.good LongText.good LongText.good LongText.good (fun _ v => v)
      (fun _ _ _ _ _ _ a b c d => ⟨a, b, c, d⟩)) fun _ _ => rfl
  have numbers : Good ⟨rest.rest⟩ Item.Valid Any (fun _ => 16408) (fun t s => { s with
      level := t.level, durability := t.durability, encumbrance := t.encumbrance, no_loot := t.no_loot,
      «name» := t.name, short_description := t.short_description, description := t.description,
      action_description := t.action_description }) :=
    .as (.more (More := ⟨rest.rest.rest⟩) same I32.good I32.good I32.good I32.good texts) fun _ _ => rfl
  have flags : Good ⟨rest⟩ Item.Valid Any (fun _ => 16424) (fun t s => { s with
      flags := t.flags, weight := t.weight, timer := t.timer, rent := t.rent,
      level := t.level, durability := t.durability, encumbrance := t.encumbrance, no_loot := t.no_loot,
      «name» := t.name, short_description := t.short_description, description := t.description,
      action_description := t.action_description }) :=
    .as (.more (More := ⟨rest.rest⟩) same U32.good I32.good I32.good I32.good numbers) fun _ _ => rfl
  exact .as (.more (More := ⟨rest⟩) same U16.good I8.good I32.good (Array.good I32.good (by simp)) flags)
    fun _ _ => rfl

theorem Item.effects_good : Good Item.effects Item.Valid Any (fun _ => 30) (fun t s => { s with effects := t.effects }) :=
  .as (.one same (Array.good ItemEffect.good (by simp))) fun _ _ => rfl

theorem Item.pass_safe (it : record.Item) (place : record.Place) (r : read.Reader) (valid : Item.Valid it)
    (fine : r.Fine) : record.Item.pass_with reading it place r ⦃ x => r.To x.2.2.2 ∧
      ∀ mark, x.1 = .Ok mark → Item.Valid x.2.1 ∧ x.2.2.2.left + 1 < r.left ⦄ := by
  rw [Item.pass_with_is]
  refine spec_bind (Item.fields_good.safe it r valid fine) ?_
  rintro ⟨result, it1, r1⟩ ⟨near1, ok1⟩
  dsimp only at near1 ok1
  cases result with
  | Err e => work_out; exact (spec_ok _).mpr ⟨near1, by simp⟩
  | Ok u =>
    obtain ⟨valid1, less1⟩ := ok1 rfl
    simp only [read.Reader.Insts.SavefilePassPassDamageAt.next, read.Reader.Insts.SavefilePassPassDamageAt.here]
    work_out
    refine spec_bind (Place.good.safe place _ trivial (near1.fine fine)) ?_
    rintro ⟨result, place1, r2⟩ ⟨near2, ok2⟩
    dsimp only at near2 ok2
    have near : r.To r2 := near1.trans near2
    cases result with
    | Err e => work_out; exact (spec_ok _).mpr ⟨near, by simp⟩
    | Ok u =>
      have less2 : r2.left < r1.left := (ok2 rfl).2
      work_out
      refine spec_bind (Item.effects_good.safe it1 r2 valid1 (near.fine fine)) ?_
      rintro ⟨result, it2, r3⟩ ⟨near3, ok3⟩
      dsimp only at near3 ok3
      cases result with
      | Err e => work_out; exact (spec_ok _).mpr ⟨near.trans near3, by simp⟩
      | Ok u =>
        obtain ⟨valid3, less3⟩ := ok3 rfl
        work_out
        exact (spec_ok _).mpr ⟨near.trans near3, fun _ _ => ⟨valid3, by dsimp only; omega⟩⟩

theorem Item.pass_same (it : record.Item) (place : record.Place) (valid : Item.Valid it) : ∃ bytes,
    bytes.length ≤ 16483 ∧
    (∀ w : write.Writer, w.file.val.length ≤ 16777216 → record.Item.pass_with writing it place w ⦃ x =>
      (∀ mark, x.1 = .Ok mark → x.2.1 = it ∧ x.2.2.1 = place ∧ x.2.2.2.file.val = w.file.val ++ bytes ∧
        x.2.2.2.file.val.length ≤ 16777216) ∧
      ((∀ mark, x.1 ≠ .Ok mark) → 16777216 < w.file.val.length + bytes.length) ⦄) ∧
    ∀ s place' (r : read.Reader), r.Has bytes → record.Item.pass_with reading s place' r ⦃ x =>
      (∃ mark, x.1 = .Ok mark) ∧ x.2.1 = it ∧ x.2.2.1 = place ∧ r.After bytes.length x.2.2.2 ⦄ := by
  obtain ⟨b1, l1, w1, g1⟩ := Item.fields_good.same it valid
  obtain ⟨b2, l2, w2, g2⟩ := Place.good.same place trivial
  obtain ⟨b3, l3, w3, g3⟩ := Item.effects_good.same it valid
  refine ⟨b1 ++ b2 ++ b3, by simp only [List.length_append]; omega, fun w short => ?_, fun s place' r has => ?_⟩
  · rw [Item.pass_with_is]
    refine spec_bind (w1 w short) ?_
    rintro ⟨result, it1, wr1⟩ h
    cases result with
    | Err e => no_room h.2
    | Ok u =>
      obtain ⟨is1, file1, short1⟩ := h.1 rfl
      dsimp only at is1 file1 short1
      subst is1
      simp only [write.Writer.Insts.SavefilePassPassTooLongTuple.next,
        write.Writer.Insts.SavefilePassPassTooLongTuple.here]
      work_out
      refine spec_bind (w2 wr1 short1) ?_
      rintro ⟨result, place1, wr2⟩ h
      cases result with
      | Err e => no_room h.2 as_in file1
      | Ok u =>
        obtain ⟨is2, file2, short2⟩ := h.1 rfl
        dsimp only at is2 file2 short2
        subst is2
        work_out
        refine spec_bind (w3 wr2 short2) ?_
        rintro ⟨result, it2, wr3⟩ h
        cases result with
        | Err e => no_room h.2 as_in file2, file1
        | Ok u =>
          obtain ⟨is3, file3, short3⟩ := h.1 rfl
          dsimp only at is3 file3 short3
          subst is3
          work_out
          exact (spec_ok _).mpr ⟨fun _ _ => ⟨rfl, rfl, by dsimp only; rw [file3, file2, file1]; simp, short3⟩, fun h => absurd rfl (h _)⟩
  · rw [Item.pass_with_is]
    refine spec_bind (g1 s trivial r has.first.first) ?_
    rintro ⟨result, it1, r1⟩ ⟨h, h', after1⟩
    dsimp only at h h' after1
    subst h h'
    simp only [read.Reader.Insts.SavefilePassPassDamageAt.next, read.Reader.Insts.SavefilePassPassDamageAt.here]
    work_out
    refine spec_bind (g2 place' trivial _ (read.Reader.Has.next (r' := r1) has.first after1)) ?_
    rintro ⟨result, place1, r2⟩ ⟨h, h', after2⟩
    dsimp only at h h' after2
    subst h h'
    have after2 : r.After (b1 ++ b2).length r2 := by rw [List.length_append]; exact after1.trans after2
    work_out
    refine spec_bind (g3 _ trivial r2 (has.next after2)) ?_
    rintro ⟨result, it2, r3⟩ ⟨h, h', after3⟩
    dsimp only at h h' after3
    subst h h'
    work_out
    exact (spec_ok _).mpr ⟨⟨_, rfl⟩, rfl, rfl, by rw [List.length_append]; exact after2.trans after3⟩

end savefile
