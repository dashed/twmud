/- What the code uses of Rust's own library and Aeneas does not know: written by hand, and trusted.
A function that is not here stops the build. -/
module
public import Aeneas
public import Savefile.Types
@[expose] public section
open Aeneas Aeneas.Std Result

/-- `Vec::default`: an empty one. -/
@[rust_fun "alloc::vec::{core::default::Default<alloc::vec::Vec<@T>>}::default"]
def alloc.vec.Vec.Insts.CoreDefaultDefault.default (T : Type _) : Result (alloc.vec.Vec T) :=
  ok (alloc.vec.Vec.new T)

/-- `Option::default`: `None`. -/
@[rust_fun "core::option::{core::default::Default<core::option::Option<@T>>}::default"]
def core.option.Option.Insts.CoreDefaultDefault.default (T : Type _) : Result (Option T) :=
  ok none

/-- `Option::clone`: a copy of what is in it. -/
@[rust_fun "core::option::{core::clone::Clone<core::option::Option<@T>>}::clone"]
def core.option.Option.Insts.CoreCloneClone.clone {T : Type _} (clone : core.clone.Clone T) :
    Option T → Result (Option T)
  | none => ok none
  | some x => do
    let y ← clone.clone x
    ok (some y)
