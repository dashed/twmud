import Claims.Control
import Proofs.Reconnect
open Aeneas Aeneas.Std Result WP

namespace rules.session.ownership.seats
open admission

variable {N : Type}

variable {a : Names N} {s : Seats N} {tickets : List (Ticket N)} {log : List (Receipt N)}

private def Recorded (a : Names N) (s : Seats N) (tickets : List (Ticket N)) (log : List (Receipt N)) : Prop :=
  (∃ owners, Stable a s owners) ∧ (∀ g ∈ tickets, Legitimate g) ∧
  ∀ r ∈ log, ∃ source, Uses a source r.body r.permit r.successes

private theorem chosen {A : Type} {P : A → Prop} {l r : List A} {x : A}
    (all : ∀ t ∈ l ++ x :: r, P t) :
    P x ∧ (∀ t ∈ l ++ r, P t) ∧ (∀ y, P y → ∀ t ∈ l ++ y :: r, P t) := by
  have rest : ∀ t ∈ l ++ r, P t := by
    intro t mem
    exact all t (List.mem_append.mpr ((List.mem_append.mp mem).imp_right (List.mem_cons_of_mem _)))
  refine ⟨all x (by simp), rest, ?_⟩
  intro y py t mem
  simp only [List.mem_append, List.mem_cons] at mem
  rcases mem with before | rfl | after_
  · exact rest _ (List.mem_append_left _ before)
  · exact py
  · exact rest _ (List.mem_append_right _ after_)

private theorem issued {ticket : Ticket N} (h : Legitimate ticket) :
    ∃ source i n, request source i n = ok (some ticket.grant) := by
  cases ticket with
  | login src i n g => exact ⟨src, i, n, h.2⟩
  | menu i g =>
    obtain ⟨src, _, made⟩ := h
    exact ⟨src, i, g.confirmed, made⟩

private theorem authentic {source : Admission} {i : U64} {n : N} {g : Grant N}
    (made : request source i n = ok (some g)) : source.valid := by
  obtain ⟨r, checked, _, accepted⟩ := grants N source i n
  exact ((accepted g).mp (Result.ok_injective (checked.symm.trans made))).1

