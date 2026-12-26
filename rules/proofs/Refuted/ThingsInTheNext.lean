import Proofs.Things
import Proofs.ThingsWaiting
open Aeneas Aeneas.Std Result WP

/-! The code that puts a thing on the list before it looks how many are on it. So what is in the thing is
said to be in the one that comes next. -/

namespace rules.things
open rules.handles rules.within
open rules.table (answer)

/-- One turn of this code, when one waits that somebody opens. -/
private theorem turn {T : Type} {ONES : U8} {s : Things T ONES} {book : Book T} {most : Nat}
    (whole : Whole s book most) (room : most + 2 < Usize.max) {F : Type} (asks : core.ops.function.Fn F T Bool)
    (f : F) (always : ∀ value, asks.call f value = ok true) (left listed : alloc.vec.Vec Listed) (one : Listed)
    (waits : left.val = [one]) (few : listed.val.length ≤ 1) {value : T}
    (found : (book.life one.thing.val).found = some value) :
    Things.listed_loop1.body asks s f left listed ⦃ turn => ∃ left' listed' n, turn = .cont (left', listed') ∧
      listed'.val = listed.val ++ [one] ∧ n.val = listed.val.length + 1 ∧
      left'.val.reverse = there s.within (.Member one.thing) (.Inside n) ⦄ := by
  unfold Things.listed_loop1.body
  have more : alloc.vec.Vec.is_empty left = ok false := by simp [alloc.vec.Vec.is_empty, waits]
  simp only [more, bind_ok, Bool.false_eq_true, ite_false]
  have len : left.val.length = 1 := by rw [waits]; rfl
  step as ⟨i1, hi1⟩
  have at_ : i1.val = 0 := by scalar_tac
  step as ⟨last, left1, hlast, hleft1⟩
  have hlast : last = one := by rw [hlast]; simp [waits, at_]
  have hleft1 : left1.val = [] := by rw [hleft1, waits, at_]; rfl
  subst hlast
  rw [handles.get_finds whole.keeps, found]
  simp only [bind_ok, always]
  step as ⟨listed1, hlisted1⟩
  simp only [ite_true]
  have fits := whole.good.no_more (whole.good.nodup (.Member last.thing)) fun b hb => by
    rw [(whole.good.on_list b _).mp hb]; simp
  apply spec_bind (wait_spec whole.good (.Member last.thing) (.Inside (alloc.vec.Vec.len listed1)) left1
    (by rw [hleft1]; simp; omega))
  intro left2 hleft2
  simp only [spec_ok]
  exact ⟨left2, listed1, alloc.vec.Vec.len listed1, rfl, hlisted1, by simp [hlisted1], by rw [hleft2, hleft1]; simp⟩

/-- Whoever opens everything. -/
private def all : core.ops.function.Fn Unit Unit Bool where
  FnMutInst := {
    FnOnceInst := { call_once := fun _ _ => ok true }
    call_mut := fun _ _ => ok (true, ()) }
  call := fun _ _ => ok true

private abbrev floor : Holder := .Other 0#u8 0#u64

