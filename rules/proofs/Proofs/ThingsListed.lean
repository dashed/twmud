import Proofs.ThingsGoing
open Aeneas Aeneas.Std Result WP

/-! What holds in the middle of a list of what is in some places: here only the lists, without the code. -/

namespace rules.things
open rules.handles rules.within

/-- The things on a list. -/
def names (l : List Listed) : List Birth := l.map (·.thing)

/-- What is in a place itself, with what the list says of where it is. -/
def there (w : Within) (h : Holder) (place : At) : List Listed := (w.list h).map fun b => ⟨b, place⟩

theorem names_there (w : Within) (h : Holder) (place : At) : names (there w h place) = w.list h := by
  simp [names, there, Function.comp_def]

variable {w : Within} {most : Nat} {places : List Holder} {opens : Birth → Prop}

/-- Once a list says where something is, that stays so when the list gets longer. -/
theorem IsWhereItIs.longer {place : Birth → Option Holder} {before more : List Birth} {one : Listed}
    (is : IsWhereItIs place places before one) : IsWhereItIs place places (before ++ more) one := by
  unfold IsWhereItIs at *
  cases hat : one.at with
  | Place h => rw [hat] at is; exact is
  | Inside i =>
    rw [hat] at is
    obtain ⟨c, at_, place⟩ := is
    exact ⟨c, by rw [List.getElem?_append_left (List.getElem?_eq_some_iff.mp at_).1]; exact at_, place⟩

/-- Whatever is met is in something that is with the places. -/
theorem IsMet.under {place : Birth → Option Holder} {b : Birth} (is : IsMet place opens places b) :
    ∃ h, place b = some h ∧ IsWith place places h := by
  induction is with
  | itself at_ hh => exact ⟨_, at_, .one hh⟩
  | over at_ _ _ ih =>
    obtain ⟨h, held, under⟩ := ih
    exact ⟨_, at_, .over held under⟩

/-- `out` is on the list, and `left` waits, the next one first. -/
structure Listing (w : Within) (places : List Holder) (opens : Birth → Prop) (out left : List Listed) : Prop where
  once : (names out ++ names left).Nodup
  right : ∀ i one, out[i]? = some one → IsWhereItIs w.hold places ((names out).take i) one
  next : ∀ one ∈ left, IsWhereItIs w.hold places (names out) one
  met : ∀ b ∈ names out ++ names left, IsMet w.hold opens places b
  all : ∀ b h, w.hold b = some h → (h ∈ places ∨ ∃ c ∈ names out, opens c ∧ h = .Member c) →
    b ∈ names out ++ names left
  order : ∀ rest, InOrder w.list opens (names left) rest →
    InOrder w.list opens (places.flatMap w.list) (names out ++ rest)

/-- What waits first. -/
def begins (w : Within) (places : List Holder) : List Listed := places.flatMap fun h => there w h (.Place h)

theorem names_begins (w : Within) (places : List Holder) : names (begins w places) = places.flatMap w.list := by
  unfold names begins
  rw [List.map_flatMap]
  exact congrArg (List.flatMap · places) (funext fun h => names_there w h _)

theorem begins_once (good : Good w most) (once : places.Nodup) : (names (begins w places)).Nodup := by
  rw [names_begins, List.nodup_flatMap]
  refine ⟨fun h _ => good.nodup h, once.imp fun ne b one two => ?_⟩
  exact on_one_list good one ne.symm two

theorem Listing.begins (good : Good w most) (once : places.Nodup) :
    Listing w places opens [] (begins w places) := by
  have mem : ∀ one ∈ things.begins w places, ∃ h ∈ places, one.at = .Place h ∧ w.hold one.thing = some h := by
    intro one hone
    obtain ⟨h, hh, hone⟩ := List.mem_flatMap.mp hone
    obtain ⟨b, hb, rfl⟩ := List.mem_map.mp hone
    exact ⟨h, hh, rfl, (good.on_list b h).mp hb⟩
  refine ⟨by simpa [names] using begins_once good once, by simp, fun one hone => ?_, fun b hb => ?_,
    fun b h at_ is => ?_, fun rest order => ?_⟩
  · obtain ⟨h, hh, at_, place⟩ := mem one hone
    unfold IsWhereItIs
    rw [at_]
    exact ⟨hh, place⟩
  · obtain ⟨one, hone, rfl⟩ := List.mem_map.mp (by simpa [names] using hb : b ∈ names (things.begins w places))
    obtain ⟨h, hh, -, place⟩ := mem one hone
    exact .itself place hh
  · have hh : h ∈ places := by simpa [names] using is
    have : b ∈ names (things.begins w places) := by
      rw [names_begins]; exact List.mem_flatMap.mpr ⟨h, hh, (good.on_list b h).mpr at_⟩
    simpa [names] using this
  · rw [names_begins] at order
    simpa [names] using order

