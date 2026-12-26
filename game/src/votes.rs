//! The vote for a hero: `do_nominate`, `do_vote` and `vote_update` in act.obj1.c of the C++ server. Gods
//! nominate players and begin the vote, everybody has one vote in it, and whoever wins gets a point.
//!
//! Who is nominated and who has voted, only the [`Election`] says.

use crate::auction::{Auctioning, gets};
use crate::channels::{Announced, announce};
use crate::commands::first_that_counts;
use crate::find::{Wanted, unseen};
use crate::random::Random;
use crate::session::Name;
use crate::sight::{is_immortal, is_player};
use crate::telling::{Line, Telling};
use crate::world::live::{CannotBegin, CannotNominate, CannotVote, CharacterId, Election};

fn says(game: &mut impl Auctioning, text: &[u8]) {
    announce(game, Announced::Vote, text);
}

/// The player who is called so, in whatever shape. Monsters are neither nominated, nor do they hide a player
/// who has a name like theirs: `player_called`.
fn player_called(game: &impl Auctioning, word: &[u8]) -> Option<Name> {
    let world = game.world();
    let who = unseen::player(world, word).or_else(|| unseen::person(world, Wanted::read(word)));
    let who = who.filter(|who| world.character(*who).is_some_and(is_player));
    world.player_name(who?).cloned()
}

/// A god types `nominate` and this behind it.
pub fn nominate(game: &mut impl Auctioning, who: CharacterId, argument: &[u8]) {
    let (word, _) = first_that_counts(argument);
    if word.is_empty() {
        return game.tell(who, "You must nominate a player\r\n");
    }
    let Some(player) = player_called(game, &word) else {
        return game.tell(who, "That player is not present in this world\r\n");
    };
    match election(game).nominates(player.clone()) {
        Ok(()) => {
            let words = [b"Player ", player.as_bytes(), b" added to nominees\r\n"].concat();
            game.tell(who, Line::colored(&words));
        }
        Err(CannotNominate::Already) => {
            game.tell(who, "That player has already been nominated\r\n");
        }
        Err(CannotNominate::Full) => {
            game.tell(who, "There are as many nominees as there can be\r\n");
        }
    }
}

fn election(game: &mut impl Auctioning) -> &mut Election {
    game.world_mut().election_mut()
}

/// Somebody types `vote` and this behind it.
pub fn vote(game: &mut impl Auctioning, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    let Some(is) = world.character(who).filter(|is| is_player(is)) else {
        return;
    };
    let is_god = is_immortal(is, &world.rank(who));
    let (word, _) = first_that_counts(argument);
    match &word[..] {
        b"" => return lists(game, who, is_god),
        b"stop" | b"cancel" if is_god => return stops(game, who),
        b"clear" if is_god => return clears(game, who),
        b"help" => return helps(game, who, is_god),
        b"start" if is_god && !begins(game, who) => return,
        _ => {}
    }
    votes_for(game, who, &word);
}

fn lists(game: &mut impl Auctioning, who: CharacterId, is_god: bool) {
    game.tell(who, "\r\n  ***** And the nominees are *****\n\r");
    let nominees = game.world().election().nominees();
    let lines = nominees.iter().map(|one| {
        let votes = match is_god {
            true => format!("  * {} votes: ", one.votes),
            false => "  * ".to_owned(),
        };
        [votes.as_bytes(), one.name.as_bytes(), b"\n\r"].concat()
    });
    let lines: Vec<_> = lines.collect();
    if lines.is_empty() {
        game.tell(who, "  * No nominees on this hero vote.\n\r");
    }
    for line in lines {
        game.tell(who, Line::colored(&line));
    }
    game.tell(who, "  ***********************************\n\r");
}

fn stops(game: &mut impl Auctioning, who: CharacterId) {
    if !game.world().election().goes_on() {
        return game.tell(who, "There is no vote going on you can stop.\n\r");
    }
    says(
        game,
        b"$CcThis vote has been cancelled by the Gods, no points awarded\n\r",
    );
    *election(game) = Election::default();
}

fn clears(game: &mut impl Auctioning, who: CharacterId) {
    if game.world().election().goes_on() {
        let text =
            "You can't clear a vote while it's in progress. Type 'vote stop' to cancel vote\n\r";
        return game.tell(who, text);
    }
    game.tell(who, "Vote has been cleared\n\r");
    *election(game) = Election::default();
}

