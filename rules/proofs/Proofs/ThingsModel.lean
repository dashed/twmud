import Claims.ThingsModel
import Proofs.ThingsClaims
open Aeneas Aeneas.Std Result WP

namespace rules.things
open rules.handles rules.within
open rules.table (answer)
open model.places (State)

variable {T : Type} {ONES : U8}

/-! ## List ordering helpers (`BeforeList`) -/

private theorem before_cons {α : Type} {x y b : α} {l : List α} :
    BeforeList x y (b :: l) ↔ (x = b ∧ y ∈ l) ∨ BeforeList x y l := by
  constructor
  · rintro ⟨l1, l2, l3, h⟩
    cases l1 with
    | nil =>
      simp only [List.nil_append, List.cons_append, List.cons.injEq] at h
      exact .inl ⟨h.1.symm, by rw [h.2]; simp⟩
    | cons a rest =>
      simp only [List.cons_append, List.cons.injEq] at h
      exact .inr ⟨rest, l2, l3, h.2⟩
  · rintro (⟨rfl, hy⟩ | ⟨l1, l2, l3, rfl⟩)
    · obtain ⟨l2, l3, rfl⟩ := List.append_of_mem hy
      exact ⟨[], l2, l3, rfl⟩
    · exact ⟨b :: l1, l2, l3, rfl⟩

private theorem before_mem {α : Type} {x y : α} {l : List α} (h : BeforeList x y l) :
    x ∈ l ∧ y ∈ l := by
  rcases h with ⟨l1, l2, l3, rfl⟩
  simp

private theorem before_filter {α : Type} {x y : α} {p : α → Bool} {l : List α} :
    BeforeList x y (l.filter p) ↔ BeforeList x y l ∧ p x = true ∧ p y = true := by
  induction l with
  | nil => simp [BeforeList]
  | cons a rest ih =>
    cases hpa : p a with
    | false =>
      simp only [List.filter, hpa, ih, before_cons]
      constructor
      · rintro ⟨h, hx, hy⟩; exact ⟨.inr h, hx, hy⟩
      · rintro ⟨⟨rfl, _⟩ | h, hx, hy⟩
        · rw [hpa] at hx; cases hx
        · exact ⟨h, hx, hy⟩
    | true =>
      simp only [List.filter, hpa, before_cons, List.mem_filter, ih]
      constructor
      · rintro (⟨rfl, hy, hpy⟩ | ⟨h, hx, hy⟩)
        · exact ⟨.inl ⟨rfl, hy⟩, hpa, hpy⟩
        · exact ⟨.inr h, hx, hy⟩
      · rintro ⟨⟨rfl, hy⟩ | h, hx, hy'⟩
        · exact .inl ⟨rfl, hy, hy'⟩
        · exact .inr ⟨h, hx, hy'⟩

/-! ## Bridging `Whole` and `Shows` -/

/-- `Shows`, expressed directly in terms of `s.within.hold`, `s.within.list`, and `Book.finds book`. -/
private structure Beside (HANDS : Set Place) (m : State Birth Place) (s : Things T ONES)
    (book : Book T) : Prop where
  there : ∀ b, b ∈ m.there ↔ Book.finds book b ≠ none
  nowhere : m.nowhere = ∅
  held : ∀ b h, (b, h) ∈ m.held ↔ s.within.hold b = some h.holder
  inside : ∀ b c, (b, c) ∈ m.inside ↔ s.within.hold b = some (.Member c)
  holds : ∀ h b, (h, b) ∈ m.holds ↔ b ∈ s.within.list h.holder
  contains : ∀ c b, (c, b) ∈ m.contains ↔ b ∈ s.within.list (.Member c)
  before : ∀ x y, (x, y) ∈ m.before ↔ ∃ k, BeforeList x y (s.within.list k)
  counted : ∀ x c, (x, c) ∈ m.counted ↔ x ≠ c ∧ Leads s.within.hold x c
  load : ∀ x h, (x, h) ∈ m.load ↔
    h ∈ HANDS ∧ ∃ root, Leads s.within.hold x root ∧ s.within.hold root = some h.holder

private theorem shows_iff_beside {HANDS : Set Place} {m : State Birth Place} {s : Things T ONES}
    {book : Book T} {most : Nat} (whole : Whole s book most) :
    Shows HANDS m s ↔ Beside HANDS m s book := by
  have hsays := whole.says
  have place_eq : ∀ place, (∀ b, s.place b = ok (place b)) → place = s.within.hold := by
    intro place hp
    funext b
    have h1 := hsays.place b
    rw [hp b] at h1
    exact Result.ok_injective h1
  have mem_iff : ∀ k b,
      (∃ list, s.members k = ok list ∧ b ∈ list.val.map (·.value)) ↔ b ∈ s.within.list k := by
    intro k b
    obtain ⟨list0, hl0, hmap0⟩ := hsays.members k
    constructor
    · rintro ⟨list, hl, hb⟩
      rw [hl0] at hl
      cases Result.ok_injective hl
      rwa [← hmap0]
    · intro hb
      exact ⟨list0, hl0, hmap0 ▸ hb⟩
  have before_iff : ∀ x y,
      (∃ k list, s.members k = ok list ∧ BeforeList x y (list.val.map (·.value))) ↔
      ∃ k, BeforeList x y (s.within.list k) := by
    intro x y
    constructor
    · rintro ⟨k, list, hl, hb⟩
      obtain ⟨list0, hl0, hmap0⟩ := hsays.members k
      rw [hl0] at hl
      cases Result.ok_injective hl
      exact ⟨k, hmap0 ▸ hb⟩
    · rintro ⟨k, hb⟩
      obtain ⟨list0, hl0, hmap0⟩ := hsays.members k
      exact ⟨k, list0, hl0, hmap0.symm ▸ hb⟩
  have get_iff : ∀ b, (∃ v, s.get b = ok (some v)) ↔ Book.finds book b ≠ none := by
    intro b
    rw [hsays.get b]
    constructor
    · rintro ⟨v, hv⟩
      have := Result.ok_injective hv
      simp [this]
    · intro hne
      obtain ⟨v, hv⟩ := Option.ne_none_iff_exists'.mp hne
      exact ⟨v, congrArg ok hv⟩
  have place_some : ∀ b k, s.place b = ok (some k) ↔ s.within.hold b = some k := by
    intro b k
    rw [hsays.place b]
    exact ⟨fun h => Result.ok_injective h, fun h => congrArg ok h⟩
  constructor
  · intro sh
    refine ⟨fun b => (sh.there b).trans (get_iff b), sh.nowhere,
      fun b h => (sh.held b h).trans (place_some b h.holder),
      fun b c => (sh.inside b c).trans (place_some b (.Member c)),
      fun h b => (sh.holds h b).trans (mem_iff h.holder b),
      fun c b => (sh.contains c b).trans (mem_iff (.Member c) b),
      fun x y => (sh.before x y).trans (before_iff x y),
      fun x c => ?_, fun x h => ?_⟩
    · rw [sh.counted x c]
      constructor
      · rintro ⟨hne, place, hp, hl⟩
        rw [place_eq place hp] at hl
        exact ⟨hne, hl⟩
      · rintro ⟨hne, hl⟩
        exact ⟨hne, s.within.hold, hsays.place, hl⟩
    · rw [sh.load x h]
      constructor
      · rintro ⟨hh, place, root, hp, hl, hr⟩
        rw [place_eq place hp] at hl hr
        exact ⟨hh, root, hl, hr⟩
      · rintro ⟨hh, root, hl, hr⟩
        exact ⟨hh, s.within.hold, root, hsays.place, hl, hr⟩
  · intro be
    refine ⟨fun b => (be.there b).trans (get_iff b).symm, be.nowhere,
      fun b h => (be.held b h).trans (place_some b h.holder).symm,
      fun b c => (be.inside b c).trans (place_some b (.Member c)).symm,
      fun h b => (be.holds h b).trans (mem_iff h.holder b).symm,
      fun c b => (be.contains c b).trans (mem_iff (.Member c) b).symm,
      fun x y => (be.before x y).trans (before_iff x y).symm,
      fun x c => ?_, fun x h => ?_⟩
    · rw [be.counted x c]
      constructor
      · rintro ⟨hne, hl⟩
        exact ⟨hne, s.within.hold, hsays.place, hl⟩
      · rintro ⟨hne, place, hp, hl⟩
        rw [place_eq place hp] at hl
        exact ⟨hne, hl⟩
    · rw [be.load x h]
      constructor
      · rintro ⟨hh, root, hl, hr⟩
        exact ⟨hh, s.within.hold, root, hsays.place, hl, hr⟩
      · rintro ⟨hh, place, root, hp, hl, hr⟩
        rw [place_eq place hp] at hl hr
        exact ⟨hh, root, hl, hr⟩

/-! ## `Leads` algebra -/

