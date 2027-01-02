import Claims.Lease
import Proofs.Replay
open Aeneas Aeneas.Std Result WP

namespace rules.web

private theorem u64_max_val : (core.num.U64.MAX : U64).val = U64.max := by
  simp [core.num.U64.MAX, U64.rMax, U64.max, U64.numBits]

private theorem expire_spec (lease : Lease) (now grace : U64) :
    Lease.expire lease now grace ⦃ r =>
      match lease with
      | .Attached _ _ => r = (false, lease)
      | .Finished _ => r = (true, lease)
      | .Detached turn since =>
        if now.val - since.val ≥ grace.val then r = (true, .Finished turn)
        else r = (false, lease) ⦄ := by
  cases lease with
  | Attached turn accepted =>
    simp [Lease.expire]
  | Finished last =>
    simp [Lease.expire]
  | Detached turn since =>
    simp only [Lease.expire]
    by_cases hns : now ≥ since
    · simp only [hns, ite_true]
      step as ⟨elapsed, hel⟩
      by_cases hge : elapsed ≥ grace
      · simp only [hge, ite_true, spec_ok]
        have : now.val - since.val ≥ grace.val := by scalar_tac
        simp [this]
      · simp only [hge, ite_false, spec_ok]
        have : ¬ (now.val - since.val ≥ grace.val) := by scalar_tac
        simp [this]
    · simp only [hns, ite_false, bind_ok]
      by_cases hge : (0#u64 : U64) ≥ grace
      · simp only [hge, ite_true, spec_ok]
        have : now.val - since.val ≥ grace.val := by scalar_tac
        simp [this]
      · simp only [hge, ite_false, spec_ok]
        have : ¬ (now.val - since.val ≥ grace.val) := by scalar_tac
        simp [this]

theorem stream_lease_authority : StreamLeaseAuthority := by
  refine ⟨rfl, ?_, ?_, expire_spec, ?_, ?_, ?_⟩
  · intro lease turn
    cases lease <;> simp [Lease.owns]
  · intro lease
    cases lease <;> simp [Lease.finish]
  · intro lease turn now grace
    unfold Lease.attach
    cases lease with
    | Finished last =>
      simp [Lease.expire]
    | Attached last accepted =>
      have hexp := expire_spec (.Attached last accepted) now grace
      step with hexp as ⟨b, s1, hres⟩
      rcases hres with ⟨h1, h2⟩
      subst h1
      subst h2
      simp only [Bool.false_eq_true, ite_false]
      by_cases hle : turn ≤ last
      · simp only [hle, ite_true, spec_ok]
        have hnot : ¬ (last.val < turn.val) := by scalar_tac
        simp [hnot]
      · simp only [hle, ite_false, spec_ok]
        have hlt : last.val < turn.val := by scalar_tac
        simp [hlt]
    | Detached last since =>
      have hexp := expire_spec (.Detached last since) now grace
      step with hexp as ⟨b, s1, hres⟩
      by_cases hgrace : now.val - since.val ≥ grace.val
      · simp only [hgrace, ite_true] at hres
        rcases hres with ⟨h1, h2⟩
        subst h1
        subst h2
        simp [hgrace]
      · simp only [hgrace, ite_false] at hres
        rcases hres with ⟨h1, h2⟩
        subst h1
        subst h2
        simp only [Bool.false_eq_true, ite_false]
        by_cases hle : turn ≤ last
        · simp only [hle, ite_true, spec_ok]
          have hnot : ¬ (last.val < turn.val) := by scalar_tac
          simp [hgrace, hnot]
        · simp only [hle, ite_false, spec_ok]
          have hlt : last.val < turn.val := by scalar_tac
          simp [hgrace, hlt]
  · intro lease turn now
    unfold Lease.detach
    cases lease with
    | Attached owner accepted =>
      simp only [Lease.owns, bind_ok]
      by_cases h : owner = turn <;> simp [h]
    | Detached turn1 since =>
      simp [Lease.owns]
    | Finished last =>
      simp [Lease.owns]
  · intro lease turn ordinal
    cases lease with
    | Detached turn1 since =>
      simp [Lease.claim]
    | Finished last =>
      simp [Lease.claim]
    | Attached owner accepted =>
      simp only [Lease.claim]
      by_cases howner : owner = turn
      · simp only [howner, bne_self_eq_false, Bool.false_eq_true, ite_false]
        by_cases hmax : accepted = core.num.U64.MAX
        · simp only [hmax, ite_true, spec_ok]
          have hrmax : U64.rMax = U64.max := by
            simpa [core.num.U64.MAX] using u64_max_val
          simp [hrmax]
        · simp only [hmax, ite_false]
          have hltmax : accepted.val < U64.max := by
            have hval : accepted.val ≠ U64.max := by
              intro h
              apply hmax
              apply UScalar.eq_of_val_eq
              rw [h, u64_max_val]
            scalar_tac
          step as ⟨next, hnext⟩
          by_cases hord : ordinal = next
          · simp only [hord, bne_self_eq_false, Bool.false_eq_true, ite_false, spec_ok]
            have hval_ord : next.val = accepted.val + 1 := by scalar_tac
            simp [hltmax, hval_ord]
          · have hbne : (ordinal != next) = true := by simp [bne, hord]
            simp only [hbne, ite_true, spec_ok]
            have hneq_ord : ordinal.val ≠ accepted.val + 1 := by
              intro h
              apply hord
              apply UScalar.eq_of_val_eq
              scalar_tac
            simp [hneq_ord]
      · have hbne : (owner != turn) = true := by simp [bne, howner]
        simp only [hbne, ite_true, spec_ok]
        simp [howner]

private theorem delivery_spec
    (lease : Lease) (turn : U64) (ended : Bool) (latest retained cursor : U64) :
    delivery lease turn ended latest retained cursor ⦃ r =>
      match lease with
      | .Attached owner _ =>
        if !ended ∧ owner = turn then
          match r with
          | .Send start =>
            retained.val ≤ latest.val ∧ start.val ≤ retained.val ∧
            cursor.val + (retained.val - start.val) = latest.val
          | .Resync =>
            latest.val < retained.val ∨ cursor.val + retained.val < latest.val ∨
            latest.val < cursor.val
          | _ => False
        else r = .Replaced
      | .Detached _ _ => r = .Replaced
      | .Finished last =>
        if ended ∧ last = turn then
          match r with
          | .Finish start =>
            retained.val ≤ latest.val ∧ start.val ≤ retained.val ∧
            cursor.val + (retained.val - start.val) = latest.val
          | .Resync =>
            latest.val < retained.val ∨ cursor.val + retained.val < latest.val ∨
            latest.val < cursor.val
          | _ => False
        else r = .Replaced ⦄ := by
  have hrep := replay_window_is_exact latest retained cursor
  cases lease with
  | Detached turn1 since =>
    simp [delivery]
  | Attached owner accepted =>
    cases ended with
    | true =>
      simp [delivery]
    | false =>
      simp only [delivery, Bool.false_eq_true, ite_false]
      by_cases h : owner = turn
      · simp only [h, bne_self_eq_false, Bool.false_eq_true, ite_false]
        step with hrep as ⟨o, ho⟩
        cases o with
        | none =>
          simp only [spec_ok]
          simpa using ho
        | some start =>
          simp only [spec_ok]
          simpa using ho
      · have hbne : (owner != turn) = true := by simp [bne, h]
        simp [hbne, h]
  | Finished last =>
    cases ended with
    | false =>
      simp [delivery]
    | true =>
      simp only [delivery, ite_true]
      by_cases h : last = turn
      · simp only [h, bne_self_eq_false, Bool.false_eq_true, ite_false]
        step with hrep as ⟨o, ho⟩
        cases o with
        | none =>
          simp only [spec_ok]
          simpa using ho
        | some start =>
          simp only [ite_true, spec_ok]
          simpa using ho
      · have hbne : (last != turn) = true := by simp [bne, h]
        simp [hbne, h]

theorem stream_delivery_during_handoff : StreamDeliveryDuringHandoff := by
  refine ⟨delivery_spec, ?_⟩
  intro prev next now grace latest retained cursor hlt hret hlo hhi
  have hattach := stream_lease_authority.2.2.2.2.1 (.Attached prev 0#u64) next now grace
  simp only [hlt, ite_true] at hattach
  step with hattach as ⟨ok_, handed, ha, hb⟩
  subst ha
  subst hb
  have hfin := stream_lease_authority.2.2.1 (.Attached next 0#u64)
  step with hfin as ⟨endedLease, hf⟩
  subst hf
  have hnew := delivery_spec (.Finished next) next true latest retained cursor
  simp only [true_and, ite_true] at hnew
  step with hnew as ⟨forNew, hnewRes⟩
  have hold := delivery_spec (.Finished next) prev true latest retained cursor
  have hne : next ≠ prev := by
    intro h
    have : next.val = prev.val := congrArg UScalar.val h
    omega
  simp only [hne, and_false, ite_false] at hold
  step with hold as ⟨forOld, holdRes⟩
  subst holdRes
  cases forNew with
  | Finish start =>
    exact ⟨⟨start, rfl, hnewRes.2.1, hnewRes.2.2⟩, rfl⟩
  | Resync =>
    omega
  | Replaced =>
    cases hnewRes
  | Send _ =>
    cases hnewRes

end rules.web
