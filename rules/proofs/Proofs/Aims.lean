import Proofs.AimsPlace
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.aims
open rules.handles (Birth)

/-! ## What the parts say -/

variable {l r : List Aim} {who : Birth}

/-- Whoever comes after somebody is somebody else. -/
theorem others {x : Aim} (once : ((l ++ x :: r).map (·.who)).Nodup) (is_ : x.who = who) :
    ∀ y ∈ r, y.who ≠ who := by
  rw [List.map_append, List.map_cons, List.nodup_append, List.nodup_cons] at once
  intro y hy h
  exact once.2.1.1 (is_ ▸ h ▸ List.mem_map_of_mem hy)

theorem kept (not : ∀ y ∈ l, y.who ≠ who) : l.filter (·.who ≠ who) = l := by
  rw [List.filter_eq_self]; intro y hy; simpa using not y hy

theorem same (not : ∀ y ∈ l, y.who ≠ who) (new : Aim) :
    l.map (fun y => if y.who = who then new else y) = l := by
  conv => rhs; rw [← List.map_id l]
  apply List.map_congr_left
  intro y hy; rw [ite_eq_right (not y hy)]; rfl

/-! ## The claims -/

theorem new_is_empty : NewIsEmpty := by
  unfold NewIsEmpty Aims.new
  simp only [spec_ok]
  refine ⟨⟨?_, ?_, ?_⟩, ?_⟩ <;> simp [Aims.list]

theorem at_says_whom : AtSaysWhom := by
  intro a sound who
  unfold Aims.at
  apply spec_bind (place_spec a who)
  rintro p ⟨l, r, whole, at_, before, rest⟩
  have once := sound.once
  rw [whole] at once
  have total : a.all.val.length = l.length + r.length := by
    have := congrArg List.length whole; simpa [Aims.list] using this
  rcases rest with rfl | ⟨x, r', rfl, is_⟩
  · have : ¬ p < alloc.vec.Vec.len a.all := by simp at total; scalar_tac
    simp only [this, ite_false, spec_ok]
    intro one
    simp only [reduceCtorEq, false_iff, whole, List.append_nil]
    exact fun h => before _ h rfl
  · have : p < alloc.vec.Vec.len a.all := by simp at total; scalar_tac
    simp only [this, ite_true]
    have there : p.val < a.all.val.length := by scalar_tac
    step as ⟨y, hy⟩
    have : y = x := by
      have h : a.all.val[p.val]? = some x := by
        have : a.all.val = l ++ x :: r' := whole
        rw [this, at_]; simp
      rw [List.getElem?_eq_getElem there] at h
      rw [hy]; exact Option.some.inj h
    subst this
    intro one
    rw [whole]
    constructor
    · intro h
      have : y = ⟨who, one⟩ := by cases y; simp_all
      simp [this]
    · intro h
      rcases List.mem_append.mp h with h | h
      · exact absurd rfl (before _ h)
      · rcases List.mem_cons.mp h with h | h
        · rw [← h]
        · exact absurd rfl (others once is_ _ h)

theorem whoever_begins_is_last : WhoeverBeginsIsLast := by
  intro a sound room who one
  unfold Aims.begin
  simp only [handles.Birth.number, bind_ok]
  by_cases self : who = one
  · simp only [self, ite_true, spec_ok]
    exact ⟨sound, rfl, by simp, by simp, by simp⟩
  · simp only [self, ite_false]
    apply spec_bind (place_spec a who)
    rintro p ⟨l, r, whole, at_, before, rest⟩
    have total : a.all.val.length = l.length + r.length := by
      have := congrArg List.length whole; simpa [Aims.list] using this
    rcases rest with rfl | ⟨x, r', rfl, is_⟩
    · have : ¬ p < alloc.vec.Vec.len a.all := by simp at total; scalar_tac
      simp only [this, ite_false]
      rw [List.append_nil] at whole
      have fits : a.all.val.length < Usize.max := room
      step as ⟨v, hv⟩
      have list : Aims.list { a with all := v } = a.list ++ [⟨who, one⟩] := by simp [Aims.list, hv]
      refine ⟨⟨?_, ?_, ?_⟩, ?_, ?_, ?_, ?_⟩
      · rw [list, List.map_append, List.nodup_append]
        refine ⟨sound.once, by simp, ?_⟩
        intro w hw z hz
        obtain ⟨y, hy, rfl⟩ := List.mem_map.mp hw
        simp only [List.map_cons, List.map_nil, List.mem_singleton] at hz
        rw [hz]; exact before y (whole ▸ hy)
      · intro y hy
        rw [list] at hy
        rcases List.mem_append.mp hy with hy | hy
        · exact sound.apart y hy
        · rw [List.mem_singleton.mp hy]; exact self
      · rw [list]; have := sound.waits; simp; omega
      · unfold Aims.wait; rw [list, List.take_append_of_le_length sound.waits]
      · simp
      · simp only [reduceCtorEq, false_iff]
        rintro ⟨-, y, hy, is_⟩
        exact before y (whole ▸ hy) is_
      · simp [list]
    · have : p < alloc.vec.Vec.len a.all := by simp at total; scalar_tac
      simp only [this, ite_true, spec_ok]
      refine ⟨sound, rfl, by simp, ?_, by simp⟩
      exact ⟨fun _ => ⟨self, x, by rw [whole]; simp, is_⟩, fun _ => rfl⟩

