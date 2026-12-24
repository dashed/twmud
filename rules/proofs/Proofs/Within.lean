import Proofs.Seats
open Aeneas Aeneas.Std Result WP

namespace rules.within
open rules.handles (Birth)
open rules.table (Entry Table answer has_iff_key no_more_than below_spec put_at taken_at remove_spec)

/-! ## Putting -/

theorem put_spec {w : Within} {most : Nat} (good : Good w most) (room : most < Usize.max) (m : Birth)
    (h : Holder) :
    w.put m h ⦃ answer w' => match answer with
      | .Ok before => before = w.hold m ∧ (∀ c, h = .Member c → ¬ Leads w.hold c m) ∧
          Good w' (most + 1) ∧ Moved w w' m h
      | .Err _ => (∃ c, h = .Member c ∧ Leads w.hold c m) ∧ w' = w ⦄ := by
  unfold Within.put
  have circle : (match h with
      | .Member other => w.leads_to other m
      | .Other _ _ => ok false) ⦃ circle => circle = true ↔ ∃ c, h = .Member c ∧ Leads w.hold c m ⦄ := by
    cases h with
    | Member c =>
      apply spec_mono (leads_is good c m)
      intro leads hl
      rw [hl]
      exact ⟨fun x => ⟨c, rfl, x⟩, fun ⟨c', x, y⟩ => by cases x; exact y⟩
    | Other kind b => simp
  apply spec_bind circle
  intro circle hc
  by_cases bad : circle = true
  · simp only [bad, ite_true, spec_ok, uncurry'_pair]
    exact ⟨hc.mp bad, trivial⟩
  · simp only [bad, Bool.false_eq_true, ite_false]
    have free : ∀ c, h = .Member c → ¬ Leads w.hold c m := fun c x y => bad (hc.mpr ⟨c, x, y⟩)
    apply spec_bind (take_spec good m)
    rintro ⟨before, w1⟩ ⟨hb, good1, taken⟩
    have hold1 : w1.hold = fun x => if x = m then none else w.hold x := funext taken.hold
    refine come_spec good1 room m h (by rw [hold1]; simp)
      (fun c x y => free c x (leads_without.mp (hold1 ▸ y)))
      (fun w' => (core.result.Result.Ok before, w')) _ fun w' good' moved => ?_
    refine ⟨hb, free, good', fun x => ?_, fun key => ?_⟩
    · rw [moved.hold, taken.hold]; split <;> rfl
    · rw [moved.sits, taken.sits]; simp

/-! ## Taking away all that a holder has -/

