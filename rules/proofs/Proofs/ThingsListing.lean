import Proofs.ThingsWaiting
import Proofs.ThingsClaims
open Aeneas Aeneas.Std Result WP

/-! The code that lists what is in some places: until nothing waits any more. -/

namespace rules.things
open rules.handles rules.within
open rules.table (answer)

variable {T : Type} {ONES : U8} {s : Things T ONES} {book : Book T} {most : Nat}

/-- Whoever asks what somebody opens, asks of what the numbers find. -/
def Opened (book : Book T) (opens : T → Bool) (b : Birth) : Prop :=
  ∃ value, Book.finds book b = some value ∧ opens value = true

theorem Listing.no_more {places : List Holder} {opens : Birth → Prop} {out left : List Listed}
    (good : Good s.within most) (listing : Listing s.within places opens out left) :
    out.length + left.length ≤ most := by
  have := good.no_more listing.once fun b hb => by
    obtain ⟨h, held, -⟩ := (listing.met b hb).under
    rw [held]; simp
  simpa [names] using this

/-- One turn: nothing waits any more, or one more is on the list. -/
theorem turn_spec (whole : Whole s book most) (room : most < Usize.max) {places : List Holder}
    (apart : ∀ c h, .Member c ∈ places → s.within.hold c = some h → ¬ IsWith s.within.hold places h)
    {F : Type} (asks : core.ops.function.Fn F T Bool) (f : F) (opens : T → Bool)
    (always : ∀ value, asks.call f value = ok (opens value)) (left listed : alloc.vec.Vec Listed)
    (listing : Listing s.within places (Opened book opens) listed.val left.val.reverse) :
    Things.listed_loop1.body asks s f left listed ⦃ turn => match turn with
      | .done list => Listing s.within places (Opened book opens) list.val []
      | .cont (left', listed') =>
          Listing s.within places (Opened book opens) listed'.val left'.val.reverse ∧
          listed'.val.length = listed.val.length + 1 ⦄ := by
  have fits := listing.no_more whole.good
  unfold Things.listed_loop1.body
  rcases List.eq_nil_or_concat left.val with none_ | ⟨before, one, some_⟩
  · rw [none_] at listing
    simpa [alloc.vec.Vec.is_empty, none_] using listing
  · have len : left.val.length = before.length + 1 := by rw [some_]; simp
    have more : alloc.vec.Vec.is_empty left = ok false := by simp [alloc.vec.Vec.is_empty, some_]
    simp only [more, bind_ok, Bool.false_eq_true, ite_false]
    step as ⟨i1, hi1⟩
    have at_ : i1.val = before.length := by scalar_tac
    step as ⟨last, left1, hlast, hleft1⟩
    have hlast : last = one := by rw [hlast]; simp [some_, at_]
    have hleft1 : left1.val = before := by
      rw [hleft1, some_, at_]; simp [List.eraseIdx_append_of_length_le]
    subst hlast
    have now : left.val.reverse = last :: left1.val.reverse := by rw [some_, hleft1]; simp
    rw [now] at listing
    have goes_on : ∀ is_open : Bool, (is_open = true ↔ Opened book opens last.thing) →
        (do
          let left2 ← if is_open then
              s.wait (.Member last.thing) (.Inside (alloc.vec.Vec.len listed)) left1
            else ok left1
          let listed1 ← alloc.vec.Vec.push listed last
          ok (ControlFlow.cont (left2, listed1)) : Result (ControlFlow _ (alloc.vec.Vec Listed)))
          ⦃ turn => match turn with
            | .done list => Listing s.within places (Opened book opens) list.val []
            | .cont (left', listed') =>
                Listing s.within places (Opened book opens) listed'.val left'.val.reverse ∧
                listed'.val.length = listed.val.length + 1 ⦄ := by
      intro is_open is
      cases is_open with
      | false =>
        have on := listing.shut (n := alloc.vec.Vec.len listed) apart (fun yes => by simpa using is.mpr yes) (by simp)
        simp only [Bool.false_eq_true, ite_false, bind_ok]
        step as ⟨listed1, hlisted1⟩
        rw [← hlisted1] at on
        exact ⟨on, by rw [hlisted1]; simp⟩
      | true =>
        have on := listing.opened (n := alloc.vec.Vec.len listed) whole.good apart (is.mp rfl) (by simp)
        have fits' := on.no_more whole.good
        simp only [List.length_append, List.length_reverse, there, List.length_map, List.length_cons,
          List.length_nil] at fits'
        simp only [ite_true]
        apply spec_bind (wait_spec whole.good (.Member last.thing) (.Inside (alloc.vec.Vec.len listed)) left1
          (by omega))
        intro left2 hleft2
        step as ⟨listed1, hlisted1⟩
        rw [← hleft2, ← hlisted1] at on
        exact ⟨on, by rw [hlisted1]; simp⟩
    rw [handles.get_finds whole.keeps]
    simp only [bind_ok]
    cases found : (book.life last.thing.val).found with
    | none =>
      simp only [bind_ok]
      refine goes_on false ⟨fun h => by simp at h, ?_⟩
      rintro ⟨value, is, -⟩
      rw [Book.finds, found] at is; cases is
    | some value =>
      simp only [always, bind_ok]
      refine goes_on (opens value) ⟨fun yes => ⟨value, found, yes⟩, ?_⟩
      rintro ⟨value', is, yes⟩
      rw [Book.finds, found] at is; cases is
      exact yes

/-- One after the other, until nothing waits. There is an end, as nobody waits twice. -/
theorem rest_spec (whole : Whole s book most) (room : most < Usize.max) {places : List Holder}
    (apart : ∀ c h, .Member c ∈ places → s.within.hold c = some h → ¬ IsWith s.within.hold places h)
    {F : Type} (asks : core.ops.function.Fn F T Bool) (f : F) (opens : T → Bool)
    (always : ∀ value, asks.call f value = ok (opens value)) :
    ∀ (n : Nat) (left listed : alloc.vec.Vec Listed), most < listed.val.length + n →
      Listing s.within places (Opened book opens) listed.val left.val.reverse →
      s.listed_loop1 asks f left listed
        ⦃ list => Listing s.within places (Opened book opens) list.val [] ⦄ := by
  intro n
  induction n with
  | zero =>
    intro left listed few listing
    have := listing.no_more whole.good
    omega
  | succ n ih =>
    intro left listed few listing
    unfold Things.listed_loop1 loop
    apply spec_bind (turn_spec whole room apart asks f opens always left listed listing)
    intro turn is
    cases turn with
    | done list => simpa using is
    | cont x =>
      obtain ⟨left', listed'⟩ := x
      obtain ⟨listing', one_more⟩ := is
      exact ih left' listed' (by omega) listing'

theorem what_is_met_is_listed : WhatIsMetIsListed T := by
  intro ONES steps s found place members room after told F asks f opens always places once apart
  obtain ⟨book, whole⟩ := after.whole room
  obtain ⟨rfl, rfl, rfl⟩ := whole.said told
  have : s.listed asks places f ⦃ list => Listing s.within places.val (Opened book opens) list.val [] ⦄ := by
    unfold Things.listed
    apply spec_bind (first_spec whole room places once)
    intro left hleft
    refine rest_spec whole room apart asks f opens always (steps.length + 1) left _ (by simp) ?_
    rw [hleft]
    exact .begins whole.good once
  obtain ⟨list, did, listing⟩ := answer this
  obtain ⟨nodup, mem, order⟩ := listing.ends
  exact ⟨list, did, nodup, mem, listing.right, order⟩

end rules.things
