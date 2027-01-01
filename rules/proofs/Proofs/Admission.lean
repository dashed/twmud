import Claims.Admission
import Proofs.Ownership
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.admission
open rules.table (answer)

variable {N : Type} {a : Names N} {s : Links N} {owners : Owners N}

private theorem decision (source : Admission) (i : U64) (n : N) :
    (source.valid → request source i n = ok (some ⟨i, n⟩)) ∧
    (¬ source.valid → request source i n = ok none) := by
  rw [← source.authorized]
  cases source with
  | password kept made =>
    obtain ⟨r, hr, _⟩ := answer (session_invariants.2.2.1 kept made)
    cases r <;> simp [Admission.granted, request, Grant.password, hr]
  | byName p has used =>
    cases p <;> cases has <;> cases used <;>
      simp [Admission.granted, request, Grant.by_name, name_is_enough]
  | created first welcome approved =>
    cases first <;> cases welcome <;> cases approved <;>
      simp [Admission.granted, request, Grant.newcomer]

theorem grants : Grants := by
  intro N source i n
  by_cases h : source.valid
  · refine ⟨some ⟨i, n⟩, (decision source i n).1 h, by simp [h], ?_⟩
    rintro ⟨j, body⟩
    simp [h, eq_comm]
  · exact ⟨none, (decision source i n).2 h, by simp [h], by simp [h]⟩

private theorem identity {source : Admission} {i : U64} {n : N} {g : Grant N}
    (issued : request source i n = ok (some g)) : source.granted ∧ g = ⟨i, n⟩ := by
  obtain ⟨r, eq, _, right⟩ := grants N source i n
  rw [issued] at eq
  have good := (right g).mp (Result.ok_injective eq).symm
  rcases g with ⟨j, body⟩
  exact ⟨source.authorized.mpr good.1, by simp [show j = i from good.2.1, show body = n from good.2.2]⟩

private theorem reserve_if (a : Names N) (s : Links N) (i : U64) (n : N) (id : U64) (body : N) :
    Links.reserve a.same s id ⟨i, n⟩ body =
      if i = id ∧ a.key n = a.key body then ownership.Links.attach a.same s id body
      else ok (.Err body, s) := by
  obtain ⟨b, hb, correct⟩ := answer (a.compares n body)
  cases b <;> by_cases he : i = id <;> simp [Links.reserve, he, hb, ← correct]

private theorem reserves (h : History a s owners) : Reserves a s owners := by
  intro source i n g issued id body room
  obtain ⟨auth, rfl⟩ := identity issued
  rw [reserve_if]
  split
  · next same =>
    obtain ⟨r, t, did, reply⟩ := (one_controller N a).2 s owners h |>.2.2.2.1 id body room
    refine ⟨r, t, did, ?_⟩
    cases r with
    | Err returned => exact ⟨reply.1, reply.2.1, fun ready => reply.2.2 ready.2.2⟩
    | Ok u =>
      cases u
      exact ⟨⟨same.1, same.2, reply.1⟩, .attach h auth room did,
        by simp [reply.2.2]⟩
  · next wrong =>
    exact ⟨.Err body, s, rfl, rfl, rfl, fun ready => wrong ⟨ready.1, ready.2.1⟩⟩

private theorem enters (h : History a s owners) : Enters a s owners := by
  intro source i n g issued id body adrift menu room
  cases adrift <;> cases menu
  case false.true | true.false | true.true =>
    exact ⟨none, s, by simp [Links.enter, may_load], rfl, by simp [CanArrive]⟩
  have gave : Permit.issue a.copy a.same body = ok (body, ⟨some body⟩) := by
    simp [Permit.issue, a.copies]
  obtain ⟨r, t, did, reply⟩ := reserves h source i n g issued id body room
  cases r with
  | Err returned =>
    exact ⟨none, t, by simp [Links.enter, may_load, gave, did],
      reply.2.1, fun ready => reply.2.2 ready.2.2⟩
  | Ok u =>
    cases u
    exact ⟨some ⟨some body⟩, t, by simp [Links.enter, may_load, gave, did],
      ⟨rfl, rfl, reply.1⟩, reply.2, rfl, .issue (identity issued).1 gave⟩

private theorem already_taken (h : History a s owners) : BlocksDuplicate a s := by
  rintro id ⟨i, n⟩ body holder occupied room
  obtain ⟨p, gave⟩ := (arrival_once N a body).1
  rw [Links.enter]
  by_cases same : i = id ∧ a.key n = a.key body
  · obtain ⟨r, t, did, reply⟩ := (one_controller N a).2 s owners h |>.2.2.2.1 id body room
    cases r with
    | Err returned => simp [may_load, gave, reserve_if, same, did, reply.2.1]
    | Ok _ => exact (reply.1.2 holder occupied).elim
  · simp [may_load, gave, reserve_if, same]