theorem taken_at (l r : List Aim) (x : Aim) : (l ++ x :: r).eraseIdx l.length = l ++ r := by
  induction l with
  | nil => rfl
  | cons y l ih => simp [ih]

/-- A list, and those of it who wait, without somebody. -/
theorem without {x : Aim} (before : ∀ y ∈ l, y.who ≠ who) (is_ : x.who = who)
    (after : ∀ y ∈ r, y.who ≠ who) :
    (l ++ x :: r).filter (·.who ≠ who) = l ++ r ∧
    ∀ n, ((l ++ x :: r).take n).filter (·.who ≠ who) =
      (l ++ r).take (if l.length < n then n - 1 else n) := by
  have goes : ∀ k : List Aim, (x :: k).filter (·.who ≠ who) = k.filter (·.who ≠ who) := by
    intro k; rw [List.filter_cons_of_neg]; simp [is_]
  refine ⟨by rw [List.filter_append, goes, kept before, kept after], fun n => ?_⟩
  by_cases h : l.length < n
  · obtain ⟨k, rfl⟩ : ∃ k, n = l.length + (k + 1) := ⟨n - l.length - 1, by omega⟩
    have : l.length + (k + 1) - 1 = l.length + k := by omega
    rw [ite_eq_left h, this, List.take_length_add_append, List.take_length_add_append, List.take_succ_cons,
      List.filter_append, goes, kept before, kept fun y hy => after y (List.mem_of_mem_take hy)]
  · rw [ite_eq_right h, List.take_append_of_le_length (by omega), List.take_append_of_le_length (by omega)]
    exact kept fun y hy => before y (List.mem_of_mem_take hy)

theorem whoever_stops_is_gone : WhoeverStopsIsGone := by
  intro a sound who
  unfold Aims.stop
  apply spec_bind (place_spec a who)
  rintro p ⟨l, r, whole, at_, before, rest⟩
  have once := sound.once
  rw [whole] at once
  have total : a.all.val.length = l.length + r.length := by
    have := congrArg List.length whole; simpa [Aims.list] using this
  rcases rest with rfl | ⟨x, r', rfl, is_⟩
  · have : p ≥ alloc.vec.Vec.len a.all := by simp at total; scalar_tac
    simp only [this, ite_true, spec_ok]
    rw [List.append_nil] at whole
    have not : ∀ y ∈ a.list, y.who ≠ who := whole ▸ before
    refine ⟨sound, fun one => ?_, (kept not).symm,
      (kept fun y hy => not y (List.mem_of_mem_take hy)).symm⟩
    simp only [reduceCtorEq, false_iff]
    exact fun h => not _ h rfl
  · have after := others once is_
    have there : p.val < a.all.length := by simp at total; scalar_tac
    have : ¬ p ≥ alloc.vec.Vec.len a.all := by scalar_tac
    simp only [this, ite_false]
    step as ⟨y, v, hy, hv⟩
    have : y = x := by
      have h : a.all.val[p.val]? = some x := by
        have : a.all.val = l ++ x :: r' := whole
        rw [this, at_]; simp
      rw [List.getElem?_eq_getElem there] at h
      rw [hy]; exact Option.some.inj h
    subst this
    have rest : v.val = l ++ r' := by
      have : a.all.val = l ++ y :: r' := whole
      rw [hv, this, at_, taken_at]
    obtain ⟨filtered, waits⟩ := without before is_ after
    have found : ∀ one, some y.at = some one ↔ ⟨who, one⟩ ∈ a.list := by
      intro one
      rw [whole]
      constructor
      · intro h
        have : y = ⟨who, one⟩ := by cases y; simp_all
        simp [this]
      · intro h
        rcases List.mem_append.mp h with h | h
        · exact absurd rfl (before _ h)
        · rcases List.mem_cons.mp h with h | h
          · rw [← h]
          · exact absurd rfl (after _ h)
    -- Whatever number waits now, it is this one.
    have goal : ∀ n : Usize, n.val = (if l.length < a.waiting.val then a.waiting.val - 1 else a.waiting.val) →
        Aims.Sound { all := v, waiting := n } ∧ (∀ one, some y.at = some one ↔ ⟨who, one⟩ ∈ a.list) ∧
        Aims.list { all := v, waiting := n } = a.list.filter (·.who ≠ who) ∧
        Aims.wait { all := v, waiting := n } = a.wait.filter (·.who ≠ who) := by
      intro n hn
      have list : Aims.list { all := v, waiting := n } = l ++ r' := rest
      have sub : List.Sublist (l ++ r') (l ++ y :: r') :=
        List.Sublist.append (List.Sublist.refl _) (List.sublist_cons_self _ _)
      have fits := sound.waits
      rw [whole] at fits
      refine ⟨⟨?_, ?_, ?_⟩, found, by rw [list, whole, filtered], ?_⟩
      · rw [list]; exact once.sublist (sub.map _)
      · rw [list]; intro z hz; exact sound.apart z (whole ▸ sub.subset hz)
      · rw [list, hn]; simp at fits ⊢; split <;> omega
      · unfold Aims.wait; rw [list, whole, waits, hn]
    by_cases h : p < a.waiting
    · simp only [h, ite_true]
      step as ⟨n, hn⟩
      exact goal n (by rw [ite_eq_left (by scalar_tac)]; scalar_tac)
    · simp only [h, ite_false, spec_ok]
      exact goal a.waiting (by rw [ite_eq_right (by scalar_tac)])

