import Proofs.Table
open Aeneas Aeneas.Std Result WP

/-! What is so of the wrong versions in `Refuted/` too. -/

namespace rules.timers
open rules.table (Table)

variable {T : Type}

theorem u64_max : core.num.U64.MAX.val = 18446744073709551615 := by simp [U64.rMax]

theorem i64_min : core.num.I64.MIN.val = -9223372036854775808 := by simp [I64.rMin]

theorem numbers : NUMBERS ⦃ n => n.val = 18446744073709551616 ⦄ := by
  unfold NUMBERS
  step as ⟨n, hn⟩
  simp [hn, U128.size_eq]

theorem last_spec (t : Table T) (after : Usize) :
    last t after ⦃ found => found = t.entries.val.reverse[after.val]? ⦄ := by
  unfold last
  apply spec_bind (table.len_counts_all t)
  intro len hlen
  have hlen : len.val = t.entries.val.length := by simpa [Table.keys] using hlen
  by_cases h : after < len
  · simp only [h, ite_true]
    step as ⟨i, hi⟩
    step as ⟨place, hp⟩
    apply spec_mono (table.at_goes_through_all t place)
    intro found hfound
    have : after.val < t.entries.val.length := by scalar_tac
    rw [hfound, List.getElem?_reverse this]
    congr 1
    scalar_tac
  · simp only [h, ite_false, spec_ok]
    have : t.entries.val.length ≤ after.val := by scalar_tac
    simp [this]

/-- The entry with the highest key is the last one. -/
theorem the_highest_is_last {t : Table T} (ordered : t.Ordered) {k : Nat} {what : T} (here : t.has k = some what)
    (highest : ∀ k', t.has k' ≠ none → k' ≤ k) :
    ∃ e : table.Entry T, t.entries.val.reverse[0]? = some e ∧ e.key.val = k ∧ e.value = what := by
  obtain ⟨e, he, hk, hv⟩ := table.Table.entry_of_has here
  rcases List.eq_nil_or_concat t.entries.val with nothing | ⟨l, x, whole⟩
  · simp [nothing] at he
  · have last := highest x.key.val (by rw [ordered.has_entry x (by simp [whole])]; simp)
    have := ordered
    unfold Table.Ordered Table.keys at this
    rw [whole] at he this
    simp only [List.map_append, List.pairwise_append, List.mem_map, List.mem_append,
      List.concat_eq_append, List.mem_singleton] at he this
    rcases he with he | rfl
    · have := this.2.2 _ ⟨e, he, rfl⟩ _ ⟨x, rfl, rfl⟩
      omega
    · exact ⟨e, by simp [whole], hk, hv⟩

end rules.timers
