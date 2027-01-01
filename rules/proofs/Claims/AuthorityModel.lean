import Claims.Authority
open Aeneas Aeneas.Std Result

/-! `spec/offline_authority.spock` in Lean, and the L6 step-by-step refinement connecting
translated `rules::install::authority::{is_current, after_attempt}` to `model.authority.State`
across world reopenings and unreadable disks. -/

namespace model.authority

inductive DiskVersion where
  | Absent
  | V1
  | V2
  | V3
  | Unreadable
  deriving DecidableEq

inductive CachedDigest where
  | Unknown
  | KnownV1
  | KnownV2
  | KnownV3
  deriving DecidableEq

structure State where
  disk : DiskVersion
  highest : Nat
  cached : CachedDigest
  regressed : Bool

namespace State

def init : State :=
  { disk := .Absent, highest := 0, cached := .Unknown, regressed := false }

def reopen (s after : State) : Prop :=
  s.disk ≠ .Unreadable ∧ after = { s with cached := .Unknown }

def create_v1 (s after : State) : Prop :=
  if s.disk = .Absent then
    after = { disk := .V1, highest := 1, cached := .KnownV1, regressed := s.regressed }
  else
    after = s

def replace_from_v1_to_v2 (s after : State) : Prop :=
  if s.disk = .V1 then
    after = {
      disk := .V2
      highest := if s.highest < 2 then 2 else s.highest
      cached := .KnownV2
      regressed := s.regressed || decide (s.highest > 2)
    }
  else
    after = s

def replace_stale_v1 (s after : State) : Prop :=
  if s.disk = .V1 then
    after = {
      disk := .V1
      highest := s.highest
      cached := .KnownV1
      regressed := s.regressed || decide (s.highest > 1)
    }
  else
    after = s

def replace_from_v2_to_v3 (s after : State) : Prop :=
  if s.disk = .V2 then
    after = { disk := .V3, highest := 3, cached := .KnownV3, regressed := s.regressed }
  else
    after = s

def disk_unreadable (s after : State) : Prop :=
  s.disk = .V2 ∧ after = { s with disk := .Unreadable }

def disk_readable_v2 (s after : State) : Prop :=
  s.disk = .Unreadable ∧ after = { s with disk := .V2 }

end State
end model.authority

namespace rules.install.authority
open model.authority (DiskVersion CachedDigest)

/-- Production adapter state around `rules::install::authority`: durable file on disk,
monotonic watermark, in-memory cached digest (cleared on reopen), and regression flag. -/
structure Game where
  disk : DiskVersion
  highest : Nat
  cached : CachedDigest
  regressed : Bool

def Game.start : Game :=
  { disk := .Absent, highest := 0, cached := .Unknown, regressed := false }

inductive Act where
  | reopen
  | create_v1
  | replace_from_v1_to_v2
  | replace_stale_v1
  | replace_from_v2_to_v3
  | disk_unreadable
  | disk_readable_v2

def Game.May (g : Game) : Act → Prop
  | .reopen => g.disk ≠ .Unreadable
  | .create_v1 => True
  | .replace_from_v1_to_v2 => True
  | .replace_stale_v1 => True
  | .replace_from_v2_to_v3 => True
  | .disk_unreadable => g.disk = .V2
  | .disk_readable_v2 => g.disk = .Unreadable

/-- File version encoded for a durable disk version (for an unreadable disk, the stale
in-memory version may match the draft while `DiskState` is `.Unknown`). -/
def diskVersionOf (fallback : FileVersion) : DiskVersion → FileVersion
  | .Absent => .Absent 0#u64
  | .V1 => .Revision 1#u64
  | .V2 => .Revision 2#u64
  | .V3 => .Revision 3#u64
  | .Unreadable => fallback

/-- On-disk observation under the directory lock against the draft's expected source version. -/
def observe (disk expected : DiskVersion) : DiskState :=
  match disk with
  | .Absent => .Absent
  | .Unreadable => .Unknown
  | d => if d = expected then .MatchesExpected else .Different

