import Claims.Install
import Mathlib.Data.Set.Insert
import Mathlib.Logic.Relation
open Aeneas Aeneas.Std Result

/-! A durability projection of `spec/install.spock`. Compare the states before and after each
whole attempt, kill, cleanup or loss of power. `Claims.InstallOrder` separately records and checks
the order of the translated installer's actual disk calls. -/

namespace model.install

/-- File-level state of `spec/install.spock` (`FLUSHES_FILE = true`, `FLUSHES_FOLDER = true`,
`NEW_FILE = true`, `FAILURES_COUNT = true`, `TOLD_LAST = true`, `POWER_FAILS = true`).
File `0` means absent; file `n + 1` corresponds to index `n` in `Machine.files`. -/
structure Disk where
  count : Nat
  live : Nat
  whole : Set Nat
  flushed : Set Nat
  live_may : Set Nat
  told : Nat

namespace Disk

def init : Disk :=
  { count := 0, live := 0, whole := ∅, flushed := ∅, live_may := {0}, told := 0 }

/-- Transitions on the projected fields only. These omit the stage guards, including the
requirement that a folder flush follow a swap. -/
inductive Step : Disk → Disk → Prop
  | open_ (d : Disk) :
      Step d { d with count := d.count + 1 }
  | write (d : Disk) (whole_ : Bool) :
      0 < d.count →
      Step d { d with whole := if whole_ then insert d.count d.whole else d.whole }
  | flush (d : Disk) :
      0 < d.count → d.count ∈ d.whole →
      Step d { d with flushed := insert d.count d.flushed }
  | swap (d : Disk) :
      0 < d.count → d.count ∈ d.flushed →
      Step d { d with live := d.count, live_may := insert d.count d.live_may }
  | flush_folder (d : Disk) (tell : Bool) :
      Step d { d with
        live_may := {d.live}
        told := if tell then d.live else d.told }
  | lose_power (d : Disk) (live : Nat) (whole' : Set Nat) :
      live ∈ d.live_may →
      (∀ x, x ∈ d.flushed → x ∈ whole') →
      (∀ x, x ∈ whole' → x ∈ d.whole) →
      Step d { d with
        live := live
        whole := whole'
        flushed := whole'
        live_may := {live} }

abbrev Steps : Disk → Disk → Prop := Relation.ReflTransGen Step

end Disk
end model.install

namespace rules.install

def encode : Option Nat → Nat
  | none => 0
  | some n => n + 1

/-- The `spec/install.spock` state agrees with `Machine` and `told`. -/
structure Shows (d : model.install.Disk) (m : Machine) (told : Option Nat) : Prop where
  count : d.count = m.files.length
  live : d.live = encode m.live
  told : d.told = encode told
  live_may : ∀ x, x ∈ d.live_may ↔ ∃ o ∈ m.live_may, encode o = x
  whole : ∀ x, x ∈ d.whole ↔ ∃ n file, x = n + 1 ∧ m.files[n]? = some file ∧ file.whole = true
  flushed : ∀ x, x ∈ d.flushed ↔ ∃ n file, x = n + 1 ∧ m.files[n]? = some file ∧ file.flushed = true

/-- High-level events on the machine running translated `rules::install::install`. -/
inductive Event where
  | writeSave (at' : Beside) (save : Slice U8)
  | stops (after : Machine)
  | cleared

/-- Execute one event on `(m, told)` using translated `install`. -/
def Event.does (ev : Event) (m : Machine) (told : Option Nat) (m' : Machine) (told' : Option Nat) :
    Prop :=
  match ev with
  | .writeSave at' save =>
      (rules.install.install (disk at') m save = ok (.Ok (), m') ∧ told' = m'.live) ∨
      (∃ why, rules.install.install (disk at') m save = ok (.Err why, m') ∧ told' = told)
  | .stops after => Stops m after ∧ m' = after ∧ told' = told
  | .cleared => m' = { m with tmp := none, tmp_may := none :: m.tmp_may } ∧ told' = told

/-- The Rust `install` machine and `model.install.Disk` stepping side by side since start. -/
inductive Alongside : Machine → Option Nat → model.install.Disk → Prop
  | start (chances : List Chance) :
      Alongside
        { files := [], live := none, tmp := none, mended := none,
          live_may := [none], tmp_may := [none], chances }
        none .init
  | step {m told d m' told' d'} {ev : Event} :
      Alongside m told d → ev.does m told m' told' →
      model.install.Disk.Steps d d' → Shows d' m' told' →
      Alongside m' told' d'

/-- Each event has some path through the durability projection preserving `Shows`. An event
can include all five calls. The path need not describe their order. -/
def EachStepIsOneOfTheModel : Prop :=
  ∀ m told d, Alongside m told d →
    Shows d m told ∧
    ∀ (ev : Event) m' told', ev.does m told m' told' →
      ∃ d', model.install.Disk.Steps d d' ∧ Shows d' m' told'

end rules.install