theorem all_wait_in_a_new_round : AllWaitInANewRound := by
  intro a sound
  unfold Aims.start_round
  simp only [spec_ok]
  have all : (alloc.vec.Vec.len a.all).val = a.list.length := by simp [Aims.list]
  exact ⟨⟨sound.once, sound.apart, Nat.le_of_eq all⟩, rfl, by
    show a.list.take (alloc.vec.Vec.len a.all).val = a.list
    rw [all, List.take_length]⟩

theorem the_last_who_waits_is_next : TheLastWhoWaitsIsNext := by
  intro a sound
  have fits := sound.waits
  unfold Aims.next_turn
  by_cases h : a.waiting = 0#usize
  · have : a.wait = [] := by unfold Aims.wait; rw [h]; rfl
    simp only [h, ite_true, spec_ok]
    refine ⟨sound, rfl, by rw [this]; rfl, by rw [this]; rfl⟩
  · simp only [h, ite_false]
    step as ⟨n, hn⟩
    have there : n.val < a.all.val.length := by
      have : a.list.length = a.all.val.length := rfl
      scalar_tac
    step as ⟨x, hx⟩
    have taken : a.wait = a.list.take n.val ++ [x] := by
      unfold Aims.wait
      have : a.waiting.val = n.val + 1 := by scalar_tac
      rw [this, List.take_add_one, Aims.list, List.getElem?_eq_getElem there, hx]; rfl
    refine ⟨⟨sound.once, sound.apart, ?_⟩, rfl, by rw [taken]; simp, by rw [taken]; simp [Aims.wait, Aims.list]⟩
    show n.val ≤ a.list.length
    exact Nat.le_of_lt there

/-! ## A whole round -/

/-- Those who wait, by name. -/
abbrev Aims.names (a : Aims) : List Birth := a.wait.map (·.who)

/-- Whoever turns to another keeps their name, and so their place. -/
theorem same_names (k : List Aim) (who one : Birth) :
    (k.map (fun x => if x.who = who then ⟨who, one⟩ else x)).map (·.who) = k.map (·.who) := by
  rw [List.map_map]
  apply List.map_congr_left
  intro x _
  by_cases h : x.who = who <;> simp [h]

