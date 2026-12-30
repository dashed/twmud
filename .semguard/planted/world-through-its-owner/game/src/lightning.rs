fn planted_sale(
    world: &mut crate::world::live::World,
    who: CharacterId,
    item: crate::world::live::ItemId,
    least: rules::auction::Asked,
) {
    let _ = world.offers(who, item, least); //~ world-through-its-owner
    world.leaves_the_rod_unclaimed(who, item); //~ world-through-its-owner
    let _ = world.bids(who, 900); //~ world-through-its-owner
    let _ = world.gives_back_the_bid(); //~ world-through-its-owner
}
fn planted_hero(world: &mut crate::world::live::World, name: Name) {
    let _ = world.election_mut(); //~ world-through-its-owner
    let _ = world.owes_a_hero_point(name); //~ world-through-its-owner
}
fn planted_owners(
    world: &mut crate::world::live::World,
    who: CharacterId,
    whom: CharacterId,
    room: RoomId,
) {
    let _ = world.makes_a_room(planted()); //~ world-through-its-owner
    let _ = world.room_mut(room); //~ world-through-its-owner
    let shift = world.begins_shift(who); //~ world-through-its-owner
    world.ends_shift(shift); //~ world-through-its-owner
    let wolf = crate::world::number::MonsterNumber(60);
    let _ = world.number_for_reset(wolf); //~ world-through-its-owner
    let _ = world.monster_count(wolf); //~ world-through-its-owner
    let _ = world.store_for(who); //~ world-through-its-owner
    let (_, was) = world.leaves_storage(who); //~ world-through-its-owner
    world.store_visit_ends(was); //~ world-through-its-owner
    let _ = world.come_back_to_leave(who, planted()); //~ world-through-its-owner
    let _ = world.writes_room_field(room, planted(), Some(b"room")); //~ world-through-its-owner
    world.loads_room(planted()); //~ world-through-its-owner
    let _ = world.enter_room(planted()); //~ world-through-its-owner
    let _ = world.enter(who, room); //~ world-through-its-owner
    let entry = world.begins_entry(who, room); //~ world-through-its-owner
    let _ = world.completes_entry(entry); //~ world-through-its-owner
    let _ = world.join_gates(who, whom, 137); //~ world-through-its-owner
    let _ = world.gate_stays(who); //~ world-through-its-owner
    let _ = world.follow(who, whom); //~ world-through-its-owner
    let _ = world.stop_following(who); //~ world-through-its-owner
    let _ = world.take_in(whom, who); //~ world-through-its-owner
    let _ = world.ride(who, whom); //~ world-through-its-owner
    world.dismount(who, Position::Standing); //~ world-through-its-owner
    world.parts_with_the_mount(who); //~ world-through-its-owner
    world.put_out(who); //~ world-through-its-owner
    let _ = world.charm(who, whom, Charm::ForGood); //~ world-through-its-owner
    let _ = world.start_fight(who, whom); //~ world-through-its-owner
    world.stop_fight(who); //~ world-through-its-owner
    let _ = world.stop_with_notice(who); //~ world-through-its-owner
    let _ = world.too_many_attackers(whom); //~ world-through-its-owner
    world.sends_pulse(who); //~ world-through-its-owner
    world.leaves_energy(who, who, planted()); //~ world-through-its-owner
    world.takes_charges(who, true); //~ world-through-its-owner
    world.spends_charge(who); //~ world-through-its-owner
    world.after_wave(planted()); //~ world-through-its-owner
    world.accuse(who, whom); //~ world-through-its-owner
    world.takes_on(who, MonsterFlags::PATTACK); //~ world-through-its-owner
    world.leaves_off(who, MonsterFlags::PATTACK); //~ world-through-its-owner
    world.builds(who, planted()); //~ world-through-its-owner
    world.comes_to_life(who); //~ world-through-its-owner
    world.calms_down(who); //~ world-through-its-owner
    let _ = world.stops_paying(who, whom, None); //~ world-through-its-owner
    world.waits_no_longer(who, Skill::GroupAttack); //~ world-through-its-owner
    let _ = world.are_areas_deadly(); //~ world-through-its-owner
    world.sets_hit_points(who, 1); //~ world-through-its-owner
    world.update_position(who); //~ world-through-its-owner
    let _ = world.has_gold(Purse::Hand(who), 1); //~ world-through-its-owner
    let _ = world.is_trusted(who, 1); //~ world-through-its-owner
    let _ = world.turns_mark(who, Mark::Protect); //~ world-through-its-owner
    world.may_do(who, Groups::ALL); //~ world-through-its-owner
    world.has_energy(who, planted()); //~ world-through-its-owner
    world.has_level(who, None, 1); //~ world-through-its-owner
    world.makes_areas_deadly(true); //~ world-through-its-owner
    world.set_wimpy(who, Some(15)); //~ world-through-its-owner
    world.casino_has(100); //~ world-through-its-owner
    world.waits_to_probe(who, whom); //~ world-through-its-owner
    world.probes_no_more(who); //~ world-through-its-owner
    world.takes_aura(who, planted(), planted(), 1); //~ world-through-its-owner
    world.drops_aura(who, planted()); //~ world-through-its-owner
    world.aura_goes_on(planted(), 1, 0); //~ world-through-its-owner
    world.aura_is_over(planted()); //~ world-through-its-owner
}
fn planted_teleport(world: &mut crate::world::live::World, timer: crate::world::live::RoomTimer) {
    world.finish_room_timer(timer, None); //~ world-through-its-owner
}
fn planted_tinkering(
    world: &mut crate::world::live::World,
    who: CharacterId,
    item: ItemId,
    room: RoomId,
) {
    world.resembles(who, planted()); //~ world-through-its-owner
    world.remodels(item, |_| {}); //~ world-through-its-owner
    let _ = world.remove_room(room); //~ world-through-its-owner
    world.changes_programs(planted()); //~ world-through-its-owner
}
fn planted_stage(stage: &mut impl Stage, who: CharacterId) {
    stage.world_mut().hunts_on(who); //~ world-through-its-owner
}
fn planted_item(stage: &mut impl Stage, item: Item, room: RoomId) {
    let _ = stage.world_mut().add_item(item, Place::Room(room)); //~ world-through-its-owner
}
fn planted_parts(parts: &mut Parts<'_, impl Random>, item: Item, room: RoomId) {
    let _ = parts.world.add_item(item, Place::Room(room)); //~ world-through-its-owner
}
struct PlantedBox {
    world: crate::world::live::World,
}
impl PlantedBox {
    fn puts(&mut self, item: Item, room: RoomId) {
        let _ = self.world.add_item(item, Place::Room(room)); //~ world-through-its-owner
    }
}
impl PlantedPuts for PlantedBox {
    fn puts_as_asked(&mut self, item: Item, room: RoomId) {
        let _ = self.world.add_item(item, Place::Room(room)); //~ world-through-its-owner
    }
}
fn planted_corpse(parts: &mut Parts<'_, impl Random>, corpse: Item, lost: Lost) {
    let _ = parts.world.lay_out(lost, corpse, 1, parts.random); //~ world-through-its-owner
}
fn planted_copy(world: &mut crate::world::live::World, corpse: ItemId) {
    use crate::world::live::{Claim, Snapshot};
    let copy = Snapshot {
        ids: vec![corpse],
        bytes: Vec::new(),
        protected: false,
    };
    let _ = world.copy_generation(); //~ world-through-its-owner
    let _ = world.death_waits(); //~ world-through-its-owner
    if let Some(player) = world.holder(corpse) {
        let Some(name) = crate::save::FileName::of(b"Ann") else {
            return;
        };
        let _ = world.has_unsettled_name(&name); //~ world-through-its-owner
        let _ = world.death_needs_recovery(&name); //~ world-through-its-owner
        let _ = world.has_unsettled_item(player); //~ world-through-its-owner
        world.defer_death(player, corpse, None); //~ world-through-its-owner
        let _ = world.waiting_copy(player, &name); //~ world-through-its-owner
        let _ = world.resume_death(player, &name); //~ world-through-its-owner
    }
    let _ = world.copy_in_flight(); //~ world-through-its-owner
    world.completed_copy(None); //~ world-through-its-owner
    if let Some(owner) = world.holder(corpse) {
        let image = std::sync::Arc::new(copy);
        let Some(name) = crate::save::FileName::of(b"Ann") else {
            return;
        };
        world.holds_copy(Claim::Death { owner, name, image }); //~ world-through-its-owner
    } else {
        world.is_copied(corpse, copy); //~ world-through-its-owner
    }
    let _ = world.copy_image(); //~ world-through-its-owner
    let _ = world.stale_copy(); //~ world-through-its-owner
}
fn planted_dealer(stage: &mut impl Stage, who: CharacterId) {
    use crate::world::live::tables::Play;
    let _ = stage.world_mut().blackjack(who, Play::Stay, None); //~ world-through-its-owner
    stage.world_mut().casino_gets(100); //~ world-through-its-owner
    let _ = stage.world().casino_gold();
}
fn planted_gift(stage: &mut impl Stage, item: ItemId, to: CharacterId) {
    let _ = stage.world_mut().give_item(item, to); //~ world-through-its-owner
}
fn planted_prize(
    world: &mut crate::world::live::World,
    who: CharacterId,
    random: &mut impl Random,
) {
    let _ = world.gains_a_level(who, Class::Mage, random); //~ world-through-its-owner
}
fn planted_path(who: CharacterId) -> Option<Trace> {
    let ask = crate::world::live::World::looks_for_the_trail; //~ world-through-its-owner
    ask(planted_world(), who)
}
// Somebody else's `enter` and `follow`, and what everybody may ask the world.
fn planted_allowed(door: &mut Door, world: &mut crate::world::live::World, who: CharacterId) {
    door.opens();
    world.get_up(who);
}
fn planted_newcomer(number: ItemNumber, place: Place, parts: &mut Parts<'_, impl Random>) {
    let _ = crate::newcomers::item(number, place, parts);
}
fn planted_another(door: &mut Door) {
    door.enter();
    door.follow();
}
fn planted_team(world: &mut crate::world::live::World, who: CharacterId) {
    use crate::program::{Owner, Value};
    let owner = Owner::Character(who);
    let _ = world.variables_of(owner);
    world.leaves_variable(owner, b"ctf_team", Value::Number(1)); //~ world-through-its-owner
}
fn planted_note(world: &mut crate::world::live::World, who: CharacterId) {
    world.writes_number(who, crate::world::live::Note::State(0)); //~ world-through-its-owner
    let _ = world.character(who).map(|who| who.program_state());
}

