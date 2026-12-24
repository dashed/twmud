import Savefile.Funs
open Aeneas Aeneas.Std Result

/-! What there can be in a save, and that it comes back from its file as it was.

Numbers may be anything. For the rest there are rules, and in Rust nobody can go round them: what they
are about is private to the crate, and `MadeWhole` says that what the crate makes keeps them.

What is assumed: the proofs know nothing of memory running out. A file has at most 16 MiB: of a save that
needs more there is none, and `write` says so. -/

namespace savefile

/-- A text is not too long, and has no 0 in it: that would end it. -/
def Fits (most : Nat) (text : List U8) : Prop := text.length ≤ most ∧ ∀ b ∈ text, b ≠ 0#u8

/-- There are at most 490 skills, and the last one is not nothing. -/
def Skills.Valid (t : record.Skills) : Prop := t.val.length ≤ 490 ∧
  ∀ k, t.val.getLast? = some k → ¬ (k.learned = 0#u8 ∧ k.recognised = false)

/-- There may be as many effects as Rust can count: in fact fewer, as each needs some bytes. -/
def Effects.Valid (t : record.Effects) : Prop := t.val.length < Usize.max

def Names.Valid (t : record.Names) : Prop := Fits 4095 t.name.val ∧ Fits 4095 t.short_description.val ∧
  Fits 4095 t.description.val ∧ Fits 4095 t.title.val

def Poofs.Valid (t : record.Poofs) : Prop := Fits 255 t.arrival.val ∧ Fits 255 t.departure.val

def Character.Valid (t : record.Character) : Prop := Names.Valid t.names ∧ Fits 255 t.password.val ∧
  Skills.Valid t.skills ∧ Effects.Valid t.effects ∧ Poofs.Valid t.poofs ∧ Fits 255 t.prompt.val ∧
  Fits 255 t.host.val

def Item.Valid (t : record.Item) : Prop := Fits 4095 t.name.val ∧ Fits 4095 t.short_description.val ∧
  Fits 4095 t.description.val ∧ Fits 4095 t.action_description.val

/-- The item with so many before it is in one of those, if it is in any. -/
def Goes (before : Nat) (h : items.Holder items.ItemIndex) : Prop := ∀ i, h = .In i → i.val < before

abbrev Entry := items.Holder items.ItemIndex × record.Item

def Entries.Valid (l : List Entry) : Prop := ∀ k, ∀ h : k < l.length, Goes k l[k].1 ∧ Item.Valid l[k].2

/-- There are no more items than the file can count. -/
def Items.Valid (t : items.Items) : Prop := t.val.length ≤ 32767 ∧ Entries.Valid t.val

/-- An alias has a word, which is not `!` alone, and a line. -/
def Alias.Valid (a : record.Alias) : Prop := Fits 255 a.word.val ∧ Fits 255 a.line.val ∧
  a.word.val ≠ [] ∧ a.word.val ≠ [33#u8] ∧ a.line.val ≠ []

def Aliases.Valid (t : record.Aliases) : Prop := t.val.length ≤ 20 ∧ ∀ a ∈ t.val, Alias.Valid a

def Save.Valid (s : Save) : Prop :=
  Character.Valid s.character ∧ Items.Valid s.items ∧ Aliases.Valid s.aliases

/-- A save with at most 1,000 items and 1,000 effects has a file, however long the texts are. -/
def write.HasAFile : Prop := ∀ save, Save.Valid save → save.items.val.length ≤ 1000 →
  save.character.effects.val.length ≤ 1000 → ∃ file, write.write save = ok (.Ok file)

/-- What is written of a save is read as that same save, and there is nothing to say of the file. -/
def write.ComesBackAsItWas : Prop := ∀ save, Save.Valid save → ∃ answer, write.write save = ok answer ∧
  ∀ file, answer = .Ok file →
    read.read (alloc.vec.Vec.deref file) = ok (.Ok (save, alloc.vec.Vec.new note.Note))

/-- If there is nothing to say of a file, then what is written of the save in it is that file again. -/
def read.ExactIsTheSameFile : Prop := ∀ file save notes, read.read file = ok (.Ok (save, notes)) →
  notes.val = [] → ∃ again, write.write save = ok (.Ok again) ∧ again.val = file.val

/-- Whatever there is in a file, the save that is read from it keeps the rules. -/
def read.GivesAWholeSave : Prop := ∀ file save notes, read.read file = ok (.Ok (save, notes)) → Save.Valid save

/-- Whoever makes a part of a save gets one that keeps the rules, or none: a new save, a text as it is or
cut, the skills, an alias, one more alias, and one more item. -/
structure MadeWhole : Prop where
  a_save : ∃ save, Save.Insts.CoreDefaultDefault.default = ok save ∧ Save.Valid save
  a_text : ∀ most (bytes : alloc.vec.Vec U8), ∃ answer,
    text.Bounded.new most (core.convert.IntoFrom (core.convert.FromSame (alloc.vec.Vec U8))) bytes = ok answer ∧
      ∀ it, answer = .Ok it → it.val = bytes.val ∧ Fits most.val it.val
  a_cut_text : ∀ (most : Usize) bytes, ∃ it lost,
    text.Bounded.cut most bytes = ok (it, lost) ∧ Fits most.val it.val
  the_skills : ∀ all, ∃ skills, record.Skills.new all = ok skills ∧ Skills.Valid skills
  an_alias : ∀ word line, Fits 255 word.val → Fits 255 line.val → ∃ answer,
    record.Alias.new word line = ok answer ∧ ∀ a, answer = some a → Alias.Valid a
  one_more_alias : ∀ aliases a, Aliases.Valid aliases → Alias.Valid a → ∃ answer aliases',
    record.Aliases.add aliases a = ok (answer, aliases') ∧ Aliases.Valid aliases'
  one_more_item : ∀ its holder item, Items.Valid its → Item.Valid item → ∃ answer its',
    items.Items.add its holder item = ok (answer, its') ∧ Items.Valid its'

end savefile
