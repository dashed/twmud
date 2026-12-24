------------------------------- MODULE Login -------------------------------
(* Who gets to play which character: from connecting, through the name and  *)
(* password prompts, to the game and back to the menu.                      *)
(*                                                                          *)
(* Source: nanny() in src/interpreter.c, close_socket() in src/comm.c and   *)
(* extract_char() in src/handler.c. Line numbers are for the original       *)
(* source, commit 8ed2c2a; a bare number is a line of interpreter.c.        *)
(*                                                                          *)
(* The configs choose between the original and the patched server:           *)
(*   Login.cfg       the patched server; every rule holds                   *)
(*   Chart.cfg       the same with two connections, small enough to draw    *)
(*   Original.cfg    the original without the master password               *)
(*   Broken*.cfg     one deliberate mistake for each rule                   *)
(*                                                                          *)
(* Writers of each variable:                                                *)
(*   at      every step of that connection; Takeover* closes other ones     *)
(*   name    GiveName, SayNo, Takeover*, closing                            *)
(*   proved  the three password steps and FinishMaking; GiveName clears it  *)
(*   holds   KeepCharacter sets it; GiveName clears it when it loads a save *)
(*   tries   GiveName resets it, WrongPassword counts                       *)
(*   bodies  EnterGame, LeaveGame, FreeBodyLeaves                           *)
(*   saved   FinishMaking, EnterGame, LeaveGame, DeleteCharacter            *)
(*                                                                          *)
(* Left out: ident lookups (off by default, they end at the name prompt),   *)
(* site bans, wizlock, opening hours, PLR_DENY, approval of new players     *)
(* (`tw` starts the server with -a), the story and description screens, and *)
(* shape changes. All but the last only turn people away or come back to    *)
(* the menu. How passwords are hashed and whether they can be guessed is    *)
(* also left out: crypt() reads only the first 8 characters of a password.  *)
EXTENDS Naturals, FiniteSets

CONSTANTS
  Conns,      \* connections
  Names,      \* character names
  None,

  \* What the server is built with. The comment gives the patched value.
  MasterPassword,       \* FALSE: one password opens every character (675)
  LimitsTries,          \* TRUE:  the third wrong password ends the login (677)
  TakeoverCloses,       \* TRUE:  taking over closes the other connections (820)
  ReadsSaveAgain,       \* TRUE:  a password and entering the game read the save
                        \*        again, and without one the connection ends
  DeclineShowsMenu,     \* TRUE:  "no" to deleting goes back to the menu; the
                        \*        original shows the menu but asks a name (1516)
  RingLogHides,         \* states whose input the ring log masks (567)
  LastStateHides        \* states whose input "Last Known State" leaves out
                        \* (main.c:419, logged by panic_save)

VARIABLES
  at,         \* where each connection is
  name,       \* the character each connection has named, or None
  proved,     \* the character each connection proved to own, or None
  holds,      \* the connection still has another character's data loaded
  tries,      \* wrong passwords in this login (d->pwd_attempt)
  bodies,     \* how many copies of each character are in the game world
  saved       \* the characters that have a save file

vars == <<at, name, proved, holds, tries, bodies, saved>>

\* Each state stands for these CON_ states of structs.h:1487.
States == {
  "closed",
  "name",             \* NME
  "password",         \* PWDNRM
  "takeover",         \* PWDCSCKT: the password for a character already in use
  "confirm_name",     \* NMECNF
  "new_password",     \* PWDGET, PWDCNF
  "making",           \* QRACE, QSEX, QCLASS, QALIGN, AUTH
  "menu",             \* RMOTD, SLCT, CITY_CHOICE
  "change_password",  \* PWDNEW, PWDNCNF
  "confirm_delete",   \* DELETE
  "playing",          \* PLYNG
  "refused" }         \* WIZLOCK: the next line closes the connection

AsksPassword == {"password", "takeover", "new_password", "change_password"}

