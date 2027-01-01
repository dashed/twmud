import Claims.Authority
open Aeneas Aeneas.Std Result

/-! One canonical offline name under the directory lock. The Spock actions describe
whole files. The adapter supplies the observed equality of the source and current
bytes and an independently allocated world revision to the translated Rust. -/

namespace model.authority

inductive DiskVersion where
  | Absent | V1 | V2 | V3 | Unreadable
  deriving DecidableEq

inductive Reply where
  | Idle | Installed | Refused | Unchanged | Published | Uncertain
  deriving DecidableEq

inductive Retry where
  | NoRetry | SameV2 | ReturnedV3 | RetiredV2
  deriving DecidableEq

inductive Act where
  | reopen | create_v1 | replace_from_v1_to_v2 | replace_stale_v1
  | replace_current_v2 | replace_from_v2_to_v3 | disk_unreadable | disk_readable_v2
  | fail_before | fail_after | uncertain_old | uncertain_new | retry

structure State where
  disk : DiskVersion
  highest : Nat
  cached : Bool
  regressed : Bool
  reply : Reply
  retry : Retry

namespace State

def init : State := ⟨.Absent, 0, false, false, .Idle, .NoRetry⟩

def enabled (s : State) : Act → Prop
  | .reopen => s.disk ≠ .Unreadable
  | .disk_unreadable | .fail_before | .fail_after | .uncertain_old | .uncertain_new => s.disk = .V2
  | .disk_readable_v2 => s.disk = .Unreadable
  | .retry => s.disk ≠ .Unreadable ∧ s.retry ≠ .NoRetry
  | _ => True

def result (s : State) (reply : Reply) (retry : Retry) : State := { s with reply, retry }

def publish (s : State) (disk : DiskVersion) (n : Nat) : State :=
  ⟨disk, max s.highest n, true, s.regressed || decide (s.highest > n), .Installed, .NoRetry⟩

/-- Fixed transitions in spec/offline_authority.spock, including the reply. -/
def step (s : State) : Act → State
  | .reopen => { s.result .Idle .NoRetry with cached := false }
  | .create_v1 => if s.disk = .Absent then s.publish .V1 1 else s.result .Refused .NoRetry
  | .replace_from_v1_to_v2 => if s.disk = .V1 then s.publish .V2 2 else s.result .Refused .NoRetry
  | .replace_stale_v1 => if s.disk = .V1 then s.publish .V1 1 else s.result .Refused .NoRetry
  | .replace_current_v2 => if s.disk = .V2 then s.publish .V2 2 else s.result .Refused .NoRetry
  | .replace_from_v2_to_v3 =>
      if s.disk = .V2 then s.publish .V3 3
      else if s.disk = .Unreadable then s.result .Refused .SameV2 else s.result .Refused .NoRetry
  | .disk_unreadable => { s.result .Idle .NoRetry with disk := .Unreadable }
  | .disk_readable_v2 => { s with disk := .V2, reply := .Idle }
  | .fail_before => s.result .Unchanged .SameV2
  | .fail_after => (s.publish .V3 3).result .Published .ReturnedV3
  | .uncertain_old => { s.result .Uncertain .RetiredV2 with cached := true }
  | .uncertain_new => (s.publish .V3 3).result .Uncertain .RetiredV2
  | .retry => if s.retry = .RetiredV2 then s.result .Refused .NoRetry else s.publish .V3 3

end State
end model.authority

namespace rules.install.authority
open model.authority

/-- A returned V2 → V3 save has both a Rust draft and a source for the next disk comparison. -/
structure Held where
  draft : Draft
  source : DiskVersion

structure Game where
  disk : DiskVersion
  version : FileVersion
  held : Option Held
  highest : Nat
  regressed : Bool

def Game.start : Game := ⟨.Absent, .Absent 0#u64, none, 0, false⟩

def observe (disk source : DiskVersion) : DiskState :=
  match disk with
  | .Absent => .Absent
  | .Unreadable => .Unknown
  | d => if d = source then .MatchesExpected else .Different

def cached : FileVersion → Bool
  | .Absent _ => false
  | .Revision _ => true

/-- Check the actual draft, its source, and what the writer can read on retry.
Only a distinct revision can retire an ambiguous attempt whose original bytes
are still on disk. -/
def retained (g : Game) : Retry → Prop
  | .NoRetry => g.held = none
  | .SameV2 => g.held = some ⟨.Offline g.version .Replace, .V2⟩ ∧
      (g.disk = .V2 ∨ g.disk = .Unreadable)
  | .ReturnedV3 => g.held = some ⟨.Offline g.version .Replace, .V3⟩ ∧ g.disk = .V3
  | .RetiredV2 => ∃ old, old ≠ g.version ∧ g.held = some ⟨.Offline old .Replace, .V2⟩

structure Shows (s : State) (g : Game) : Prop where
  disk : s.disk = g.disk
  highest : s.highest = g.highest
  cached : s.cached = authority.cached g.version
  regressed : s.regressed = g.regressed
  retry : retained g s.retry

