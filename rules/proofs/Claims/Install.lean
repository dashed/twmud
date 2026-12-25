import Rules.Funs
open Aeneas Aeneas.Std Result

/-! A save is never lost and never half, whenever the program is killed, whenever the power is lost, and
whatever the disk refuses. This is about the Rust code. The C++ server has the same steps, by code of its own,
which tests hold against `spec/install.spock`. It leaves the flushes out when it saves because of experience.

`install` is the Rust function. What it works on is written here: a disk, as `rules::install` and
`spec/install.spock` say that it is. Nobody can prove that a real one is like this. In particular:

- What was flushed stays.
- After a loss of power a name is one of those that it was since its folder was flushed. A folder whose flush
  has failed is flushed by the next one that goes well. For a file that is not assumed.

What cannot happen here: that a player deletes the character; and that there is a NAME.bak or a crash save. -/

namespace rules.install

/-- One file that `install` has made. -/
structure File where
  /-- What was to be written into it. -/
  save : List U8
  /-- Whoever looks finds all of that in it. -/
  whole : Bool
  /-- All of that has reached the disk. -/
  flushed : Bool
  /-- A flush has failed. The system can have lost what it could not write, and still say that the next flush of
  this file went well. -/
  lost : Bool

/-- What an operation of the disk does. Nobody knows before. -/
inductive Chance where
  /-- It is done, and the program hears so. -/
  | well
  /-- The program hears that it failed, and it is done all the same. -/
  | done
  /-- The program hears that it failed, and it is done in part: each operation says what that is. -/
  | partly
  /-- It is not done. -/
  | failed

/-- Where the new file is made. -/
inductive Beside where
  /-- NAME.tmp: a server does this. `tw` reads it, if there is no NAME. -/
  | tmp
  /-- NAME.mended: `tw` does this with a save that it has read. Nobody reads it. -/
  | mended

/-- The files of one character. -/
structure Machine where
  /-- All that were ever made, in this order. A name says which of them it is. -/
  files : List File
  /-- NAME, which a login reads. -/
  live : Option Nat
  tmp : Option Nat
  mended : Option Nat
  /-- What the names may be after a loss of power: all that they were since the folder was flushed. -/
  live_may : List (Option Nat)
  tmp_may : List (Option Nat)
  /-- What the next operations do. After them the program is killed: nothing more is done. -/
  chances : List Chance

/-- One operation, which does `change` if it is done, and `part` if it is done in part. -/
def Machine.operation (m : Machine) (change : Machine → Machine) (part : Machine → Machine := id) :
    Result (core.result.Result Unit Unit × Machine) :=
  match m.chances with
  | [] => ok (.Err (), m)
  | .well :: next => ok (.Ok (), change { m with chances := next })
  | .done :: next => ok (.Err (), change { m with chances := next })
  | .partly :: next => ok (.Err (), part { m with chances := next })
  | .failed :: next => ok (.Err (), { m with chances := next })

def Machine.new (m : Machine) : Beside → Option Nat
  | .tmp => m.tmp
  | .mended => m.mended