private theorem leads_trans {hold : Birth → Option Holder} {x y z : Birth}
    (h1 : Leads hold x y) (h2 : Leads hold y z) : Leads hold x z := by
  induction h1 with
  | here _ => exact h2
  | over at_ _ ih => exact .over at_ (ih h2)

private theorem leads_not_mem {hold : Birth → Option Holder} {x y : Birth}
    (h : Leads hold x y) (hnone : hold x = none) : x = y := by
  cases h with
  | here _ => rfl
  | over at_ _ => rw [hnone] at at_; cases at_

private theorem leads_other_eq {hold : Birth → Option Holder} {x y : Birth} {k : U8} {id : U64}
    (h : Leads hold x y) (ho : hold x = some (.Other k id)) : x = y := by
  cases h with
  | here _ => rfl
  | over at_ _ => rw [ho] at at_; cases at_

private theorem leads_no_cycle {w : Within} {most : Nat} (good : Good w most) {x y : Birth}
    (h1 : Leads w.hold x y) (h2 : Leads w.hold y x) : x = y := by
  cases h1 with
  | here _ => rfl
  | over at_ rest =>
    exfalso
    exact (good.ends _).no_circle _ at_ (leads_trans rest h2)

private theorem leads_map {h1 h2 : Birth → Option Holder} {x y : Birth}
    (hl : Leads h1 x y) (h : ∀ a c, h1 a = some (.Member c) → h2 a = some (.Member c)) :
    Leads h2 x y := by
  induction hl with
  | here a => exact .here a
  | over hat _ ih => exact .over (h _ _ hat) ih

private theorem leads_to_unborn {s : Things T ONES} {book : Book T} {most : Nat}
    (whole : Whole s book most) {x b : Birth} (hl : Leads s.within.hold x b)
    (hunborn : Book.finds book b = none) : x = b := by
  induction hl with
  | here _ => rfl
  | over hat _ ih =>
    obtain rfl := ih hunborn
    exact absurd hunborn (whole.inside _ _ hat)

private theorem leads_to_none_false {s : Things T ONES} {book : Book T} {most : Nat}
    (whole : Whole s book most) {x b : Birth} (hl : Leads s.within.hold x b)
    (hnone : s.within.hold b = none) (hne : s.within.hold x ≠ none) : False := by
  induction hl with
  | here _ => exact hne hnone
  | over hat _ ih => exact ih hnone (fun h => whole.inside _ _ hat ((whole.both _).mpr h))

