import Claims.Ownership
import Proofs.Session
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership
open rules.table (Table answer)

variable {N : Type} {a : Names N} {s : Links N}

theorem Admission.authorized (g : Admission) : g.granted ↔ g.valid := by
  cases g with
  | created first welcome approved =>
    simp [Admission.granted, Admission.valid, or_assoc]
  | password kept made =>
    obtain ⟨r, hr, correct⟩ := answer (session_invariants.2.2.1 kept made)
    simpa [Admission.granted, Admission.valid, hr] using correct
  | byName p has used =>
    simp [Admission.granted, Admission.valid, session_invariants.2.2.2.1]

private theorem may_issue {o : Origin} (h : o.allowed) : o.valid := by
  cases o with
  | player g => exact g.authorized.mp h
  | load world menu =>
    change may_load world menu = ok (.Ok ()) at h
    rw [session_invariants.2.2.2.2.2.2.1] at h
    cases world <;> cases menu <;> simp_all [Origin.valid]

private theorem permitted (a : Names N) (n : N) :
    Permit.issue a.copy a.same n = ok (n, ⟨some n⟩) := by
  simp [Permit.issue, a.copies]

private theorem reads (a : Names N) (p : Permit N) :
    Permit.body a.copy a.same p = ok p.issued := by
  rcases p with ⟨_|n⟩ <;> rfl

private theorem consumes (a : Names N) (p : Permit N) :
    Permit.spend a.copy a.same p = ok (p.issued, ⟨none⟩) := by
  rcases p with ⟨_|n⟩ <;> rfl