TypeOK ==
  /\ at \in [Conns -> States]
  /\ name \in [Conns -> Names \cup {None}]
  /\ proved \in [Conns -> Names \cup {None}]
  /\ holds \in [Conns -> BOOLEAN]
  /\ tries \in [Conns -> 0..3]
  /\ bodies \in [Names -> 0..2]
  /\ saved \in SUBSET Names

Init ==
  /\ at = [c \in Conns |-> "closed"]
  /\ name = [c \in Conns |-> None]
  /\ proved = [c \in Conns |-> None]
  /\ holds = [c \in Conns |-> FALSE]
  /\ tries = [c \in Conns |-> 0]
  /\ bodies = [n \in Names |-> 0]
  /\ saved \in SUBSET Names

Playing(n) == {c \in Conns : at[c] = "playing" /\ name[c] = n}

\* A copy in the world with nobody controlling it, which Reconnect finds (704).
FreeBody(n) == bodies[n] > Cardinality(Playing(n))

\* Close every connection in S. A body in the world stays there, without a
\* link (comm.c:743 to :778); everything else a connection held is freed.
Closing(S) ==
  /\ name' = [c \in Conns |-> IF c \in S THEN None ELSE name[c]]
  /\ proved' = [c \in Conns |-> IF c \in S THEN None ELSE proved[c]]
  /\ holds' = [c \in Conns |-> IF c \in S THEN FALSE ELSE holds[c]]
  /\ tries' = [c \in Conns |-> IF c \in S THEN 0 ELSE tries[c]]

------------------------------------------------------------------------------
\* Connecting and naming a character

Connect(c) ==
  /\ at[c] = "closed"
  /\ at' = [at EXCEPT ![c] = "name"]
  /\ UNCHANGED <<name, proved, holds, tries, bodies, saved>>

\* 594 to 611: another connection has this character, whatever it is doing.
InUse(c, n) == \E d \in Conns \ {c} : at[d] # "closed" /\ name[d] = n

\* LoadChar reads the save over whatever this connection had loaded (603, 614).
\* With no save it changes nothing, so older data stays.
GiveName(c, n) ==
  /\ at[c] = "name"
  /\ at' = [at EXCEPT ![c] = IF InUse(c, n) THEN "takeover"
                             ELSE IF n \in saved THEN "password"
                             ELSE "confirm_name"]
  /\ name' = [name EXCEPT ![c] = IF n \in saved \/ ~InUse(c, n) THEN n ELSE @]
  /\ proved' = [proved EXCEPT ![c] = None]
  /\ holds' = [holds EXCEPT ![c] = @ /\ n \notin saved]
  /\ tries' = [tries EXCEPT ![c] = 0]
  /\ UNCHANGED <<bodies, saved>>

\* 880 to 884: "no" to "did I get that right".
SayNo(c) ==
  /\ at[c] = "confirm_name"
  /\ at' = [at EXCEPT ![c] = "name"]
  /\ name' = [name EXCEPT ![c] = None]
  /\ UNCHANGED <<proved, holds, tries, bodies, saved>>

SayYes(c) ==
  /\ at[c] = "confirm_name"
  /\ at' = [at EXCEPT ![c] = "new_password"]
  /\ UNCHANGED <<name, proved, holds, tries, bodies, saved>>

------------------------------------------------------------------------------
\* Passwords

\* What the connection read at the name is enough for the original. The rest of
\* what can be old in it is in spec/character.spock.
CanRead(n) == ReadsSaveAgain => n \in saved

\* 673 to 691.
WrongPassword(c) ==
  /\ at[c] = "password"
  /\ CanRead(name[c])
  /\ tries' = [tries EXCEPT ![c] = IF @ = 3 THEN 3 ELSE @ + 1]
  /\ at' = [at EXCEPT ![c] =
              IF LimitsTries /\ tries[c] + 1 > 2 THEN "refused" ELSE @]
  /\ UNCHANGED <<name, proved, holds, bodies, saved>>

\* 702 to 784: rejoin a body that has lost its link, or go to the menu.
Rejoin(c) == IF FreeBody(name[c]) THEN "playing" ELSE "menu"