/-- Nothing that is in the next one is known yet: it was not on the list itself, and is with none of the
places in another way. -/
theorem Listing.new {out left : List Listed} {one : Listed}
    (apart : ∀ c h, .Member c ∈ places → w.hold c = some h → ¬ IsWith w.hold places h)
    (listing : Listing w places opens out (one :: left)) {b : Birth} (at_ : w.hold b = some (.Member one.thing)) :
    b ∉ names out ++ names (one :: left) := by
  intro old
  obtain ⟨k, held, under⟩ := (listing.met one.thing (by simp [names])).under
  have fresh : one.thing ∉ names out := fun h =>
    (List.nodup_append.mp listing.once).2.2 _ h _ (by simp [names]) rfl
  have known : ∃ before other, (∀ c ∈ before, c ∈ names out) ∧ other.thing = b ∧
      IsWhereItIs w.hold places before other := by
    rcases List.mem_append.mp old with h | h
    · obtain ⟨i, hi⟩ := List.mem_iff_getElem?.mp h
      obtain ⟨other, hother, rfl⟩ : ∃ other, out[i]? = some other ∧ other.thing = b := by
        simpa [names] using hi
      exact ⟨_, other, fun c hc => List.mem_of_mem_take hc, rfl, listing.right i other hother⟩
    · obtain ⟨other, hother, rfl⟩ := List.mem_map.mp h
      exact ⟨_, other, fun c hc => hc, rfl, listing.next other hother⟩
  obtain ⟨before, other, sub, rfl, is⟩ := known
  unfold IsWhereItIs at is
  cases hat : other.at with
  | Place h =>
    rw [hat] at is
    obtain ⟨hh, place⟩ := is
    rw [at_] at place
    cases place
    exact apart _ k hh held under
  | Inside i =>
    rw [hat] at is
    obtain ⟨c, hc, place⟩ := is
    rw [at_] at place
    cases place
    exact fresh (sub _ (List.mem_of_getElem? hc))