fn helps(game: &mut impl Auctioning, who: CharacterId, is_god: bool) {
    game.tell(who, Line::colored(b"$CCVote help---\n\r$CN"));
    game.tell(
        who,
        "   vote   (no parameters)   -- will show the list of nominees\n\r\
         \x20  vote <player>            -- Vote for one of the nominees\n\r",
    );
    if is_god {
        game.tell(
            who,
            "   nominate <player>        -- Nominate a player for the hero point\n\r\
             \x20  vote start               -- Starts a vote with the current setup\n\r\
             \x20  vote clear               -- Clear current vote setup\n\r\
             \x20  vote stop/cancel         -- Stop current vote in progress\n\r",
        );
    }
    let text = "NB: You can only vote once and only during the progressing of a vote\n\r";
    game.tell(who, text);
}

/// Whether a vote has begun. Whoever begins it votes for whoever is called `start`, as in the C++ server.
fn begins(game: &mut impl Auctioning, who: CharacterId) -> bool {
    match election(game).begins() {
        Ok(()) => {
            says(
                game,
                b"$CcA new vote has started, type 'vote' to see nominees.\n\r",
            );
            says(
                game,
                b"$CwPlease vote for the most worthy candidate now.\n\r",
            );
            true
        }
        Err(CannotBegin::NobodyIsNominated) => {
            game.tell(who, "But no candidates have been nominated yet\r\n");
            false
        }
        Err(CannotBegin::GoesOn) => {
            game.tell(who, "Easy now, a vote is already in progress");
            false
        }
    }
}

fn votes_for(game: &mut impl Auctioning, who: CharacterId, word: &[u8]) {
    let Some(voter) = game.world().player_name(who).cloned() else {
        return;
    };
    let voted = match game.world().election().may_vote(&voter) {
        Err(why) => Err(why),
        Ok(()) => match player_called(game, word) {
            Some(whom) => election(game).votes(voter, &whom),
            None => Err(CannotVote::NotNominated),
        },
    };
    match voted {
        Ok(()) => game.tell(who, "Thank you for your vote\r\n"),
        Err(CannotVote::NotNow) => {
            let text = b"$CwVote for who? No vote in session, wait for it.\n\r";
            game.tell(who, Line::colored(text));
        }
        Err(CannotVote::HasVoted) => {
            game.tell(who, "Oh no you don't, you have already voted once!\r\n");
        }
        Err(CannotVote::ForOneself) => {
            game.tell(who, "You cannot vote for yourself!\r\n");
        }
        Err(CannotVote::NotNominated) => {}
    }
}

/// Every 20 seconds, after the auction: `vote_update`.
pub fn round(game: &mut impl Auctioning) {
    let Some(left) = election(game).count_down() else {
        return;
    };
    let placed = game.world().election().voters();
    match left {
        0 => {
            decides(game);
            *election(game) = Election::default();
        }
        1 => says(game, b"$Cw[Countdown: 1] $CGAnd the winner is ..\n\r$CN"),
        _ => says(
            game,
            format!(
                "$Cw[Countdown: {left}] $CGPlease vote now - {placed} votes have already been \
                 placed\n\r$CN"
            )
            .as_bytes(),
        ),
    }
}

/// Somebody has won, or nobody is there any more who could. In a tie chance decides.
fn decides(game: &mut impl Auctioning) {
    let Some(lead) = game.world().election().lead() else {
        return says(
            game,
            b"$CBThe Winner has left TW, no reward can be given$CN\r\n",
        );
    };
    let is_tie = lead.shared_by() > 1;
    let mut number = 1;
    if is_tie {
        says(game, b"$CB***** We have a TIE! ****$CN\r\n");
        let most = i32::try_from(lead.shared_by()).unwrap_or(i32::MAX);
        number = game.random().number(1, most);
        let line = format!("tie = {}, rand_number = {number}\r\n", most - 1);
        crate::channels::log::all_gods_read(game, &line);
        says(game, b"$CwWinner chosen by random to be$CN\r\n");
    }
    let election = game.world().election();
    let winner = election.leader(lead, number.unsigned_abs());
    let Some(winner) = winner.cloned() else {
        return;
    };
    let (before, behind) = match is_tie {
        true => ("$CB**** WINNER $Cw", " $CBWINNER ****$CN\r\n"),
        false => ("$CB**** Winner $Cw", " $CBWinner ****$CN\n\r"),
    };
    says(
        game,
        &[before.as_bytes(), winner.as_bytes(), behind.as_bytes()].concat(),
    );
    let point = game.world_mut().owes_a_hero_point(winner);
    gets(game, point);
}
