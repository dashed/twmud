import Proofs.TimersBook
import Claims.TimersInTheGame
import Mathlib.Data.Set.Card
open Aeneas Aeneas.Std Result WP

namespace rules.timers
open rules.table (answer)
open model (State)

variable {T : Type}

/-! ## What each step does with the code -/

abbrev Game.book (g : Game T) : Book T := g.timers.book

/-- What a step does, in terms of the book. -/
def Did (g : Game T) (act : Act T) (told : Option Timer) (g' : Game T) : Prop :=
  match act with
  | .in_pulses ahead what => g' = { g with timers := g'.timers } ∧ ∃ timer due, told = some timer ∧
      timer.due = .Pulse due ∧ due.val = g.tick.val + ahead.val ∧
      timer.number.val = g.book.asked ∧ g'.book.asked = g.book.asked + 1 ∧
      g.book.Sets g'.book timer (some what)
  | .in_seconds seconds what => g' = { g with timers := g'.timers } ∧ ∃ timer due, told = some timer ∧
      timer.due = .Time due ∧ due.val = g.now.val + seconds.val ∧
      timer.number.val = g.book.asked ∧ g'.book.asked = g.book.asked + 1 ∧
      g.book.Sets g'.book timer (some what)
  | .cancel timer => told = none ∧ g' = { g with timers := g'.timers } ∧
      g'.book.asked = g.book.asked ∧ g.book.Sets g'.book timer none
  | .rename timer what => told = none ∧ g' = { g with timers := g'.timers } ∧
      g'.book.asked = g.book.asked ∧ g.book.Sets g'.book timer ((g.book.waits timer).map fun _ => what)
  | .leaves what => told = none ∧ g' = { g with gone := insert what g.gone }
  | .begin clock => told = none ∧ g' = { g with now := clock, begun := true }
  | .count => told = none ∧ ∃ tick : U64, tick.val = g.tick.val + 1 ∧
      g' = { g with tick, begun := false, busy := true }
  | .go => ∃ found there, (∀ what, there what = false ↔ what ∈ g.gone) ∧
      g.book.Does (.next g.tick g.now there) (.next found) g'.book ∧ told = found.map (·.1) ∧
      g' = { g with timers := g'.timers, busy := found.isSome }