def Game.May (g : Game) : Act → Prop
  | .reopen => g.disk ≠ .Unreadable
  | .disk_unreadable | .fail_before | .fail_after | .uncertain_old | .uncertain_new => g.disk = .V2
  | .disk_readable_v2 => g.disk = .Unreadable
  | .retry => g.disk ≠ .Unreadable ∧ g.held ≠ none
  | _ => True

inductive Write where
  | success | beforeSwap | afterSwap | unknown (changed : Bool)

def Game.written (g : Game) (next : U64) (disk : DiskVersion) (n : Nat) : Game :=
  ⟨disk, .Revision next, none, max g.highest n, g.regressed || decide (g.highest > n)⟩

/-- The disk read is relative to the draft's origin. Only a known publication
also changes its source bytes. next is supplied by the world's allocator. -/
def Game.attempt (g : Game) (next : U64) (d : Held) (target : DiskVersion) (n : Nat)
    (write : Write) (keepRefusal : Bool := false) : Result (Reply × Game) := do
  let allowed ← is_current true true d.draft
    (.Offline true g.version (observe g.disk d.source))
  if allowed then
    let published := g.written next target n
    match write with
    | .success => ok (.Installed, published)
    | .beforeSwap =>
        let back ← after_attempt d.draft .Unchanged
        ok (.Unchanged, { g with held := some ⟨back, d.source⟩ })
    | .afterSwap =>
        let back ← after_attempt d.draft (.Published published.version none)
        ok (.Published, { published with held := some ⟨back, target⟩ })
    | .unknown changed =>
        let back ← after_attempt d.draft .Uncertain
        let actual := if changed then published else { g with version := .Revision next }
        ok (.Uncertain, { actual with held := some ⟨back, d.source⟩ })
  else
    let back ← after_attempt d.draft .Unchanged
    ok (.Refused, { g with held := if keepRefusal then some ⟨back, d.source⟩ else none })

def Game.fromFile (g : Game) (source : DiskVersion) : Held :=
  ⟨.Offline g.version .Replace, source⟩

def Game.does (g : Game) (next : U64) : Act → Result (Reply × Game)
  | .reopen => ok (.Idle, { g with version := .Absent 0#u64, held := none })
  | .create_v1 => g.attempt next ⟨.Offline g.version .CreateIfAbsent, .Absent⟩ .V1 1 .success
  | .replace_from_v1_to_v2 => g.attempt next (g.fromFile .V1) .V2 2 .success
  | .replace_stale_v1 => g.attempt next (g.fromFile .V1) .V1 1 .success
  | .replace_current_v2 => g.attempt next (g.fromFile .V2) .V2 2 .success
  | .replace_from_v2_to_v3 =>
      g.attempt next (g.fromFile .V2) .V3 3 .success (decide (g.disk = .Unreadable))
  | .disk_unreadable => ok (.Idle, { g with disk := .Unreadable, held := none })
  | .disk_readable_v2 => ok (.Idle, { g with disk := .V2 })
  | .fail_before => g.attempt next (g.fromFile .V2) .V3 3 .beforeSwap
  | .fail_after => g.attempt next (g.fromFile .V2) .V3 3 .afterSwap
  | .uncertain_old => g.attempt next (g.fromFile .V2) .V3 3 (.unknown false)
  | .uncertain_new => g.attempt next (g.fromFile .V2) .V3 3 (.unknown true)
  | .retry => match g.held with
    | some returned => g.attempt next returned .V3 3 .success
    | none => .fail .panic

/-- An inductive simulation for every related state, including the initial
pair. Enabled actions agree both ways. The very reply returned to the caller
must equal the model reply and the returned draft must support the next step. -/
def EachStepIsOneOfTheModel : Prop :=
  Shows .init .start ∧ ∀ s g, Shows s g → ∀ act,
    (g.May act ↔ s.enabled act) ∧
    ∀ next, g.version ≠ .Revision next → g.May act →
      ∃ g', g.does next act = ok ((s.step act).reply, g') ∧ Shows (s.step act) g'

def reopened : Game := ⟨.V2, .Absent 0#u64, none, 2, false⟩

def reachReopened : Result (Reply × Game) := do
  let (one, first) ← Game.start.does 1#u64 .create_v1
  let (two, second) ← first.does 2#u64 .replace_from_v1_to_v2
  if one = .Installed ∧ two = .Installed then second.does 3#u64 .reopen
  else .fail .panic

/-- A reachable, empty cache over readable V2. Both drafts have the same
revision as the world. The only differing input to is_current is the observed
file. Check the actual results and resulting files as well as that decision. -/
def ReopenUsesTheFile : Prop :=
  reachReopened = ok (.Idle, reopened) ∧
  ∀ next,
    reopened.does next .replace_stale_v1 = ok (.Refused, reopened) ∧
    reopened.does next .replace_current_v2 = ok (.Installed, ⟨.V2, .Revision next, none, 2, false⟩)

end rules.install.authority