private theorem menu (h : History a s owners) : Menu a s owners := by
  intro id
  obtain ⟨safe, account, _, _, release⟩ := (one_controller N a).2 s owners h
  obtain ⟨who, t, released, prior, _, gone⟩ := release id
  refine ⟨who.map (fun n => ⟨id, n⟩), t, ?_, .release h released, ?_⟩
  · cases who <;> simp [Links.to_menu, released]
  · rw [account.1] at prior
    cases found : owners id.val with
    | none => simp [found] at prior; subst who; rfl
    | some pair =>
      obtain ⟨n, source⟩ := pair
      have linked : s.connected.has id.val = some n := by simp [account.1, found]
      simp [found] at prior
      subst who
      refine ⟨rfl, (decision source id n).1 (account.2 _ _ _ found), rfl, by simp [gone], ?_⟩
      intro k held
      unfold Holds at held
      rw [gone] at held
      split at held
      · cases held
      · have before_ : Holds a s id.val (a.key n) := by simp [Holds, linked]
        exact ‹k ≠ id.val› (safe.unique _ _ _ held before_)

theorem controls_entry : ControlsEntry := by
  intro N a s owners h
  exact ⟨reserves h, enters h, already_taken h, menu h⟩

theorem takes_only_its_own_grant : TakesOnlyItsOwnGrant := by
  intro N a source i j n other valid wrong
  obtain ⟨t, made, ordered, empty⟩ := table.new_is_empty (T := N)
  let s : Links N := ⟨t⟩
  have new_ : ownership.Links.new a.same = ok s := by simp [ownership.Links.new, made, s]
  have start : History a s (fun _ => none) := .start new_
  have zero := table.no_more_than ordered [] (by simp [empty])
  have room : s.connected.entries.length < Usize.max := by
    change t.entries.length < Usize.max
    simp only [List.length_nil] at zero
    scalar_tac
  have granted := (decision source i n).1 valid
  have different := (decision source j other).1 valid
  obtain ⟨r, playing, accepted, reply⟩ := reserves start source i n _ granted i n room
  have refused : Links.reserve a.same s i ⟨j, other⟩ n = ok (.Err n, s) := by
    obtain ⟨answer_, u, did, why⟩ := reserves start source j other _ different i n room
    cases answer_ with
    | Err back =>
      obtain ⟨rfl, rfl, _⟩ := why
      exact did
    | Ok _ =>
      rcases wrong with bad | bad
      · exact (bad why.1.1.symm).elim
      · exact (bad why.1.2.1.symm).elim
  cases r with
  | Err _ =>
    exact (reply.2.2 (by simp [Available, Free, Holds, s, empty])).elim
  | Ok u =>
    cases u
    exact ⟨s, playing, new_, granted, different, accepted, reply.2, refused⟩

/-- The extra quit is an observation of an empty seat. In this case even the
representation of the table stays the same, by the real Table.remove. -/
private theorem empty_menu (a : Names N) (id : U64) (ord : s.connected.Ordered)
    (empty : s.connected.has id.val = none) :
    Links.to_menu a.same s id = ok (none, s) := by
  let k := UScalar.cast .U128 id
  have wide : k.val = id.val := UScalar.cast_val_mod_pow_greater_numBits_eq .U128 id (by simp)
  obtain ⟨atKey, did, reply⟩ := answer (s.connected.place_spec ord k)
  cases atKey with
  | none => simp [Links.to_menu, ownership.Links.release, lift, table.Table.remove, did, k]
  | some p =>
    obtain ⟨_, _, _, _, _, _, found, _⟩ := reply
    rw [wide, empty] at found
    cases found

theorem returns_to_play : ReturnsToPlay := by
  intro N a s owners id n source current h owner same room
  obtain ⟨reply, waiting, quit, next, outcome⟩ := menu h id
  rw [owner] at outcome
  obtain ⟨rfl, issued, _, free⟩ := outcome
  obtain ⟨safe, account, _⟩ := (one_controller N a).2 _ _ next
  obtain ⟨prior, _⟩ := (one_controller N a).2 _ _ h |>.2.1
  have smaller := table.fewer (t := s.connected) safe.sorted fun k has => by
    rw [account.1, replaceAt] at has
    split at has
    · exact (has rfl).elim
    · rw [prior]
      exact has
  obtain ⟨answer_, playing, enter, result⟩ :=
    enters next source id n ⟨id, n⟩ issued id current false false (Nat.lt_of_le_of_lt smaller room)
  cases answer_ with
  | none =>
    have ready : Free a waiting id current :=
      ⟨free.1, by rw [← same]; exact free.2⟩
    exact (result.2 ⟨rfl, rfl, rfl, same, ready⟩).elim
  | some p =>
    obtain ⟨_, ⟨played, _⟩, exactBody, use_⟩ := result
    obtain ⟨_, _, _, _, spend⟩ := (arrival_once N a current).2 _ _ _ use_
    rw [exactBody] at spend
    have again : replaceAt (replaceAt owners id none) id (some (current, source)) =
        replaceAt owners id (some (current, source)) := by
      funext j
      by_cases this : j = id.val <;> simp [replaceAt, this]
    rw [again] at played
    exact ⟨_, waiting, p, playing, quit, empty_menu a id safe.sorted free.1, enter,
      spend, by simp [Permit.spend], played⟩

end rules.session.ownership.admission