private theorem keep (h : Run a s tickets log) : Recorded a s tickets log := by
  induction h with
  | start did =>
    obtain ⟨_, fresh, state, _⟩ := (one_live_seat N a).1
    rw [did] at fresh
    cases Result.ok_injective fresh
    exact ⟨⟨_, state⟩, by simp, by simp⟩
  | @request s tickets log source i n r _ made ih =>
    refine ⟨ih.1, ?_, ih.2.2⟩
    cases r with
    | none => exact ih.2.1
    | some g =>
      intro t mem
      rcases List.mem_cons.mp mem with rfl | rest
      · exact ⟨authentic made, made⟩
      · exact ih.2.1 _ rest
  | @enter s l ticket r log i n menu answer t _ room did ih =>
    obtain ⟨⟨owners, state⟩, grants_, receipts⟩ := ih
    obtain ⟨valid, rest, _⟩ := chosen grants_
    obtain ⟨source, k, previous, made⟩ := issued valid
    obtain ⟨p, next, checked, reply⟩ := entry state source k previous _ made i n menu room
    rw [did] at checked
    obtain ⟨rfl, rfl⟩ := Prod.mk.inj (Result.ok_injective checked)
    cases answer with
    | none => exact ⟨⟨_, reply.1.symm ▸ state⟩, rest, receipts⟩
    | some permit =>
      obtain ⟨_, _, _, stable, _, _, used⟩ := reply
      refine ⟨⟨_, stable⟩, rest, ?_⟩
      intro x mem
      rcases List.mem_cons.mp mem with rfl | prior
      · exact ⟨_, used⟩
      · exact receipts _ prior
  | @back s l ticket r log i answer t _ room did ih =>
    obtain ⟨⟨_, state⟩, grants_, receipts⟩ := ih
    obtain ⟨valid, rest, give⟩ := chosen grants_
    obtain ⟨source, k, n, made⟩ := issued valid
    obtain ⟨reply, next, checked, result⟩ := reconnect state source k n _ made i room
    rw [did] at checked
    obtain ⟨rfl, rfl⟩ := Prod.mk.inj (Result.ok_injective checked)
    cases answer with
    | Absent g =>
      have same : ticket.givenBack g = ticket := by rw [result.1]; cases ticket <;> rfl
      exact ⟨⟨_, result.2.1.symm ▸ state⟩, give _ (same.symm ▸ valid), receipts⟩
    | Refused => exact ⟨⟨_, result.1.symm ▸ state⟩, rest, receipts⟩
    | Back n => exact ⟨⟨_, result.2.2.2.1⟩, rest, receipts⟩
  | @menu s tickets log i r t _ did ih =>
    obtain ⟨⟨owners, state⟩, grants_, receipts⟩ := ih
    obtain ⟨g, next, checked, stable, _, result⟩ := (leave state i).1
    rw [did] at checked
    obtain ⟨rfl, rfl⟩ := Prod.mk.inj (Result.ok_injective checked)
    refine ⟨⟨_, stable⟩, ?_, receipts⟩
    cases own : owners i.val with
    | none =>
      rw [own] at result
      rw [show r = none from result]
      exact grants_
    | some p =>
      obtain ⟨n, src⟩ := p
      rw [own] at result
      obtain ⟨rfl, made, _⟩ := result
      intro x mem
      rcases List.mem_cons.mp mem with rfl | prior
      · exact ⟨src, state.account.2 _ _ _ own, made⟩
      · exact grants_ _ prior
  | @discard s tickets log i r t _ did ih =>
    obtain ⟨_, state⟩ := ih.1
    obtain ⟨next, checked, stable, _⟩ := (leave state i).2
    rw [did] at checked
    cases (Prod.mk.inj (Result.ok_injective checked)).2
    exact ⟨⟨_, stable⟩, ih.2⟩
  | @disconnect s tickets log i r t _ room did ih =>
    obtain ⟨_, state⟩ := ih.1
    obtain ⟨next, checked, stable, _⟩ := disconnect state i room
    rw [did] at checked
    cases (Prod.mk.inj (Result.ok_injective checked)).2
    exact ⟨⟨_, stable⟩, ih.2⟩
  | @load s tickets log n menu answer t _ room did ih =>
    obtain ⟨_, state⟩ := ih.1
    obtain ⟨reply, next, checked, result⟩ := load state n menu room
    rw [did] at checked
    obtain ⟨rfl, rfl⟩ := Prod.mk.inj (Result.ok_injective checked)
    cases answer with
    | Err _ => exact ⟨⟨_, result.1.symm ▸ state⟩, ih.2⟩
    | Ok p =>
      obtain ⟨_, _, stable, _, _, _, used⟩ := result
      refine ⟨⟨_, stable⟩, ih.2.1, ?_⟩
      intro x mem
      rcases List.mem_cons.mp mem with rfl | prior
      · exact ⟨_, used⟩
      · exact ih.2.2 _ prior
  | @gone s tickets log n found t _ did ih =>
    obtain ⟨_, state⟩ := ih.1
    obtain ⟨_, _, checked, stable, _⟩ := remove state n
    rw [did] at checked
    cases (Prod.mk.inj (Result.ok_injective checked)).2
    exact ⟨⟨_, stable⟩, ih.2⟩
  | @rename s tickets log n spelling used r t _ room did ih =>
    obtain ⟨_, state⟩ := ih.1
    obtain ⟨_, reply, next, _, _, checked, result⟩ := rename state n spelling used room
    rw [did] at checked
    obtain ⟨rfl, rfl⟩ := Prod.mk.inj (Result.ok_injective checked)
    refine ⟨?_, ih.2⟩
    cases r with
    | none => exact ⟨_, result.1.symm ▸ state⟩
    | some prior =>
      rcases result.2.2 with ⟨_, _, _, _, stable⟩ | ⟨_, _, _, _, _, stable⟩
      · exact ⟨_, stable⟩
      · exact ⟨_, stable⟩
  | spell _ did ih =>
    obtain ⟨⟨source, used⟩, _, replace⟩ := chosen ih.2.2
    exact ⟨ih.1, ih.2.1, replace _ ⟨source, .spell used did⟩⟩
  | spend _ did ih =>
    obtain ⟨⟨source, used⟩, _, replace⟩ := chosen ih.2.2
    exact ⟨ih.1, ih.2.1, replace _ ⟨source, .spend used did⟩⟩

