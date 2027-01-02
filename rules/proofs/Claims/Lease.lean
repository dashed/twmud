import Claims.Replay
open Aeneas Aeneas.Std Result WP

namespace rules.web

/-- Full-width `u64` stream writer and command-ordinal authority.
The initial page owns turn 1 with zero accepted commands; only a strictly newer
turn may attach before the detach grace expires (including immediately before
expiry at `since + grace - 1`, and never at or after `since + grace`); only the
current writer may detach; only the current writer with `ordinal = accepted + 1`
(below `u64::MAX`) may submit the next command; and a finished game never revives. -/
def StreamLeaseAuthority : Prop :=
  (Lease.new = ok (Lease.Attached 1#u64 0#u64)) ∧
  (∀ (lease : Lease) (turn : U64),
    Lease.owns lease turn ⦃ ok_ =>
      ok_ = match lease with
        | .Attached owner _ => decide (owner = turn)
        | .Detached _ _ => false
        | .Finished _ => false ⦄) ∧
  (∀ (lease : Lease),
    Lease.finish lease ⦃ next =>
      next = match lease with
        | .Attached t _ => .Finished t
        | .Detached t _ => .Finished t
        | .Finished t => .Finished t ⦄) ∧
  (∀ (lease : Lease) (now grace : U64),
    Lease.expire lease now grace ⦃ r =>
      match lease with
      | .Attached _ _ => r = (false, lease)
      | .Finished _ => r = (true, lease)
      | .Detached turn since =>
        if now.val - since.val ≥ grace.val then r = (true, .Finished turn)
        else r = (false, lease) ⦄) ∧
  (∀ (lease : Lease) (turn now grace : U64),
    Lease.attach lease turn now grace ⦃ r =>
      match lease with
      | .Finished _ => r = (false, lease)
      | .Attached last _ =>
        if last.val < turn.val then r = (true, .Attached turn 0#u64)
        else r = (false, lease)
      | .Detached last since =>
        if now.val - since.val ≥ grace.val then r = (false, .Finished last)
        else if last.val < turn.val then r = (true, .Attached turn 0#u64)
        else r = (false, lease) ⦄) ∧
  (∀ (lease : Lease) (turn now : U64),
    Lease.detach lease turn now ⦃ next =>
      match lease with
      | .Attached owner _ =>
        next = if owner = turn then .Detached turn now else lease
      | .Detached _ _ => next = lease
      | .Finished _ => next = lease ⦄) ∧
  (∀ (lease : Lease) (turn ordinal : U64),
    Lease.claim lease turn ordinal ⦃ r =>
      match lease with
      | .Attached owner accepted =>
        if owner = turn ∧ accepted.val < U64.max ∧ ordinal.val = accepted.val + 1 then
          r = (true, .Attached owner ordinal)
        else r = (false, lease)
      | .Detached _ _ => r = (false, lease)
      | .Finished _ => r = (false, lease) ⦄)

/-- While the game is open, only the attached writer receives unread output;
any other turn is told it was replaced. When the game ends, including right
after a handoff, the final writer turn still receives any remaining retained
output before the terminal reason, while any superseded turn is told it was
replaced. -/
def StreamDeliveryDuringHandoff : Prop :=
  (∀ (lease : Lease) (turn : U64) (ended : Bool) (latest retained cursor : U64),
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
        else r = .Replaced ⦄) ∧
  (∀ (prev next now grace latest retained cursor : U64),
    prev.val < next.val →
    retained.val ≤ latest.val →
    latest.val - retained.val ≤ cursor.val →
    cursor.val ≤ latest.val →
    (do
      let (ok_, handed) ← Lease.attach (.Attached prev 0#u64) next now grace
      let endedLease ← Lease.finish handed
      let forNew ← delivery endedLease next true latest retained cursor
      let forOld ← delivery endedLease prev true latest retained cursor
      ok (ok_, forNew, forOld)) ⦃ r =>
        r.1 = true ∧
        (∃ start, r.2.1 = .Finish start ∧ start.val ≤ retained.val ∧
          cursor.val + (retained.val - start.val) = latest.val) ∧
        r.2.2 = .Replaced ⦄)

end rules.web