theorem clear_spec {w : Within} {most : Nat} (good : Good w most) (room : most < Usize.max) (h : Holder) :
    w.clear h ⦃ gone w' => gone.val = w.list h ∧ Good w' most ∧
      (∀ x, w'.hold x = if w.hold x = some h then none else w.hold x) ∧
      ∀ k, w'.list k = if k = h then [] else w.list k ⦄ := by
  have whole_fits : (w.list h).length ≤ most := by
    have h1 : (w.list h).length ≤ w.seats.val.length := by
      unfold Within.list sit; rw [List.length_map]; exact List.length_filter_le _ _
    have := good.as_many
    have := good.fits
    simp only [alloc.vec.Vec.length] at *
    omega
  have nodup : (w.list h).Nodup := by
    unfold Within.list sit
    exact good.once.sublist (List.Sublist.map _ List.filter_sublist)
  unfold Within.clear Within.clear_loop
  apply loop.spec_decr_nat (measure := fun (w', _) => (w'.list h).length)
    (inv := fun (w', gone) => Good w' most ∧ gone.val ++ w'.list h = w.list h ∧
      (∀ x, w'.hold x = if x ∈ gone.val then none else w.hold x) ∧
      ∀ k, k ≠ h → w'.list k = w.list k)
  · rintro ⟨w', gone⟩ ⟨good', whole, hold, others⟩
    unfold Within.clear_loop.body
    simp only [first_is good' h, bind_ok]
    cases hl : w'.list h with
    | nil =>
      rw [hl, List.append_nil] at whole
      simp only [List.head?_nil, spec_ok, uncurry'_pair]
      refine ⟨whole, good', fun x => ?_, fun k => ?_⟩
      · rw [hold, whole]
        by_cases y : w.hold x = some h
        · simp [y, (good.on_list x h).mpr y]
        · have : x ∉ w.list h := fun z => y ((good.on_list x h).mp z)
          simp [y, this]
      · by_cases y : k = h
        · simp [y, hl]
        · simp [y, others k y]
    | cons m rest =>
      rw [hl] at whole
      simp only [List.head?_cons]
      apply spec_bind (take_spec good' m)
      rintro ⟨before, w1⟩ ⟨-, good1, taken⟩
      have len : gone.val.length + (rest.length + 1) = (w.list h).length := by rw [← whole]; simp
      step as ⟨gone1, hgone1⟩
      have fresh : m ∉ rest := by
        rw [← whole, List.nodup_append] at nodup
        exact (List.nodup_cons.mp nodup.2.1).1
      have list1 : w1.list h = rest := by
        have := taken.sits h.num
        change w1.list h = (w'.list h).filter _ at this
        rw [this, hl, List.filter_cons]
        simp only [ne_eq, not_true_eq_false, decide_false, Bool.false_eq_true, ite_false]
        rw [List.filter_eq_self]
        intro x hx
        have : x ≠ m := by rintro rfl; exact fresh hx
        simpa using this
      refine ⟨good1, by rw [hgone1, list1, ← whole]; simp, fun x => ?_, fun k hk => ?_, by
        rw [list1]; simp⟩
      · rw [taken.hold, hold, hgone1]
        by_cases y : x = m <;> simp [y]
      · have := taken.sits k.num
        change w1.list k = (w'.list k).filter _ at this
        rw [this, others k hk, List.filter_eq_self]
        intro x hx
        have : x ≠ m := by
          rintro rfl
          have hx := (good'.on_list x k).mp (by rw [others k hk]; exact hx)
          have hm := (good'.on_list x h).mp (by rw [hl]; simp)
          rw [hx] at hm
          exact hk (Option.some.inj hm)
        simpa using this
  · exact ⟨good, by simp, by simp, fun _ _ => rfl⟩

/-! ## Any number of steps -/

theorem Good.more {w : Within} {most : Nat} (good : Good w most) : Good w (most + 1) :=
  { good with fits := Nat.le_succ_of_le good.fits }

theorem step_is_done {w : Within} {most : Nat} (good : Good w most) (room : most < Usize.max) (s : Step) :
    w.step s ⦃ w' => Good w' (most + 1) ⦄ := by
  unfold Within.step
  cases s with
  | put m h =>
    apply spec_bind (put_spec good room m h)
    rintro ⟨answer, w'⟩ what
    cases answer with
    | Ok before => exact (spec_ok _).mpr what.2.2.1
    | Err e =>
      have : w' = w := what.2
      subst this
      exact (spec_ok _).mpr good.more
  | take m =>
    apply spec_bind (take_spec good m)
    rintro ⟨gone, w'⟩ ⟨-, good', -⟩
    exact (spec_ok _).mpr good'.more
  | clear h =>
    apply spec_bind (clear_spec good room h)
    rintro ⟨gone, w'⟩ ⟨-, good', -⟩
    exact (spec_ok _).mpr good'.more

theorem run_is_done (steps : List Step) {w : Within} {most : Nat} (good : Good w most)
    (room : most + steps.length ≤ Usize.max) : w.run steps ⦃ w' => Good w' (most + steps.length) ⦄ := by
  induction steps generalizing w most with
  | nil => simpa [Within.run] using good
  | cons s rest ih =>
    simp only [List.length_cons] at room ⊢
    unfold Within.run
    apply spec_bind (step_is_done good (by omega) s)
    intro w' good'
    have := ih good' (by omega)
    rwa [show most + (rest.length + 1) = most + 1 + rest.length by omega]

theorem begun (steps : List Step) (room : steps.length < Usize.max) :
    (do let w ← Within.new; w.run steps) ⦃ w => Good w steps.length ⦄ := by
  apply spec_bind new_is_good
  intro w good
  simpa using run_is_done steps good (by omega)

/-! ## The claims -/

theorem After.good {steps : List Step} {w : Within} (after : After steps w)
    (room : steps.length < Usize.max) : Good w steps.length := by
  have := begun steps room
  rw [after] at this
  exact (spec_ok w).mp this

/-- What the code says is what it has: there is one answer only. -/
theorem Good.said {w : Within} {most : Nat} (good : Good w most) {holder : Birth → Option Holder}
    {members : Holder → List Birth} (told : Says w holder members) : holder = w.hold ∧ members = w.list := by
  constructor
  · funext m
    have := told.holder m
    rw [holder_is good.ordered] at this
    exact (Result.ok_injective this).symm
  · funext h
    obtain ⟨found, h1, h2⟩ := told.members h
    obtain ⟨found', h1', h2'⟩ := good.says.members h
    rw [h1] at h1'
    rw [← h2, ← h2', Result.ok_injective h1']

theorem every_step_is_done : EveryStepIsDone := by
  intro steps room
  obtain ⟨w, ran, -⟩ := answer (begun steps room)
  exact ⟨w, ran⟩

theorem both_ends_agree : BothEndsAgree := by
  intro steps w room after
  have good := after.good room
  refine ⟨w.hold, w.list, good.says, fun h => ?_, good.on_list⟩
  unfold Within.list sit
  exact good.once.sublist (List.Sublist.map _ List.filter_sublist)

theorem nothing_is_in_itself : NothingIsInItself := by
  intro steps w holder members room after told
  have good := after.good room
  obtain ⟨rfl, rfl⟩ := good.said told
  exact fun m => (good.ends m).no_circle

theorem one_thing_moves : OneThingMoves := by
  intro steps w holder members room after told m h
  have good := after.good room
  obtain ⟨rfl, rfl⟩ := good.said told
  obtain ⟨⟨given, w'⟩, did, what⟩ := answer (put_spec good room m h)
  cases given with
  | Err e =>
    obtain ⟨circle, x⟩ := what
    have : w' = w := x
    subst this
    exact .inl ⟨circle, did⟩
  | Ok before =>
    obtain ⟨hb, free, good', moved⟩ := what
    refine .inr ⟨free, w', by rw [did, hb], ?_⟩
    have told' := good'.says
    have h1 : w'.hold = fun x => if x = m then some h else w.hold x := funext moved.hold
    have h2 : w'.list = fun k => if k = h then m :: (w.list k).filter (· ≠ m)
        else (w.list k).filter (· ≠ m) := by
      funext k
      have := moved.sits k.num
      by_cases y : k = h
      · subst y; simpa [Within.list] using this
      · have : ¬ k.num = h.num := fun x => y (num_injective x)
        simp_all [Within.list]
    rwa [h1, h2] at told'

theorem what_is_taken_is_nowhere : WhatIsTakenIsNowhere := by
  intro steps w holder members room after told m
  have good := after.good room
  obtain ⟨rfl, rfl⟩ := good.said told
  obtain ⟨⟨gone, w'⟩, did, hg, good', taken⟩ := answer (take_spec good m)
  have hg : gone = w.hold m := hg
  subst hg
  have h1 : w'.hold = fun x => if x = m then none else w.hold x := funext taken.hold
  have h2 : w'.list = fun k => (w.list k).filter (· ≠ m) := funext fun k => taken.sits k.num
  have told' := good'.says
  rw [h1, h2] at told'
  exact ⟨w', did, told'⟩

theorem clear_takes_all : ClearTakesAll := by
  intro steps w holder members room after told h
  have good := after.good room
  obtain ⟨rfl, rfl⟩ := good.said told
  obtain ⟨⟨gone, w'⟩, did, hg, good', hold, list⟩ := answer (clear_spec good room h)
  have told' := good'.says
  rw [show w'.hold = _ from funext hold, show w'.list = _ from funext list] at told'
  exact ⟨gone, w', did, hg, told'⟩

theorem every_answer_fits : EveryAnswerFits := by
  intro steps w holder members room after told
  have good := after.good room
  obtain ⟨rfl, rfl⟩ := good.said told
  refine ⟨first_is good, fun a b => answer (leads_is good a b), ?_⟩
  obtain ⟨len, h1, h2⟩ := answer (table.len_counts_all w.holders)
  refine ⟨alloc.vec.Vec.deref w.seats, len, rfl, h1, ?_, ?_, ?_⟩
  · rw [same_seats, good.as_many]; simpa [Table.keys] using h2
  · rw [same_seats]; exact good.once
  · rw [same_seats]; exact good.all

end rules.within