fn planted_teacher(
    world: &mut crate::world::live::World,
    who: CharacterId,
    item: ItemId,
    random: &mut impl Random,
) {
    world.first_request(who, planted(), random); //~ world-through-its-owner
    world.another_request(who, planted(), random); //~ world-through-its-owner
    let _ = world.paid_lesson(who, who, item); //~ world-through-its-owner
    let _ = world.refuses_gift(who, item); //~ world-through-its-owner
}

fn planted_storm(world: &mut crate::world::live::World) {
    world.set_chaos(true); //~ world-through-its-owner
}

fn planted_hours(world: &mut crate::world::live::World, who: CharacterId) {
    let _ = world.hours_idle(who);
    world.is_idle_for(who, -4); //~ world-through-its-owner
    world.clear_idle(who); //~ world-through-its-owner
    let _ = world.starts_idle_hour(who, false); //~ world-through-its-owner
    let _ = world.finishes_idle_hour(who); //~ world-through-its-owner
    world.learns_by_waiting(who); //~ world-through-its-owner
}

fn planted_save_authority(world: &mut crate::world::live::World, who: CharacterId) {
    let _ = world.save_world_id(); //~ world-through-its-owner
    let _ = world.live_save_revision(who); //~ world-through-its-owner
    let Some(name) = crate::save::FileName::of(b"Ann") else {
        return;
    };
    let _ = world.file_save_version(&name); //~ world-through-its-owner
    let _ = world.file_save_digest(&name); //~ world-through-its-owner
    let _ = world.record_save_published(&name, None); //~ world-through-its-owner
    world.record_save_uncertain(&name); //~ world-through-its-owner
}