theorem what_is_said_to_be_in_the_next_is_noticed : ¬ WhatIsMetIsListed Unit := by
  intro claim
  have many : 8 < Usize.max := by scalar_tac
  obtain ⟨s0, new, whole0⟩ := answer (new_is_whole Unit 2#u8)
  -- A thing comes to a floor, and another one into it.
  obtain ⟨⟨r1, s1⟩, did1, h1⟩ := answer (add_spec whole0 (by omega) () floor)
  cases r1 with
  | Err why =>
    obtain ⟨-, no | ⟨-, -, full⟩⟩ := h1
    · cases no with
      | taken one _ => obtain ⟨kind, b, x, y⟩ := one; cases x; simp at y
    · simp [Book.empty, handles.NEVER] at full
  | Ok a =>
    obtain ⟨-, ha, left, whole1, moved1⟩ := h1
    have here1 : Book.finds ((Book.empty Unit handles.NEVER).step (.insert ())) a = some () := by
      simp [Book.finds, Book.step, left, ha, handles.Life.found]
    obtain ⟨⟨r2, s2⟩, did2, h2⟩ := answer (add_spec whole1 (by omega) () (.Member a))
    cases r2 with
    | Err why =>
      obtain ⟨-, no | ⟨-, -, full⟩⟩ := h2
      · cases no with
        | gone none_ => rw [here1] at none_; cases none_
        | taken one _ => obtain ⟨kind, b, x, y⟩ := one; cases x
      · simp [Book.step, Book.empty, handles.NEVER] at full
    | Ok b =>
      obtain ⟨-, hb, -, whole2, moved2⟩ := h2
      have ne : a ≠ b := by
        rintro rfl
        rw [ha] at hb
        simp [Book.step, left] at hb
      have ne_ : a.val ≠ b.val := fun h => ne (UScalar.eq_of_val_eq h)
      -- What is in each place.
      have empty : ∀ k, s0.within.list k = [] := fun k => by
        have := whole0.good.no_more (whole0.good.nodup k) fun x hx => by
          rw [(whole0.good.on_list x _).mp hx]; simp
        exact List.eq_nil_of_length_eq_zero (by omega)
      have on1 : ∀ k, s1.within.list k = if k = floor then [a] else [] := fun k => by
        rw [moved_list moved1, empty]; simp
      have on2 : ∀ k, s2.within.list k = if k = .Member a then [b] else if k = floor then [a] else [] := by
        intro k
        rw [moved_list moved2, on1]
        by_cases x : k = .Member a
        · subst x; simp [floor]
        · by_cases y : k = floor <;> simp [x, y, ne_]
      have stays : ∀ x : Birth, s2.within.hold x ≠ none →
          (((((Book.empty Unit handles.NEVER).step (.insert ())).step (.insert ())).life x.val).found = some ()) := by
        intro x hx
        obtain ⟨value, hv⟩ := Option.ne_none_iff_exists'.mp fun y => hx ((whole2.both x).mp y)
        exact hv
      have a_there := stays a (by rw [(whole2.good.on_list a floor).mp (by rw [on2]; simp [floor])]; simp)
      have b_there := stays b (by rw [(whole2.good.on_list b (.Member a)).mp (by rw [on2]; simp)]; simp)
      have after : After [.add () floor, .add () (.Member a)] s2 := by
        simp [After, new, Things.run, Things.step, did1, did2]
      -- The list of what is on the floor.
      let places : Slice Holder := .from [floor] (by scalar_tac)
      have is_list : places.val = [floor] := rfl
      obtain ⟨list, did, -, -, right, -⟩ := claim 2#u8 _ s2 _ _ _ (by simp; omega) after whole2.says Unit all ()
        (fun _ => true) (fun _ => rfl) places (by simp [is_list]) (by simp [is_list, floor])
      obtain ⟨left0, first, hleft0⟩ := answer (first_spec whole2 (by omega) places (by simp [is_list]))
      have hleft0 : left0.val = [⟨a, .Place floor⟩] := by
        have : begins s2.within places.val = [⟨a, .Place floor⟩] := by
          simp [is_list, begins, there, on2, floor]
        rw [this] at hleft0
        simpa using congrArg List.reverse hleft0
      obtain ⟨_, turn1, left1, listed1, n1, rfl, hlisted1, hn1, hleft1⟩ := answer
        (turn whole2 (by omega) all () (fun _ => rfl) left0 (alloc.vec.Vec.new Listed) _ hleft0 (by simp) a_there)
      have hleft1 : left1.val = [⟨b, .Inside n1⟩] := by
        simpa [there, on2] using congrArg List.reverse hleft1
      obtain ⟨_, turn2, left2, listed2, n2, rfl, hlisted2, -, hleft2⟩ := answer
        (turn whole2 (by omega) all () (fun _ => rfl) left1 listed1 _ hleft1 (by simp [hlisted1]) b_there)
      have hleft2 : left2.val = [] := by
        have : Holder.Member b ≠ .Member a := fun x => ne (Holder.Member.inj x).symm
        simpa [there, on2, this, floor] using congrArg List.reverse hleft2
      have turn3 : Things.listed_loop1.body all s2 () left2 listed2 = ok (.done listed2) := by
        unfold Things.listed_loop1.body
        simp [alloc.vec.Vec.is_empty, hleft2]
      have is : s2.listed all places () = ok listed2 := by
        unfold Things.listed
        simp only [first, bind_ok]
        unfold Things.listed_loop1
        rw [loop]; simp only [turn1, bind_ok]
        rw [loop]; simp only [turn2, bind_ok]
        rw [loop]; simp only [turn3, bind_ok]
      rw [is] at did
      have did : listed2 = list := Result.ok_injective did
      subst did
      have second : listed2.val[1]? = some ⟨b, .Inside n1⟩ := by simp [hlisted2, hlisted1]
      obtain ⟨c, hc, -⟩ := right 1 _ second
      have : n1.val = 1 := by simpa using hn1
      rw [this] at hc
      simp [hlisted2, hlisted1] at hc

end rules.things