/-- Execute one step using translated `is_current` and `after_attempt`. -/
def Game.does (g : Game) : Act → Result (Bool × Game)
  | .reopen => ok (true, { g with cached := .Unknown })
  | .create_v1 => do
      let draft : Draft := .Offline (.Absent 0#u64) .CreateIfAbsent
      let current : Current := .Offline true (diskVersionOf (.Absent 0#u64) g.disk) (observe g.disk .Absent)
      let allowed ← is_current true true draft current
      if allowed then
        let _ ← after_attempt draft (.Published (.Revision 1#u64) none)
        ok (true, { disk := .V1, highest := 1, cached := .KnownV1, regressed := g.regressed })
      else
        let _ ← after_attempt draft .Unchanged
        ok (false, g)
  | .replace_from_v1_to_v2 => do
      let draft : Draft := .Offline (.Revision 1#u64) .Replace
      let current : Current := .Offline true (diskVersionOf (.Revision 1#u64) g.disk) (observe g.disk .V1)
      let allowed ← is_current true true draft current
      if allowed then
        let _ ← after_attempt draft (.Published (.Revision 2#u64) none)
        ok (true, {
          disk := .V2
          highest := if g.highest < 2 then 2 else g.highest
          cached := .KnownV2
          regressed := g.regressed || decide (g.highest > 2)
        })
      else
        let _ ← after_attempt draft .Unchanged
        ok (false, g)
  | .replace_stale_v1 => do
      let draft : Draft := .Offline (.Revision 1#u64) .Replace
      let current : Current := .Offline true (diskVersionOf (.Revision 1#u64) g.disk) (observe g.disk .V1)
      let allowed ← is_current true true draft current
      if allowed then
        let _ ← after_attempt draft (.Published (.Revision 1#u64) none)
        ok (true, {
          disk := .V1
          highest := g.highest
          cached := .KnownV1
          regressed := g.regressed || decide (g.highest > 1)
        })
      else
        let _ ← after_attempt draft .Unchanged
        ok (false, g)
  | .replace_from_v2_to_v3 => do
      let draft : Draft := .Offline (.Revision 2#u64) .Replace
      let current : Current := .Offline true (diskVersionOf (.Revision 2#u64) g.disk) (observe g.disk .V2)
      let allowed ← is_current true true draft current
      if allowed then
        let _ ← after_attempt draft (.Published (.Revision 3#u64) none)
        ok (true, { disk := .V3, highest := 3, cached := .KnownV3, regressed := g.regressed })
      else
        let _ ← after_attempt draft .Unchanged
        ok (false, g)
  | .disk_unreadable => ok (true, { g with disk := .Unreadable })
  | .disk_readable_v2 => ok (true, { g with disk := .V2 })

structure Shows (s : model.authority.State) (g : Game) : Prop where
  disk : s.disk = g.disk
  highest : s.highest = g.highest
  cached : s.cached = g.cached
  regressed : s.regressed = g.regressed

def Act.Is (act : Act) (s after : model.authority.State) : Prop :=
  match act with
  | .reopen => s.reopen after
  | .create_v1 => s.create_v1 after
  | .replace_from_v1_to_v2 => s.replace_from_v1_to_v2 after
  | .replace_stale_v1 => s.replace_stale_v1 after
  | .replace_from_v2_to_v3 => s.replace_from_v2_to_v3 after
  | .disk_unreadable => s.disk_unreadable after
  | .disk_readable_v2 => s.disk_readable_v2 after

inductive Alongside : List (Act × Bool) → Game → model.authority.State → Prop
  | start : Alongside [] Game.start .init
  | step {done g s act allowed g' s'} :
      Alongside done g s → g.May act → g.does act = ok (allowed, g') →
      act.Is s s' → Shows s' g' → Alongside (done ++ [(act, allowed)]) g' s'

/-- L6 refinement: every step of the offline-save authority adapter backed by translated
`rules::install::authority` matches `spec/offline_authority.spock` step for step. -/
def EachStepIsOneOfTheModel : Prop :=
  ∀ done g s, Alongside done g s →
    Shows s g ∧
    ∀ act, g.May act → ∃ allowed g' s',
      g.does act = ok (allowed, g') ∧ act.Is s s' ∧ Shows s' g'

end rules.install.authority