theorem whoever_turns_keeps_their_place : WhoeverTurnsKeepsTheirPlace := by
  intro a sound who one
  unfold Aims.turn_to
  apply spec_bind (place_spec a who)
  rintro p ⟨l, r, whole, at_, before, rest⟩
  have once := sound.once
  rw [whole] at once
  have total : a.all.val.length = l.length + r.length := by
    have := congrArg List.length whole; simpa [Aims.list] using this
  simp only [handles.Birth.number, bind_ok]
  by_cases self : who = one
  · simp only [self, ite_true, spec_ok]
    exact ⟨sound, by simp, by simp, by simp⟩
  · simp only [self, ite_false]
    rcases rest with rfl | ⟨x, r', rfl, is_⟩
    · have : p ≥ alloc.vec.Vec.len a.all := by simp at total; scalar_tac
      simp only [this, ite_true, spec_ok]
      rw [List.append_nil] at whole
      refine ⟨sound, ?_, by simp, by simp⟩
      simp only [Bool.false_eq_true, false_iff, not_and, not_exists]
      exact fun _ y hy => before y (whole ▸ hy)
    · have after := others once is_
      have there : p.val < a.all.length := by simp at total; scalar_tac
      have : ¬ p ≥ alloc.vec.Vec.len a.all := by scalar_tac
      simp only [this, ite_false]
      step as ⟨y, back, hy, hback⟩
      have set_ : Aims.list { a with all := back ⟨who, one⟩ } =
          a.list.map (fun x => if x.who = who then ⟨who, one⟩ else x) := by
        have all : a.all.val = l ++ x :: r' := whole
        rw [whole, List.map_append, List.map_cons, same before, same after, ite_eq_left is_]
        simp [Aims.list, hback, all, at_]
      refine ⟨⟨?_, ?_, ?_⟩, ?_, by rw [set_]; simp, ?_⟩
      · rw [set_, same_names]; exact sound.once
      · rw [set_]
        intro z hz
        obtain ⟨w, hw, rfl⟩ := List.mem_map.mp hz
        by_cases h : w.who = who
        · rw [ite_eq_left h]; exact self
        · rw [ite_eq_right h]; exact sound.apart w hw
      · rw [set_, List.length_map]; exact sound.waits
      · simp only [true_iff]
        exact ⟨self, x, by rw [whole]; simp, is_⟩
      · simp only [ite_true]
        unfold Aims.wait; rw [set_, List.map_take]

