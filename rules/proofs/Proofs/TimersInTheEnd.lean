import Proofs.TimersInTheGame
open Aeneas Aeneas.Std Result WP

namespace rules.timers
open rules.table (answer)

variable {T : Type}

/-! ## What is so after any steps -/

/-- Those for a pulse are due within an hour. And when a pulse is over, nobody waits who is due. -/
structure Game.Right (g : Game T) : Prop where
  soon : ∀ timer what, g.book.waits timer = some what → ∀ due, timer.due = .Pulse due →
    due.val < g.tick.val + 300
  over : g.begun = false → g.busy = false → ∀ timer what, g.book.waits timer = some what →
    ¬ timer.due.has_come g.tick g.now

theorem Game.Right.step {g g' : Game T} {act : Act T} {told : Option Timer} (right : g.Right)
    (may : g.May act) (did : Did g act told g') : g'.Right := by
  have later : g.tick.val ≤ g'.tick.val := by
    cases act with
    | count => obtain ⟨-, tick, h, rfl⟩ := did; simp only [h]; omega
    | go => obtain ⟨_, _, -, -, -, same⟩ := did; rw [same]
    | in_pulses => obtain ⟨same, -⟩ := did; rw [same]
    | in_seconds => obtain ⟨same, -⟩ := did; rw [same]
    | cancel => obtain ⟨-, same, -⟩ := did; rw [same]
    | rename => obtain ⟨-, same, -⟩ := did; rw [same]
    | leaves => obtain ⟨-, rfl⟩ := did; exact Nat.le_refl _
    | begin => obtain ⟨-, rfl⟩ := did; exact Nat.le_refl _
  refine ⟨fun timer what waits due is => ?_, fun begun busy timer what waits => ?_⟩
  · rcases did.before may waits with ⟨was, h, -⟩ | ⟨-, -, -, -, -, h⟩
    · have := right.soon timer was h due is; omega
    · have := h due is; omega
  · have quiet (same : g'.tick = g.tick ∧ g'.now = g.now ∧ g'.begun = g.begun ∧ g'.busy = g.busy) :
        ¬ timer.due.has_come g'.tick g'.now := by
      rw [same.1, same.2.1]
      rcases did.before may waits with ⟨was, h, -⟩ | ⟨-, -, -, -, h, -⟩
      · exact right.over (same.2.2.1 ▸ begun) (same.2.2.2 ▸ busy) timer was h
      · exact h
    cases act with
    | in_pulses => obtain ⟨same, -⟩ := did; exact quiet (by rw [same]; exact ⟨rfl, rfl, rfl, rfl⟩)
    | in_seconds => obtain ⟨same, -⟩ := did; exact quiet (by rw [same]; exact ⟨rfl, rfl, rfl, rfl⟩)
    | cancel => obtain ⟨-, same, -⟩ := did; exact quiet (by rw [same]; exact ⟨rfl, rfl, rfl, rfl⟩)
    | rename => obtain ⟨-, same, -⟩ := did; exact quiet (by rw [same]; exact ⟨rfl, rfl, rfl, rfl⟩)
    | leaves => obtain ⟨-, rfl⟩ := did; exact quiet ⟨rfl, rfl, rfl, rfl⟩
    | begin => obtain ⟨-, rfl⟩ := did; cases begun
    | count => obtain ⟨-, tick, -, rfl⟩ := did; cases busy
    | go =>
      obtain ⟨found, there, -, ⟨found', h, -, does⟩, -, same⟩ := did
      obtain rfl : found = found' := by injection h
      rw [same] at busy
      rcases found with _ | found
      · have : g'.tick = g.tick ∧ g'.now = g.now := by rw [same]; exact ⟨rfl, rfl⟩
        rw [this.1, this.2]
        intro come
        rw [(does.2 timer).1 come] at waits
        cases waits
      · cases busy

/-- After any steps from a game that is right, for as long as they can be counted. -/
theorem Game.Then.kept {g g' : Game T} {later : List (Act T × Option Timer)} (run : g.Then later g')
    {n : Nat} (sound : g.timers.Sound n) (right : g.Right) (few : n + later.length ≤ Usize.max) :
    g'.timers.Sound (n + later.length) ∧ g'.Right := by
  induction run with
  | nothing => exact ⟨sound, right⟩
  | @step done g' act told g'' _ may does ih =>
    have few : n + done.length + 1 ≤ Usize.max := by simpa [Nat.add_assoc] using few
    obtain ⟨sound, right⟩ := ih (by omega)
    obtain ⟨told', g3, h, sound', did⟩ := does_spec sound (by omega) may
    rw [does] at h
    cases Result.ok_injective h
    exact ⟨by simpa [Nat.add_assoc] using sound', right.step may did⟩

theorem Game.After.kept {before : List (Act T × Option Timer)} {g : Game T} (after : Game.After before g)
    (few : before.length ≤ Usize.max) : g.timers.Sound before.length ∧ g.Right := by
  obtain ⟨timers, now, new, run⟩ := after
  obtain ⟨t, h, sound, empty⟩ := answer (new_is_sound T)
  rw [new] at h
  have h := Result.ok_injective h
  subst h
  have nothing : ∀ timer, (Game.start timers now).book.waits timer = none := fun timer => by
    show timers.book.waits timer = none
    rw [empty]; rfl
  have := run.kept (n := 0) sound
    ⟨fun timer _ h => (by rw [nothing timer] at h; cases h),
      fun _ _ timer _ h => (by rw [nothing timer] at h; cases h)⟩ (by simpa using few)
  simpa using this

/-- One step more, with what it does. -/
theorem Game.Then.did {g g' g'' : Game T} {done : List (Act T × Option Timer)} {act : Act T}
    {told : Option Timer} (run : g.Then done g') {n : Nat} (sound : g.timers.Sound n) (right : g.Right)
    (few : n + (done ++ [(act, told)]).length ≤ Usize.max) (may : g'.May act)
    (does : g'.does act = ok (told, g'')) : Did g' act told g'' := by
  have few : n + done.length + 1 ≤ Usize.max := by simpa [Nat.add_assoc] using few
  obtain ⟨sound, -⟩ := run.kept sound right (by omega)
  obtain ⟨told', g3, h, -, did⟩ := does_spec sound (by omega) may
  rw [does] at h
  cases Result.ok_injective h
  exact did

/-! ## A pulse ends -/

/-- Those that can go off in this pulse. -/
def Game.ripe (g : Game T) : Set Timer :=
  {timer | g.book.waits timer ≠ none ∧ timer.due.has_come g.tick g.now}

theorem Game.ripe_are_few {g : Game T} {n : Nat} (sound : g.timers.Sound n) :
    g.ripe.Finite ∧ g.ripe.ncard ≤ g.timers.all.length := by
  classical
  have sub : g.ripe ⊆ ((g.timers.all.map (·.1)).toFinset : Set Timer) := by
    rintro timer ⟨h, -⟩
    obtain ⟨what, h⟩ := Option.ne_none_iff_exists'.mp h
    simp only [List.coe_toFinset, Set.mem_setOf_eq, List.mem_map]
    exact ⟨(timer, what), (all_that_wait sound timer what).mpr h, rfl⟩
  refine ⟨(Finset.finite_toSet _).subset sub, ?_⟩
  refine Nat.le_trans (Set.ncard_le_ncard sub (Finset.finite_toSet _)) ?_
  rw [Set.ncard_coe_finset]
  exact Nat.le_trans (List.toFinset_card_le _) (by simp)

def Act.is_go : Act T → Bool
  | .go => true
  | _ => false

theorem Act.go_is_go : (Act.go : Act T).is_go = true := rfl

/-- Each that has gone off leaves one less that can go off in this pulse. -/
theorem Game.Then.fewer {g g' : Game T} {later : List (Act T × Option Timer)} (run : g.Then later g')
    {n : Nat} (sound : g.timers.Sound n) (right : g.Right) (few : n + later.length < Usize.max)
    (busy : g.busy = true) (same : ∀ step ∈ later, step.1 ≠ .count) :
    (later.filter fun step => step.2.isSome && step.1.is_go).length +
      (if g'.busy then g'.ripe.ncard else 0) ≤ g.ripe.ncard := by
  induction run with
  | nothing => simp [busy]
  | @step done g1 act told g2 run may does ih =>
    have few' : n + done.length + 1 < Usize.max := by simpa [Nat.add_assoc] using few
    have ih := ih (by omega) fun step h => same step (List.mem_append_left _ h)
    have did := run.did sound right (Nat.le_of_lt few) may does
    obtain ⟨sound1, -⟩ := run.kept sound right (by omega)
    have no : act ≠ .count := same (act, told) (by simp)
    have fin := (Game.ripe_are_few sound1).1
    rw [List.filter_append, List.length_append]
    by_cases b : g1.busy = true
    · rw [b, if_pos rfl] at ih
      -- Whoever can go off then could do so before.
      have less (h : g2.tick = g1.tick ∧ g2.now = g1.now) : g2.ripe ⊆ g1.ripe := by
        rintro timer ⟨waits, come⟩
        rw [h.1, h.2] at come
        obtain ⟨what, waits⟩ := Option.ne_none_iff_exists'.mp waits
        rcases did.before may waits with ⟨was, h, -⟩ | ⟨-, -, -, -, h, -⟩
        · exact ⟨by rw [h]; simp, come⟩
        · exact absurd come h
      have quiet (h : g2.tick = g1.tick ∧ g2.now = g1.now) (nogo : act.is_go = false) :
          (done.filter fun step => step.2.isSome && step.1.is_go).length +
            ([(act, told)].filter fun step => step.2.isSome && step.1.is_go).length +
            (if g2.busy then g2.ripe.ncard else 0) ≤ g.ripe.ncard := by
        have := Set.ncard_le_ncard (less h) fin
        have none_ : ([(act, told)].filter fun step => step.2.isSome && step.1.is_go) = [] := by
          simp [nogo]
        rw [none_]
        simp only [List.length_nil]
        split <;> omega
      cases act with
      | in_pulses => exact quiet (by obtain ⟨h, -⟩ := did; rw [h]; exact ⟨rfl, rfl⟩) rfl
      | in_seconds => exact quiet (by obtain ⟨h, -⟩ := did; rw [h]; exact ⟨rfl, rfl⟩) rfl
      | cancel => exact quiet (by obtain ⟨-, h, -⟩ := did; rw [h]; exact ⟨rfl, rfl⟩) rfl
      | rename => exact quiet (by obtain ⟨-, h, -⟩ := did; rw [h]; exact ⟨rfl, rfl⟩) rfl
      | leaves => exact quiet (by obtain ⟨-, rfl⟩ := did; exact ⟨rfl, rfl⟩) rfl
      | begin => rw [may.2] at b; cases b
      | count => exact absurd rfl no
      | go =>
        obtain ⟨found, there, is, ⟨found', h, asked, does⟩, rfl, same'⟩ := did
        obtain rfl : found = found' := by injection h
        have clock : g2.tick = g1.tick ∧ g2.now = g1.now := by rw [same']; exact ⟨rfl, rfl⟩
        rcases found with _ | ⟨timer, what⟩
        · have : g2.busy = false := by rw [same']; rfl
          rw [this]
          simp only [List.filter_cons, List.filter_nil, Act.go_is_go, Option.map_none, Option.map_some,
            Option.isSome_none, Option.isSome_some, Bool.and_true, Bool.false_eq_true, if_false, if_true,
            List.length_nil, List.length_cons]
          omega
        · obtain ⟨waits, come, -, -, rest⟩ := does
          have gone := (rest timer).1 (.inl rfl)
          have : g2.ripe.ncard < g1.ripe.ncard := by
            refine Set.ncard_lt_ncard ⟨less clock, fun all => ?_⟩ fin
            exact (all (show timer ∈ g1.ripe from ⟨by rw [waits]; simp, come⟩)).1 gone
          have b2 : g2.busy = true := by rw [same']; rfl
          rw [b2, if_pos rfl]
          simp only [List.filter_cons, List.filter_nil, Act.go_is_go, Option.map_none, Option.map_some,
            Option.isSome_none, Option.isSome_some, Bool.and_true, Bool.false_eq_true, if_false, if_true,
            List.length_nil, List.length_cons]
          omega
    · have b : g1.busy = false := by simpa using b
      have over : g2.busy = false ∧ act.is_go = false := by
        cases act with
        | in_pulses => obtain ⟨h, -⟩ := did; exact ⟨by rw [h]; exact b, rfl⟩
        | in_seconds => obtain ⟨h, -⟩ := did; exact ⟨by rw [h]; exact b, rfl⟩
        | cancel => obtain ⟨-, h, -⟩ := did; exact ⟨by rw [h]; exact b, rfl⟩
        | rename => obtain ⟨-, h, -⟩ := did; exact ⟨by rw [h]; exact b, rfl⟩
        | leaves => obtain ⟨-, rfl⟩ := did; exact ⟨b, rfl⟩
        | begin => obtain ⟨-, rfl⟩ := did; exact ⟨b, rfl⟩
        | count => exact absurd rfl no
        | go => rw [show g1.busy = true from may] at b; cases b
      have none_ : ([(act, told)].filter fun step => step.2.isSome && step.1.is_go) = [] := by
        simp [over.2]
      rw [b] at ih
      rw [none_, over.1]
      simpa using ih

theorem a_pulse_ends : APulseEnds T := by
  intro before later g g' len few after run busy same hlen
  replace few : before.length + later.length < Usize.max := by simpa using few
  obtain ⟨sound, right⟩ := after.kept (by omega)
  have : len.val = g.timers.all.length := by
    obtain ⟨len', h, h'⟩ := answer (len_spec g.timers (by have := sound.few; omega))
    rw [hlen] at h
    have h := Result.ok_injective h
    rw [h, h']
  rw [this]
  exact Nat.le_trans (Nat.le_add_right _ _)
    (Nat.le_trans (run.fewer sound right few busy same) (Game.ripe_are_few sound).2)

/-! ## What is due goes off in the end -/

theorem Game.Then.gone {g g' : Game T} {later : List (Act T × Option Timer)} (run : g.Then later g')
    {n : Nat} (sound : g.timers.Sound n) (right : g.Right) (few : n + later.length ≤ Usize.max)
    {timer : Timer} {what : T} (waits : g.book.waits timer = some what) :
    (∃ called, g'.book.waits timer = some called ∧ (called = what ∨ (.rename timer called, none) ∈ later)) ∨
    (.go, some timer) ∈ later ∨ (.cancel timer, none) ∈ later ∨
      ∃ called ∈ g'.gone, called = what ∨ (.rename timer called, none) ∈ later := by
  induction run with
  | nothing => exact .inl ⟨what, waits, .inl rfl⟩
  | @step done g1 act told g2 run may does ih =>
    have few' : n + done.length + 1 ≤ Usize.max := by simpa [Nat.add_assoc] using few
    have did := run.did sound right few may does
    have still {x} (h : x ∈ done) : x ∈ done ++ [(act, told)] := List.mem_append_left _ h
    have last : (act, told) ∈ done ++ [(act, told)] := by simp
    have stays : g1.gone ⊆ g2.gone := by
      cases act with
      | in_pulses => obtain ⟨h, -⟩ := did; rw [h]
      | in_seconds => obtain ⟨h, -⟩ := did; rw [h]
      | cancel => obtain ⟨-, h, -⟩ := did; rw [h]
      | rename => obtain ⟨-, h, -⟩ := did; rw [h]
      | leaves => obtain ⟨-, rfl⟩ := did; exact Set.subset_insert _ _
      | begin => obtain ⟨-, rfl⟩ := did; exact fun _ h => h
      | count => obtain ⟨-, tick, -, rfl⟩ := did; exact fun _ h => h
      | go => obtain ⟨_, _, -, -, -, h⟩ := did; rw [h]
    rcases ih (by omega) with ⟨called, h, named⟩ | h | h | ⟨called, h, named⟩
    · have named : called = what ∨ (.rename timer called, none) ∈ done ++ [(act, told)] := named.imp id still
      have same (h' : g2.book.waits timer = g1.book.waits timer) :
          ∃ called, g2.book.waits timer = some called ∧
            (called = what ∨ (.rename timer called, none) ∈ done ++ [(act, told)]) :=
        ⟨called, h'.trans h, named⟩
      obtain ⟨sound1, -⟩ := run.kept sound right (by omega)
      have old := known sound1 h
      cases act with
      | in_pulses ahead w =>
        obtain ⟨-, new, _, -, -, -, number, -, sets⟩ := did
        exact .inl (same (sets.2 timer (by rintro rfl; omega)))
      | in_seconds ahead w =>
        obtain ⟨-, new, _, -, -, -, number, -, sets⟩ := did
        exact .inl (same (sets.2 timer (by rintro rfl; omega)))
      | cancel other =>
        obtain ⟨rfl, -, -, sets⟩ := did
        by_cases x : timer = other
        · subst x; exact .inr (.inr (.inl last))
        · exact .inl (same (sets.2 timer x))
      | rename other w =>
        obtain ⟨rfl, -, -, sets⟩ := did
        by_cases x : timer = other
        · subst x; exact .inl ⟨w, by rw [sets.1, h]; rfl, .inr last⟩
        · exact .inl (same (sets.2 timer x))
      | leaves w => obtain ⟨-, rfl⟩ := did; exact .inl (same rfl)
      | begin clock => obtain ⟨-, rfl⟩ := did; exact .inl (same rfl)
      | count => obtain ⟨-, tick, -, rfl⟩ := did; exact .inl (same rfl)
      | go =>
        obtain ⟨found, there, is, ⟨found', heq, -, does⟩, rfl, -⟩ := did
        obtain rfl : found = found' := by injection heq
        rcases found with _ | ⟨first, w⟩
        · by_cases c : timer.due.has_come g1.tick g1.now
          · exact .inr (.inr (.inr ⟨called, stays ((is called).mp (does.1 timer called h c)), named⟩))
          · exact .inl (same ((does.2 timer).2 c))
        · obtain ⟨-, -, -, before, rest⟩ := does
          by_cases x : timer = first
          · subst x; exact .inr (.inl last)
          · by_cases c : timer.due.has_come g1.tick g1.now ∧ timer.is_before first
            · exact .inr (.inr (.inr ⟨called, stays ((is called).mp (before timer called h c.1 c.2)), named⟩))
            · exact .inl (same ((rest timer).2 x c))
    · exact .inr (.inl (still h))
    · exact .inr (.inr (.inl (still h)))
    · exact .inr (.inr (.inr ⟨called, stays h, named.imp id still⟩))

def Act.is_count : Act T → Bool
  | .count => true
  | _ => false

theorem Act.count_is_count : (Act.count : Act T).is_count = true := rfl

/-- Each pulse is counted once. -/
theorem Game.Then.pulses {g g' : Game T} {later : List (Act T × Option Timer)} (run : g.Then later g')
    {n : Nat} (sound : g.timers.Sound n) (right : g.Right) (few : n + later.length ≤ Usize.max) :
    g'.tick.val = g.tick.val + (later.filter fun step => step.1.is_count).length := by
  induction run with
  | nothing => simp
  | @step done g1 act told g2 run may does ih =>
    have few' : n + done.length + 1 ≤ Usize.max := by simpa [Nat.add_assoc] using few
    have ih := ih (by omega)
    have did := run.did sound right few may does
    have one : ([(act, told)].filter fun step => step.1.is_count).length = if act.is_count then 1 else 0 := by
      cases act <;> rfl
    rw [List.filter_append, List.length_append, one]
    cases act with
    | in_pulses => obtain ⟨h, -⟩ := did; rw [h]; exact ih
    | in_seconds => obtain ⟨h, -⟩ := did; rw [h]; exact ih
    | cancel => obtain ⟨-, h, -⟩ := did; rw [h]; exact ih
    | rename => obtain ⟨-, h, -⟩ := did; rw [h]; exact ih
    | leaves => obtain ⟨-, rfl⟩ := did; exact ih
    | begin => obtain ⟨-, rfl⟩ := did; exact ih
    | count =>
      obtain ⟨-, tick, h, rfl⟩ := did
      rw [Act.count_is_count, if_pos rfl]
      simp only [h, ih, Nat.add_assoc]
    | go => obtain ⟨_, _, -, -, -, h⟩ := did; rw [h]; exact ih

theorem what_is_due_goes_off_in_the_end : WhatIsDueGoesOffInTheEnd T := by
  intro before later g g' timer what few after run waits begun busy due
  have few : before.length + later.length < Usize.max := by simpa using few
  obtain ⟨sound, right⟩ := after.kept (by omega)
  obtain ⟨sound', right'⟩ := run.kept sound right (Nat.le_of_lt few)
  have waits := (waits_iff sound (by omega)).mp waits
  rcases run.gone sound right (Nat.le_of_lt few) waits with ⟨called, h, -⟩ | h
  · refine absurd ?_ (right'.over begun busy timer called h)
    have := run.pulses sound right (Nat.le_of_lt few)
    cases is : timer.due with
    | Pulse d =>
      simp only [is] at due
      replace due : 299 ≤ (later.filter fun step => step.1.is_count).length := due
      have := right.soon timer what waits d is
      simp only [Due.has_come]
      omega
    | Time d =>
      simp only [is] at due
      exact due
  · exact h

end rules.timers