private theorem leads_out_iff {w : Within} {most : Nat} (good : Good w most)
    (b x y : Birth) :
    Leads (fun z => if z = b then none else w.hold z) x y ↔
      Leads w.hold x y ∧ (x = y ∨ ¬ (Leads w.hold x b ∧ b ≠ y ∧ Leads w.hold b y)) := by
  let hold' : Birth → Option Holder := fun z => if z = b then none else w.hold z
  show Leads hold' x y ↔ _
  constructor
  · intro hl
    induction hl with
    | here a => exact ⟨.here a, .inl rfl⟩
    | @over a d c hat rest ih =>
      have hne : a ≠ b := by
        intro h; subst h; simp [hold'] at hat
      have hat' : w.hold a = some (.Member c) := by simpa [hold', hne] using hat
      refine ⟨.over hat' ih.1, ?_⟩
      by_cases had : a = d
      · exact .inl had
      · refine .inr fun ⟨hab, hbd, hbdl⟩ => ?_
        cases hab with
        | here _ => exact hne rfl
        | over hat2 hcb =>
          rw [hat'] at hat2
          injection hat2 with hc
          injection hc with hc
          subst hc
          rcases ih.2 with rfl | hnot
          · exact hbd (leads_no_cycle good hcb hbdl).symm
          · exact hnot ⟨hcb, hbd, hbdl⟩
  · rintro ⟨hl, hcond⟩
    induction hl with
    | here a => exact .here a
    | @over a d c hat rest ih =>
      by_cases hab : a = b
      · subst hab
        rcases hcond with rfl | hnot
        · exact .here a
        · exact absurd ⟨.here a, fun h => by subst h; exact (good.ends a).no_circle c hat rest,
            .over hat rest⟩ hnot
      · have hat' : hold' a = some (.Member c) := by simp [hold', hab, hat]
        refine .over hat' (ih ?_)
        by_cases hcd : c = d
        · exact .inl hcd
        · refine .inr fun ⟨hcb, hbd, hbdl⟩ => ?_
          rcases hcond with rfl | hnot
          · exact (good.ends a).no_circle c hat rest
          · exact hnot ⟨.over hat hcb, hbd, hbdl⟩

private theorem part_of_beside {HANDS : Set Place} {m : State Birth Place} {s : Things T ONES}
    {book : Book T} (be : Beside HANDS m s book) (x y : Birth) :
    m.part_of x y ↔ Leads s.within.hold x y := by
  unfold State.part_of
  rw [be.counted x y]
  constructor
  · rintro (rfl | ⟨-, hl⟩)
    · exact .here x
    · exact hl
  · intro hl
    by_cases h : x = y
    · exact .inl h
    · exact .inr ⟨h, hl⟩

private theorem place_holder_inj {h1 h2 : Place} (heq : h1.holder = h2.holder) : h1 = h2 := by
  rcases h1 with ⟨k1, b1⟩
  rcases h2 with ⟨k2, b2⟩
  simp [Place.holder] at heq
  exact Prod.ext heq.1 heq.2

private theorem has_place_of_not_refused {HANDS : Set Place} {m : State Birth Place}
    {s : Things T ONES} {book : Book T} (be : Beside HANDS m s book) (h : Place)
    (free : ∀ why, ¬ Refuses ONES (Book.finds book) s.within.list h.holder why) :
    m.has_place (slotsOf ONES) h := by
  by_cases hslot : h ∈ slotsOf ONES
  · refine .inr fun x hx => ?_
    have hmem : x ∈ s.within.list h.holder := (be.holds h x).mp hx
    have hnil := (not_refused free).2 ⟨h.1, h.2, rfl, hslot⟩
    rw [hnil] at hmem; cases hmem
  · exact .inl hslot

/-- Helper for any step that sets `hold' = update hold b (some dest)` and `list' = move b to front of dest`,
covering `add_in`, `add_inside`, `put_in`, and `put_inside`. -/
private theorem beside_after_add_in {HANDS : Set Place} {m : State Birth Place}
    {s s' : Things T ONES} {book : Book T} {most : Nat} {value : T} {b : Birth} {h : Place}
    (whole : Whole s book most) (be : Beside HANDS m s book)
    (hb : b.val = book.next) (hleft : book.next ≠ handles.NEVER)
    (whole' : Whole s' (book.step (.insert value)) (most + 1))
    (moved : Moved s.within s'.within b h.holder) :
    Beside HANDS ((m.made b).into_holder HANDS b h) s' (book.step (.insert value)) := by
  have hunborn : Book.finds book b = none := by
    show (book.life b.val).found = none
    rw [whole.keeps.sound _ (Nat.le_of_eq hb.symm)]; rfl
  have hnowhere : s.within.hold b = none := (whole.both b).mp hunborn
  have hnot_leads_to_b : ∀ x, Leads s.within.hold x b → x = b :=
    fun _ hl => leads_to_unborn whole hl hunborn
  have hleads' : ∀ x y, Leads s'.within.hold x y ↔ Leads s.within.hold x y := by
    intro x y
    constructor
    · intro hl
      exact leads_map hl fun a c hat => by
        rw [moved.hold] at hat
        by_cases hab : a = b
        · subst hab; simp [Place.holder] at hat
        · simpa [hab] using hat
    · intro hl
      exact leads_map hl fun a c hat => by
        have hab : a ≠ b := fun h => by rw [h, hnowhere] at hat; cases hat
        rw [moved.hold]; simp [hab, hat]
  have hfilter_self : ∀ k, (s.within.list k).filter (· ≠ b) = s.within.list k := by
    intro k
    rw [List.filter_eq_self]
    intro x hx
    have hne : x ≠ b := fun h => by
      have := (whole.good.on_list x k).mp hx
      rw [h, hnowhere] at this; cases this
    simpa using hne
  refine ⟨fun x => ?_, ?_, fun x k => ?_, fun x c => ?_, fun k x => ?_, fun c x => ?_,
    fun x y => ?_, fun x c => ?_, fun x k => ?_⟩
  · simp only [State.into_holder, State.made, Set.mem_insert_iff, be.there]
    by_cases hxb : x = b
    · subst hxb; simp [Book.finds, Book.step, hleft, hb, handles.Life.found]
    · have hne : x.val ≠ book.next := fun z => hxb (UScalar.eq_of_val_eq (z.trans hb.symm))
      simp [Book.finds, Book.step, hleft, hne, hxb]
  · simp [State.into_holder, State.made, be.nowhere]
  · simp only [State.into_holder, State.made, Set.mem_insert_iff, Prod.mk.injEq, be.held, moved.hold]
    by_cases hxb : x = b
    · subst hxb
      simp only [true_and, ite_true, Option.some.injEq]
      constructor
      · rintro (rfl | h0)
        · rfl
        · rw [hnowhere] at h0; cases h0
      · intro heq; exact .inl (place_holder_inj heq.symm)
    · simp [hxb]
  · simp only [State.into_holder, State.made, be.inside, moved.hold]
    by_cases hxb : x = b
    · subst hxb; simp [hnowhere, Place.holder]
    · simp [hxb]
  · simp only [State.into_holder, State.made, Set.mem_insert_iff, Prod.mk.injEq, be.holds,
      moved_list moved, hfilter_self]
    by_cases hkh : k = h
    · subst hkh; simp [eq_comm]
    · have hne : k.holder ≠ h.holder := fun e => hkh (place_holder_inj e)
      simp [hkh, hne]
  · simp only [State.into_holder, State.made, be.contains, moved_list moved, hfilter_self, Place.holder]
    simp
  · simp only [State.into_holder, State.made, Set.mem_setOf_eq, be.before, be.holds]
    constructor
    · rintro (⟨k, hbef⟩ | ⟨rfl, hy⟩)
      · refine ⟨k, ?_⟩
        rw [moved_list moved, hfilter_self]
        split
        · exact before_cons.mpr (.inr hbef)
        · exact hbef
      · refine ⟨h.holder, ?_⟩
        rw [moved_list moved, hfilter_self, if_pos rfl]
        exact before_cons.mpr (.inl ⟨rfl, hy⟩)
    · rintro ⟨k, hbef⟩
      rw [moved_list moved, hfilter_self] at hbef
      by_cases hkh : k = h.holder
      · subst hkh
        rw [if_pos rfl] at hbef
        rcases before_cons.mp hbef with ⟨rfl, hy⟩ | hbef'
        · exact .inr ⟨rfl, hy⟩
        · exact .inl ⟨h.holder, hbef'⟩
      · rw [if_neg hkh] at hbef
        exact .inl ⟨k, hbef⟩
  · simp only [State.into_holder, State.made, be.counted, hleads']
  · have hpart : ∀ x, (m.made b).part_of x b ↔ x = b := by
      intro x
      unfold State.part_of
      simp only [State.made, be.counted]
      exact ⟨fun h => by rcases h with rfl | ⟨_, hl⟩; rfl; exact hnot_leads_to_b x hl, Or.inl⟩
    simp only [State.into_holder, Set.mem_ofPred_eq, hpart]
    simp only [State.made, be.load]
    constructor
    · rintro (⟨hk, root, hl, hroot⟩ | ⟨rfl, hh, rfl⟩)
      · have hrb : root ≠ b := by rintro rfl; rw [hnowhere] at hroot; cases hroot
        exact ⟨hk, root, (hleads' _ _).mpr hl, by rw [moved.hold]; simp [hrb, hroot]⟩
      · exact ⟨hh, x, .here x, by rw [moved.hold]; simp⟩
    · rintro ⟨hk, root, hl, hroot⟩
      have hl0 := (hleads' x root).mp hl
      rw [moved.hold] at hroot
      by_cases hrb : root = b
      · subst hrb
        simp only [ite_true, Option.some.injEq] at hroot
        obtain rfl := place_holder_inj hroot
        exact .inr ⟨rfl, hk, hnot_leads_to_b x hl0⟩
      · simp only [hrb, ite_false] at hroot
        exact .inl ⟨hk, root, hl0, hroot⟩

private theorem beside_after_add_inside {HANDS : Set Place} {m : State Birth Place}
    {s s' : Things T ONES} {book : Book T} {most : Nat} {value : T} {b c : Birth}
    (whole : Whole s book most) (be : Beside HANDS m s book)
    (hb : b.val = book.next) (hleft : book.next ≠ handles.NEVER)
    (hc_there : Book.finds book c ≠ none)
    (whole' : Whole s' (book.step (.insert value)) (most + 1))
    (moved : Moved s.within s'.within b (.Member c)) :
    Beside HANDS ((m.made b).into_item b c) s' (book.step (.insert value)) := by
  have hunborn : Book.finds book b = none := by
    show (book.life b.val).found = none
    rw [whole.keeps.sound _ (Nat.le_of_eq hb.symm)]; rfl
  have hnowhere : s.within.hold b = none := (whole.both b).mp hunborn
  have hbc : b ≠ c := by rintro rfl; exact hc_there hunborn
  have hnot_leads_to_b : ∀ x, Leads s.within.hold x b → x = b :=
    fun _ hl => leads_to_unborn whole hl hunborn
  have hleads' : ∀ x y, Leads s'.within.hold x y ↔
      Leads s.within.hold x y ∨ (x = b ∧ Leads s.within.hold c y) := by
    intro x y
    constructor
    · intro hl
      induction hl with
      | here a => exact .inl (.here a)
      | @over a d e hat rest ih =>
        rw [moved.hold] at hat
        by_cases hab : a = b
        · subst hab
          simp only [ite_true, Option.some.injEq, Holder.Member.injEq] at hat
          subst hat
          rcases ih with hce | ⟨hcb, hce⟩
          · exact .inr ⟨rfl, hce⟩
          · exact absurd hcb.symm hbc
        · simp only [hab, ite_false] at hat
          rcases ih with hde | ⟨rfl, hce⟩
          · exact .inl (.over hat hde)
          · exact absurd hunborn (whole.inside a b hat)
    · rintro (hl | ⟨rfl, hcy⟩)
      · exact leads_map hl fun a e hat => by
          have hab : a ≠ b := fun h => by rw [h, hnowhere] at hat; cases hat
          rw [moved.hold]; simp [hab, hat]
      · refine .over (by rw [moved.hold]; simp) ?_
        exact leads_map hcy fun a e hat => by
          have hab : a ≠ x := fun h => by rw [h, hnowhere] at hat; cases hat
          rw [moved.hold]; simp [hab, hat]
  have hfilter_self : ∀ k, (s.within.list k).filter (· ≠ b) = s.within.list k := by
    intro k
    rw [List.filter_eq_self]
    intro x hx
    have hne : x ≠ b := fun h => by
      have := (whole.good.on_list x k).mp hx
      rw [h, hnowhere] at this; cases this
    simpa using hne
  have hpart_b : ∀ x, (m.made b).part_of x b ↔ x = b := by
    intro x
    unfold State.part_of
    simp only [State.made, be.counted]
    exact ⟨fun h => by rcases h with rfl | ⟨_, hl⟩; rfl; exact hnot_leads_to_b x hl, Or.inl⟩
  have hpart_c : ∀ y, (m.made b).part_of c y ↔ Leads s.within.hold c y := by
    intro y
    simpa [State.part_of, State.made] using part_of_beside be c y
  refine ⟨fun x => ?_, ?_, fun x k => ?_, fun x d => ?_, fun k x => ?_, fun d x => ?_,
    fun x y => ?_, fun x d => ?_, fun x k => ?_⟩
  · simp only [State.into_item, State.made, Set.mem_insert_iff, be.there]
    by_cases hxb : x = b
    · subst hxb; simp [Book.finds, Book.step, hleft, hb, handles.Life.found]
    · have hne : x.val ≠ book.next := fun z => hxb (UScalar.eq_of_val_eq (z.trans hb.symm))
      simp [Book.finds, Book.step, hleft, hne, hxb]
  · simp [State.into_item, State.made, be.nowhere]
  · simp only [State.into_item, State.made, be.held, moved.hold]
    by_cases hxb : x = b
    · subst hxb; simp [hnowhere, Place.holder]
    · simp [hxb]
  · simp only [State.into_item, State.made, Set.mem_insert_iff, Prod.mk.injEq, be.inside, moved.hold]
    by_cases hxb : x = b
    · subst hxb
      simp only [true_and, ite_true, Option.some.injEq, Holder.Member.injEq]
      constructor
      · rintro (rfl | h0)
        · rfl
        · rw [hnowhere] at h0; cases h0
      · intro heq; exact .inl heq.symm
    · simp [hxb]
  · simp only [State.into_item, State.made, be.holds, moved_list moved, hfilter_self, Place.holder]
    simp
  · simp only [State.into_item, State.made, Set.mem_insert_iff, Prod.mk.injEq, be.contains,
      moved_list moved, hfilter_self]
    by_cases hdc : d = c
    · subst hdc; simp [eq_comm]
    · simp [hdc]
  · simp only [State.into_item, State.made, Set.mem_setOf_eq, be.before, be.contains]
    constructor
    · rintro (⟨k, hbef⟩ | ⟨rfl, hy⟩)
      · refine ⟨k, ?_⟩
        rw [moved_list moved, hfilter_self]
        split
        · exact before_cons.mpr (.inr hbef)
        · exact hbef
      · refine ⟨.Member c, ?_⟩
        rw [moved_list moved, hfilter_self, if_pos rfl]
        exact before_cons.mpr (.inl ⟨rfl, hy⟩)
    · rintro ⟨k, hbef⟩
      rw [moved_list moved, hfilter_self] at hbef
      by_cases hkc : k = .Member c
      · subst hkc
        rw [if_pos rfl] at hbef
        rcases before_cons.mp hbef with ⟨rfl, hy⟩ | hbef'
        · exact .inr ⟨rfl, hy⟩
        · exact .inl ⟨.Member c, hbef'⟩
      · rw [if_neg hkc] at hbef
        exact .inl ⟨k, hbef⟩
  · simp only [State.into_item, Set.mem_ofPred_eq, hpart_b, hpart_c]
    simp only [State.made, be.counted, hleads']
    constructor
    · rintro (⟨hne, hl⟩ | ⟨rfl, hcd⟩)
      · exact ⟨hne, .inl hl⟩
      · refine ⟨?_, .inr ⟨rfl, hcd⟩⟩
        rintro rfl
        exact hbc (hnot_leads_to_b c hcd).symm
    · rintro ⟨hne, hl | ⟨rfl, hcd⟩⟩
      · exact .inl ⟨hne, hl⟩
      · exact .inr ⟨rfl, hcd⟩
  · simp only [State.into_item, Set.mem_ofPred_eq, hpart_b]
    simp only [State.made, be.load]
    constructor
    · rintro (⟨hk, root, hl, hroot⟩ | ⟨rfl, hk, root, hl, hroot⟩)
      · have hrb : root ≠ b := by rintro rfl; rw [hnowhere] at hroot; cases hroot
        exact ⟨hk, root, (hleads' _ _).mpr (.inl hl), by rw [moved.hold]; simp [hrb, hroot]⟩
      · have hrb : root ≠ x := fun h => by rw [h, hnowhere] at hroot; cases hroot
        exact ⟨hk, root, (hleads' _ _).mpr (.inr ⟨rfl, hl⟩), by rw [moved.hold]; simp [hrb, hroot]⟩
    · rintro ⟨hk, root, hl, hroot⟩
      rw [moved.hold] at hroot
      have hrb : root ≠ b := by rintro rfl; simp [Place.holder] at hroot
      simp only [hrb, ite_false] at hroot
      rcases (hleads' x root).mp hl with hl0 | ⟨rfl, hcr⟩
      · exact .inl ⟨hk, root, hl0, hroot⟩
      · exact .inr ⟨rfl, hk, root, hcr, hroot⟩

private theorem beside_after_put_in {HANDS : Set Place} {m : State Birth Place}
    {s s' : Things T ONES} {book : Book T} {most : Nat} {b : Birth} {h : Place}
    (whole : Whole s book most) (be : Beside HANDS m s book)
    (whole' : Whole s' book most) (moved : Moved s.within s'.within b h.holder) :
    Beside HANDS ((m.out b).into_holder HANDS b h) s' book := by
  let holdOut : Birth → Option Holder := fun z => if z = b then none else s.within.hold z
  have hout_part : ∀ x, (m.out b).part_of x b ↔ Leads s.within.hold x b := by
    intro x
    unfold State.part_of State.out
    simp only [Set.mem_setOf_eq, be.counted]
    constructor
    · rintro (rfl | ⟨⟨_, hl⟩, _⟩)
      · exact .here x
      · exact hl
    · intro hl
      by_cases hxb : x = b
      · exact .inl hxb
      · refine .inr ⟨⟨hxb, hl⟩, fun ⟨_, hbb⟩ => hbb.1 rfl⟩
  have hleads_out : ∀ x y, Leads holdOut x y ↔
      Leads s.within.hold x y ∧ (x = y ∨ ¬ (Leads s.within.hold x b ∧ b ≠ y ∧ Leads s.within.hold b y)) :=
    leads_out_iff whole.good b
  have hleads' : ∀ x y, Leads s'.within.hold x y ↔ Leads holdOut x y := by
    intro x y
    constructor
    · intro hl
      induction hl with
      | here a => exact .here a
      | @over a d c hat rest ih =>
        rw [moved.hold] at hat
        by_cases hab : a = b
        · subst hab; simp [Place.holder] at hat
        · simp only [hab, ite_false] at hat
          exact .over (by simp [holdOut, hab, hat]) ih
    · intro hl
      induction hl with
      | here a => exact .here a
      | @over a d c hat rest ih =>
        have hab : a ≠ b := by rintro rfl; simp [holdOut] at hat
        simp only [holdOut, hab, ite_false] at hat
        exact .over (by rw [moved.hold]; simp [hab, hat]) ih
  refine ⟨be.there, by simp [State.into_holder, State.out, be.nowhere], fun x k => ?_, fun x c => ?_,
    fun k x => ?_, fun c x => ?_, fun x y => ?_, fun x c => ?_, fun x k => ?_⟩
  · simp only [State.into_holder, State.out, Set.mem_insert_iff, Set.mem_setOf_eq, Prod.mk.injEq,
      be.held, moved.hold]
    by_cases hxb : x = b
    · subst hxb
      simp only [true_and, ne_eq, not_true_eq_false, and_false, or_false, ite_true, Option.some.injEq]
      exact ⟨fun heq => by rw [heq], fun heq => place_holder_inj heq.symm⟩
    · simp [hxb]
  · simp only [State.into_holder, State.out, Set.mem_setOf_eq, be.inside, moved.hold]
    by_cases hxb : x = b
    · subst hxb; simp [Place.holder]
    · simp [hxb]
  · simp only [State.into_holder, State.out, Set.mem_insert_iff, Set.mem_ofPred_eq, Prod.mk.injEq,
      be.holds, moved_list moved]
    by_cases hkh : k = h
    · subst hkh
      by_cases hxb : x = b
      · subst hxb; simp
      · simp only [hxb, false_or, true_and, List.mem_cons, List.mem_filter, decide_eq_true_eq,
          and_iff_left_iff_imp]
        intro _; exact hxb
    · have hne : k.holder ≠ h.holder := fun e => hkh (place_holder_inj e)
      simp [hkh, hne, List.mem_filter]
  · simp only [State.into_holder, State.out, Set.mem_ofPred_eq, be.contains, moved_list moved,
      Place.holder]
    simp [List.mem_filter]
  · simp only [State.into_holder, State.out, Set.mem_setOf_eq, be.before, be.holds]
    constructor
    · rintro (⟨⟨k, hbef⟩, hxne, hyne⟩ | ⟨rfl, hy, hyne⟩)
      · refine ⟨k, ?_⟩
        rw [moved_list moved]
        have hbf : BeforeList x y ((s.within.list k).filter (· ≠ b)) :=
          before_filter.mpr ⟨hbef, by simp [hxne], by simp [hyne]⟩
        split
        · exact before_cons.mpr (.inr hbf)
        · exact hbf
      · refine ⟨h.holder, ?_⟩
        rw [moved_list moved, if_pos rfl]
        exact before_cons.mpr (.inl ⟨rfl, List.mem_filter.mpr ⟨hy, by simp [hyne]⟩⟩)
    · rintro ⟨k, hbef⟩
      rw [moved_list moved] at hbef
      by_cases hkh : k = h.holder
      · subst hkh
        rw [if_pos rfl] at hbef
        rcases before_cons.mp hbef with ⟨rfl, hy⟩ | hbef'
        · rw [List.mem_filter] at hy
          exact .inr ⟨rfl, hy.1, by simpa using hy.2⟩
        · obtain ⟨hbef0, hxne, hyne⟩ := before_filter.mp hbef'
          exact .inl ⟨⟨h.holder, hbef0⟩, by simpa using hxne, by simpa using hyne⟩
      · rw [if_neg hkh] at hbef
        obtain ⟨hbef0, hxne, hyne⟩ := before_filter.mp hbef
        exact .inl ⟨⟨k, hbef0⟩, by simpa using hxne, by simpa using hyne⟩
  · simp only [State.into_holder, State.out, Set.mem_setOf_eq, be.counted, hleads', hleads_out,
      part_of_beside be]
    constructor
    · rintro ⟨⟨hne, hl⟩, hnot⟩
      refine ⟨hne, hl, .inr fun ⟨hxb, hbc, hbc'⟩ => hnot ⟨hxb, hbc, hbc'⟩⟩
    · rintro ⟨hne, hl, rfl | hnot⟩
      · exact absurd rfl hne
      · exact ⟨⟨hne, hl⟩, fun ⟨hxb, hbc, hbc'⟩ => hnot ⟨hxb, hbc, hbc'⟩⟩
  · simp only [State.into_holder, Set.mem_ofPred_eq, hout_part]
    simp only [State.out, Set.mem_ofPred_eq, be.load, part_of_beside be]
    constructor
    · rintro (⟨⟨hk, root, hl, hroot⟩, hnotb⟩ | ⟨rfl, hh, hxb⟩)
      · have hrb : root ≠ b := fun h => hnotb (h ▸ hl)
        refine ⟨hk, root, (hleads' x root).mpr ((hleads_out x root).mpr ⟨hl, ?_⟩),
          by rw [moved.hold]; simp [hrb, hroot]⟩
        exact .inr fun ⟨hxb, _, _⟩ => hnotb hxb
      · refine ⟨hh, b, (hleads' x b).mpr ((hleads_out x b).mpr ⟨hxb, ?_⟩),
          by rw [moved.hold]; simp⟩
        exact .inr fun ⟨_, hne, _⟩ => hne rfl
    · rintro ⟨hk, root, hl, hroot⟩
      obtain ⟨hl0, hcond⟩ := (hleads_out x root).mp ((hleads' x root).mp hl)
      rw [moved.hold] at hroot
      by_cases hrb : root = b
      · subst hrb
        simp only [ite_true, Option.some.injEq] at hroot
        obtain rfl := place_holder_inj hroot
        exact .inr ⟨rfl, hk, hl0⟩
      · simp only [hrb, ite_false] at hroot
        refine .inl ⟨⟨hk, root, hl0, hroot⟩, fun hxb => ?_⟩
        rcases hcond with rfl | hnot
        · exact hrb (leads_other_eq hxb hroot)
        · -- `x` leads to `b` and `x` leads to `root` (with `hold root = Other`), so `b` must lead to `root`!
          have hbr : Leads s.within.hold b root := by
            have hchain : ∀ {a u v : Birth}, Leads s.within.hold a u → Leads s.within.hold a v →
                Leads s.within.hold u v ∨ Leads s.within.hold v u := by
              intro a u v hu hv
              induction hu generalizing v with
              | here a => exact .inl hv
              | @over a u' c hat rest ih =>
                cases hv with
                | here _ => exact .inr (.over hat rest)
                | over hat2 rest2 =>
                  rw [hat] at hat2
                  injection hat2 with hc
                  injection hc with hc
                  subst hc
                  exact ih rest2
            rcases hchain hxb hl0 with h1 | h2
            · exact h1
            · exact absurd (leads_other_eq h2 hroot) hrb
          exact hnot ⟨hxb, fun e => hrb e.symm, hbr⟩

private theorem beside_after_put_inside {HANDS : Set Place} {m : State Birth Place}
    {s s' : Things T ONES} {book : Book T} {most : Nat} {b c : Birth}
    (whole : Whole s book most) (be : Beside HANDS m s book)
    (hfree : ¬ Leads s.within.hold c b)
    (whole' : Whole s' book most) (moved : Moved s.within s'.within b (.Member c)) :
    Beside HANDS ((m.out b).into_item b c) s' book := by
  let holdOut : Birth → Option Holder := fun z => if z = b then none else s.within.hold z
  have hchain : ∀ {a u v : Birth}, Leads s.within.hold a u → Leads s.within.hold a v →
      Leads s.within.hold u v ∨ Leads s.within.hold v u := by
    intro a u v hu hv
    induction hu generalizing v with
    | here a => exact .inl hv
    | @over a u' d hat rest ih =>
      cases hv with
      | here _ => exact .inr (.over hat rest)
      | over hat2 rest2 =>
        rw [hat] at hat2
        injection hat2 with hd
        injection hd with hd
        subst hd
        exact ih rest2
  have hleads_out := leads_out_iff whole.good b
  have hout_part_b : ∀ x, (m.out b).part_of x b ↔ Leads s.within.hold x b := by
    intro x
    unfold State.part_of State.out
    simp only [Set.mem_setOf_eq, be.counted]
    constructor
    · rintro (rfl | ⟨⟨_, hl⟩, _⟩)
      · exact .here x
      · exact hl
    · intro hl
      by_cases hxb : x = b
      · exact .inl hxb
      · exact .inr ⟨⟨hxb, hl⟩, fun ⟨_, hbb⟩ => hbb.1 rfl⟩
  have hout_part_c : ∀ y, (m.out b).part_of c y ↔ Leads s.within.hold c y := by
    intro y
    unfold State.part_of State.out
    simp only [Set.mem_setOf_eq, be.counted, part_of_beside be]
    constructor
    · rintro (rfl | ⟨⟨_, hl⟩, _⟩)
      · exact .here c
      · exact hl
    · intro hl
      by_cases hcy : c = y
      · exact .inl hcy
      · exact .inr ⟨⟨hcy, hl⟩, fun ⟨hcb, _⟩ => hfree hcb⟩
  have hleads' : ∀ x y, Leads s'.within.hold x y ↔
      Leads holdOut x y ∨ (Leads s.within.hold x b ∧ Leads s.within.hold c y) := by
    intro x y
    constructor
    · intro hl
      induction hl with
      | here a => exact .inl (.here a)
      | @over a d e hat rest ih =>
        rw [moved.hold] at hat
        by_cases hab : a = b
        · subst hab
          simp only [ite_true, Option.some.injEq, Holder.Member.injEq] at hat
          subst hat
          rcases ih with hce | ⟨hcb, hce⟩
          · exact .inr ⟨.here a, (hleads_out c d).mp hce |>.1⟩
          · exact absurd hcb hfree
        · simp only [hab, ite_false] at hat
          rcases ih with hde | ⟨heb, hcd⟩
          · exact .inl (.over (by simp [holdOut, hab, hat]) hde)
          · exact .inr ⟨.over hat heb, hcd⟩
    · rintro (hl | ⟨hxb, hcy⟩)
      · exact leads_map hl fun a e hat => by
          have hab : a ≠ b := fun h => by simp [holdOut, h] at hat
          simp only [holdOut, hab, ite_false] at hat
          rw [moved.hold]; simp [hab, hat]
      · have hxb' : Leads s'.within.hold x b :=
          leads_map ((hleads_out x b).mpr ⟨hxb, .inr fun ⟨_, hne, _⟩ => hne rfl⟩) fun a e hat => by
            have hab : a ≠ b := fun h => by simp [holdOut, h] at hat
            simp only [holdOut, hab, ite_false] at hat
            rw [moved.hold]; simp [hab, hat]
        have hcy' : Leads s'.within.hold c y :=
          leads_map ((hleads_out c y).mpr ⟨hcy, .inr fun ⟨hcb, _, _⟩ => hfree hcb⟩) fun a e hat => by
            have hab : a ≠ b := fun h => by simp [holdOut, h] at hat
            simp only [holdOut, hab, ite_false] at hat
            rw [moved.hold]; simp [hab, hat]
        exact leads_trans hxb' (.over (by rw [moved.hold]; simp) hcy')
  refine ⟨be.there, by simp [State.into_item, State.out, be.nowhere], fun x k => ?_, fun x d => ?_,
    fun k x => ?_, fun d x => ?_, fun x y => ?_, fun x d => ?_, fun x k => ?_⟩
  · simp only [State.into_item, State.out, Set.mem_setOf_eq, be.held, moved.hold]
    by_cases hxb : x = b
    · subst hxb; simp [Place.holder]
    · simp [hxb]
  · simp only [State.into_item, State.out, Set.mem_insert_iff, Set.mem_setOf_eq, Prod.mk.injEq,
      be.inside, moved.hold]
    by_cases hxb : x = b
    · subst hxb
      simp only [true_and, ne_eq, not_true_eq_false, and_false, or_false, ite_true,
        Option.some.injEq, Holder.Member.injEq]
      exact ⟨Eq.symm, Eq.symm⟩
    · simp [hxb]
  · simp only [State.into_item, State.out, Set.mem_ofPred_eq, be.holds, moved_list moved,
      Place.holder]
    simp [List.mem_filter]
  · simp only [State.into_item, State.out, Set.mem_insert_iff, Set.mem_ofPred_eq, Prod.mk.injEq,
      be.contains, moved_list moved]
    by_cases hdc : d = c
    · subst hdc
      by_cases hxb : x = b
      · subst hxb; simp
      · simp only [hxb, false_or, true_and, List.mem_cons, List.mem_filter, decide_eq_true_eq,
          and_iff_left_iff_imp]
        intro _; exact hxb
    · simp [hdc, List.mem_filter]
  · simp only [State.into_item, State.out, Set.mem_setOf_eq, be.before, be.contains]
    constructor
    · rintro (⟨⟨k, hbef⟩, hxne, hyne⟩ | ⟨rfl, hy, hyne⟩)
      · refine ⟨k, ?_⟩
        rw [moved_list moved]
        have hbf : BeforeList x y ((s.within.list k).filter (· ≠ b)) :=
          before_filter.mpr ⟨hbef, by simp [hxne], by simp [hyne]⟩
        split
        · exact before_cons.mpr (.inr hbf)
        · exact hbf
      · refine ⟨.Member c, ?_⟩
        rw [moved_list moved, if_pos rfl]
        exact before_cons.mpr (.inl ⟨rfl, List.mem_filter.mpr ⟨hy, by simp [hyne]⟩⟩)
    · rintro ⟨k, hbef⟩
      rw [moved_list moved] at hbef
      by_cases hkc : k = .Member c
      · subst hkc
        rw [if_pos rfl] at hbef
        rcases before_cons.mp hbef with ⟨rfl, hy⟩ | hbef'
        · rw [List.mem_filter] at hy
          exact .inr ⟨rfl, hy.1, by simpa using hy.2⟩
        · obtain ⟨hbef0, hxne, hyne⟩ := before_filter.mp hbef'
          exact .inl ⟨⟨.Member c, hbef0⟩, by simpa using hxne, by simpa using hyne⟩
      · rw [if_neg hkc] at hbef
        obtain ⟨hbef0, hxne, hyne⟩ := before_filter.mp hbef
        exact .inl ⟨⟨k, hbef0⟩, by simpa using hxne, by simpa using hyne⟩
  · simp only [State.into_item, Set.mem_ofPred_eq, hout_part_b, hout_part_c]
    simp only [State.out, Set.mem_ofPred_eq, be.counted, part_of_beside be, hleads', holdOut, hleads_out]
    constructor
    · rintro (⟨⟨hne, hl⟩, hnot⟩ | ⟨hxb, hcd⟩)
      · exact ⟨hne, .inl ⟨hl, .inr fun ⟨h1, h2, h3⟩ => hnot ⟨h1, h2, h3⟩⟩⟩
      · refine ⟨?_, .inr ⟨hxb, hcd⟩⟩
        rintro rfl
        exact hfree (leads_trans hcd hxb)
    · rintro ⟨hne, ⟨hl, hcond⟩ | ⟨hxb, hcd⟩⟩
      · rcases hcond with rfl | hnot
        · exact absurd rfl hne
        · exact .inl ⟨⟨hne, hl⟩, fun ⟨h1, h2, h3⟩ => hnot ⟨h1, h2, h3⟩⟩
      · exact .inr ⟨hxb, hcd⟩
  · simp only [State.into_item, Set.mem_ofPred_eq, hout_part_b]
    simp only [State.out, Set.mem_ofPred_eq, be.load, part_of_beside be]
    constructor
    · rintro (⟨⟨hk, root, hl, hroot⟩, hnotb⟩ | ⟨hxb, ⟨hk, root, hcr, hroot⟩, _⟩)
      · have hrb : root ≠ b := fun h => hnotb (h ▸ hl)
        refine ⟨hk, root, (hleads' x root).mpr (.inl ((hleads_out x root).mpr ⟨hl, .inr fun ⟨h1, _, _⟩ => hnotb h1⟩)),
          by rw [moved.hold]; simp [hrb, hroot]⟩
      · have hrb : root ≠ b := fun h => hfree (h ▸ hcr)
        exact ⟨hk, root, (hleads' x root).mpr (.inr ⟨hxb, hcr⟩), by rw [moved.hold]; simp [hrb, hroot]⟩
    · rintro ⟨hk, root, hl, hroot⟩
      rw [moved.hold] at hroot
      have hrb : root ≠ b := by rintro rfl; simp [Place.holder] at hroot
      simp only [hrb, ite_false] at hroot
      rcases (hleads' x root).mp hl with hout | ⟨hxb, hcr⟩
      · obtain ⟨hl0, hcond⟩ := (hleads_out x root).mp hout
        refine .inl ⟨⟨hk, root, hl0, hroot⟩, fun hxb => ?_⟩
        rcases hcond with rfl | hnot
        · exact hrb (leads_other_eq hxb hroot)
        · rcases hchain hxb hl0 with h1 | h2
          · exact hnot ⟨hxb, fun e => hrb e.symm, h1⟩
          · exact hrb (leads_other_eq h2 hroot)
      · exact .inr ⟨hxb, ⟨hk, root, hcr, hroot⟩, hfree⟩

private theorem beside_after_remove {HANDS : Set Place} {m : State Birth Place}
    {s s' : Things T ONES} {book : Book T} {most : Nat} {b : Birth} {gone : List (Birth × T)}
    (whole : Whole s book most) (be : Beside HANDS m s book)
    (hb_there : s.within.hold b ≠ none)
    (hout : ∀ x, x ∈ births gone ↔ s.within.hold x ≠ none ∧ Leads s.within.hold x b)
    (whole' : Whole s' ((births gone |>.map handles.Step.remove).foldl Book.step book) most)
    (hhold' : ∀ x, s'.within.hold x = if x ∈ births gone then none else s.within.hold x)
    (hlist' : ∀ k, s'.within.list k = (s.within.list k).filter (· ∉ births gone)) :
    Beside HANDS ((m.out b).ended b) s' ((births gone |>.map handles.Step.remove).foldl Book.step book) := by
  generalize births gone = out at hout whole' hhold' hlist' ⊢
  have hpart_b : ∀ x, (m.out b).part_of x b ↔ Leads s.within.hold x b := by
    intro x
    unfold State.part_of State.out
    simp only [Set.mem_setOf_eq, be.counted]
    constructor
    · rintro (rfl | ⟨⟨_, hl⟩, _⟩)
      · exact .here x
      · exact hl
    · intro hl
      by_cases hxb : x = b
      · exact .inl hxb
      · exact .inr ⟨⟨hxb, hl⟩, fun ⟨_, hbb⟩ => hbb.1 rfl⟩
  have hin_out : ∀ x, x ∈ out ↔ Book.finds book x ≠ none ∧ Leads s.within.hold x b := by
    intro x
    rw [hout x]
    exact and_congr_left fun _ => by constructor <;> intro h h' <;> [exact h ((whole.both x).mp h'); exact h ((whole.both x).mpr h')]
  have hbook' : ∀ x, Book.finds ((out.map handles.Step.remove).foldl Book.step book) x =
      if x ∈ out then none else Book.finds book x := by
    intro x
    have hfold : ∀ (l : List Birth) (bk : Book T),
        ((l.map handles.Step.remove).foldl Book.step bk |>.life x.val).found =
          if x ∈ l then none else (bk.life x.val).found := by
      intro l
      induction l with
      | nil => intro bk; simp
      | cons a rest ih =>
        intro bk
        simp only [List.map_cons, List.foldl_cons, ih, List.mem_cons]
        by_cases hxr : x ∈ rest
        · simp [hxr]
        · simp only [hxr, or_false, ite_false]
          by_cases hxa : x = a
          · subst hxa
            simp only [ite_true, Book.step]
            cases bk.life x.val <;> rfl
          · have hne : x.val ≠ a.val := fun h => hxa (UScalar.eq_of_val_eq h)
            simp [hxa, Book.step, hne]
    exact hfold out book
  have hchain : ∀ {a u v : Birth}, Leads s.within.hold a u → Leads s.within.hold a v →
      Leads s.within.hold u v ∨ Leads s.within.hold v u := by
    intro a u v hu hv
    induction hu generalizing v with
    | here a => exact .inl hv
    | @over a u' d hat rest ih =>
      cases hv with
      | here _ => exact .inr (.over hat rest)
      | over hat2 rest2 =>
        rw [hat] at hat2
        injection hat2 with hd
        injection hd with hd
        subst hd
        exact ih rest2
  have hleads' : ∀ x y, Leads s'.within.hold x y ↔
      x = y ∨ (Leads s.within.hold x y ∧ ¬ Leads s.within.hold x b ∧ ¬ Leads s.within.hold y b) := by
    intro x y
    constructor
    · intro hl
      induction hl with
      | here a => exact .inl rfl
      | @over a d c hat rest ih =>
        rw [hhold'] at hat
        by_cases hao : a ∈ out
        · simp [hao] at hat
        · simp only [hao, ite_false] at hat
          have hna : ¬ Leads s.within.hold a b := fun h => hao ((hout a).mpr ⟨by simp [hat], h⟩)
          have hnc : ¬ Leads s.within.hold c b := fun h => hna (.over hat h)
          rcases ih with rfl | ⟨hcd, _, hnd⟩
          · exact .inr ⟨.over hat (.here c), hna, hnc⟩
          · exact .inr ⟨.over hat hcd, hna, hnd⟩
    · rintro (rfl | ⟨hl, hna, hnb⟩)
      · exact .here x
      · induction hl with
        | here a => exact .here a
        | @over a d c hat rest ih =>
          have hao : a ∉ out := fun h => hna ((hout a).mp h).2
          have hnc : ¬ Leads s.within.hold c b := fun h => hna (.over hat h)
          exact .over (by rw [hhold']; simp [hao, hat]) (ih hnc hnb)
  have hnot_out_of_held : ∀ {x : Birth} {h : Place}, s.within.hold x = some h.holder → x ≠ b → x ∉ out := by
    intro x h hx hxb ho
    have hxb' := ((hout x).mp ho).2
    exact hxb (leads_other_eq hxb' hx)
  refine ⟨fun x => ?_, ?_, fun x h => ?_, fun x c => ?_, fun h x => ?_, fun c x => ?_,
    fun x y => ?_, fun x c => ?_, fun x h => ?_⟩
  · simp only [State.ended, Set.mem_ofPred_eq, hpart_b]
    simp only [State.out, be.there, hbook']
    by_cases ho : x ∈ out
    · simp only [ho, ite_true, ne_eq, not_true_eq_false, iff_false, not_and, not_not]
      intro _; exact ((hin_out x).mp ho).2
    · simp only [ho, ite_false]
      exact ⟨fun h => h.1, fun hne => ⟨hne, fun hxb => ho ((hin_out x).mpr ⟨hne, hxb⟩)⟩⟩
  · ext x
    simp only [State.ended, Set.mem_inter_iff, Set.mem_ofPred_eq, hpart_b, Set.mem_empty_iff_false,
      iff_false, not_and]
    simp only [State.out, be.nowhere, Set.mem_insert_iff, Set.mem_empty_iff_false, or_false]
    rintro rfl ⟨_, hnot⟩
    exact hnot (.here _)
  · simp only [State.ended, State.out, Set.mem_ofPred_eq, be.held, hhold']
    constructor
    · rintro ⟨hx, hxb⟩
      simp [hnot_out_of_held hx hxb, hx]
    · intro hx
      by_cases ho : x ∈ out
      · simp [ho] at hx
      · simp only [ho, ite_false] at hx
        exact ⟨hx, fun h => ho (h ▸ (hout b).mpr ⟨hb_there, .here b⟩)⟩
  · simp only [State.ended, Set.mem_ofPred_eq, hpart_b]
    simp only [State.out, Set.mem_ofPred_eq, be.inside, hhold']
    constructor
    · rintro ⟨⟨hx, hxb⟩, hnot⟩
      have ho : x ∉ out := fun h => hnot ((hout x).mp h).2
      simp [ho, hx]
    · intro hx
      by_cases ho : x ∈ out
      · simp [ho] at hx
      · simp only [ho, ite_false] at hx
        have hnot : ¬ Leads s.within.hold x b := fun h => ho ((hout x).mpr ⟨by simp [hx], h⟩)
        exact ⟨⟨hx, fun h => hnot (by rw [h]; exact .here b)⟩, hnot⟩
  · simp only [State.ended, State.out, Set.mem_ofPred_eq, be.holds, hlist', List.mem_filter,
      decide_eq_true_eq]
    constructor
    · rintro ⟨hx, hxb⟩
      have hh := (whole.good.on_list x h.holder).mp hx
      exact ⟨hx, hnot_out_of_held hh hxb⟩
    · rintro ⟨hx, ho⟩
      exact ⟨hx, fun h => ho (h ▸ (hout b).mpr ⟨hb_there, .here b⟩)⟩
  · simp only [State.ended, Set.mem_ofPred_eq, hpart_b]
    simp only [State.out, Set.mem_ofPred_eq, be.contains, hlist', List.mem_filter, decide_eq_true_eq]
    constructor
    · rintro ⟨⟨hx, hxb⟩, hnotc⟩
      have hc := (whole.good.on_list x (.Member c)).mp hx
      have ho : x ∉ out := by
        intro h
        cases ((hout x).mp h).2 with
        | here _ => exact hxb rfl
        | over hat rest =>
          rw [hc] at hat; injection hat with he; injection he with he; subst he
          exact hnotc rest
      exact ⟨hx, ho⟩
    · rintro ⟨hx, ho⟩
      have hc := (whole.good.on_list x (.Member c)).mp hx
      have hnotx : ¬ Leads s.within.hold x b := fun h => ho ((hout x).mpr ⟨by simp [hc], h⟩)
      exact ⟨⟨hx, fun h => hnotx (by rw [h]; exact .here b)⟩, fun hcb => hnotx (.over hc hcb)⟩
  · simp only [State.ended, Set.mem_ofPred_eq, hpart_b]
    simp only [State.out, Set.mem_ofPred_eq, be.before]
    constructor
    · rintro ⟨⟨⟨k, hbef⟩, hxne, hyne⟩, hnotx⟩
      have ⟨hxm, hym⟩ := before_mem hbef
      have hxk := (whole.good.on_list x k).mp hxm
      have hyk := (whole.good.on_list y k).mp hym
      have hxo : x ∉ out := fun h => hnotx ((hout x).mp h).2
      have hyo : y ∉ out := by
        intro h
        cases ((hout y).mp h).2 with
        | here _ => exact hyne rfl
        | over hat rest =>
          rw [hyk] at hat; cases hat
          exact hnotx (.over hxk rest)
      refine ⟨k, ?_⟩
      rw [hlist' k]
      exact before_filter.mpr ⟨hbef, by simp [hxo], by simp [hyo]⟩
    · rintro ⟨k, hbef⟩
      rw [hlist' k] at hbef
      obtain ⟨hbef0, hxo, hyo⟩ := before_filter.mp hbef
      have hxo' : x ∉ out := by simpa using hxo
      have hyo' : y ∉ out := by simpa using hyo
      have ⟨hxm, _⟩ := before_mem hbef0
      have hxk := (whole.good.on_list x k).mp hxm
      have hnotx : ¬ Leads s.within.hold x b := fun h => hxo' ((hout x).mpr ⟨by simp [hxk], h⟩)
      exact ⟨⟨⟨k, hbef0⟩, fun h => hnotx (by rw [h]; exact .here b),
        fun h => hyo' (h ▸ (hout b).mpr ⟨hb_there, .here b⟩)⟩, hnotx⟩
  · simp only [State.ended, Set.mem_ofPred_eq, hpart_b]
    simp only [State.out, Set.mem_ofPred_eq, be.counted, part_of_beside be, hleads']
    constructor
    · rintro ⟨⟨⟨hne, hl⟩, hnot⟩, hnotc⟩
      refine ⟨hne, .inr ⟨hl, ?_, hnotc⟩⟩
      intro hxb
      rcases hchain hxb hl with hbc | hcb
      · by_cases hbeqc : b = c
        · exact hnotc (hbeqc ▸ .here b)
        · exact hnot ⟨hxb, hbeqc, hbc⟩
      · exact hnotc hcb
    · rintro ⟨hne, rfl | ⟨hl, hnotx, hnotc⟩⟩
      · exact absurd rfl hne
      · exact ⟨⟨⟨hne, hl⟩, fun ⟨hxb, _, _⟩ => hnotx hxb⟩, hnotc⟩
  · simp only [State.ended, State.out, Set.mem_ofPred_eq, be.load, part_of_beside be]
    constructor
    · rintro ⟨⟨hk, root, hl, hroot⟩, hnotx⟩
      have hnotr : ¬ Leads s.within.hold root b := fun hrb => hnotx (leads_trans hl hrb)
      have hro : root ∉ out := fun h => hnotr ((hout root).mp h).2
      refine ⟨hk, root, (hleads' x root).mpr (.inr ⟨hl, hnotx, hnotr⟩), by rw [hhold']; simp [hro, hroot]⟩
    · rintro ⟨hk, root, hl, hroot⟩
      rw [hhold'] at hroot
      by_cases hro : root ∈ out
      · simp [hro] at hroot
      · simp only [hro, ite_false] at hroot
        have hnotr : ¬ Leads s.within.hold root b := fun h => hro ((hout root).mpr ⟨by simp [hroot], h⟩)
        rcases (hleads' x root).mp hl with rfl | ⟨hl0, hnotx, _⟩
        · exact ⟨⟨hk, x, .here x, hroot⟩, hnotr⟩
        · exact ⟨⟨hk, root, hl0, hroot⟩, hnotx⟩

/-! ## Step lemma and L6 theorem -/

private theorem does_step {HANDS : Set Place} {s : Things T ONES} {book : Book T} {most : Nat}
    {m : State Birth Place} (whole : Whole s book most) (room : most < Usize.max)
    (be : Beside HANDS m s book) (act : Act T) :
    ∃ ans s' m' book', s.does act = ok (ans, s') ∧ Whole s' book' (most + 1) ∧
      act.Is ONES HANDS ans m m' ∧ Beside HANDS m' s' book' := by
  cases act with
  | add_in value h =>
    obtain ⟨⟨res, s'⟩, hadd, what⟩ := answer (add_spec whole room value h.holder)
    cases res with
    | Err why =>
      obtain ⟨rfl, _⟩ := what
      exact ⟨none, s', m, book, by simp [Things.does, hadd], whole.more, rfl, be⟩
    | Ok b =>
      obtain ⟨free, hb, hleft, whole', moved⟩ := what
      have hunborn : Book.finds book b = none := by
        show (book.life b.val).found = none
        rw [whole.keeps.sound _ (Nat.le_of_eq hb.symm)]; rfl
      have hnot : b ∉ m.there := fun hin => ((be.there b).mp hin) hunborn
      exact ⟨some b, s', (m.made b).into_holder HANDS b h, book.step (.insert value),
        by simp [Things.does, hadd], whole',
        ⟨hnot, has_place_of_not_refused be h free, rfl⟩,
        beside_after_add_in whole be hb hleft whole' moved⟩
  | add_inside value c =>
    obtain ⟨⟨res, s'⟩, hadd, what⟩ := answer (add_spec whole room value (.Member c))
    cases res with
    | Err why =>
      obtain ⟨rfl, _⟩ := what
      exact ⟨none, s', m, book, by simp [Things.does, hadd], whole.more, rfl, be⟩
    | Ok b =>
      obtain ⟨free, hb, hleft, whole', moved⟩ := what
      have hunborn : Book.finds book b = none := by
        show (book.life b.val).found = none
        rw [whole.keeps.sound _ (Nat.le_of_eq hb.symm)]; rfl
      have hnot : b ∉ m.there := fun hin => ((be.there b).mp hin) hunborn
      have hc : Book.finds book c ≠ none := (not_refused free).1 c rfl
      have hc_in : c ∈ m.there := (be.there c).mpr hc
      exact ⟨some b, s', (m.made b).into_item b c, book.step (.insert value),
        by simp [Things.does, hadd], whole',
        ⟨hnot, hc_in, rfl⟩,
        beside_after_add_inside whole be hb hleft hc whole' moved⟩
  | put_in b h =>
    obtain ⟨⟨res, s'⟩, hput, what⟩ := answer (put_spec whole room b h.holder)
    cases res with
    | Err why =>
      obtain ⟨rfl, _⟩ := what
      exact ⟨none, s', m, book, by simp [Things.does, hput], whole.more, rfl, be⟩
    | Ok before =>
      obtain ⟨hwas, hor, _, whole', moved⟩ := what
      have hb_in : b ∈ m.there := (be.there b).mpr fun h0 => by
        rw [(whole.both b).mp h0] at hwas; cases hwas
      have hok : (b, h) ∈ m.held ∨ m.has_place (slotsOf ONES) h := by
        rcases hor with rfl | free
        · exact .inl ((be.held b h).mpr hwas)
        · exact .inr (has_place_of_not_refused be h free)
      exact ⟨some b, s', (m.out b).into_holder HANDS b h, book,
        by simp [Things.does, hput], whole'.more,
        ⟨rfl, hb_in, hok, rfl⟩,
        beside_after_put_in whole be whole' moved⟩
  | put_inside b c =>
    obtain ⟨⟨res, s'⟩, hput, what⟩ := answer (put_spec whole room b (.Member c))
    cases res with
    | Err why =>
      obtain ⟨rfl, _⟩ := what
      exact ⟨none, s', m, book, by simp [Things.does, hput], whole.more, rfl, be⟩
    | Ok before =>
      obtain ⟨hwas, hor, hfree, whole', moved⟩ := what
      have hb_in : b ∈ m.there := (be.there b).mpr fun h0 => by
        rw [(whole.both b).mp h0] at hwas; cases hwas
      have hc_in : c ∈ m.there := (be.there c).mpr (by
        rcases hor with rfl | free
        · exact whole.inside b c hwas
        · exact (not_refused free).1 c rfl)
      have hnotpart : ¬ m.part_of c b := by
        rw [part_of_beside be]
        exact hfree c rfl
      exact ⟨some b, s', (m.out b).into_item b c, book,
        by simp [Things.does, hput], whole'.more,
        ⟨rfl, hb_in, hc_in, hnotpart, rfl⟩,
        beside_after_put_inside whole be (hfree c rfl) whole' moved⟩
  | remove b =>
    obtain ⟨⟨gone, s'⟩, hrem, _, _, hout, hcons, whole', hhold', hlist'⟩ :=
      answer (remove_spec whole room b)
    cases hthere : s.within.hold b with
    | none =>
      have hnil : gone.val = [] := by
        cases hg : gone.val with
        | nil => rfl
        | cons x rest =>
          have hx : x.1 ∈ births gone.val := by simp [births, hg]
          have ⟨hne, hl⟩ := (hout x.1).mp hx
          exact False.elim (leads_to_none_false whole hl hthere hne)
      have hnot : b ∉ m.there := fun hin => ((be.there b).mp hin) ((whole.both b).mpr hthere)
      have hbe' : Beside HANDS m s' ((births gone.val |>.map handles.Step.remove).foldl Book.step book) := by
        have hb0 : births gone.val = [] := by simp [births, hnil]
        rw [hb0] at hhold' hlist' ⊢
        refine ⟨be.there, be.nowhere,
          fun x h => by rw [be.held, hhold']; simp,
          fun x c => by rw [be.inside, hhold']; simp,
          fun h x => by rw [be.holds, hlist']; simp,
          fun c x => by rw [be.contains, hlist']; simp,
          fun x y => by rw [be.before]; simp [hlist'],
          fun x c => by
            have heq : s'.within.hold = s.within.hold := funext fun z => by simpa using hhold' z
            rw [heq]; exact be.counted x c,
          fun x h => by
            have heq : s'.within.hold = s.within.hold := funext fun z => by simpa using hhold' z
            rw [heq]; exact be.load x h⟩
      exact ⟨none, s', m, _, by simp [Things.does, hrem, hnil], whole'.more, ⟨hnot, rfl⟩, hbe'⟩
    | some place =>
      have hne_b : s.within.hold b ≠ none := by simp [hthere]
      have hne_gone : gone.val ≠ [] := by
        intro hg
        have hb_mem : b ∈ births gone.val := (hout b).mpr ⟨hne_b, .here b⟩
        simp [births, hg] at hb_mem
      have hb_in : b ∈ m.there := (be.there b).mpr fun h0 => by
        rw [(whole.both b).mp h0] at hthere; cases hthere
      exact ⟨some b, s', (m.out b).ended b, _,
        by simp [Things.does, hrem, hne_gone], whole'.more,
        ⟨rfl, hb_in, rfl⟩,
        beside_after_remove whole be hne_b hout whole' hhold' hlist'⟩

private theorem Alongside.kept {HANDS : Set Place} {done : List (Act T × Option Birth)}
    {s : Things T ONES} {m : State Birth Place}
    (along : Alongside ONES HANDS done s m) (few : done.length ≤ Usize.max) :
    ∃ book, Whole s book done.length ∧ Beside HANDS m s book := by
  induction along with
  | @start s0 hnew =>
    obtain ⟨s1, hnew1, whole0⟩ := answer (new_is_whole T ONES)
    rw [hnew] at hnew1
    cases Result.ok_injective hnew1
    have hnone_book : ∀ b : Birth, Book.finds (Book.empty T handles.NEVER) b = none := fun _ => rfl
    have hnone_hold : ∀ b : Birth, s0.within.hold b = none := fun b => (whole0.both b).mp rfl
    have hnil_list : ∀ k : Holder, s0.within.list k = [] := by
      intro k
      cases hl : s0.within.list k with
      | nil => rfl
      | cons x _ =>
        have := (whole0.good.on_list x k).mp (by simp [hl])
        rw [hnone_hold x] at this; cases this
    refine ⟨Book.empty T handles.NEVER, whole0,
      ⟨fun b => by simp [State.init, hnone_book], rfl,
       fun b h => by simp [State.init, hnone_hold],
       fun b c => by simp [State.init, hnone_hold],
       fun h b => by simp [State.init, hnil_list],
       fun c b => by simp [State.init, hnil_list],
       fun x y => by simp [State.init, hnil_list, BeforeList],
       fun x c => by
         simp only [State.init, Set.mem_empty_iff_false, false_iff, not_and]
         intro hne hl
         exact hne (leads_not_mem hl (hnone_hold x)),
       fun x h => by
         simp only [State.init, Set.mem_empty_iff_false, false_iff, not_and, not_exists]
         intro _ root _ hroot
         rw [hnone_hold root] at hroot; cases hroot⟩⟩
  | @step done s m act ans s' m' _ hdoes _ hshows ih =>
    have hlen : (done ++ [(act, ans)]).length = done.length + 1 := by simp
    rw [hlen] at few ⊢
    obtain ⟨book, whole, be⟩ := ih (by omega)
    obtain ⟨ans1, s1, m1, book1, hdoes1, whole1, -, -⟩ := does_step whole (by omega) be act
    rw [hdoes] at hdoes1
    cases Result.ok_injective hdoes1
    exact ⟨book1, whole1, (shows_iff_beside whole1).mp hshows⟩

theorem each_step_is_one_of_the_model : EachStepIsOneOfTheModel T := by
  intro ONES HANDS done s m few along
  obtain ⟨book, whole, be⟩ := along.kept (Nat.le_of_lt few)
  refine ⟨(shows_iff_beside whole).mpr be, fun act => ?_⟩
  obtain ⟨ans, s', m', book', hdoes, whole', his, be'⟩ := does_step whole few be act
  exact ⟨ans, s', m', hdoes, his, (shows_iff_beside whole').mpr be'⟩

end rules.things