/-- One step: whoever has a turn waited and waits no more, and nobody else comes to wait. -/
theorem step_spec (a : Aims) (sound : a.Sound) (room : a.list.length < Usize.max) (s : Step) :
    a.step s ⦃ (turn, a') => a'.Sound ∧ a'.list.length ≤ a.list.length + 1 ∧
      (∀ who, turn = some who → who ∈ a.names ∧ who ∉ a'.names) ∧
      ∀ who ∈ a'.names, who ∈ a.names ⦄ := by
  cases s with
  | begin who one =>
    apply spec_bind (whoever_begins_is_last a sound room who one)
    rintro ⟨became, a'⟩ ⟨sound', wait, -, -, list⟩
    apply (spec_ok _).mpr
    refine ⟨sound', ?_, by simp, by unfold Aims.names; rw [wait]; exact fun _ h => h⟩
    rw [list]; split <;> simp
  | turn_to who one =>
    apply spec_bind (whoever_turns_keeps_their_place a sound who one)
    rintro ⟨turned, a'⟩ ⟨sound', -, list, wait⟩
    apply (spec_ok _).mpr
    refine ⟨sound', ?_, by simp, ?_⟩
    · rw [list]; split <;> simp
    · unfold Aims.names; rw [wait]
      split
      · rw [same_names]; exact fun _ h => h
      · exact fun _ h => h
  | stop who =>
    apply spec_bind (whoever_stops_is_gone a sound who)
    rintro ⟨found, a'⟩ ⟨sound', -, list, wait⟩
    apply (spec_ok _).mpr
    refine ⟨sound', ?_, by simp, ?_⟩
    · rw [list]; have := List.length_filter_le (fun x : Aim => decide (x.who ≠ who)) a.list; omega
    · unfold Aims.names; rw [wait]
      intro w hw
      obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hw
      exact List.mem_map_of_mem (List.mem_filter.mp hx).1
  | next =>
    apply spec_bind (the_last_who_waits_is_next a sound)
    rintro ⟨next, a'⟩ ⟨sound', list, is_, wait⟩
    apply (spec_ok _).mpr
    refine ⟨sound', by rw [list]; omega, ?_, ?_⟩
    · intro who h
      cases next with
      | none => cases h
      | some x =>
        have h : x.who = who := Option.some.inj h
        obtain ⟨k, hk⟩ := List.getLast?_eq_some_iff.mp is_.symm
        have once : (a.wait.map (·.who)).Nodup := sound.once.sublist ((List.take_sublist _ _).map _)
        unfold Aims.names
        rw [wait, hk, List.dropLast_concat]
        rw [hk, List.map_append, List.nodup_append] at once
        refine ⟨by simp [h], fun hw => ?_⟩
        exact once.2.2 who hw who (by simp [h]) rfl
    · unfold Aims.names; rw [wait]
      intro w hw
      obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hw
      exact List.mem_map_of_mem (List.mem_of_mem_dropLast hx)

theorem run_spec (steps : List Step) : ∀ a : Aims, a.Sound → a.list.length + steps.length < Usize.max →
    a.run steps ⦃ (turns, last) => last.Sound ∧ turns.Nodup ∧ ∀ who ∈ turns, who ∈ a.names ⦄ := by
  induction steps with
  | nil => intro a sound _; simp only [Aims.run, spec_ok]; exact ⟨sound, List.nodup_nil, by simp⟩
  | cons s rest ih =>
    intro a sound room
    simp only [List.length_cons] at room
    simp only [Aims.run]
    apply spec_bind (step_spec a sound (by omega) s)
    rintro ⟨turn, a'⟩ ⟨sound', longer, waited, waits⟩
    apply spec_bind (ih a' sound' (by omega))
    rintro ⟨turns, last⟩ ⟨sound'', once, all⟩
    apply (spec_ok _).mpr
    cases turn with
    | none => exact ⟨sound'', once, fun who h => waits who (all who h)⟩
    | some one =>
      obtain ⟨did, no_more⟩ := waited one rfl
      refine ⟨sound'', List.nodup_cons.mpr ⟨fun h => no_more (all one h), once⟩, ?_⟩
      intro who h
      rcases List.mem_cons.mp h with rfl | h
      · exact did
      · exact waits who (all who h)

theorem one_turn_each : OneTurnEach := by
  intro a sound steps room
  apply spec_bind (all_wait_in_a_new_round a sound)
  rintro a' ⟨sound', list, wait⟩
  apply spec_mono (run_spec steps a' sound' (by rw [list]; exact room))
  rintro ⟨turns, last⟩ ⟨sound'', once, all⟩
  refine ⟨sound'', once, fun who h => ?_⟩
  have := all who h
  unfold Aims.names at this
  rwa [wait] at this

theorem whoever_does_not_wait_has_no_turn : WhoeverDoesNotWaitHasNoTurn := by
  intro a sound steps room
  apply spec_mono (run_spec steps a sound room)
  rintro ⟨turns, last⟩ ⟨-, -, all⟩ who not h
  exact not (all who h)

/-- The search from the end finds the last one. -/
theorem last_at_is_the_last : LastAtIsTheLast := by
  intro a one
  unfold Aims.last_at Aims.last_at_loop
  apply loop.spec_decr_nat (measure := fun p => p.val)
    (inv := fun p => p.val ≤ a.list.length ∧ ∀ x ∈ a.list.drop p.val, x.at ≠ one)
  · rintro p ⟨h1, h2⟩
    unfold Aims.last_at_loop.body
    have all : a.list.length = a.all.val.length := rfl
    have parted := List.take_append_drop p.val a.list
    have rest : (a.list.drop p.val).filter (·.at = one) = [] := by
      rw [List.filter_eq_nil_iff]; intro x hx; simpa using h2 x hx
    by_cases h : p > 0#usize
    · simp only [h, ite_true]
      step as ⟨q, hq⟩
      have there : q.val < a.all.val.length := by scalar_tac
      step as ⟨x, hx⟩
      have before : a.list.take p.val = a.list.take q.val ++ [x] := by
        have : p.val = q.val + 1 := by scalar_tac
        rw [this, List.take_add_one, Aims.list, List.getElem?_eq_getElem there, hx]; rfl
      simp only [handles.Birth.number, bind_ok]
      by_cases k : x.at = one
      · simp only [k, ite_true, spec_ok]
        rw [← parted, List.filter_append, rest, before, List.append_nil, List.filter_append]
        simp [k]
      · simp only [k, ite_false, spec_ok]
        refine ⟨by omega, ?_, by scalar_tac⟩
        intro y hy
        have : a.list.drop q.val = x :: a.list.drop p.val := by
          have h' : p.val = q.val + 1 := by scalar_tac
          rw [h', hx]; exact List.drop_eq_getElem_cons there
        rw [this] at hy
        rcases List.mem_cons.mp hy with rfl | hy
        · exact k
        · exact h2 y hy
    · simp only [h, ite_false, spec_ok]
      have : p.val = 0 := by scalar_tac
      rw [this, List.drop_zero] at rest
      rw [rest]; rfl
  · have all : (alloc.vec.Vec.len a.all).val = a.list.length := by simp [Aims.list]
    refine ⟨Nat.le_of_eq all, ?_⟩
    rw [all, List.drop_length]
    exact fun _ h => by cases h

end rules.aims