/-- The next one goes on the list, and `now`, which is what is in it if somebody opens it, waits before all
others. -/
theorem Listing.goes_on {out left now : List Listed} {one : Listed} {n : Usize}
    (apart : ∀ c h, .Member c ∈ places → w.hold c = some h → ¬ IsWith w.hold places h)
    (listing : Listing w places opens out (one :: left)) (len : n.val = out.length)
    (once : (names now).Nodup)
    (is : ∀ other ∈ now, other.at = .Inside n ∧ w.hold other.thing = some (.Member one.thing) ∧ opens one.thing)
    (all : ∀ b, w.hold b = some (.Member one.thing) → opens one.thing → b ∈ names now)
    (order : ∀ rest, InOrder w.list opens (names now ++ names left) rest →
      InOrder w.list opens (one.thing :: names left) (one.thing :: rest)) :
    Listing w places opens (out ++ [one]) (now ++ left) := by
  have out_ : names (out ++ [one]) = names out ++ [one.thing] := by simp [names]
  have left_ : names (now ++ left) = names now ++ names left := by simp [names]
  have cons : names (one :: left) = one.thing :: names left := rfl
  have in_it : ∀ b ∈ names now, w.hold b = some (.Member one.thing) ∧ opens one.thing := by
    intro b hb
    obtain ⟨other, hother, rfl⟩ := List.mem_map.mp hb
    exact (is other hother).2
  refine ⟨?_, fun i other h => ?_, fun other h => ?_, fun b hb => ?_, fun b h at_ is_ => ?_, fun rest rest_ => ?_⟩
  · rw [out_, left_]
    have perm : (names out ++ [one.thing] ++ (names now ++ names left)).Perm
        (names now ++ (names out ++ names (one :: left))) := by
      rw [cons]
      refine List.perm_iff_count.mpr fun b => ?_
      simp only [List.count_append, List.count_cons, List.count_nil]
      omega
    rw [perm.nodup_iff, List.nodup_append]
    refine ⟨once, listing.once, ?_⟩
    rintro b hb c hc rfl
    exact listing.new apart (in_it b hb).1 hc
  · rcases Nat.lt_or_ge i out.length with lt | ge
    · rw [List.getElem?_append_left lt] at h
      rw [out_, List.take_append_of_le_length (by simp [names]; omega)]
      exact listing.right i other h
    · have : i = out.length := by
        have := (List.getElem?_eq_some_iff.mp h).1
        simp at this; omega
      subst this
      have : other = one := by simpa using h.symm
      subst this
      rw [out_, List.take_append_of_le_length (by simp [names]), List.take_of_length_le (by simp [names])]
      exact listing.next _ (by simp)
  · rw [out_]
    rcases List.mem_append.mp h with h | h
    · obtain ⟨at_, held, -⟩ := is other h
      unfold IsWhereItIs
      rw [at_]
      exact ⟨one.thing, by rw [List.getElem?_append_right (by simp [names, len])]; simp [names, len], held⟩
    · exact (listing.next other (by simp [h])).longer
  · rw [out_, left_] at hb
    by_cases y : b ∈ names now
    · exact .over (in_it b y).1 (listing.met _ (by simp [cons])) (in_it b y).2
    · refine listing.met b ?_
      simp only [cons, List.mem_append, List.mem_cons, List.not_mem_nil, or_false] at hb ⊢
      tauto
  · rw [out_, left_]
    rw [out_] at is_
    have old := listing.all b h at_
    have : h = .Member one.thing ∧ opens one.thing ∨ (h ∈ places ∨ ∃ c ∈ names out, opens c ∧ h = .Member c) := by
      rcases is_ with y | ⟨c, hc, yes, rfl⟩
      · exact .inr (.inl y)
      · rcases List.mem_append.mp hc with hc | hc
        · exact .inr (.inr ⟨c, hc, yes, rfl⟩)
        · rw [List.mem_singleton] at hc; subst hc; exact .inl ⟨rfl, yes⟩
    rcases this with ⟨rfl, yes⟩ | y
    · have := all b at_ yes
      simp [this]
    · have := old y
      simp only [cons, List.mem_append, List.mem_cons, List.not_mem_nil, or_false] at this ⊢
      tauto
  · rw [left_] at rest_
    have := listing.order (one.thing :: rest) (order rest rest_)
    rw [out_]
    simpa using this

/-- Somebody opens the next one. -/
theorem Listing.opened {out left : List Listed} {one : Listed} {n : Usize} (good : Good w most)
    (apart : ∀ c h, .Member c ∈ places → w.hold c = some h → ¬ IsWith w.hold places h)
    (listing : Listing w places opens out (one :: left)) (yes : opens one.thing) (len : n.val = out.length) :
    Listing w places opens (out ++ [one]) (there w (.Member one.thing) (.Inside n) ++ left) := by
  refine listing.goes_on apart len (by rw [names_there]; exact good.nodup _) (fun other h => ?_)
    (fun b at_ _ => by rw [names_there]; exact (good.on_list _ _).mpr at_) fun rest order => ?_
  · obtain ⟨b, hb, rfl⟩ := List.mem_map.mp h
    exact ⟨rfl, (good.on_list _ _).mp hb, yes⟩
  · rw [names_there] at order
    exact .opened yes order

/-- Nobody opens the next one. -/
theorem Listing.shut {out left : List Listed} {one : Listed} {n : Usize}
    (apart : ∀ c h, .Member c ∈ places → w.hold c = some h → ¬ IsWith w.hold places h)
    (listing : Listing w places opens out (one :: left)) (no : ¬ opens one.thing) (len : n.val = out.length) :
    Listing w places opens (out ++ [one]) left :=
  listing.goes_on (now := []) apart len (by simp [names]) (by simp) (fun _ _ yes => absurd yes no)
    fun _ order => .shut no order

/-- Nothing waits any more. -/
theorem Listing.ends {out : List Listed} (listing : Listing w places opens out []) :
    (names out).Nodup ∧ (∀ b, b ∈ names out ↔ IsMet w.hold opens places b) ∧
      InOrder w.list opens (places.flatMap w.list) (names out) := by
  have nil : names out ++ names [] = names out := by simp [names]
  have met := listing.met
  have all := listing.all
  have once := listing.once
  rw [nil] at met all once
  refine ⟨once, fun b => ⟨met b, fun is => ?_⟩, by simpa using listing.order [] .done⟩
  induction is with
  | itself at_ hh => exact all _ _ at_ (.inl hh)
  | over at_ _ yes ih => exact all _ _ at_ (.inr ⟨_, ih, yes, rfl⟩)

end rules.things
