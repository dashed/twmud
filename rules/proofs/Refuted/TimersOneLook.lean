import Proofs.TimersAll
open Aeneas Aeneas.Std Result WP

/-! The code that looks at one timer only when the game wants the next one: if what that was for is gone,
nothing goes off, and whatever else is due is late. In the game it is forgotten until something else asks,
which the model does not allow either. -/

namespace rules.timers
open rules.table (answer)

theorem one_look_only_is_noticed : ¬ NoneIsLate Nat := by
  intro claim
  obtain ⟨t, new_, sound, empty⟩ := answer (new_is_sound Nat)
  obtain ⟨⟨one, t1⟩, asks1, sound1, x, h, due1, number1, asked1, sets1⟩ :=
    answer (ask_spec sound (by scalar_tac) (.Pulse 0#u64) 7)
  cases h
  obtain ⟨⟨other, t2⟩, asks2, sound2, x, h, due2, number2, -, sets2⟩ :=
    answer (ask_spec sound1 (by scalar_tac) (.Pulse 0#u64) 8)
  cases h
  have ne : one ≠ other := by rintro rfl; omega
  have come : ∀ timer : Timer, timer.due = .Pulse 0#u64 → timer.due.has_come 0#u64 0#i64 := by
    intro timer h; simp [h, Due.has_come]
  obtain ⟨⟨found, t3⟩, first, -, -, h⟩ := answer (t2.first_spec sound2 0#u64 0#i64)
  -- What was asked for last is looked at first.
  have : found = some (other, 8) := by
    rcases found with _ | ⟨timer, what⟩
    · exact absurd (come other due2) (h.2 other (by rw [sets2.1]; simp))
    · obtain ⟨waits, -, -, -, before⟩ := h
      by_cases is : timer = other
      · subst is; rw [sets2.1] at waits; cases waits; rfl
      · have := before other (by rw [sets2.1]; simp) (come other due2) (Ne.symm is)
        by_cases is' : timer = one
        · subst is'
          simp [Timer.is_before, due1, due2] at this
          omega
        · rw [sets2.2 timer is, sets1.2 timer is', empty] at waits
          cases waits
  subst this
  have next_ : t2.next asks 0#u64 0#i64 (fun what => what == 7) = ok (none, t3) := by
    simp [Timers.next, first]
  have := claim [.ask (.Pulse 0#u64) 7, .ask (.Pulse 0#u64) 8] [.asked one, .asked other] t3 0#u64 0#i64
    (fun what => what == 7) one (by simp; scalar_tac)
    (by simp [After, new_, Timers.run, Timers.step, asks1, asks2, next_]) (by simp) (come one due1)
  rcases this with ⟨_, h⟩ | h | ⟨before, p, n, asked, _, later, what, whole, is_for, -, no⟩
  · simp at h
  · simp at h
  · rcases before with _ | ⟨x, _ | ⟨y, _ | ⟨z, rest⟩⟩⟩
    · simp at whole
    · simp at whole
    · simp only [List.zip_cons_cons, List.zip_nil_right, List.cons_append, List.nil_append, List.cons.injEq,
        Prod.mk.injEq, Step.next.injEq] at whole
      obtain ⟨rfl, rfl, ⟨⟨-, -, rfl⟩, -⟩, -⟩ := whole
      -- It was for 7 all the time, and 7 is there.
      obtain ⟨before, step, told, _, whole, named, -⟩ := is_for
      rcases before with _ | ⟨x, _ | ⟨y, rest⟩⟩
      · simp only [List.nil_append, List.cons.injEq, Prod.mk.injEq] at whole
        obtain ⟨⟨rfl, rfl⟩, -⟩ := whole
        rcases named with ⟨h, -⟩ | h
        · injection h with _ h
          subst h
          simp at no
        · cases h
      · simp only [List.cons_append, List.nil_append, List.cons.injEq, Prod.mk.injEq] at whole
        obtain ⟨-, ⟨rfl, rfl⟩, -⟩ := whole
        rcases named with ⟨-, h⟩ | h
        · injection h with h
          exact ne h.symm
        · cases h
      · simp at whole
    · simp at whole

/-! ## In the game -/

/-- What the game may do, and what comes of it. -/
private def Does (g : Game Nat) (act : Act Nat) (answer : Option Timer) (g' : Game Nat) : Prop :=
  g.May act ∧ g.does act = ok (answer, g')

/-- Two ask for a timer in a second, the second of them leaves, and a second later nothing goes off. -/
private theorem so_it_goes : ∃ timers one other due g1 g2 g3 g4 g5 g6, Timers.new Nat = ok timers ∧
    Does (.start timers 0#i64) (.in_seconds 1#i64 7) (some one) g1 ∧
    Does g1 (.in_seconds 1#i64 8) (some other) g2 ∧ Does g2 (.leaves 8) none g3 ∧
    Does g3 (.begin due) none g4 ∧ Does g4 .count none g5 ∧ Does g5 .go none g6 ∧
    one.due = .Time due ∧ g2.timers.Waits one 7 ∧ g5.timers = g2.timers ∧ g5.now = due ∧ g5.gone = {8} ∧
    g6.now = due ∧ g6.gone = {8} ∧ g6.begun = false ∧ g6.busy = false := by
  obtain ⟨due, hdue, -⟩ := answer (I64.add_spec (x := 0#i64) (y := 1#i64) (by scalar_tac) (by scalar_tac))
  obtain ⟨tick, htick, -⟩ := answer (U64.add_spec (x := 0#u64) (y := 1#u64) (by scalar_tac))
  obtain ⟨t, new_, sound, empty⟩ := answer (new_is_sound Nat)
  obtain ⟨⟨one, t1⟩, asks1, sound1, x, h, due1, number1, asked1, sets1⟩ :=
    answer (ask_spec sound (by scalar_tac) (.Time due) 7)
  cases h
  obtain ⟨⟨other, t2⟩, asks2, sound2, x, h, due2, number2, -, sets2⟩ :=
    answer (ask_spec sound1 (by scalar_tac) (.Time due) 8)
  cases h
  have ne : one ≠ other := by rintro rfl; omega
  have waits1 : t2.book.waits one = some 7 := by rw [sets2.2 one ne]; exact sets1.1
  obtain ⟨⟨found, t3⟩, first, -, -, h⟩ := answer (t2.first_spec sound2 tick due)
  -- What was asked for last is looked at first.
  have : found = some (other, 8) := by
    rcases found with _ | ⟨timer, what⟩
    · exact absurd (by simp [due2, Due.has_come]) (h.2 other (by rw [sets2.1]; simp))
    · obtain ⟨waits, -, -, -, before⟩ := h
      by_cases is : timer = other
      · subst is; rw [sets2.1] at waits; cases waits; rfl
      · have := before other (by rw [sets2.1]; simp) (by simp [due2, Due.has_come]) (Ne.symm is)
        by_cases is' : timer = one
        · subst is'
          simp [Timer.is_before, due1, due2] at this
          omega
        · rw [sets2.2 timer is, sets1.2 timer is', empty] at waits
          cases waits
  subst this
  refine ⟨t, one, other, due, { Game.start t 0#i64 with timers := t1 }, { Game.start t 0#i64 with timers := t2 },
    { Game.start t 0#i64 with timers := t2, gone := {8} },
    { Game.start t 0#i64 with timers := t2, gone := {8}, now := due, begun := true },
    { timers := t2, gone := {8}, now := due, begun := false, busy := true, tick },
    { timers := t3, gone := {8}, now := due, begun := false, busy := false, tick },
    new_, ⟨?_, ?_⟩, ⟨?_, ?_⟩, ⟨trivial, ?_⟩, ⟨⟨rfl, rfl⟩, rfl⟩, ⟨⟨rfl, ?_⟩, ?_⟩, ⟨rfl, ?_⟩, due1,
    (waits_iff sound2 (by scalar_tac)).mpr waits1, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩
  · simp only [Game.May, Game.start]; scalar_tac
  · simp [Game.does, Game.start, hdue, asks1]
  · simp only [Game.May, Game.start]; scalar_tac
  · simp [Game.does, Game.start, hdue, asks2]
  · simp [Game.does, Game.start]
  · simp only [Game.start]; scalar_tac
  · simp [Game.does, Game.start, htick]
  · simp [Game.does, Timers.next, first]

theorem one_look_only_is_not_in_the_model : ¬ EachStepIsOneOfTheModel Nat := by
  intro claim
  obtain ⟨t, one, other, due, g1, g2, g3, g4, g5, g6, new_, d1, d2, d3, d4, d5, d6, hdue, waits, same, now,
    gone, -⟩ := so_it_goes
  have walk : ∀ {done g s act answer g'}, done.length < 6 → Alongside done g s → Does g act answer g' →
      ∃ s', Alongside (done ++ [(act, answer)]) g' s' ∧ act.Is g answer s s' := by
    intro done g s act answer g' few beside does
    obtain ⟨x, y, s', h, is, shows_⟩ := (claim done g s (by scalar_tac) beside).2 act does.1
    rw [does.2] at h
    cases Result.ok_injective h
    exact ⟨s', .step beside does.1 does.2 is shows_, is⟩
  obtain ⟨s1, a1, -⟩ := walk (by simp) (.start 0#i64 new_) d1
  obtain ⟨s2, a2, -⟩ := walk (by simp) a1 d2
  obtain ⟨s3, a3, -⟩ := walk (by simp) a2 d3
  obtain ⟨s4, a4, -⟩ := walk (by simp) a3 d4
  obtain ⟨s5, a5, -⟩ := walk (by simp) a4 d5
  obtain ⟨s6, a6, ⟨-, step⟩, told⟩ := walk (by simp) a5 d6
  have shows_ := (claim _ g5 s5 (by simp; scalar_tac) a5).1
  rw [← same] at waits
  -- The model has a timer that goes off, and the code has none.
  have clock := shows_.due one 7 waits
  simp only [hdue] at clock
  have rings : s5.rings one.number.val := by
    refine ⟨(shows_.waits _).mpr ⟨one, 7, rfl, waits⟩, .inl ⟨clock.1, ?_⟩, fun h => ?_⟩
    · rw [clock.2, shows_.now, now]
    · have := (shows_.unwanted one 7 waits).mp h
      simp [gone] at this
  rcases step with ⟨none_, -⟩ | ⟨timer, -, rfl⟩
  · exact none_ _ rings
  · simp at told

theorem one_look_only_forgets : ¬ WhatIsDueGoesOffInTheEnd Nat := by
  intro claim
  obtain ⟨t, one, other, due, g1, g2, g3, g4, g5, g6, new_, d1, d2, d3, d4, d5, d6, hdue, waits, -, -, -, now,
    gone, begun, busy⟩ := so_it_goes
  have before : Game.After [(.in_seconds 1#i64 7, some one), (.in_seconds 1#i64 8, some other)] g2 :=
    ⟨t, 0#i64, new_, .step (.step .nothing d1.1 d1.2) d2.1 d2.2⟩
  have later : g2.Then [(.leaves 8, none), (.begin due, none), (.count, none), (.go, none)] g6 :=
    .step (.step (.step (.step .nothing d3.1 d3.2) d4.1 d4.2) d5.1 d5.2) d6.1 d6.2
  have := claim _ _ g2 g6 one 7 (by simp; scalar_tac) before later waits begun busy (by simp [hdue, now])
  simp [gone] at this

end rules.timers
