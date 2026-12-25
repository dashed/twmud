import Proofs.EffectsFlags
open Aeneas Aeneas.Std Result WP
open rules.table (answer)

/-! The numbers of a character: there is always an answer, and the order of the changes does not matter.

Each change is one step on the numbers, `Numbers.next`. Two of them can change places, so a list of them
can be in any order. -/

namespace rules.effects.numbers

/-! ## Strength -/

theorem Strength.up_is (s : Strength) : ∃ s', s.up = ok s' := by
  have : s.up ⦃ _ => True ⦄ := by
    unfold Strength.up
    split
    · split
      · obtain ⟨i, h, -⟩ := answer (I16.add_spec (x := s.percent) (y := 10#i16) (by scalar_tac) (by scalar_tac))
        simp [h]
      · split
        · obtain ⟨i, h, -⟩ := answer (I8.add_spec (x := s.points) (y := 1#i8) (by scalar_tac) (by scalar_tac))
          simp [h]
        · simp
    · split
      · obtain ⟨i, h, -⟩ := answer (I8.add_spec (x := s.points) (y := 1#i8) (by scalar_tac) (by scalar_tac))
        simp [h]
      · simp
  obtain ⟨r, h, -⟩ := answer this
  exact ⟨r, h⟩

theorem Strength.down_is (s : Strength) : ∃ s', s.down = ok s' := by
  have : s.down ⦃ _ => True ⦄ := by
    unfold Strength.down
    split
    · split
      · obtain ⟨i, h, -⟩ := answer (I16.sub_spec (x := s.percent) (y := 10#i16) (by scalar_tac) (by scalar_tac))
        simp [h]
      · split
        · obtain ⟨i, h, -⟩ := answer (I8.sub_spec (x := s.points) (y := 1#i8) (by scalar_tac) (by scalar_tac))
          simp [h]
        · simp
    · split
      · obtain ⟨i, h, -⟩ := answer (I8.sub_spec (x := s.points) (y := 1#i8) (by scalar_tac) (by scalar_tac))
        simp [h]
      · simp
  obtain ⟨r, h, -⟩ := answer this
  exact ⟨r, h⟩

/-- However many steps, they end. -/
theorem Strength.by_is (s : Strength) (steps : I64) : ∃ s', s.by steps = ok s' := by
  have : s.by steps ⦃ _ => True ⦄ := by
    unfold Strength.by
    have ups : Strength.by_loop0 s steps ⦃ _ => True ⦄ := by
      unfold Strength.by_loop0
      apply loop.spec_decr_nat (measure := fun (_, left) => left.val.toNat) (inv := fun _ => True)
      · rintro ⟨s, left⟩ -
        unfold Strength.by_loop0.body
        by_cases h : left > 0#i64
        · obtain ⟨s', hs⟩ := s.up_is
          simp only [h, ite_true, hs, bind_ok]
          step as ⟨less, hless⟩
          scalar_tac
        · simp [h]
      · trivial
    apply spec_bind ups
    rintro ⟨s, left⟩ -
    change spec (Strength.by_loop1 s left) _
    unfold Strength.by_loop1
    apply loop.spec_decr_nat (measure := fun (_, left) => (-left.val).toNat) (inv := fun _ => True)
    · rintro ⟨s, left⟩ -
      unfold Strength.by_loop1.body
      by_cases h : left < 0#i64
      · obtain ⟨s', hs⟩ := s.down_is
        simp only [h, ite_true, hs, bind_ok]
        step as ⟨more, hmore⟩
        scalar_tac
      · simp [h]
    · trivial
  obtain ⟨r, h, -⟩ := answer this
  exact ⟨r, h⟩

/-- The steps of one change. -/
theorem steps_is (c : change.Change) : ∃ n, steps c = ok n := by
  obtain ⟨on, h⟩ := change.On.of_is c.on
  have : steps c ⦃ _ => True ⦄ := by
    unfold steps
    rw [h]
    cases on <;> simp only [bind_ok] <;> (repeat' split) <;> simp
  obtain ⟨r, h, -⟩ := answer this
  exact ⟨r, h⟩

/-! ## One step

What a change does to all but the strength, written without a look at the order in which the code does
it: it adds to some of the numbers, may turn the sex round, and may set the guild. -/

structure Step where
  dexterity : BitVec 8 := 0
  intelligence : BitVec 8 := 0
  wisdom : BitVec 8 := 0
  constitution : BitVec 8 := 0
  charisma : BitVec 8 := 0
  turns : Bool := false
  born : BitVec 64 := 0
  weight : BitVec 32 := 0
  height : BitVec 32 := 0
  more_mana : BitVec 16 := 0
  more_movement : BitVec 16 := 0
  most_hit_points : BitVec 32 := 0
  armor : BitVec 16 := 0
  hit_bonus : BitVec 16 := 0
  damage_bonus : BitVec 16 := 0
  saving_throws : Nat → BitVec 16 := fun _ => 0
  dice : BitVec 8 := 0
  sides : BitVec 8 := 0
  guild : Option I32 := none

def otherSex (sex : I8) : I8 := if sex = 1#i8 then 2#i8 else if sex = 2#i8 then 1#i8 else sex

theorem other_twice (sex : I8) : otherSex (otherSex sex) = sex := by
  unfold otherSex
  by_cases h : sex = 1#i8
  · subst h; simp
  · by_cases h' : sex = 2#i8
    · subst h'; simp
    · simp [h, h']

/-- So much more, round the ends of the type. -/
def up {ty : IScalarTy} (x : IScalar ty) (more : BitVec ty.numBits) : IScalar ty := ⟨x.bv + more⟩

theorem up_nothing {ty : IScalarTy} (x : IScalar ty) : up x 0 = x := by
  simp [up]

theorem up_swap {ty : IScalarTy} (x : IScalar ty) (a b : BitVec ty.numBits) : up (up x a) b = up (up x b) a := by
  simp only [up, BitVec.add_assoc, BitVec.add_comm a b]

def plus (a : Array I16 5#usize) (f : Nat → BitVec 16) : Array I16 5#usize :=
  Array.from (a.val.mapIdx fun i x => up x (f i)) (by simp)

theorem plus_nothing (a : Array I16 5#usize) : plus a (fun _ => 0) = a := by
  apply (Array.eq_iff _ _).mpr
  rw [plus, Array.from_val]
  apply List.ext_getElem (by simp)
  intro i h h'
  rw [List.getElem_mapIdx]
  exact up_nothing _

theorem plus_swap (a : Array I16 5#usize) (f g : Nat → BitVec 16) : plus (plus a f) g = plus (plus a g) f := by
  apply (Array.eq_iff _ _).mpr
  simp only [plus, Array.from_val]
  apply List.ext_getElem (by simp)
  intro i h h'
  simp only [List.getElem_mapIdx]
  exact up_swap _ _ _

def Step.on (s : Step) (n : Numbers) : Numbers where
  strength := n.strength
  dexterity := up n.dexterity s.dexterity
  intelligence := up n.intelligence s.intelligence
  wisdom := up n.wisdom s.wisdom
  constitution := up n.constitution s.constitution
  charisma := up n.charisma s.charisma
  sex := if s.turns then otherSex n.sex else n.sex
  born := up n.born s.born
  weight := up n.weight s.weight
  height := up n.height s.height
  more_mana := up n.more_mana s.more_mana
  more_movement := up n.more_movement s.more_movement
  most_hit_points := up n.most_hit_points s.most_hit_points
  armor := up n.armor s.armor
  hit_bonus := up n.hit_bonus s.hit_bonus
  damage_bonus := up n.damage_bonus s.damage_bonus
  saving_throws := plus n.saving_throws s.saving_throws
  dice := up n.dice s.dice
  sides := up n.sides s.sides
  guild := s.guild.getD n.guild

/-- Two steps can change places, unless both set the guild. -/
theorem Step.swap (s t : Step) (n : Numbers) (one : s.guild = none ∨ t.guild = none) :
    t.on (s.on n) = s.on (t.on n) := by
  have sexes : (if t.turns then otherSex (if s.turns then otherSex n.sex else n.sex)
      else if s.turns then otherSex n.sex else n.sex) =
      if s.turns then otherSex (if t.turns then otherSex n.sex else n.sex)
      else if t.turns then otherSex n.sex else n.sex := by
    cases s.turns <;> cases t.turns <;> rfl
  have guilds : t.guild.getD (s.guild.getD n.guild) = s.guild.getD (t.guild.getD n.guild) := by
    rcases one with h | h <;> simp [h]
  unfold Step.on
  dsimp only
  rw [sexes, guilds, plus_swap]
  congr 1 <;> exact up_swap _ _ _

end rules.effects.numbers