private theorem same_key {p p' : Permit N} {spelling : N}
    (did : Permit.spell a.copy a.same p spelling = ok p') :
    p'.issued.map a.key = p.issued.map a.key := by
  unfold Permit.spell at did
  rw [reads] at did
  rcases p with ⟨_|n⟩
  · simp at did
    subst p'
    rfl
  · obtain ⟨b, hb, same⟩ := answer (a.compares n spelling)
    cases b
    · simp [hb] at did
      subst p'
      rfl
    · simp [hb] at did
      subst p'
      simp [same.mp rfl]

private theorem once {o : Origin} {p : Permit N} {n : N} {names : List N}
    (h : Uses a o n p names) :
    o.valid ∧ (p.issued.toList ++ names).map a.key = [a.key n] := by
  induction h with
  | issue allowed did =>
    rw [permitted] at did
    cases Result.ok_injective did
    exact ⟨may_issue allowed, rfl⟩
  | spell _ did ih =>
    refine ⟨ih.1, ?_⟩
    simpa only [List.map_append, ← Option.toList_map, same_key did] using ih.2
  | spend _ did ih =>
    rw [consumes] at did
    cases Result.ok_injective did
    exact ih

theorem arrival_once : ArrivalOnce := by
  intro N a n
  refine ⟨⟨_, permitted a n⟩, ?_⟩
  intro o p names h
  obtain ⟨valid, same⟩ := once h
  refine ⟨valid, same, ?_, reads a p, consumes a p⟩
  have length := congrArg List.length same
  simp only [List.length_map, List.length_append, List.length_cons, List.length_nil] at length
  omega

private theorem wide (i : U64) : (UScalar.cast .U128 i).val = i.val :=
  UScalar.cast_val_mod_pow_greater_numBits_eq .U128 i (by simp)

private theorem body_at (safe : Sound a s) (i : U64) :
    Links.body a.same s i = ok (s.connected.has i.val) := by
  obtain ⟨_, found, rfl⟩ :=
    answer (table.get_gives_what_is_there s.connected safe.sorted (UScalar.cast .U128 i))
  simpa [Links.body, lift, wide] using found

/-- While looking for a controller, every earlier entry has a different name. -/
private theorem reverse_lookup (safe : Sound a s) (who : N) :
    Links.controller a.same s who ⦃ r => ∀ j,
      r.map (fun id => id.val) = some j ↔ Holds a s j (a.key who) ⦄ := by
  unfold Links.controller Links.controller_loop
  apply loop.spec_decr_nat (measure := fun i => s.connected.entries.val.length - i.val)
    (inv := fun i => i.val ≤ s.connected.entries.val.length ∧
      ∀ j (hj : j < s.connected.entries.val.length), j < i.val →
        a.key s.connected.entries.val[j].value ≠ a.key who)
  · rintro i ⟨limit, passed⟩
    unfold Links.controller_loop.body
    apply spec_bind (table.len_counts_all s.connected)
    intro len hl
    simp only [table.Table.keys, List.length_map] at hl
    by_cases inside : i < len
    · simp only [inside, ite_true]
      have h : i.val < s.connected.entries.val.length := by scalar_tac
      apply spec_bind (table.at_goes_through_all s.connected i)
      rintro got rfl
      rw [List.getElem?_eq_getElem h]
      let e := s.connected.entries.val[i.val]
      apply spec_bind (a.compares e.value who)
      intro b check
      cases b
      · simp only [Bool.false_eq_true, ite_false]
        step as ⟨next, hx⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj less
        rcases Nat.lt_or_eq_of_le (show j ≤ i.val by scalar_tac) with before | rfl
        · exact passed j hj before
        · exact fun equal => Bool.false_ne_true (check.mpr equal)
      · have member : e ∈ s.connected.entries.val := List.getElem_mem h
        have at_key := safe.sorted.has_entry e member
        have bound := safe.fits e.key.val (by simp [at_key])
        have cast : (UScalar.cast .U64 e.key).val = e.key.val := by
          simp only [UScalar.cast_val_eq]
          apply Nat.mod_eq_of_lt
          simp [U64.max, U64.numBits, UScalarTy.numBits] at bound ⊢
          omega
        have this : Holds a s e.key.val (a.key who) := by
          simp [Holds, at_key, check.mp rfl]
        simp only [ite_true, lift, bind_ok, spec_ok, Option.map_some, Option.some.injEq]
        intro j
        change (UScalar.cast .U64 e.key).val = j ↔ _
        rw [cast]
        exact ⟨fun eq => eq ▸ this, safe.unique _ _ _ this⟩
    · simp only [inside, ite_false, spec_ok, Option.map_none]
      intro j
      refine ⟨(by intro bad; cases bad), ?_⟩
      intro has
      obtain ⟨n, value, same⟩ := Option.map_eq_some_iff.mp has
      obtain ⟨e, mem, _, rfl⟩ := table.Table.entry_of_has value
      obtain ⟨k, hk, rfl⟩ := List.getElem_of_mem mem
      exact (passed k hk (by scalar_tac) same).elim
  · simp

private theorem observed (safe : Sound a s) : Observed a s :=
  ⟨body_at safe, fun who => answer (reverse_lookup safe who)⟩

/-- Reuse the single-key table laws for both directions of the relation. -/
private theorem updated {i : U64} {t : Links N} {value : Option N}
    (safe : Sound a s) (sorted : t.connected.Ordered)
    (fresh : ∀ n, value = some n → ∀ j, j ≠ i.val → ¬ Holds a s j (a.key n))
    (changed : ∀ j, t.connected.has j = if j = i.val then value else s.connected.has j) :
    Sound a t := by
  refine ⟨sorted, ?_, ?_⟩
  · intro j occupied
    by_cases h : j = i.val
    · subst j
      scalar_tac
    · apply safe.fits
      simpa only [changed, h, ite_false] using occupied
  · intro j k v hj hk
    unfold Holds at hj hk
    rw [changed] at hj hk
    by_cases h : j = i.val <;> by_cases g : k = i.val <;>
      simp only [h, g, ite_true, ite_false] at hj hk
    · exact h.trans g.symm
    · obtain ⟨n, hn, rfl⟩ := Option.map_eq_some_iff.mp hj
      exact (fresh n hn k g hk).elim
    · obtain ⟨n, hn, rfl⟩ := Option.map_eq_some_iff.mp hk
      exact (fresh n hn j h hj).elim
    · exact safe.unique j k v hj hk

private theorem attaches (safe : Sound a s) : Attach a s := by
  intro i n room
  unfold Links.attach
  rw [body_at safe i]
  cases used : s.connected.has i.val with
  | some other =>
    refine ⟨.Err n, s, by simp [core.option.Option.is_some], rfl, rfl, ?_⟩
    exact fun free => by rw [free.1] at used; cases used
  | none =>
    obtain ⟨found, search, iff⟩ := answer (reverse_lookup safe n)
    cases found with
    | some held =>
      refine ⟨.Err n, s, by simp [core.option.Option.is_some, search], rfl, rfl, ?_⟩
      exact fun free => free.2 held.val ((iff held.val).mp rfl)
    | none =>
      have fresh : ∀ k, ¬ Holds a s k (a.key n) := by
        intro k has
        have := (iff k).mpr has
        cases this
      obtain ⟨⟨old, t⟩, did, _, sorted, changed⟩ :=
        answer (table.insert_changes_one_key s.connected safe.sorted (UScalar.cast .U128 i) n room)
      simp only [wide] at changed
      refine ⟨.Ok (), ⟨t⟩, ?_, ⟨used, fresh⟩, ?_, changed⟩
      · simp [core.option.Option.is_some, search, lift, did]
      · exact updated (i := i) (value := some n) safe sorted
          (by rintro m h; cases h; exact fun j _ => fresh j) changed

private theorem releases (safe : Sound a s) : Release a s := by
  intro i
  obtain ⟨⟨old, t⟩, did, prior, sorted, changed⟩ :=
    answer (table.remove_changes_one_key s.connected safe.sorted (UScalar.cast .U128 i))
  simp only [wide] at prior changed
  exact ⟨old, ⟨t⟩, by simp [Links.release, lift, did], prior,
    updated (i := i) (value := none) safe sorted (by simp) changed, changed⟩

private theorem invariant {old : Owners N} (h : History a s old) :
    Sound a s ∧ AccountsFor s old := by
  induction h with
  | start did =>
    obtain ⟨t, made, ordered, empty⟩ := table.new_is_empty (T := N)
    simp [Links.new, made] at did
    subst_vars
    exact ⟨⟨ordered, by simp [empty], by simp [Holds, empty]⟩,
      by simp [AccountsFor, empty]⟩
  | @attach s old t i n g _ checked room step ih =>
    obtain ⟨r, found, result, what⟩ := attaches ih.1 i n room
    rw [step] at result
    cases Result.ok_injective result
    obtain ⟨_, safe, changed⟩ := what
    refine ⟨safe, ?_, ?_⟩
    · intro j
      by_cases this : j = i.val <;> simp [replaceAt, changed, this, ih.2.1]
    · intro j who grant has
      by_cases this : j = i.val
      · simp [replaceAt, this] at has
        exact has.2 ▸ g.authorized.mp checked
      · exact ih.2.2 _ _ _ (by simpa [replaceAt, this] using has)
  | @rename s old t i n source spelling _ prior free room step ih =>
    obtain ⟨⟨_, found⟩, did, _, sorted, changed⟩ :=
      answer (table.insert_changes_one_key s.connected ih.1.sorted (UScalar.cast .U128 i)
        spelling room)
    rw [step] at did
    cases Result.ok_injective did
    simp only [wide] at changed
    have safe : Sound a ⟨t⟩ :=
      updated (i := i) (value := some spelling) ih.1 sorted
        (by rintro m h; cases h; exact free) changed
    refine ⟨safe, ?_, ?_⟩
    · intro j
      change t.has j = _
      by_cases this : j = i.val <;> simp [replaceAt, changed, this, ih.2.1]
    · intro j who grant has
      by_cases this : j = i.val
      · simp [replaceAt, this] at has
        exact has.2 ▸ ih.2.2 _ _ _ prior
      · exact ih.2.2 _ _ _ (by simpa [replaceAt, this] using has)
  | @refused s old t i n returned _ room step ih =>
    obtain ⟨r, found, result, what⟩ := attaches ih.1 i n room
    rw [step] at result
    cases Result.ok_injective result
    exact what.2.1.symm ▸ ih
  | @release s old t i returned _ step ih =>
    obtain ⟨n, found, result, _, safe, changed⟩ := releases ih.1 i
    rw [step] at result
    cases Result.ok_injective result
    refine ⟨safe, ?_, ?_⟩
    · intro j
      by_cases this : j = i.val <;> simp [replaceAt, changed, this, ih.2.1]
    · intro j who grant has
      by_cases this : j = i.val
      · simp [replaceAt, this] at has
      · exact ih.2.2 _ _ _ (by simpa [replaceAt, this] using has)

theorem one_controller : OneController := by
  intro N a
  refine ⟨?_, ?_⟩
  · intro i n g auth
    obtain ⟨t, made, ordered, empty⟩ := table.new_is_empty (T := N)
    let s : Links N := ⟨t⟩
    have start : History a s (fun _ => none) := .start (by simp [Links.new, made, s])
    have zero := table.no_more_than ordered [] (by simp [empty])
    have room : s.connected.entries.length < Usize.max := by
      change t.entries.length < Usize.max
      simp only [List.length_nil] at zero
      scalar_tac
    obtain ⟨r, first, did, what⟩ := attaches (invariant start).1 i n room
    cases r with
    | Err _ =>
      exact (what.2.2 (by simp [Free, Holds, s, empty])).elim
    | Ok u =>
      cases u
      have granted := History.attach start auth room did
      obtain ⟨_, safe, changed⟩ := what
      refine ⟨first, granted, safe, (invariant granted).2, observed safe, ?_⟩
      refine table.no_more_than safe.sorted [i.val] ?_
      intro j has
      by_contra absent
      simp only [List.mem_singleton] at absent
      simp [changed, absent, s, empty] at has
  · intro s old h
    obtain ⟨safe, account⟩ := invariant h
    exact ⟨safe, account, observed safe, attaches safe, releases safe⟩

theorem takes_over : TakesOver := by
  intro N a
  refine ⟨(one_controller N a).1, ?_⟩
  intro s owners old next n g h granted played free room
  obtain ⟨safe, _⟩ := invariant h
  have ne : old.val ≠ next.val := by
    intro same
    rw [same, free] at played
    cases played
  have early : Links.attach a.same s next n = ok (.Err n, s) := by
    obtain ⟨r, t, did, reply⟩ := attaches safe next n room
    cases r with
    | Err who =>
      obtain ⟨rfl, rfl, _⟩ := reply
      exact did
    | Ok _ =>
      exact (reply.1.2 old.val (by simp [Holds, played])).elim
  obtain ⟨who, adrift, released, prior, detached, gone⟩ := releases safe old
  rw [played] at prior
  subst who
  have smaller := table.fewer (t := s.connected) detached.sorted fun k occupied => by
    rw [gone] at occupied
    split at occupied
    · exact (occupied rfl).elim
    · exact occupied
  have enough := Nat.lt_of_le_of_lt smaller room
  have ready : Free a adrift next n := by
    refine ⟨by simp [gone, Ne.symm ne, free], ?_⟩
    intro k linked
    unfold Holds at linked
    rw [gone] at linked
    split at linked
    · cases linked
    · have before : Holds a s old.val (a.key n) := by simp [Holds, played]
      exact ‹k ≠ old.val› (safe.unique _ _ _ linked before)
  obtain ⟨reply, back, accepted, result⟩ := attaches detached next n enough
  cases reply with
  | Err _ => exact (result.2.2 ready).elim
  | Ok u =>
    cases u
    obtain ⟨_, attached, now⟩ := result
    have oldGone : back.connected.has old.val = none := by simp [now, ne, gone]
    obtain ⟨late, last, ended, current, intact, stays⟩ := releases attached old
    rw [oldGone] at current
    subst late
    have finalSeat : last.connected.has next.val = some n := by simp [stays, Ne.symm ne, now]
    refine ⟨adrift, back, last, early, released, accepted, by rw [body_at attached, oldGone],
      ended, ?_, by rw [body_at intact, finalSeat],
      .release (.attach (.release h released) granted enough accepted) ended⟩
    obtain ⟨found, lookup, correct⟩ := answer (reverse_lookup intact n)
    have identifies := (correct next.val).mpr (by simp [Holds, finalSeat])
    cases found with
    | none => cases identifies
    | some id =>
      have eq : id = next := UScalar.eq_of_val_eq (Option.some.inj identifies)
      exact eq ▸ lookup

end rules.session.ownership
