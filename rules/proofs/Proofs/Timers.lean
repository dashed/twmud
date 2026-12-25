import Proofs.TimersSteps
open Aeneas Aeneas.Std Result WP

namespace rules.timers
open rules.table (Table answer one_more fewer)

variable {T : Type}

/-! ## What goes off -/

theorem Timer.not_both {one other : Timer} (h : one.is_before other) : ¬ other.is_before one := by
  obtain ⟨d, n⟩ := one
  obtain ⟨d', n'⟩ := other
  cases d <;> cases d' <;> simp only [Timer.is_before] at h ⊢ <;> first | omega | exact id

/-- What was first is forgotten, as it was for the gone. What comes next is what would have come. -/
theorem Book.Does.after_the_gone {book between after : Book T} {pulse : U64} {now : I64} {there : T → Bool}
    {timer : Timer} {what : T} {found : Option (Timer × T)} (waits : book.waits timer = some what)
    (come : timer.due.has_come pulse now) (gone : there what = false)
    (sets : book.Sets between timer none) (asked : between.asked = book.asked)
    (first : ∀ other, book.waits other ≠ none → other.due.has_come pulse now → other ≠ timer →
      timer.is_before other)
    (does : between.Does (.next pulse now there) (.next found) after) :
    book.Does (.next pulse now there) (.next found) after := by
  obtain ⟨found', h, asked', does⟩ := does
  obtain rfl : found = found' := by injection h
  refine ⟨found, rfl, asked'.trans asked, ?_⟩
  -- Whoever else waits did so before.
  have still : ∀ {other w}, book.waits other = some w → other ≠ timer → between.waits other = some w :=
    fun h ne => (sets.2 _ ne).trans h
  rcases found with _ | ⟨last, w⟩
  · obtain ⟨none_, rest⟩ := does
    refine ⟨fun other g h1 h2 => ?_, fun other => ⟨(rest other).1, fun late => ?_⟩⟩
    · by_cases x : other = timer
      · subst x
        obtain rfl : what = g := by rw [waits] at h1; injection h1
        exact gone
      · exact none_ other g (still h1 x) h2
    · rw [(rest other).2 late, sets.2 other (by rintro rfl; exact late come)]
  · obtain ⟨h1, h2, h3, h4, h5⟩ := does
    have ne : last ≠ timer := by
      rintro rfl
      rw [sets.1] at h1; cases h1
    have before : book.waits last = some w := by rw [← sets.2 last ne]; exact h1
    refine ⟨before, h2, h3, fun other g w1 w2 w3 => ?_, fun other => ⟨(h5 other).1, fun x y => ?_⟩⟩
    · by_cases x : other = timer
      · subst x
        obtain rfl : what = g := by rw [waits] at w1; injection w1
        exact gone
      · exact h4 other g (still w1 x) w2 w3
    · rw [(h5 other).2 x y, sets.2 other]
      rintro rfl
      exact y ⟨come, first last (by rw [before]; simp) h2 ne⟩