theorem does_spec {g : Game T} {n : Nat} (sound : g.timers.Sound n) (room : n < Usize.max) {act : Act T}
    (may : g.May act) : ∃ told g', g.does act = ok (told, g') ∧ g'.timers.Sound (n + 1) ∧
      Did g act told g' := by
  have later := sound.later (Nat.le_succ n)
  cases act with
  | in_pulses ahead what =>
    obtain ⟨-, -, fits⟩ := may
    obtain ⟨due, h, hdue⟩ := answer (U64.add_spec (x := g.tick) (y := ahead) fits)
    obtain ⟨⟨timer, t⟩, h', sound', does⟩ := answer (ask_spec sound room (.Pulse due) what)
    obtain ⟨timer', heq, is, number, asked, sets⟩ := does
    cases heq
    exact ⟨some timer, { g with timers := t }, by simp [Game.does, h, h'], sound', rfl, timer, due, rfl, is, hdue,
      number, asked, sets⟩
  | in_seconds seconds what =>
    obtain ⟨more, fits⟩ := may
    obtain ⟨due, h, hdue⟩ := answer (I64.add_spec (x := g.now) (y := seconds)
      (by have := g.now.hBounds; scalar_tac) fits)
    obtain ⟨⟨timer, t⟩, h', sound', does⟩ := answer (ask_spec sound room (.Time due) what)
    obtain ⟨timer', heq, is, number, asked, sets⟩ := does
    cases heq
    exact ⟨some timer, { g with timers := t }, by simp [Game.does, h, h'], sound', rfl, timer, due, rfl, is, hdue,
      number, asked, sets⟩
  | cancel timer =>
    obtain ⟨⟨what, t⟩, h, sound', -, asked, sets⟩ := answer (cancel_spec sound timer)
    exact ⟨none, { g with timers := t }, by simp [Game.does, h], sound'.later (Nat.le_succ n), rfl, rfl, asked, sets⟩
  | rename timer what =>
    obtain ⟨⟨a, t⟩, h, sound', -, asked, sets⟩ := answer (change_spec sound timer what)
    exact ⟨none, { g with timers := t }, by simp [Game.does, h], sound'.later (Nat.le_succ n), rfl, rfl, asked, sets⟩
  | leaves what => exact ⟨none, _, rfl, later, rfl, rfl⟩
  | begin clock => exact ⟨none, _, rfl, later, rfl, rfl⟩
  | count =>
    obtain ⟨-, fits⟩ := may
    obtain ⟨tick, h, htick⟩ := answer (U64.add_spec (x := g.tick) (y := 1#u64) (by scalar_tac))
    exact ⟨none, { g with tick, begun := false, busy := true }, by simp [Game.does, h], later, rfl, tick,
      by simpa using htick, rfl⟩
  | go =>
    have busy : g.busy = true := may
    classical
    obtain ⟨⟨found, t⟩, h, sound', does⟩ :=
      answer (next_spec sound g.tick g.now fun what => decide (what ∉ g.gone))
    refine ⟨found.map (·.1), { g with timers := t, busy := found.isSome }, ?_, sound'.later (Nat.le_succ n), found, _,
      by simp, does, rfl, rfl⟩
    unfold Game.does
    simp only [h, bind_ok]
    rcases found with _ | ⟨timer, what⟩ <;> simp [busy]

/-! ## The model is where the game is -/

/-- `Shows`, in terms of the book. -/
structure Beside (s : State Nat) (g : Game T) : Prop where
  tick : s.tick = g.tick.val
  now : s.now = g.now.val
  begun : s.begun = g.begun
  busy : s.busy = g.busy
  waits : ∀ n, n ∈ s.waits ↔ ∃ timer what, timer.number.val = n ∧ g.book.waits timer = some what
  due : ∀ timer what, g.book.waits timer = some what → match timer.due with
    | .Pulse due => timer.number.val ∉ s.by_clock ∧ s.due timer.number.val = due.val
    | .Time due => timer.number.val ∈ s.by_clock ∧ s.due timer.number.val = due.val
  order : ∀ timer what, g.book.waits timer = some what → s.order timer.number.val = timer.number.val + 1
  unwanted : ∀ timer what, g.book.waits timer = some what →
    (timer.number.val ∈ s.unwanted ↔ what ∈ g.gone)

theorem shows_iff {s : State Nat} {g : Game T} {n : Nat} (sound : g.timers.Sound n) (few : n ≤ Usize.max) :
    Shows s g ↔ Beside s g := by
  have w := fun timer what => waits_iff (timer := timer) (what := what) sound few
  constructor
  · rintro ⟨a, b, c, d, e, f, h, i⟩
    simp only [w] at e f h i
    exact ⟨a, b, c, d, e, f, h, i⟩
  · rintro ⟨a, b, c, d, e, f, h, i⟩
    refine ⟨a, b, c, d, ?_, ?_, ?_, ?_⟩ <;> simp only [w] <;> assumption

/-- What is so beside that: the model knows nothing of a request that nobody has made, and no two that
wait have the same number. -/
structure Old (s : State Nat) (g : Game T) : Prop where
  asked : s.asked = g.book.asked
  fresh : ∀ n, g.book.asked ≤ n → s.order n = 0 ∧ n ∉ s.by_clock ∧ n ∉ s.unwanted
  one : ∀ timer other, g.book.waits timer ≠ none → g.book.waits other ≠ none →
    timer.number.val = other.number.val → timer = other

theorem known {g : Game T} {n : Nat} (sound : g.timers.Sound n) {timer : Timer} {what : T}
    (waits : g.book.waits timer = some what) : timer.number.val < g.book.asked :=
  sound.known timer (by rw [show g.timers.wants timer = some what from waits]; simp)

/-- After a request, whatever kind it is. -/
theorem Beside.asked {s after : State Nat} {g g' : Game T} {n : Nat} {timer : Timer} {what : T}
    (beside : Beside s g) (sound : g.timers.Sound n) (number : timer.number.val = g.book.asked)
    (sets : g.book.Sets g'.book timer (some what))
    (same : g' = { g with timers := g'.timers }) (tick : after.tick = s.tick) (now : after.now = s.now)
    (begun : after.begun = s.begun) (busy : after.busy = s.busy)
    (waits : after.waits = insert timer.number.val s.waits)
    (own : match timer.due with
      | .Pulse due => timer.number.val ∉ after.by_clock ∧ after.due timer.number.val = due.val
      | .Time due => timer.number.val ∈ after.by_clock ∧ after.due timer.number.val = due.val)
    (order : after.order timer.number.val = timer.number.val + 1)
    (unwanted : timer.number.val ∈ after.unwanted ↔ what ∈ g.gone)
    (others : ∀ m, m ≠ timer.number.val → (m ∈ after.by_clock ↔ m ∈ s.by_clock) ∧ after.due m = s.due m ∧
      after.order m = s.order m ∧ (m ∈ after.unwanted ↔ m ∈ s.unwanted)) : Beside after g' := by
  have hgone : g'.gone = g.gone := by rw [same]
  -- Whoever waits now is the new one, or did so before and has another number.
  have who : ∀ {other w}, g'.book.waits other = some w →
      other = timer ∧ w = what ∨ other.number.val ≠ timer.number.val ∧ g.book.waits other = some w := by
    intro other w h
    by_cases x : other = timer
    · subst x
      rw [sets.1] at h
      exact .inl ⟨rfl, by injection h with h; exact h.symm⟩
    · rw [sets.2 other x] at h
      exact .inr ⟨by have := known sound h; omega, h⟩
  refine ⟨by rw [tick, beside.tick, same], by rw [now, beside.now, same], by rw [begun, beside.begun, same],
    by rw [busy, beside.busy, same], fun m => ?_, fun other w h => ?_, fun other w h => ?_, fun other w h => ?_⟩
  · rw [waits, Set.mem_insert_iff, beside.waits]
    constructor
    · rintro (rfl | ⟨other, w, rfl, h⟩)
      · exact ⟨timer, what, rfl, sets.1⟩
      · refine ⟨other, w, rfl, ?_⟩
        rw [sets.2 other (by rintro rfl; have := known sound h; omega)]
        exact h
    · rintro ⟨other, w, rfl, h⟩
      rcases who h with ⟨rfl, -⟩ | ⟨-, h⟩
      · exact .inl rfl
      · exact .inr ⟨other, w, rfl, h⟩
  · rcases who h with ⟨rfl, -⟩ | ⟨ne, h⟩
    · exact own
    · obtain ⟨clock, due, -, -⟩ := others _ ne
      have := beside.due other w h
      split <;> rename_i d hd <;> simp only [hd] at this <;> rw [clock, due] <;> exact this
  · rcases who h with ⟨rfl, -⟩ | ⟨ne, h⟩
    · exact order
    · rw [(others _ ne).2.2.1]; exact beside.order other w h
  · rw [hgone]
    rcases who h with ⟨rfl, rfl⟩ | ⟨ne, h⟩
    · exact unwanted
    · rw [(others _ ne).2.2.2]; exact beside.unwanted other w h

/-- After a step in which some wait no more, and nothing else happens to the timers. -/
theorem Beside.fewer {s after : State Nat} {g g' : Game T} (beside : Beside s g)
    (tick : after.tick = g'.tick.val) (now : after.now = g'.now.val) (begun : after.begun = g'.begun)
    (busy : after.busy = g'.busy) (clock : after.by_clock = s.by_clock) (due : after.due = s.due)
    (order : after.order = s.order) (unwanted : after.unwanted = s.unwanted) (gone : g'.gone = g.gone)
    (still : ∀ timer what, g'.book.waits timer = some what → g.book.waits timer = some what)
    (waits : ∀ n, n ∈ after.waits ↔ ∃ timer what, timer.number.val = n ∧ g'.book.waits timer = some what) :
    Beside after g' := by
  refine ⟨tick, now, begun, busy, waits, fun other w h => ?_, fun other w h => ?_, fun other w h => ?_⟩
  · rw [clock, due]; exact beside.due other w (still _ _ h)
  · rw [order]; exact beside.order other w (still _ _ h)
  · rw [unwanted, gone]; exact beside.unwanted other w (still _ _ h)

/-- One timer after the other loses what it is for. -/
theorem all_leave (s : State Nat) (those : List Nat) (wait : ∀ n ∈ those, n ∈ s.waits) :
    Relation.ReflTransGen (fun s after => ∃ t, State.leaves s t after) s
      { s with unwanted := s.unwanted ∪ {n | n ∈ those} } := by
  induction those with
  | nil => simp; exact .refl
  | cons n rest ih =>
    have ih := ih fun m h => wait m (List.mem_cons_of_mem _ h)
    by_cases there : n ∈ s.unwanted ∪ {m | m ∈ rest}
    · have : s.unwanted ∪ {m | m ∈ n :: rest} = s.unwanted ∪ {m | m ∈ rest} := by
        ext m
        simp only [Set.mem_union, Set.mem_setOf_eq, List.mem_cons] at there ⊢
        constructor
        · rintro (h | rfl | h)
          · exact .inl h
          · exact there
          · exact .inr h
        · rintro (h | h)
          · exact .inl h
          · exact .inr (.inr h)
      rw [this]
      exact ih
    · refine ih.tail ⟨n, wait n (List.mem_cons_self ..), there, ?_⟩
      congr 1
      ext m
      simp only [Set.mem_union, Set.mem_setOf_eq, List.mem_cons, Set.mem_insert_iff]
      tauto

/-! ## Which one is next -/

theorem Beside.is_ripe {s : State Nat} {g : Game T} (beside : Beside s g) {timer : Timer} {what : T}
    (waits : g.book.waits timer = some what) :
    s.is_ripe timer.number.val ↔ timer.due.has_come g.tick g.now := by
  have := beside.due timer what waits
  unfold State.is_ripe
  cases h : timer.due with
  | Pulse due =>
    simp only [h] at this
    simp only [Due.has_come, this.1, this.2, beside.tick, false_and, not_false_eq_true, true_and, false_or]
    omega
  | Time due =>
    simp only [h] at this
    simp only [Due.has_come, this.1, this.2, beside.now, true_and, not_true_eq_false, false_and, or_false]

theorem Beside.is_before {s : State Nat} {g : Game T} (beside : Beside s g) {timer other : Timer}
    {what what' : T} (waits : g.book.waits timer = some what) (waits' : g.book.waits other = some what') :
    s.is_before timer.number.val other.number.val ↔ timer.is_before other := by
  have h1 := beside.due timer what waits
  have h2 := beside.due other what' waits'
  have o1 := beside.order timer what waits
  have o2 := beside.order other what' waits'
  unfold State.is_before Timer.is_before
  cases d1 : timer.due <;> cases d2 : other.due <;> simp only [d1, d2] at h1 h2 ⊢ <;>
    simp only [h1.1, h1.2, h2.1, h2.2, o1, o2] <;> simp <;> omega

theorem Beside.rings {s : State Nat} {g : Game T} (beside : Beside s g) (n : Nat) :
    s.rings n ↔ ∃ timer what, timer.number.val = n ∧ g.book.waits timer = some what ∧
      timer.due.has_come g.tick g.now ∧ what ∉ g.gone := by
  unfold State.rings
  rw [beside.waits]
  constructor
  · rintro ⟨⟨timer, what, rfl, waits⟩, ripe, wanted⟩
    exact ⟨timer, what, rfl, waits, (beside.is_ripe waits).mp ripe,
      fun h => wanted ((beside.unwanted _ _ waits).mpr h)⟩
  · rintro ⟨timer, what, rfl, waits, come, here⟩
    exact ⟨⟨timer, what, rfl, waits⟩, (beside.is_ripe waits).mpr come,
      fun h => here ((beside.unwanted _ _ waits).mp h)⟩

/-! ## The model has a step for each -/

theorem Beside.step {s : State Nat} {g g' : Game T} {n : Nat} {act : Act T} {told : Option Timer}
    (beside : Beside s g) (old : Old s g) (sound : g.timers.Sound n) (few : n ≤ Usize.max)
    (may : g.May act) (did : Did g act told g') : ∃ s', act.Is g told s s' ∧ Beside s' g' := by
  have w := fun timer what => waits_iff (timer := timer) (what := what) sound few
  cases act with
  | in_pulses ahead what =>
    obtain ⟨same, timer, due, rfl, is, hdue, number, asked, sets⟩ := did
    obtain ⟨new, clock, wanted⟩ := old.fresh timer.number.val (by omega)
    obtain ⟨more, less, -⟩ := may
    have ahead0 : ahead.val ≠ 0 := by omega
    let s1 : State Nat := { s with
      waits := insert timer.number.val s.waits
      due := Function.update s.due timer.number.val (s.tick + (if ahead.val = 0 then model.HOUR - 1 else ahead.val : Nat))
      order := Function.update s.order timer.number.val (s.asked + 1)
      asked := s.asked + 1 }
    have step : s.ask_pulses timer.number.val ahead.val s1 := ⟨new, less, rfl⟩
    have own : timer.number.val ∉ s.by_clock ∧ s1.due timer.number.val = due.val := by
      refine ⟨clock, ?_⟩
      simp only [s1, Function.update_self, ahead0, if_false, beside.tick, hdue]
      push_cast
      rfl
    have order : s1.order timer.number.val = timer.number.val + 1 := by
      simp only [s1, Function.update_self, old.asked, number]
    by_cases gone : what ∈ g.gone
    · refine ⟨{ s1 with unwanted := insert timer.number.val s1.unwanted }, ⟨s1, step, .inr ⟨gone,
        Set.mem_insert _ _, wanted, rfl⟩⟩, beside.asked sound number sets same rfl rfl rfl rfl rfl
        (by simp only [is]; exact own) order (by simp [gone]) fun m ne => ?_⟩
      simp [s1, Function.update_of_ne ne, ne]
    · refine ⟨s1, ⟨s1, step, .inl ⟨gone, rfl⟩⟩, beside.asked sound number sets same rfl rfl rfl rfl rfl
        (by simp only [is]; exact own) order (by simp [s1, gone, wanted]) fun m ne => ?_⟩
      simp [s1, Function.update_of_ne ne]
  | in_seconds seconds what =>
    obtain ⟨same, timer, due, rfl, is, hdue, number, asked, sets⟩ := did
    obtain ⟨new, clock, wanted⟩ := old.fresh timer.number.val (by omega)
    obtain ⟨more, -⟩ := may
    let s1 : State Nat := { s with
      waits := insert timer.number.val s.waits
      by_clock := insert timer.number.val s.by_clock
      due := Function.update s.due timer.number.val (s.now + seconds.val)
      order := Function.update s.order timer.number.val (s.asked + 1)
      asked := s.asked + 1 }
    have step : s.ask_seconds timer.number.val seconds.val s1 := ⟨new, more, rfl⟩
    have own : timer.number.val ∈ s1.by_clock ∧ s1.due timer.number.val = due.val := by
      refine ⟨Set.mem_insert _ _, ?_⟩
      simp only [s1, Function.update_self, beside.now, hdue]
    have order : s1.order timer.number.val = timer.number.val + 1 := by
      simp only [s1, Function.update_self, old.asked, number]
    by_cases gone : what ∈ g.gone
    · refine ⟨{ s1 with unwanted := insert timer.number.val s1.unwanted }, ⟨s1, step, .inr ⟨gone,
        Set.mem_insert _ _, wanted, rfl⟩⟩, beside.asked sound number sets same rfl rfl rfl rfl rfl
        (by simp only [is]; exact own) order (by simp [gone]) fun m ne => ?_⟩
      simp [s1, Function.update_of_ne ne, ne]
    · refine ⟨s1, ⟨s1, step, .inl ⟨gone, rfl⟩⟩, beside.asked sound number sets same rfl rfl rfl rfl rfl
        (by simp only [is]; exact own) order (by simp [s1, gone, wanted]) fun m ne => ?_⟩
      simp [s1, Function.update_of_ne ne, ne]
  | cancel timer =>
    obtain ⟨rfl, same, -, sets⟩ := did
    have still : ∀ other what, g'.book.waits other = some what → g.book.waits other = some what := by
      intro other what h
      by_cases x : other = timer
      · subst x; rw [sets.1] at h; cases h
      · rwa [sets.2 other x] at h
    cases here : g.book.waits timer with
    | some what =>
      refine ⟨{ s with waits := s.waits \ {timer.number.val} }, .inl ⟨⟨what, (w _ _).mpr here⟩,
        (beside.waits _).mpr ⟨timer, what, rfl, here⟩, rfl⟩,
        beside.fewer (by rw [same]; exact beside.tick) (by rw [same]; exact beside.now)
          (by rw [same]; exact beside.begun) (by rw [same]; exact beside.busy) rfl rfl rfl rfl (by rw [same])
          still fun m => ?_⟩
      rw [Set.mem_diff, beside.waits, Set.mem_singleton_iff]
      constructor
      · rintro ⟨⟨other, w, rfl, h⟩, ne⟩
        exact ⟨other, w, rfl, by rw [sets.2 other (by rintro rfl; exact ne rfl)]; exact h⟩
      · rintro ⟨other, w, rfl, h⟩
        refine ⟨⟨other, w, rfl, still _ _ h⟩, fun x => ?_⟩
        obtain rfl := old.one other timer (by rw [still _ _ h]; simp) (by rw [here]; simp) x
        rw [sets.1] at h; cases h
    | none =>
      refine ⟨s, .inr ⟨fun what h => (by rw [(w _ _).mp h] at here; cases here), rfl⟩,
        beside.fewer (by rw [same]; exact beside.tick) (by rw [same]; exact beside.now)
          (by rw [same]; exact beside.begun) (by rw [same]; exact beside.busy) rfl rfl rfl rfl (by rw [same])
          still fun m => ?_⟩
      rw [beside.waits]
      constructor
      · rintro ⟨other, w, rfl, h⟩
        exact ⟨other, w, rfl, by rw [sets.2 other (by rintro rfl; rw [here] at h; cases h)]; exact h⟩
      · rintro ⟨other, w, rfl, h⟩
        exact ⟨other, w, rfl, still _ _ h⟩
  | rename timer what =>
    obtain ⟨rfl, same, -, sets⟩ := did
    have hgone : g'.gone = g.gone := by rw [same]
    -- Whoever waits did so before, for the same or for something with the same fate.
    have was : ∀ {other w'}, g'.book.waits other = some w' →
        ∃ v, g.book.waits other = some v ∧ (v ∈ g.gone ↔ w' ∈ g.gone) := by
      intro other w' h
      by_cases x : other = timer
      · subst x
        rw [sets.1] at h
        obtain ⟨v, hv, rfl⟩ := Option.map_eq_some_iff.mp h
        exact ⟨v, hv, may v ((w _ _).mpr hv)⟩
      · rw [sets.2 other x] at h
        exact ⟨w', h, Iff.rfl⟩
    refine ⟨s, rfl, by rw [same]; exact beside.tick, by rw [same]; exact beside.now,
      by rw [same]; exact beside.begun, by rw [same]; exact beside.busy, fun m => ?_, fun other w' h => ?_,
      fun other w' h => ?_, fun other w' h => ?_⟩
    · rw [beside.waits]
      constructor
      · rintro ⟨other, w', rfl, h⟩
        by_cases x : other = timer
        · subst x; exact ⟨other, what, rfl, by rw [sets.1, h]; rfl⟩
        · exact ⟨other, w', rfl, by rw [sets.2 other x]; exact h⟩
      · rintro ⟨other, w', rfl, h⟩
        obtain ⟨v, hv, -⟩ := was h
        exact ⟨other, v, rfl, hv⟩
    · obtain ⟨v, hv, -⟩ := was h; exact beside.due other v hv
    · obtain ⟨v, hv, -⟩ := was h; exact beside.order other v hv
    · obtain ⟨v, hv, fate⟩ := was h
      rw [hgone, ← fate]; exact beside.unwanted other v hv
  | leaves what =>
    obtain ⟨rfl, rfl⟩ := did
    classical
    let those := (g.timers.all.filter fun one => one.2 = what).map fun one => one.1.number.val
    have mem : ∀ m, m ∈ those ↔ ∃ timer, timer.number.val = m ∧ g.book.waits timer = some what := by
      intro m
      simp only [those, List.mem_map, List.mem_filter, decide_eq_true_eq]
      constructor
      · rintro ⟨⟨timer, w⟩, ⟨h, rfl⟩, rfl⟩
        exact ⟨timer, rfl, (all_that_wait sound _ _).mp h⟩
      · rintro ⟨timer, rfl, h⟩
        exact ⟨(timer, what), ⟨(all_that_wait sound _ _).mpr h, rfl⟩, rfl⟩
    refine ⟨{ s with unwanted := s.unwanted ∪ {n | n ∈ those} }, all_leave s those fun m h => ?_,
      beside.tick, beside.now, beside.begun, beside.busy, beside.waits, beside.due, beside.order,
      fun timer w h => ?_⟩
    · obtain ⟨timer, rfl, w⟩ := (mem m).mp h
      exact (beside.waits _).mpr ⟨timer, what, rfl, w⟩
    · simp only [Set.mem_union, Set.mem_setOf_eq, mem, Set.mem_insert_iff, beside.unwanted timer w h]
      constructor
      · rintro (x | ⟨other, x, h'⟩)
        · exact .inr x
        · obtain rfl := old.one other timer (by rw [h']; simp) (by rw [h]; simp) x
          rw [h] at h'; injection h' with h'; exact .inl h'
      · rintro (rfl | x)
        · exact .inr ⟨timer, rfl, h⟩
        · exact .inl x
  | begin clock =>
    obtain ⟨rfl, rfl⟩ := did
    exact ⟨{ s with now := clock.val, begun := true, told := none },
      ⟨beside.begun.trans may.1, beside.busy.trans may.2, rfl⟩, beside.tick, rfl, rfl, beside.busy, beside.waits,
      beside.due, beside.order, beside.unwanted⟩
  | count =>
    obtain ⟨rfl, tick, htick, rfl⟩ := did
    exact ⟨{ s with tick := s.tick + 1, begun := false, busy := true, told := none },
      ⟨beside.begun.trans may.1, rfl⟩, by simp only [beside.tick, htick], beside.now, rfl, rfl, beside.waits,
      beside.due, beside.order, beside.unwanted⟩
  | go =>
    obtain ⟨found, there, is, does, rfl, same⟩ := did
    obtain ⟨found', h, -, does⟩ := does
    obtain rfl : found = found' := by injection h
    have busy : s.busy = true := beside.busy.trans may
    rcases found with _ | ⟨timer, what⟩
    · obtain ⟨none_, rest⟩ := does
      have still : ∀ other w, g'.book.waits other = some w →
          g.book.waits other = some w ∧ ¬ other.due.has_come g.tick g.now := by
        intro other w h
        by_cases c : other.due.has_come g.tick g.now
        · rw [(rest other).1 c] at h; cases h
        · rw [(rest other).2 c] at h; exact ⟨h, c⟩
      refine ⟨{ s with busy := false, told := none, waits := {t | t ∈ s.waits ∧ ¬ s.is_forgotten t} },
        ⟨⟨busy, .inl ⟨fun t rings => ?_, rfl⟩⟩, rfl⟩,
        beside.fewer (by rw [same]; exact beside.tick) (by rw [same]; exact beside.now)
          (by rw [same]; exact beside.begun) (by rw [same]; rfl) rfl rfl rfl rfl (by rw [same])
          (fun other w h => (still other w h).1) fun m => ?_⟩
      · obtain ⟨other, w, rfl, h, come, here⟩ := (beside.rings t).mp rings
        exact here ((is w).mp (none_ other w h come))
      · rw [Set.mem_setOf_eq, beside.waits]
        constructor
        · rintro ⟨⟨other, w, rfl, h⟩, kept⟩
          refine ⟨other, w, rfl, ?_⟩
          rw [(rest other).2 fun c => kept ⟨(beside.unwanted _ _ h).mpr ((is w).mp (none_ other w h c)),
            (beside.is_ripe h).mpr c⟩]
          exact h
        · rintro ⟨other, w, rfl, h⟩
          obtain ⟨h, c⟩ := still other w h
          exact ⟨⟨other, w, rfl, h⟩, fun f => c ((beside.is_ripe h).mp f.2)⟩
    · obtain ⟨waits, come, here, before, rest⟩ := does
      have here : what ∉ g.gone := fun x => by rw [(is what).mpr x] at here; cases here
      have still : ∀ other w, g'.book.waits other = some w → g.book.waits other = some w ∧ other ≠ timer ∧
          ¬ (other.due.has_come g.tick g.now ∧ other.is_before timer) := by
        intro other w h
        by_cases c : other = timer ∨ other.due.has_come g.tick g.now ∧ other.is_before timer
        · rw [(rest other).1 c] at h; cases h
        · have ne := fun x => c (.inl x)
          have nb := fun x => c (.inr x)
          rw [(rest other).2 ne nb] at h
          exact ⟨h, ne, nb⟩
      refine ⟨{ s with waits := {u | u ∈ s.waits ∧ u ≠ timer.number.val ∧
          ¬ (s.is_forgotten u ∧ s.is_before u timer.number.val)}, told := some timer.number.val },
        ⟨⟨busy, .inr ⟨timer.number.val, ⟨(beside.rings _).mpr ⟨timer, what, rfl, waits, come, here⟩,
          fun u ne rings => ?_⟩, rfl⟩⟩, rfl⟩,
        beside.fewer (by rw [same]; exact beside.tick) (by rw [same]; exact beside.now)
          (by rw [same]; exact beside.begun) (by rw [same]; exact busy) rfl rfl rfl rfl (by rw [same])
          (fun other w h => (still other w h).1) fun m => ?_⟩
      · obtain ⟨other, w, rfl, h, c, wanted⟩ := (beside.rings u).mp rings
        rw [beside.is_before waits h]
        rcases Timer.first_or_other (one := timer) (other := other) (by rintro rfl; exact ne rfl) with x | x
        · exact x
        · exact absurd ((is w).mp (before other w h c x)) wanted
      · rw [Set.mem_setOf_eq, beside.waits]
        constructor
        · rintro ⟨⟨other, w, rfl, h⟩, ne, kept⟩
          refine ⟨other, w, rfl, ?_⟩
          rw [(rest other).2 (by rintro rfl; exact ne rfl) fun c => kept
            ⟨⟨(beside.unwanted _ _ h).mpr ((is w).mp (before other w h c.1 c.2)), (beside.is_ripe h).mpr c.1⟩,
              (beside.is_before h waits).mpr c.2⟩]
          exact h
        · rintro ⟨other, w, rfl, h⟩
          obtain ⟨h, ne, nb⟩ := still other w h
          refine ⟨⟨other, w, rfl, h⟩, fun x => ne (old.one other timer (by rw [h]; simp) (by rw [waits]; simp) x),
            fun f => nb ⟨(beside.is_ripe h).mp f.1.2, (beside.is_before h waits).mp f.2⟩⟩

/-! ## Whoever waits after a step -/

/-- They waited before, for the same or for what has another name now. Or it is the one that was asked for,
and it is not due yet. -/
theorem Did.before {g g' : Game T} {act : Act T} {told : Option Timer} (may : g.May act)
    (did : Did g act told g') {timer : Timer} {what : T} (waits : g'.book.waits timer = some what) :
    (∃ was, g.book.waits timer = some was ∧ (was = what ∨ (act, told) = (.rename timer what, none))) ∨
    (told = some timer ∧ timer.number.val = g.book.asked ∧ g'.tick = g.tick ∧ g'.now = g.now ∧
      ¬ timer.due.has_come g.tick g.now ∧
      ∀ due, timer.due = .Pulse due → due.val < g.tick.val + 300) := by
  cases act with
  | in_pulses ahead w =>
    obtain ⟨same, new, due, rfl, is, hdue, number, -, sets⟩ := did
    by_cases x : timer = new
    · subst x
      obtain ⟨more, less, -⟩ := may
      refine .inr ⟨rfl, number, by rw [same], by rw [same], ?_, fun d hd => ?_⟩
      · rw [is]; simp only [Due.has_come]; omega
      · rw [is] at hd; cases hd; omega
    · exact .inl ⟨what, by rw [← sets.2 timer x]; exact waits, .inl rfl⟩
  | in_seconds seconds w =>
    obtain ⟨same, new, due, rfl, is, hdue, number, -, sets⟩ := did
    by_cases x : timer = new
    · subst x
      obtain ⟨more, -⟩ := may
      refine .inr ⟨rfl, number, by rw [same], by rw [same], ?_, fun d hd => ?_⟩
      · rw [is]; simp only [Due.has_come]; omega
      · rw [is] at hd; cases hd
    · exact .inl ⟨what, by rw [← sets.2 timer x]; exact waits, .inl rfl⟩
  | cancel other =>
    obtain ⟨-, -, -, sets⟩ := did
    by_cases x : timer = other
    · subst x; rw [sets.1] at waits; cases waits
    · exact .inl ⟨what, by rw [← sets.2 timer x]; exact waits, .inl rfl⟩
  | rename other w =>
    obtain ⟨rfl, -, -, sets⟩ := did
    by_cases x : timer = other
    · subst x
      rw [sets.1] at waits
      obtain ⟨was, h, rfl⟩ := Option.map_eq_some_iff.mp waits
      exact .inl ⟨was, h, .inr rfl⟩
    · exact .inl ⟨what, by rw [← sets.2 timer x]; exact waits, .inl rfl⟩
  | leaves w => obtain ⟨-, rfl⟩ := did; exact .inl ⟨what, waits, .inl rfl⟩
  | begin clock => obtain ⟨-, rfl⟩ := did; exact .inl ⟨what, waits, .inl rfl⟩
  | count => obtain ⟨-, tick, -, rfl⟩ := did; exact .inl ⟨what, waits, .inl rfl⟩
  | go =>
    obtain ⟨found, there, -, ⟨found', h, -, does⟩, -, -⟩ := did
    obtain rfl : found = found' := by injection h
    refine .inl ⟨what, ?_, .inl rfl⟩
    rcases found with _ | ⟨first, w⟩
    · by_cases c : timer.due.has_come g.tick g.now
      · rw [(does.2 timer).1 c] at waits; cases waits
      · rw [← (does.2 timer).2 c]; exact waits
    · have rest := does.2.2.2.2 timer
      by_cases c : timer = first ∨ timer.due.has_come g.tick g.now ∧ timer.is_before first
      · rw [rest.1 c] at waits; cases waits
      · rw [← rest.2 (fun x => c (.inl x)) (fun x => c (.inr x))]; exact waits

/-! ## The claim -/

theorem Old.step {s s' : State Nat} {g g' : Game T} {n : Nat} {act : Act T} {told : Option Timer}
    (old : Old s g) (beside : Beside s g) (sound : g.timers.Sound n) (may : g.May act)
    (did : Did g act told g') (is : act.Is g told s s') : Old s' g' := by
  have one : ∀ timer other, g'.book.waits timer ≠ none → g'.book.waits other ≠ none →
      timer.number.val = other.number.val → timer = other := by
    intro timer other h h' same
    obtain ⟨w, hw⟩ := Option.ne_none_iff_exists'.mp h
    obtain ⟨w', hw'⟩ := Option.ne_none_iff_exists'.mp h'
    rcases did.before may hw with ⟨v, hv, -⟩ | ⟨new, number, -⟩ <;>
      rcases did.before may hw' with ⟨v', hv', -⟩ | ⟨new', number', -⟩
    · exact old.one timer other (by rw [hv]; simp) (by rw [hv']; simp) same
    · have := known sound hv; omega
    · have := known sound hv'; omega
    · rw [new] at new'; injection new'
  cases act with
  | in_pulses ahead what =>
    obtain ⟨-, timer, due, rfl, -, -, number, asked, -⟩ := did
    obtain ⟨s1, ⟨-, -, rfl⟩, rest⟩ := is
    have fresh : ∀ m, g'.book.asked ≤ m → m ≠ timer.number.val ∧ s.order m = 0 ∧ m ∉ s.by_clock ∧
        m ∉ s.unwanted := fun m h => ⟨by omega, old.fresh m (by omega)⟩
    rcases rest with ⟨-, rfl⟩ | ⟨-, -, -, rfl⟩
    · refine ⟨by simp only [old.asked, asked], fun m h => ?_, one⟩
      obtain ⟨ne, o, c, u⟩ := fresh m h
      exact ⟨by simp only [Function.update_of_ne ne, o], c, u⟩
    · refine ⟨by simp only [old.asked, asked], fun m h => ?_, one⟩
      obtain ⟨ne, o, c, u⟩ := fresh m h
      exact ⟨by simp only [Function.update_of_ne ne, o], c, by simp [ne, u]⟩
  | in_seconds seconds what =>
    obtain ⟨-, timer, due, rfl, -, -, number, asked, -⟩ := did
    obtain ⟨s1, ⟨-, -, rfl⟩, rest⟩ := is
    have fresh : ∀ m, g'.book.asked ≤ m → m ≠ timer.number.val ∧ s.order m = 0 ∧ m ∉ s.by_clock ∧
        m ∉ s.unwanted := fun m h => ⟨by omega, old.fresh m (by omega)⟩
    rcases rest with ⟨-, rfl⟩ | ⟨-, -, -, rfl⟩
    · refine ⟨by simp only [old.asked, asked], fun m h => ?_, one⟩
      obtain ⟨ne, o, c, u⟩ := fresh m h
      exact ⟨by simp only [Function.update_of_ne ne, o], by simp [ne, c], u⟩
    · refine ⟨by simp only [old.asked, asked], fun m h => ?_, one⟩
      obtain ⟨ne, o, c, u⟩ := fresh m h
      exact ⟨by simp only [Function.update_of_ne ne, o], by simp [ne, c], by simp [ne, u]⟩
  | cancel timer =>
    obtain ⟨rfl, -, asked, -⟩ := did
    rcases is with ⟨-, -, rfl⟩ | ⟨-, rfl⟩ <;>
      exact ⟨old.asked.trans asked.symm, fun m h => old.fresh m (by omega), one⟩
  | rename timer what =>
    obtain ⟨rfl, -, asked, -⟩ := did
    obtain rfl : s' = s := is
    exact ⟨old.asked.trans asked.symm, fun m h => old.fresh m (by omega), one⟩
  | leaves what =>
    obtain ⟨rfl, rfl⟩ := did
    have still : s'.asked = s.asked ∧ s'.order = s.order ∧ s'.by_clock = s.by_clock ∧ s'.waits = s.waits ∧
        ∀ m, m ∈ s'.unwanted → m ∈ s.unwanted ∨ m ∈ s.waits := by
      replace is : Relation.ReflTransGen (fun s after => ∃ t, State.leaves s t after) s s' := is
      induction is with
      | refl => exact ⟨rfl, rfl, rfl, rfl, fun _ h => .inl h⟩
      | tail _ h ih =>
        obtain ⟨t, waits, -, rfl⟩ := h
        obtain ⟨a, b, c, d, e⟩ := ih
        refine ⟨a, b, c, d, fun m h => ?_⟩
        rcases Set.mem_insert_iff.mp h with rfl | h
        · exact .inr (d ▸ waits)
        · exact e m h
    obtain ⟨a, b, c, -, e⟩ := still
    refine ⟨a.trans old.asked, fun m h => ?_, one⟩
    obtain ⟨o, k, u⟩ := old.fresh m h
    refine ⟨by rw [b]; exact o, by rw [c]; exact k, fun x => ?_⟩
    rcases e m x with x | x
    · exact u x
    · obtain ⟨timer, w, rfl, hw⟩ := (beside.waits m).mp x
      have := known sound hw
      have h : g.book.asked ≤ timer.number.val := h
      omega
  | begin clock =>
    obtain ⟨rfl, rfl⟩ := did
    obtain ⟨-, -, rfl⟩ := is
    exact ⟨old.asked, old.fresh, one⟩
  | count =>
    obtain ⟨rfl, tick, -, rfl⟩ := did
    obtain ⟨-, rfl⟩ := is
    exact ⟨old.asked, old.fresh, one⟩
  | go =>
    obtain ⟨found, there, -, ⟨_, -, asked, -⟩, -, -⟩ := did
    obtain ⟨⟨-, ⟨-, rfl⟩ | ⟨_, -, rfl⟩⟩, -⟩ := is <;>
      exact ⟨old.asked.trans asked.symm, fun m h => old.fresh m (by omega), one⟩

theorem Alongside.kept {done : List (Act T × Option Timer)} {g : Game T} {s : State Nat}
    (along : Alongside done g s) (few : done.length ≤ Usize.max) :
    g.timers.Sound done.length ∧ Beside s g ∧ Old s g := by
  induction along with
  | @start timers now new =>
    obtain ⟨t, h, sound, empty⟩ := answer (new_is_sound T)
    rw [new] at h
    have h := Result.ok_injective h
    subst h
    have nothing : ∀ timer, (Game.start timers now).book.waits timer = none := fun timer => by
      show timers.book.waits timer = none
      rw [empty]; rfl
    refine ⟨sound, ⟨rfl, rfl, rfl, rfl, fun n => ?_, fun timer w h => ?_, fun timer w h => ?_,
      fun timer w h => ?_⟩, ⟨?_, fun _ _ => ⟨rfl, id, id⟩, fun timer _ h => absurd (nothing timer) h⟩⟩
    · constructor
      · intro h; exact absurd h id
      · rintro ⟨timer, w, -, h⟩; rw [nothing timer] at h; cases h
    · rw [nothing timer] at h; cases h
    · rw [nothing timer] at h; cases h
    · rw [nothing timer] at h; cases h
    · show 0 = timers.book.asked
      rw [empty]; rfl
  | @step done g s act told g' s' _ may does is shows ih =>
    have few : done.length + 1 ≤ Usize.max := by simpa using few
    obtain ⟨sound, beside, old⟩ := ih (by omega)
    obtain ⟨told', g'', h, sound', did⟩ := does_spec sound (by omega) may
    rw [does] at h
    cases Result.ok_injective h
    have sound' : g'.timers.Sound (done ++ [(act, told)]).length := by simpa using sound'
    exact ⟨sound', (shows_iff sound' (by simpa using few)).mp shows, old.step beside sound may did is⟩

theorem each_step_is_one_of_the_model : EachStepIsOneOfTheModel T := by
  intro done g s few along
  obtain ⟨sound, beside, old⟩ := along.kept (Nat.le_of_lt few)
  refine ⟨(shows_iff sound (Nat.le_of_lt few)).mpr beside, fun act may => ?_⟩
  obtain ⟨told, g', does, sound', did⟩ := does_spec sound few may
  obtain ⟨s', is, beside'⟩ := beside.step old sound (Nat.le_of_lt few) may did
  exact ⟨told, g', s', does, is, (shows_iff sound' few).mpr beside'⟩

end rules.timers
