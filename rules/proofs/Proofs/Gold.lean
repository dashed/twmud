import Proofs.Purses
open Aeneas Aeneas.Std Result WP

namespace rules.gold
open rules.table (Entry Table answer has_iff_key one_more fewer)

/-! ## The one step that moves gold -/

theorem pay_spec {g : Gold} {most : Nat} (good : Good g most) (room : most + 1 < Usize.max)
    (payer payee : Account) (amount : U32) :
    g.pay payer payee amount ⦃ answer g' => Good g' (most + 2) ∧ match g.hold payer, g.hold payee with
      | some has, some had =>
        if has - amount.val < payer.lowest then answer = .Err .TooLittle ∧ g' = g
        else if payer = payee then answer = .Ok () ∧ g' = g
        else if had + amount.val > payee.highest then answer = .Err .TooMuch ∧ g' = g
        else answer = .Ok () ∧ g'.hold = fun a =>
          if a = payer then some (has - amount.val)
          else if a = payee then some (had + amount.val)
          else g.hold a
      | _, _ => answer = .Err .NoPurse ∧ g' = g ⦄ := by
  unfold Gold.pay
  apply spec_bind (has_spec good.ordered payer)
  intro found hf
  apply spec_bind (has_spec good.ordered payee)
  intro found' hf'
  cases found with
  | none =>
    simp only [Option.map_none] at hf
    simp only [spec_ok, uncurry'_pair, ← hf]
    exact ⟨good.more, trivial, trivial⟩
  | some has =>
    cases found' with
    | none =>
      simp only [Option.map_none] at hf'
      simp only [spec_ok, uncurry'_pair, ← hf']
      exact ⟨good.more, by cases g.hold payer <;> simp⟩
    | some had =>
      simp only [Option.map_some] at hf hf'
      simp only [← hf, ← hf']
      have low := good.bounds payer _ hf.symm
      have high := good.bounds payee _ hf'.symm
      have wide : ∀ a : Account, -2 ^ 62 ≤ a.lowest ∧ a.highest ≤ 2 ^ 62 := by
        intro a; cases a <;> simp [Account.lowest, Account.highest]
      have wide1 := wide payer
      have wide2 := wide payee
      step as ⟨paid, hpaid⟩
      have small : amount.val < 2 ^ 32 := by have := amount.hBounds; simpa [UScalarTy.numBits] using this
      have hpaid : paid.val = amount.val := by
        rw [hpaid, UScalar.hcast_val_eq, Int.bmod_def]
        have : IScalarTy.I64.numBits = 64 := rfl
        rw [this]; split <;> omega
      step as ⟨i, hi⟩
      step as ⟨i1, hi1⟩
      rw [hpaid] at hi
      by_cases h : i < i1
      · have h' : has.val - amount.val < payer.lowest := by scalar_tac
        simp only [h, h', ite_true, spec_ok, uncurry'_pair]
        exact ⟨good.more, trivial, trivial⟩
      have h' : ¬ has.val - amount.val < payer.lowest := by scalar_tac
      simp only [h, h', ite_false]
      step as ⟨k, hk⟩
      step as ⟨k', hk'⟩
      by_cases same : k = k'
      · have : payer = payee := num_injective (by rw [← hk, ← hk', same])
        simp only [same, this, ite_true, spec_ok, uncurry'_pair]
        exact ⟨good.more, trivial, trivial⟩
      have other : payer ≠ payee := by
        rintro rfl; exact same (UScalar.eq_of_val_eq (by rw [hk, hk']))
      simp only [same, other, ite_false]
      step as ⟨i4, hi4⟩
      step as ⟨i5, hi5⟩
      rw [hpaid] at hi4
      by_cases big : i4 > i5
      · have big' : had.val + amount.val > payee.highest := by scalar_tac
        simp only [big, big', ite_true, spec_ok, uncurry'_pair]
        exact ⟨good.more, trivial, trivial⟩
      have big' : ¬ had.val + amount.val > payee.highest := by scalar_tac
      simp only [big, big', ite_false]
      have fits := good.fits
      apply spec_bind (table.insert_changes_one_key _ good.ordered k i (by omega))
      rintro ⟨-, t⟩ ⟨-, ordered, now⟩
      rw [hk] at now
      have length : t.entries.length ≤ most + 1 := by
        refine Nat.le_trans (one_more (t := g.accounts) ordered payer.num fun k' h => ?_)
          (Nat.add_le_add_right fits 1)
        rw [now] at h
        by_cases y : k' = payer.num
        · exact .inl y
        · exact .inr (by simpa [y] using h)
      apply spec_bind (table.insert_changes_one_key _ ordered k' i4 (by omega))
      rintro ⟨-, t'⟩ ⟨-, ordered', now'⟩
      rw [hk'] at now'
      have hold : ({ accounts := t' } : Gold).hold = fun a =>
          if a = payer then some (has.val - amount.val)
          else if a = payee then some (had.val + amount.val)
          else g.hold a := by
        funext a
        rw [hold_after (g := { accounts := t }) now' a, hold_after now a]
        by_cases x : a = payer
        · have : a ≠ payee := fun y => other (x ▸ y)
          simp [x, other, hi]
        · by_cases y : a = payee <;> simp [x, y, Ne.symm other, hi4]
      refine (spec_ok _).mpr ⟨⟨ordered', ?_, fun x h => ?_, fun a n h => ?_, ?_⟩, rfl, hold⟩
      · refine Nat.le_trans (one_more (t := t) ordered' payee.num fun x h => ?_)
          (Nat.add_le_add_right length 1)
        rw [now'] at h
        by_cases y : x = payee.num
        · exact .inl y
        · exact .inr (by simpa [y] using h)
      · have := has_iff_key.mp h
        rw [now', now] at this
        by_cases y : x = payee.num
        · exact ⟨payee, y.symm⟩
        by_cases y' : x = payer.num
        · exact ⟨payer, y'.symm⟩
        exact good.known x (has_iff_key.mpr (by simpa [y, y'] using this))
      · rw [hold] at h
        by_cases x : a = payer
        · simp only [x, ite_true, Option.some.injEq] at h ⊢; omega
        by_cases y : a = payee
        · simp only [y, Ne.symm other, ite_false, ite_true, Option.some.injEq] at h ⊢; omega
        exact good.bounds a n (by simpa [x, y] using h)
      · rw [hold]
        exact good.nothing.paid hf.symm hf'.symm other _

/-! ## Any number of steps -/

theorem step_is_done {g : Gold} {most : Nat} (good : Good g most) (room : most + 1 < Usize.max)
    (s : Step) : g.step s ⦃ g' => Good g' (most + 2) ⦄ := by
  unfold Gold.step
  cases s with
  | «open» a =>
    apply spec_bind (open_spec good (by omega) a)
    rintro ⟨-, g'⟩ ⟨good', -⟩
    exact (spec_ok _).mpr (good'.more (n := 1))
  | close a =>
    apply spec_bind (close_spec good a)
    rintro ⟨-, g'⟩ ⟨good', -⟩
    exact (spec_ok _).mpr good'.more
  | pay payer payee amount =>
    apply spec_bind (pay_spec good room payer payee amount)
    rintro ⟨-, g'⟩ ⟨good', -⟩
    exact (spec_ok _).mpr good'

theorem run_is_done (steps : List Step) {g : Gold} {most : Nat} (good : Good g most)
    (room : most + 2 * steps.length < Usize.max) :
    g.run steps ⦃ g' => Good g' (most + 2 * steps.length) ⦄ := by
  induction steps generalizing g most with
  | nil => simpa [Gold.run] using good
  | cons s rest ih =>
    simp only [List.length_cons] at room ⊢
    unfold Gold.run
    apply spec_bind (step_is_done good (by omega) s)
    intro g' good'
    have := ih good' (by omega)
    rwa [show most + 2 * (rest.length + 1) = most + 2 + 2 * rest.length by omega]

theorem begun (steps : List Step) (few : Few steps) :
    (do let g ← Gold.new; g.run steps) ⦃ g => Good g (2 * steps.length) ⦄ := by
  apply spec_bind new_is_good
  intro g good
  simpa using run_is_done steps good (by unfold Few at few; omega)

theorem After.good {steps : List Step} {g : Gold} (after : After steps g)
    (few : Few steps) : Good g (2 * steps.length) := by
  have := begun steps few
  rw [after] at this
  exact (spec_ok g).mp this

/-- There is one answer only. -/
theorem Good.said {g : Gold} {most : Nat} (good : Good g most) {holds : Account → Option Int}
    (told : Says g holds) : holds = g.hold := by
  funext a
  obtain ⟨n, h1, h2⟩ := told a
  obtain ⟨n', h1', h2'⟩ := good.it_says a
  rw [h1] at h1'
  rw [← h2, ← h2', Result.ok_injective h1']

/-! ## The claims -/

theorem every_step_is_done : EveryStepIsDone := by
  intro steps few
  obtain ⟨g, ran, good⟩ := answer (begun steps few)
  exact ⟨g, g.hold, ran, good.it_says⟩

theorem a_payment_moves_or_nothing : APaymentMovesOrNothing := by
  intro steps g holds few after told payer payee amount
  have good := after.good few
  obtain rfl := good.said told
  obtain ⟨⟨given, g'⟩, did, good', what⟩ := answer (pay_spec good (by unfold Few at few; omega) payer payee amount)
  refine ⟨given, g', did, ?_⟩
  revert what
  cases g.hold payer with
  | none => simp
  | some has =>
    cases g.hold payee with
    | none => simp
    | some had =>
      simp only []
      intro what
      split at what
      · next h => simp only [h, ite_true]; exact what
      · next h =>
        split at what
        · next h1 => subst h1; simp only [h, ite_true, ite_false]; exact what
        · next h1 =>
          split at what
          · next h2 => simp only [h, h1, h2, ite_true, ite_false]; exact what
          · next h2 =>
            simp only [h, h1, h2, ite_false]
            exact ⟨what.1, what.2 ▸ good'.it_says⟩

theorem nobody_has_less_than_nothing : NobodyHasLessThanNothing := by
  intro steps g holds few after told
  have good := after.good few
  obtain rfl := good.said told
  exact good.bounds

theorem the_sum_is_nothing : TheSumIsNothing := by
  intro steps g holds few after told
  have good := after.good few
  obtain rfl := good.said told
  exact good.nothing

theorem a_new_purse_is_empty : ANewPurseIsEmpty := by
  intro steps g holds few after told
  have good := after.good few
  obtain rfl := good.said told
  refine ⟨fun reason => by unfold Gold.hold; split <;> simp [Account.isPurse], fun a => ?_⟩
  obtain ⟨⟨given, g'⟩, did, good', what⟩ := answer (open_spec good (by unfold Few at few; omega) a)
  refine ⟨given, g', did, ?_⟩
  revert what
  cases g.hold a with
  | some n => exact id
  | none => exact fun what => ⟨what.1, what.2 ▸ good'.it_says⟩

theorem only_an_empty_purse_goes : OnlyAnEmptyPurseGoes := by
  intro steps g holds few after told a
  have good := after.good few
  obtain rfl := good.said told
  obtain ⟨⟨given, g'⟩, did, good', what⟩ := answer (close_spec good a)
  refine ⟨given, g', did, ?_⟩
  revert what
  cases g.hold a with
  | none => exact id
  | some n =>
    simp only []
    intro what
    split at what
    · next h => simp only [h, ite_true]; exact ⟨what.1, what.2 ▸ good'.it_says⟩
    · next h => simpa [h] using what

/-- The account of a key. -/
noncomputable def ofKey (k : Nat) : Account :=
  open Classical in if h : ∃ a : Account, a.num = k then h.choose else .Outside 0#u8

theorem of_key {k : Nat} (h : ∃ a : Account, a.num = k) : (ofKey k).num = k := by
  unfold ofKey; simp only [h, _root_.dite_true]; exact h.choose_spec

/-- How many purses there are among these entries. -/
def count (entries : List (Entry I64)) : Nat :=
  (entries.filter fun e => 18446744073709551616 ≤ e.key.val).length

theorem purses_spec {g : Gold} : g.purses ⦃ n => n.val = count g.accounts.entries.val ⦄ := by
  unfold Gold.purses Gold.purses_loop
  apply loop.spec_decr_nat (measure := fun (place, _) => g.accounts.entries.length - place.val)
    (inv := fun (place, n) => place.val ≤ g.accounts.entries.length ∧
      n.val = count (g.accounts.entries.val.take place.val))
  · rintro ⟨place, n⟩ ⟨inside, so_far⟩
    unfold Gold.purses_loop.body
    apply spec_bind (table.at_goes_through_all _ place)
    intro found hf
    have fits := g.accounts.entries.property
    cases found with
    | none =>
      have : g.accounts.entries.val.length ≤ place.val := List.getElem?_eq_none_iff.mp hf.symm
      rw [List.take_of_length_le this] at so_far
      exact (spec_ok _).mpr so_far
    | some e =>
      obtain ⟨less, at_⟩ := List.getElem?_eq_some_iff.mp hf.symm
      have next : count (g.accounts.entries.val.take (place.val + 1)) =
          count (g.accounts.entries.val.take place.val) +
            if 18446744073709551616 ≤ e.key.val then 1 else 0 := by
        rw [List.take_succ_eq_append_getElem less, at_]
        unfold count
        rw [List.filter_append, List.length_append]
        by_cases h : 18446744073709551616 ≤ e.key.val <;> simp [h]
      have few : count (g.accounts.entries.val.take place.val) ≤ place.val := by
        unfold count
        exact Nat.le_trans (List.length_filter_le _ _) (by simp)
      simp only []
      step as ⟨births, hbirths⟩
      by_cases h : e.key ≥ births
      · have h' : 18446744073709551616 ≤ e.key.val := by scalar_tac
        simp only [h, ite_true]
        step as ⟨n1, hn1⟩
        step as ⟨place1, hplace1⟩
        refine ⟨by simp only [alloc.vec.Vec.length]; omega, ?_, by simp only [alloc.vec.Vec.length]; omega⟩
        rw [hplace1, next, hn1, so_far]; simp [h']
      · have h' : ¬ 18446744073709551616 ≤ e.key.val := by scalar_tac
        simp only [h, ite_false, bind_ok]
        step as ⟨place1, hplace1⟩
        refine ⟨by simp only [alloc.vec.Vec.length]; omega, ?_, by simp only [alloc.vec.Vec.length]; omega⟩
        rw [hplace1, next, so_far]; simp [h']
  · exact ⟨by simp, by simp [count]⟩

theorem purses_are_counted : PursesAreCounted := by
  intro steps g holds few after told
  have good := after.good few
  obtain rfl := good.said told
  obtain ⟨n, did, hn⟩ := answer (purses_spec (g := g))
  refine ⟨n, did, (g.accounts.keys.filter (18446744073709551616 ≤ ·)).map ofKey, ?_, ?_, fun a => ?_⟩
  · have once : g.accounts.keys.Nodup := List.Pairwise.imp (fun h => Nat.ne_of_lt h) good.ordered
    refine List.Nodup.map_on (fun x hx y hy same => ?_) (once.filter _)
    rw [← of_key (good.known x (List.mem_filter.mp hx).1), same,
      of_key (good.known y (List.mem_filter.mp hy).1)]
  · rw [hn, List.length_map]
    simp [count, Table.keys, List.filter_map, Function.comp_def]
  · simp only [List.mem_map, List.mem_filter, decide_eq_true_eq]
    constructor
    · rintro ⟨k, ⟨there, large⟩, rfl⟩
      have num := of_key (good.known k there)
      have has := has_iff_key.mp there
      refine ⟨(is_purse _).mpr (by rw [num]; exact large), ?_⟩
      unfold Gold.hold
      rw [num]
      cases h : g.accounts.has k with
      | none => exact absurd h has
      | some n => simp
    · rintro ⟨purse, there⟩
      have has : g.accounts.has a.num ≠ none := by
        intro h; apply there; unfold Gold.hold; simp [h, purse]
      refine ⟨a.num, ⟨has_iff_key.mpr has, (is_purse a).mp purse⟩, num_injective (of_key ⟨a, rfl⟩)⟩

end rules.gold