RightPassword(c) ==
  /\ at[c] = "password"
  /\ CanRead(name[c])
  /\ at' = [at EXCEPT ![c] = Rejoin(c)]
  /\ proved' = [proved EXCEPT ![c] = name[c]]
  /\ UNCHANGED <<name, holds, tries, bodies, saved>>

\* 675, removed by a patch: gets in without the character's own password.
UseMasterPassword(c) ==
  /\ MasterPassword
  /\ at[c] = "password"
  /\ at' = [at EXCEPT ![c] = Rejoin(c)]
  /\ UNCHANGED <<name, proved, holds, tries, bodies, saved>>

\* 809 to 817: one attempt only. The same goes for a character with no save
\* yet, which has no password to compare with (801).
WrongTakeoverPassword(c) ==
  /\ at[c] = "takeover"
  /\ at' = [at EXCEPT ![c] = "closed"]
  /\ Closing({c})
  /\ UNCHANGED <<bodies, saved>>

\* 820 to 854. The loop closes the others with this name in list order and
\* stops after one that is playing, so some may be left at a prompt.
RightTakeoverPassword(c) ==
  LET n == name[c]
      others == {d \in Conns \ {c} : at[d] # "closed" /\ name[d] = n}
      ends == {S \in SUBSET others :
                 IF TakeoverCloses
                   THEN S = others \/ Cardinality(S \cap Playing(n)) = 1
                   ELSE S = {}}
  IN /\ at[c] = "takeover"
     /\ n # None
     /\ CanRead(n)
     /\ \E S \in ends :
          LET left == Cardinality(Playing(n) \ S)
          IN /\ at' = [d \in Conns |->
                         IF d \in S THEN "closed"
                         ELSE IF d = c
                           THEN IF bodies[n] > left THEN "playing" ELSE "menu"
                         ELSE at[d]]
             /\ name' = [d \in Conns |-> IF d \in S THEN None ELSE name[d]]
             /\ proved' = [d \in Conns |-> IF d \in S THEN None
                                           ELSE IF d = c THEN n ELSE proved[d]]
             /\ holds' = [d \in Conns |-> d \notin S /\ holds[d]]
             /\ tries' = [d \in Conns |-> IF d \in S THEN 0 ELSE tries[d]]
     /\ UNCHANGED <<bodies, saved>>

------------------------------------------------------------------------------
\* Making a character

\* 892 to 934: a password typed twice. Until both match, it asks again.
ChoosePassword(c) ==
  /\ at[c] = "new_password"
  /\ at' = [at EXCEPT ![c] = "making"]
  /\ UNCHANGED <<name, proved, holds, tries, bodies, saved>>

\* 1412 to 1427: the questions are answered, and SaveChar writes the file.
FinishMaking(c) ==
  /\ at[c] = "making"
  /\ at' = [at EXCEPT ![c] = "menu"]
  /\ proved' = [proved EXCEPT ![c] = name[c]]
  /\ saved' = saved \cup {name[c]}
  /\ UNCHANGED <<name, holds, tries, bodies>>

------------------------------------------------------------------------------
\* The menu and the game

\* 1586 to 1596 and enter_game (1717): saves, then puts a body in the world.
EnterGame(c) ==
  /\ at[c] = "menu"
  /\ CanRead(name[c])
  /\ at' = [at EXCEPT ![c] = "playing"]
  /\ bodies' = [bodies EXCEPT ![name[c]] = IF @ = 2 THEN 2 ELSE @ + 1]
  /\ saved' = saved \cup {name[c]}
  /\ UNCHANGED <<name, proved, holds, tries>>

\* do_quit (act.other.c:243) or death; extract_char shows the menu
\* (handler.c:889).
LeaveGame(c) ==
  /\ at[c] = "playing"
  /\ at' = [at EXCEPT ![c] = "menu"]
  /\ bodies' = [bodies EXCEPT ![name[c]] = @ - 1]
  /\ saved' = saved \cup {name[c]}
  /\ UNCHANGED <<name, proved, holds, tries>>