/-- The name of the new file is this one now, or none. -/
def Machine.set_new (m : Machine) (at' : Beside) (is : Option Nat) : Machine :=
  match at' with
  | .tmp => { m with tmp := is, tmp_may := is :: m.tmp_may }
  | .mended => { m with mended := is }

/-- The new file becomes this. -/
def Machine.change_new (m : Machine) (at' : Beside) (change : File → File) : Machine :=
  match m.new at' with
  | none => m
  | some n => { m with files := m.files.modify n change }

/-- What the five operations do. -/
def disk (at' : Beside) : Disk Machine Unit where
  /- One that is there is taken away first. -/
  create m := m.operation (fun m =>
      ({ m.set_new at' none with
        files := m.files ++ [{ save := [], whole := false, flushed := false, lost := false }] } : Machine).set_new
        at' (some m.files.length))
    fun m => m.set_new at' none
  /- Some of the bytes are there, or all but it says that it failed. -/
  write m save := m.operation (fun m =>
      m.change_new at' fun _ => { save := save.val, whole := true, flushed := false, lost := false })
    fun m => m.change_new at' fun f => { f with whole := false, flushed := false }
  flush m := m.operation (fun m => m.change_new at' fun f => { f with flushed := f.flushed || f.whole && !f.lost })
    fun m => m.change_new at' fun f => { f with lost := true }
  swap m := match m.new at' with
    | none => ok (.Err (), m)
    | some n => m.operation fun m => { m.set_new at' none with live := some n, live_may := some n :: m.live_may }
  flush_folder m := m.operation fun m => { m with live_may := [m.live], tmp_may := [m.tmp] }

/-- What a loss of power leaves of a file. -/
def File.Left (before after : File) : Prop :=
  after.save = before.save ∧ (before.flushed → after.whole) ∧ (after.whole → before.whole) ∧
  after.flushed = after.whole ∧ after.lost = false

/-- The program has ended, and another one can begin. -/
inductive Stops : Machine → Machine → Prop
  /-- What was done is done. -/
  | killed (m chances) : Stops m { m with chances }
  /-- NAME.mended can be anything. -/
  | power_lost (m chances files live tmp mended) (left : List.Forall₂ File.Left m.files files)
      (is : live ∈ m.live_may) (is' : tmp ∈ m.tmp_may) :
      Stops m { files, live, tmp, mended, live_may := [live], tmp_may := [tmp], chances }

/-- All that can happen, any number of times and in any order. `told` is the file of the last save of which
somebody was told that it is in place. -/
inductive Happens : Machine → Option Nat → Prop
  /-- Nobody has played yet. -/
  | new (chances) :
      Happens { files := [], live := none, tmp := none, mended := none, live_may := [none], tmp_may := [none], chances }
        none
  /-- A server saves, or `tw` puts a save in place that it has read. -/
  | installed {m told at' save m'} (_ : Happens m told) (_ : install (disk at') m save = ok (.Ok (), m')) :
      Happens m' m'.live
  | failed {m told at' save why m'} (_ : Happens m told) (_ : install (disk at') m save = ok (.Err why, m')) :
      Happens m' told
  /-- The program ends, or it is killed, or the power is lost. -/
  | stops {m told m'} (_ : Happens m told) (_ : Stops m m') : Happens m' told
  /-- `tw` takes NAME.tmp away. -/
  | cleared {m told} (_ : Happens m told) : Happens { m with tmp := none, tmp_may := none :: m.tmp_may } told

/-- At any moment: if there is a NAME, then it has all the bytes of a save. It is the last save of which somebody
was told that it is in place, or a later one. -/
def ThereIsAlwaysAWholeSave : Prop := ∀ m told, Happens m told →
  (∀ n, m.live = some n → ∃ file, m.files[n]? = some file ∧ file.whole) ∧
  ∀ last, told = some last → ∃ n, m.live = some n ∧ last ≤ n

/-- Whoever is told that a save is in place can rely on it: NAME has its bytes, and a loss of power changes nothing
of that. -/
def InstalledIsTrue : Prop := ∀ m told at' save m', Happens m told → install (disk at') m save = ok (.Ok (), m') →
  ∃ n file, m'.live = some n ∧ m'.files[n]? = some file ∧ file.save = save.val ∧ file.whole ∧ file.flushed ∧
    m'.live_may = [some n]

/-- Whoever hears that it failed is told how far it came: up to the flush NAME is the last save, as it was. After
that it is one of the two, with all its bytes. -/
def FailedSaysHowFar : Prop := ∀ m told at' save why m', Happens m told →
  install (disk at') m save = ok (.Err why, m') →
  m'.live = m.live ∨ (why.step = .Swap ∨ why.step = .FlushFolder) ∧
    ∃ n file, m'.live = some n ∧ m'.files[n]? = some file ∧ file.save = save.val ∧ file.whole

/-- While `tw` puts a save in place that it has read, the file that it comes from stays as it was. So a kill loses
nothing: the next start finds it again. -/
def WhatIsReadStays : Prop := ∀ (m : Machine) save said (m' : Machine), install (disk .mended) m save = ok (said, m') →
  m'.tmp = m.tmp ∧ ∀ (n : Nat) file, m.files[n]? = some file → m'.files[n]? = some file

/-- What `tw` finds where a name is. -/
def Finds (m : Machine) (which : Option Nat) (found : recovery.Found) : Prop :=
  match which.bind (m.files[·]?) with
  | none => found = .Absent
  | some file => if file.whole then found = .Exact else found = .Cut ∨ found = .Damaged

/-- What `tw` finds of this character, before it starts a server. There can be a copy of a god's save, or a
NAME.mended. -/
structure FindsAll (m : Machine) (files : recovery.Files) : Prop where
  live : Finds m m.live files.live.found
  tmp : Finds m m.tmp files.tmp.found
  bak : files.bak.found = .Absent
  crash : files.crash = .Absent

/-- Where there is a save, `tw` finds that the character can play: with NAME as it is. If there has never been one,
it is the save that was on its way, but only if that has all its bytes. -/
def TheRestIsFinished : Prop := ∀ m told files, Happens m told → FindsAll m files →
  ∃ plan, recovery.plan files = ok plan ∧
    (m.live ≠ none → plan.restored = .Nothing ∧ plan.outcome = .Readable) ∧
    (m.live = none → (plan.restored = .Tmp ↔ files.tmp.found = .Exact) ∧
      (files.tmp.found = .Exact → plan.outcome = .Readable))

/-- And `install` has an answer. -/
def AlwaysAnswers : Prop := ∀ m at' save, ∃ x, install (disk at') m save = ok x

end rules.install
