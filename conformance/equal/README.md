# Equal for every input

`conformance/equal.sh NAME` proves that a function of the C++ server and the rule in Rust that takes
its place give the same, for every input and not for samples. If they do not, it prints an input for
which they differ. It needs Kani (see `../prove.sh`), g++ and objdump.

A proof says more than a comparison of generated cases, and there is nothing to generate. So the
comparison goes, in the same commit, unless it reaches what the proof takes for granted.

## A new pair

`position` is the shortest one to copy from.

1. **`src/NAME.c`** includes the server's file and calls its function, `extern "C"`, with plain numbers
   and flags. `ANYBODY(who)` makes a character of whom nothing is known; set of them what the rule in
   Rust is told. Macros of the server work here.
   - What the function asks of others gets a body here, and what it answers is an input of the proof:
     of `number` and `number_range`, that is written already: `chance.h` and `src/chance.rs`. Texts to
     people get an empty one: see `Find_Att_by_Race` in `strength.c`.
   - What NAME.c may not write, such as a skill, it can read: leave it unknown, and give what it is to
     the rule in Rust.
   - No `static` for a variable: then it has no name in the machine code.
   - An `assert` of the server is no text for C. With `#define NDEBUG` before the first `#include` it is
     left out: say why it holds here.
   - It can include more than one file of the server: `strength.c` needs a table of `constants.c`.
2. **`src/NAME.rs`** gets each input from `kani::any()`, calls both, and asserts that they are the same.
   What it assumes of an input is a bound, and stands there with its reason. `kani::cover!` names the
   cases that must be reached. `src/lib.rs` names the file. For a rule in `game/`, write there
   `#[cfg(all(kani, feature = "game"))]`; the rule has to be `pub`.
3. **A fault on each side.** `// WRONG name: SED` in NAME.c changes the C++ text; a proof with
   `#[kani::should_panic]` in NAME.rs gets a wrong rule. Both have to be noticed: a fault in the C++ text
   by an assertion that fails in a proof which passes without it.
4. `conformance/equal.sh NAME`. Then a line for each in `../evidence.tsv`, and the comparison goes.
   It says how long the pair took: `seconds.tsv` has that, for the machines to share the pairs evenly.

When it says

- `X: a function without a body, from F, for Y`: Y calls X. Give X a body, or include its file.
- `X: a variable of another file`: include that file.
- `X: can change, and NAME.c does not say to what`: give it a value, best an input.
- `X: has a static variable`: what X does depends on what was before. That is not for this.
- `the cut is not the function that the server has`: the tool has cut wrongly. The two files that it
  names show where.
- `unwinding assertion`: a loop can take more rounds than `#[kani::unwind(N)]` says.
- `CBMC failed with status 6`, and no failed check: Rust hands over a `struct` by value. Its type has
  another name in C, and Kani takes them for two. Hand over its address.

## What it can take, and what not

- **Integers, flags, tables**: seconds.
- **Floats**: dear. `NewSkillSave`, with two of them and `exp`, took 12 minutes for each proof, so it is
  compared (`feats::as_many_are_safe_as_in_the_server`). For `exp`, `pow` and the like the
  proof can take any function, as long as it is the same one on both sides:
  `extern "C" double exp(double x) { return __CPROVER_uninterpreted_exp(x); }`.
  An expression of one `int` that goes by way of a `double` and ends as an `int` needs no Kani. With
  `// EVERY int dam: ((int)(dam*.05)) = dam / 20` in NAME.c the compiler of the server tries it for each
  `int` that there is, in some seconds, and Kani gets the form in whole numbers. The left side is as it
  stands in the cut, behind the preprocessor. If it is not there, or differs for one number, `equal.sh`
  says so and ends.
- **Loops** need a bound. Those over the 16 classes or the 19 slots are no trouble. A loop that turns as
  often as an input says is: with unknown numbers, 12 rounds in `strength` take 7 s, and 40 did not
  end in minutes. Prove a few rounds, put their number into the name of the proof, and say what
  is left to show. A loop around such a loop is better compared.
  Best is a number that is no input. When how many changes a skill has was unknown, Kani went around as
  often as `unwind` allows, and the machine had no memory left.
- **Products of two unknown numbers**: dear among other things. `rested` took nine minutes with three of
  them in one proof. Now one proof has the product alone, for every number, and another all that
  is around it, for factors of up to 3: 52 s with all that has to fail.
- **Long sums**: dear if both sides add in another order. `skill` took three minutes with three changes,
  so it has two, and the first stands for all before.
- **Lists, memory, text, the whole world**: compare. For a function that decides and does in one, give
  empty bodies to what it does. If only a stretch of it is the rule, and the rest has nothing to do with
  that, `// PART FILE: SOURCE /FROM/,/TO/` in NAME.c takes it out of the server's text from one line to
  another, and NAME.c includes FILE in a function of its own: `rested`.

## How the C++ text is cut, and how one sees that it is right

The text comes from `src/` with all patches each time, so a new patch is seen. Kani cannot read a file
of the server as it is: it is C++, and includes much. `src/main.rs` takes the text behind the
preprocessor and keeps, word for word, the function with the functions, types and variables that it
needs. It leaves out the functions of a class that nobody calls, and writes `struct` for `class`. A
class with `operator int() const`, as a skill is, gets a C function for it, `skill_percent_as_int`, which
is called wherever a function reads a member that is of this class. A function that stands in a class
becomes one of C as well: `a.inguild()` is `GuildInfo_inguild(&a)`. If two classes have one of the same
name, the call stays as it is, and C does not read it: then teach `main.rs` to tell them apart.
`static_cast<T>(a)` is `(T)(a)`, and `throw()` goes.

- g++ has to make the same machine code of each function in the cut and in the whole file. So the
  fields are at the same places, and nothing that counts is missing.
- Of a character from `ANYBODY` every field can have any value. If the function looks at one that
  the rule in Rust is not told, there is no proof, and the input that is printed shows it. This is how
  one sees that a rule has forgotten something.
- A function without a body cannot go unnoticed: `main.rs` names it, and to Kani it is a failure.

Taken for granted: that Kani reads C as g++ does (a sum that goes over the end of an `int` goes round
for Kani, and is nothing to rely on for g++), and all that is said in the bodies in NAME.c.