/-- What goes off, or that nothing does, with those that are forgotten on the way. -/
theorem next_spec {t : Timers T} {steps : Nat} (sound : t.Sound steps) (pulse : U64) (now : I64)
    (there : T → Bool) : t.next asks pulse now there ⦃ found t' => t'.Sound steps ∧
      t.book.Does (.next pulse now there) (.next found) t'.book ⦄ := by
  unfold Timers.next Timers.next_loop
  apply loop.spec_decr_nat
    (measure := fun u : Timers T => u.pulses.entries.length + u.times.entries.length)
    (inv := fun u : Timers T => u.Sound steps ∧ ∀ found (t' : Timers T),
      u.book.Does (.next pulse now there) (.next found) t'.book →
      t.book.Does (.next pulse now there) (.next found) t'.book)
  · rintro u ⟨sound, goes_on⟩
    unfold Timers.next_loop.body
    apply spec_bind (u.first_spec sound pulse now)
    rintro ⟨found, u'⟩ ⟨sound', asked, h⟩
    have same : u'.book.asked = u.book.asked := by simp [Timers.book, asked]
    rcases found with _ | ⟨timer, what⟩
    · obtain ⟨hbook, none_⟩ := h
      simp only [uncurry_apply_pair, spec_ok]
      refine ⟨sound', goes_on none u' ⟨none, rfl, same, fun other gone waits come => ?_, fun other => ⟨?_, ?_⟩⟩⟩
      · exact absurd come (none_ other (by rw [waits]; simp))
      · intro come
        rw [hbook]
        exact Classical.byContradiction fun x => none_ other x come
      · intro _; rw [hbook]
    · obtain ⟨waits, come, sets, less, first⟩ := h
      simp only [uncurry_apply_pair, bind_ok]
      by_cases here : there what
      · simp only [here, ite_true, spec_ok]
        -- Nothing that is due is before it.
        have none_ : ∀ other, u.book.waits other ≠ none → other.due.has_come pulse now →
            ¬ other.is_before timer := by
          intro other w c before
          by_cases x : other = timer
          · subst x; exact Timer.not_both before before
          · exact Timer.not_both before (first other w c x)
        refine ⟨sound', goes_on (some (timer, what)) u' ⟨_, rfl, same, waits, come, here,
          fun other gone w c before => absurd before (none_ other (by rw [w]; simp) c),
          fun other => ⟨?_, fun ne _ => sets.2 other ne⟩⟩⟩
        intro h
        by_cases x : other = timer
        · rw [x]; exact sets.1
        · rw [sets.2 other x]
          rcases h with h | ⟨c, before⟩
          · exact absurd h x
          · exact Classical.byContradiction fun w => none_ other w c before
      · have gone : there what = false := by simpa using here
        simp only [gone, Bool.false_eq_true, ite_false, spec_ok]
        exact ⟨⟨sound', fun found t' does => goes_on found t'
          (does.after_the_gone waits come gone sets same first)⟩, less⟩
  · exact ⟨sound, fun _ _ h => h⟩

/-! ## All that wait -/

/-- The timer that an entry of the first table is, with what it is for. -/
noncomputable def pulse_of (e : table.Entry T) : Timer × T :=
  let of := Classical.choose (answer (parts_spec e.key))
  (⟨.Pulse of.1, of.2⟩, e.value)

theorem pulse_of_spec (e : table.Entry T) : ∃ due number : U64, parts e.key = ok (due, number) ∧
    pulse_of e = (⟨.Pulse due, number⟩, e.value) ∧ e.key.val = K due.val number.val := by
  obtain ⟨h, hk⟩ := Classical.choose_spec (answer (parts_spec e.key))
  exact ⟨_, _, h, rfl, hk⟩

theorem time_of_key (e : table.Entry T) : ∃ due : I64 × U64 × U64, parts e.key = ok (due.2.1, due.2.2) ∧
    time due.2.1 = ok due.1 ∧ e.key.val = K (since due.1) due.2.2.val := by
  obtain ⟨⟨seconds, number⟩, h, hk⟩ := answer (parts_spec e.key)
  obtain ⟨due, h', hd⟩ := answer (time_spec seconds)
  have : since due = seconds.val := by unfold since; omega
  exact ⟨(due, seconds, number), h, h', by rw [this]; exact hk⟩

/-- And one of the second. -/
noncomputable def time_of (e : table.Entry T) : Timer × T :=
  let of := Classical.choose (time_of_key e)
  (⟨.Time of.1, of.2.2⟩, e.value)

theorem time_of_spec (e : table.Entry T) : ∃ (seconds : U64) (due : I64) (number : U64),
    parts e.key = ok (seconds, number) ∧ time seconds = ok due ∧
    time_of e = (⟨.Time due, number⟩, e.value) ∧ e.key.val = K (since due) number.val := by
  obtain ⟨h, h', hk⟩ := Classical.choose_spec (time_of_key e)
  exact ⟨_, _, _, h, h', rfl, hk⟩

noncomputable def Timers.all (t : Timers T) : List (Timer × T) :=
  t.pulses.entries.val.reverse.map pulse_of ++ t.times.entries.val.reverse.map time_of

theorem at_spec (t : Timers T) (place : Usize) : t.at place ⦃ found => found = t.all[place.val]? ⦄ := by
  unfold Timers.at Timers.all
  apply spec_bind (last_spec t.pulses place)
  intro found hfound
  cases found with
  | some e =>
    obtain ⟨due, number, h, hp, -⟩ := pulse_of_spec e
    have hlt := (List.getElem?_eq_some_iff.mp hfound.symm).1
    simp only [h, bind_ok, uncurry_apply_pair, spec_ok]
    rw [List.getElem?_append_left (by simpa using hlt), List.getElem?_map, ← hfound]
    simp [hp]
  | none =>
    have hge : t.pulses.entries.val.reverse.length ≤ place.val := by
      simpa using List.getElem?_eq_none_iff.mp hfound.symm
    simp only []
    apply spec_bind (table.len_counts_all t.pulses)
    intro len hlen
    have hlen : len.val = t.pulses.entries.val.length := by simpa [Table.keys] using hlen
    step as ⟨left, hleft⟩
    apply spec_bind (last_spec t.times left)
    intro found hfound'
    rw [List.getElem?_append_right (by simpa using hge), List.getElem?_map]
    have : place.val - (t.pulses.entries.val.reverse.map (pulse_of (T := T))).length = left.val := by
      simp; omega
    rw [this, ← hfound']
    cases found with
    | none => simp
    | some e =>
      obtain ⟨seconds, due, number, h, h', hp, -⟩ := time_of_spec e
      simp [h, h', hp]

theorem len_spec (t : Timers T) (fits : t.pulses.entries.length + t.times.entries.length ≤ Usize.max) :
    t.len ⦃ len => len.val = t.all.length ⦄ := by
  unfold Timers.len
  apply spec_bind (table.len_counts_all t.pulses)
  intro a ha
  apply spec_bind (table.len_counts_all t.times)
  intro b hb
  simp only [Table.keys, List.length_map] at ha hb
  step as ⟨len, hlen⟩
  simp [Timers.all, hlen, ha, hb]

theorem all_in_order {t : Timers T} {steps : Nat} (sound : t.Sound steps) :
    t.all.Pairwise fun one other => one.1.is_before other.1 := by
  have down : ∀ {tb : Table T}, tb.Ordered →
      tb.entries.val.reverse.Pairwise fun a b => b.key.val < a.key.val := by
    intro tb ordered
    rw [List.pairwise_reverse]
    unfold Table.Ordered Table.keys at ordered
    exact List.pairwise_map.mp ordered
  unfold Timers.all
  rw [List.pairwise_append, List.pairwise_map, List.pairwise_map]
  refine ⟨(down sound.pulses).imp ?_, (down sound.times).imp ?_, ?_⟩
  · intro a b h
    obtain ⟨d, n, -, ha, ka⟩ := pulse_of_spec a
    obtain ⟨d', n', -, hb, kb⟩ := pulse_of_spec b
    rw [ka, kb] at h
    rw [ha, hb]
    exact lower_key (Nat.le_of_lt h) (by rintro ⟨rfl, rfl⟩; exact Nat.lt_irrefl _ h)
  · intro a b h
    obtain ⟨-, d, n, -, -, ha, ka⟩ := time_of_spec a
    obtain ⟨-, d', n', -, -, hb, kb⟩ := time_of_spec b
    obtain ⟨s, -, hs⟩ := answer (since_spec d)
    obtain ⟨s', -, hs'⟩ := answer (since_spec d')
    rw [ka, kb, ← hs, ← hs'] at h
    rw [ha, hb]
    have := lower_key (Nat.le_of_lt h) (by rintro ⟨rfl, rfl⟩; omega)
    rw [hs, hs'] at this
    simp only [Timer.is_before]
    have h1 := d.hBounds; have h2 := d'.hBounds
    unfold since at this
    scalar_tac
  · intro a ha b hb
    obtain ⟨x, -, rfl⟩ := List.mem_map.mp ha
    obtain ⟨y, -, rfl⟩ := List.mem_map.mp hb
    obtain ⟨d, n, -, hx, -⟩ := pulse_of_spec x
    obtain ⟨-, d', n', -, -, hy, -⟩ := time_of_spec y
    rw [hx, hy]
    trivial

theorem all_that_wait {t : Timers T} {steps : Nat} (sound : t.Sound steps) (timer : Timer) (what : T) :
    (timer, what) ∈ t.all ↔ t.book.waits timer = some what := by
  unfold Timers.all
  rw [List.mem_append, List.mem_map, List.mem_map]
  constructor
  · rintro (⟨e, he, h⟩ | ⟨e, he, h⟩) <;> rw [List.mem_reverse] at he
    · obtain ⟨d, n, -, hx, hk⟩ := pulse_of_spec e
      rw [hx] at h
      injection h with h1 h2
      subst h1 h2
      simp only [Timers.book, Timers.wants, ← hk]
      exact sound.pulses.has_entry e he
    · obtain ⟨-, d, n, -, -, hx, hk⟩ := time_of_spec e
      rw [hx] at h
      injection h with h1 h2
      subst h1 h2
      simp only [Timers.book, Timers.wants, ← hk]
      exact sound.times.has_entry e he
  · obtain ⟨d, n⟩ := timer
    intro h
    cases d with
    | Pulse d =>
      obtain ⟨e, he, hk, rfl⟩ := table.Table.entry_of_has h
      refine .inl ⟨e, List.mem_reverse.mpr he, ?_⟩
      obtain ⟨d', n', -, hx, hk'⟩ := pulse_of_spec e
      obtain ⟨rfl, rfl⟩ := same_key (hk'.symm.trans hk)
      exact hx
    | Time d =>
      obtain ⟨e, he, hk, rfl⟩ := table.Table.entry_of_has h
      refine .inr ⟨e, List.mem_reverse.mpr he, ?_⟩
      obtain ⟨-, d', n', -, -, hx, hk'⟩ := time_of_spec e
      obtain ⟨s, -, hs⟩ := answer (since_spec d)
      obtain ⟨s', -, hs'⟩ := answer (since_spec d')
      have := hk'.symm.trans hk
      rw [← hs, ← hs'] at this
      obtain ⟨h1, rfl⟩ := same_key this
      rw [hx, same_time (hs'.symm.trans ((congrArg _ h1).trans hs))]

end rules.timers