\* A body without a link dies or a god takes it out. Hours alone do not end it:
\* that code is commented out (comm.c:1478), as ../body/Body.tla has it.
FreeBodyLeaves(n) ==
  /\ FreeBody(n)
  /\ bodies' = [bodies EXCEPT ![n] = @ - 1]
  /\ UNCHANGED <<at, name, proved, holds, tries, saved>>

\* 1620 to 1626.
AskNewPassword(c) ==
  /\ at[c] = "menu"
  /\ at' = [at EXCEPT ![c] = "change_password"]
  /\ UNCHANGED <<name, proved, holds, tries, bodies, saved>>

\* 1661 to 1709.
ChangePassword(c) ==
  /\ at[c] = "change_password"
  /\ at' = [at EXCEPT ![c] = "menu"]
  /\ UNCHANGED <<name, proved, holds, tries, bodies, saved>>

\* 1628 to 1637.
AskDelete(c) ==
  /\ at[c] = "menu"
  /\ at' = [at EXCEPT ![c] = "confirm_delete"]
  /\ UNCHANGED <<name, proved, holds, tries, bodies, saved>>

\* 1506 to 1510. In the original, another connection that had already loaded this
\* character can still enter the game with it, which saves it again.
DeleteCharacter(c) ==
  /\ at[c] = "confirm_delete"
  /\ at' = [at EXCEPT ![c] = "closed"]
  /\ saved' = saved \ {name[c]}
  /\ Closing({c})
  /\ UNCHANGED bodies

\* 1513 to 1517. The original goes to the name prompt with the character
\* still loaded.
KeepCharacter(c) ==
  /\ at[c] = "confirm_delete"
  /\ at' = [at EXCEPT ![c] = IF DeclineShowsMenu THEN "menu" ELSE "name"]
  /\ holds' = [holds EXCEPT ![c] = ~DeclineShowsMenu]
  /\ UNCHANGED <<name, proved, tries, bodies, saved>>

------------------------------------------------------------------------------
\* The connection ends: the player hangs up, the link breaks, or an empty line
\* at the name or password prompt (586, 665, 798), or 0 at the menu (1583). Or the
\* server ends it, because the save is gone (ReadsSaveAgain).
HangUp(c) ==
  /\ at[c] # "closed"
  /\ at' = [at EXCEPT ![c] = "closed"]
  /\ Closing({c})
  /\ UNCHANGED <<bodies, saved>>

Next ==
  \/ \E c \in Conns :
       \/ Connect(c)
       \/ \E n \in Names : GiveName(c, n)
       \/ SayNo(c)
       \/ SayYes(c)
       \/ WrongPassword(c)
       \/ RightPassword(c)
       \/ UseMasterPassword(c)
       \/ WrongTakeoverPassword(c)
       \/ RightTakeoverPassword(c)
       \/ ChoosePassword(c)
       \/ FinishMaking(c)
       \/ EnterGame(c)
       \/ LeaveGame(c)
       \/ AskNewPassword(c)
       \/ ChangePassword(c)
       \/ AskDelete(c)
       \/ DeleteCharacter(c)
       \/ KeepCharacter(c)
       \/ HangUp(c)
  \/ \E n \in Names : FreeBodyLeaves(n)

Spec == Init /\ [][Next]_vars

------------------------------------------------------------------------------
\* The rules

\* Whoever plays a character typed its password, or made it.
PlayersProvedIt ==
  \A c \in Conns : at[c] = "playing" => proved[c] = name[c]

\* After three wrong passwords the login is over.
ThreeWrongPasswordsEndIt ==
  \A c \in Conns : tries[c] >= 3 => at[c] = "refused"

\* A character is never controlled by two connections, and is never in the
\* world twice.
OnePlayerPerCharacter ==
  \A n \in Names : Cardinality(Playing(n)) <= 1 /\ bodies[n] <= 1

\* No prompt that reads a password lets either log see what was typed.
PasswordsStayOutOfLogs ==
  \A c \in Conns :
    at[c] \in AsksPassword => at[c] \in RingLogHides \cap LastStateHides

\* A new character starts from nothing, not from one that is still loaded.
NewCharactersStartFresh ==
  \A c \in Conns : at[c] = "making" => ~holds[c]

=============================================================================
