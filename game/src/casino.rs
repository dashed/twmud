//! What the player and dealer say and do at blackjack. The world owns the seats,
//! each hand and all gold.

use crate::channels::log::all_gods_read;
use crate::commands::number;
use crate::telling::{Stage, Telling};
use crate::world::live::CharacterId;
use crate::world::live::tables::cards::{Card, Deck};
use crate::world::live::tables::{Need, News, Outcome, Play, Turn};

pub fn bet(stage: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    play(stage, who, Play::Bet(number(argument)));
}

pub fn peek(stage: &mut impl Stage, who: CharacterId) {
    play(stage, who, Play::Peek);
}

pub fn stay(stage: &mut impl Stage, who: CharacterId) {
    play(stage, who, Play::Stay);
}

pub(crate) fn hit(stage: &mut impl Stage, who: CharacterId) {
    play(stage, who, Play::Hit);
}

pub(crate) fn sits(stage: &mut impl Stage, who: CharacterId) -> bool {
    play(stage, who, Play::Sit)
}

pub(crate) fn leaves(stage: &mut impl Stage, who: CharacterId) {
    play(stage, who, Play::Leave);
}

fn play(stage: &mut impl Stage, who: CharacterId, order: Play) -> bool {
    let mut deck = None;
    loop {
        let why = match stage.world_mut().blackjack(who, order, deck) {
            Ok(turn) => {
                tells(stage, who, turn);
                return true;
            }
            Err(why) => why,
        };
        let text = match why {
            Need::Elsewhere => "So you think you are in a casino?\n\r",
            Need::Full => "The table seems to be full at the moment.\n\r",
            Need::Seat => match order {
                Play::Bet(_) => "You are not sitting at the blackjack table yet!\n\r",
                Play::Leave => {
                    let Some(is) = stage.world().character(who) else {
                        return false;
                    };
                    let name = is.about().short_description.as_bytes();
                    let text = [name, b" left a table he was not at!"].concat();
                    all_gods_read(stage, &text);
                    return false;
                }
                _ => "You are not sitting at the blackjack table yet.\n\r",
            },
            Need::Round => "You are not playing a game of blackjack yet!\n\r",
            Need::TooLate => "Its too late to change your bet now.\n\r",
            Need::Number => "Bet how many coins?\n\r",
            Need::Poor => "You don't have that much money, pal!\n\r",
            Need::Positive => "Your bets must be positive, they don't owe you money yet!\n\r",
            Need::Bank => {
                stage.tell(
                    who,
                    "The dealer throws up his hands and says 'Sorry bud, the bank is BUSTED!'\n\r",
                );
                "The dealer then proceeds to fall to the ground, crying.\n\r"
            }
            Need::Limits => "Minimum bet is 100 coins, maximum bet is 10000 coins.\n\r",
            Need::Deck { returning } => {
                if let Some(again) = returning {
                    if again {
                        stage.tell(
                            who,
                            "The dealer grins and says, 'Great, you have returned.'\n\r",
                        );
                    }
                    stage.tell(
                        who,
                        "You move up to the blackjack table and pull up a chair.\n\r",
                    );
                }
                stage.tell(who, "The dealer shuffles the deck.\r\n");
                deck = Some(Deck::shuffled(stage.random()));
                continue;
            }
        };
        stage.tell(who, text);
        return false;
    }
}

fn hand_text(text: &mut String, hand: &[Card], hidden: bool) {
    for (place, card) in hand.iter().enumerate() {
        text.push_str(&card.to_string());
        if hidden && place == 0 {
            text.push_str(" (facedown)");
        }
        text.push_str("\r\n");
    }
}

fn tells(stage: &mut impl Stage, who: CharacterId, Turn { news, lost }: Turn) {
    match news {
        News::Sat => {}
        News::Left => stage.tell(who, "You decide to leave the blackjack table.\n\r"),
        News::Dealt {
            hand: [one, two],
            showing,
            player,
            dealer,
        } => {
            let text = format!(
                "You are dealt:\n\r{one} (facedown)\n\r{two}\n\r\n\rThe dealer is showing:\n\r{showing}\n\r"
            );
            stage.tell(who, &text);
            if player {
                stage.tell(who, "You get a blackjack! Look at that money roll in!\n\r");
                report(stage, who, lost);
            }
            if dealer {
                stage.tell(who, "The dealer grins evilly as he gets a blackjack!\n\r");
            }
        }
        News::Peeked { hand, showing } => {
            let mut text = String::from("You peek at your hand:\n\r");
            hand_text(&mut text, &hand, true);
            text.push_str("\n\rThe dealer is showing:\n\r");
            text.push_str(&showing.to_string());
            text.push_str("\n\r");
            stage.tell(who, &text);
        }
        News::Drew { card, busted } => {
            stage.tell(who, &format!("You are dealt the {card}.\n\r"));
            if busted {
                stage.tell(who, "You have busted!\n\r");
            }
        }
        News::Stayed { hand, dealer, end } => {
            stage.tell(
                who,
                &format!("The dealer's hole card is {}.\n\r", dealer[0]),
            );
            for card in &dealer[2..] {
                stage.tell(who, &format!("The dealer is dealt the {card}.\n\r"));
            }
            if end == Outcome::DealerBust {
                stage.tell(who, "The dealer cries loudly as he busts.\n\r");
            } else {
                let mut text = String::from("Your final hand:\n\r");
                hand_text(&mut text, &hand, false);
                text.push_str("\n\rThe dealer's final hand:\n\r");
                hand_text(&mut text, &dealer, false);
                stage.tell(who, &text);
            }
            let text = match end {
                Outcome::DealerBust | Outcome::Win => "You win!!\n\r",
                Outcome::Tie => "You tie.\n\r",
                Outcome::Loss => "You lose.\n\r",
            };
            stage.tell(who, text);
            report(stage, who, lost);
        }
    }
}

fn report(stage: &mut impl Stage, who: CharacterId, lost: Option<(u32, u32)>) {
    if let Some((lost, total)) = lost {
        let world = stage.world();
        if let Some(is) = world.character(world.who_is(who)) {
            let mut text =
                format!("{lost} of {total} coins do not fit into the purse of ").into_bytes();
            text.extend_from_slice(is.name());
            all_gods_read(stage, &text);
        }
    }
}