theorem every_session : EverySession := by
  intro N a
  constructor
  · intro i n source valid
    obtain ⟨s, fresh, state, empty, room⟩ := (one_live_seat N a).1
    obtain ⟨r, checked, denied, _⟩ := grants N source i n
    cases r with
    | none => exact (denied.mp rfl valid).elim
    | some g =>
      have login : Run a s [.login source i n g] [] := .request (.start fresh) checked
      obtain ⟨p, t, did, reply⟩ := entry state source i n g checked i n false room
      cases p with
      | none =>
        have free : Available a s.playing i n i n := by
          simp [Available, Free, Holds, state.account.1]
        exact (reply.2 ⟨rfl, by simp [drift, empty], free⟩).elim
      | some permit =>
        obtain ⟨_, _, _, stable, away, _, issued⟩ := reply
        refine ⟨s, g, t, permit, fresh, checked, did, issued, ?_, ?_, ?_⟩
        · exact Run.enter (l := []) (r := []) (ticket := .login source i n g)
            (answer := some permit) login room did
        · have one : t.playing.connected.entries.length ≤ 1 := by
            refine table.no_more_than stable.sound.sorted [i.val] ?_
            intro j has
            by_cases eq : j = i.val
            · simp [eq]
            · simp [stable.account.1, replaceAt, eq] at has
          exact ⟨by scalar_tac, by rw [away]; exact room.2⟩
        · simp [Seats.body, stable.observed.1, stable.account.1, replaceAt]
  · intro s tickets log run
    obtain ⟨⟨owners, state⟩, registered, receipts⟩ := keep run
    refine ⟨⟨owners, state, observations state⟩, registered, ?_, ?_⟩
    · intro r mem
      obtain ⟨source, used⟩ := receipts _ mem
      obtain ⟨valid, identity, bound, _⟩ := (arrival_once N a r.body).2 _ _ _ used
      exact ⟨source, used, valid, identity, bound⟩
    · intro i room
      obtain ⟨t, did, stable, _⟩ := disconnect state i room
      refine ⟨_, t, did, ?_, ?_, ?_⟩
      · simp [Seats.body, state.observed.1, state.account.1]
      · simp [Seats.body, stable.observed.1, stable.account.1, replaceAt]
      · intro j other
        have different : j.val ≠ i.val := fun eq => other (UScalar.eq_of_val_eq eq)
        simp [Seats.body, state.observed.1, stable.observed.1,
          stable.account.1, state.account.1, replaceAt, different]

theorem session_control : SessionControl := by
  refine ⟨every_session, fun N a s tickets log run => ?_⟩
  obtain ⟨⟨owners, state⟩, _, _⟩ := keep run
  constructor
  · intro i j n1 n2 h1 h2 hkey
    have ho1 : (owners i.val).map Prod.fst = some n1 := by
      have := (observations state).2.2.1 i
      rw [h1] at this
      exact (Result.ok_injective this).symm
    have ho2 : (owners j.val).map Prod.fst = some n2 := by
      have := (observations state).2.2.1 j
      rw [h2] at this
      exact (Result.ok_injective this).symm
    have hold1 : Holds a s.playing i.val (a.key n1) := by
      simp [Holds, state.account.1, ho1]
    have hold2 : Holds a s.playing j.val (a.key n1) := by
      rw [hkey]
      simp [Holds, state.account.1, ho2]
    exact UScalar.eq_of_val_eq (state.sound.unique _ _ _ hold1 hold2)
  · intro i
    obtain ⟨t, did, stable, _⟩ := (leave state i).2
    refine ⟨_, t, did, ?_, ?_, ?_⟩
    · simp [Seats.body, state.observed.1, state.account.1]
    · simp [Seats.body, stable.observed.1, stable.account.1, replaceAt]
    · intro j other
      have different : j.val ≠ i.val := fun eq => other (UScalar.eq_of_val_eq eq)
      simp [Seats.body, state.observed.1, stable.observed.1,
        stable.account.1, state.account.1, replaceAt, different]

end rules.session.ownership.seats
