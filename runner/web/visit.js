// One visit starts with Char.Name, even when the name is the same. A map
// outlives that visit. The current room, permission to walk and appearance
// never do. See spec/visit/Visit.tla for the transitions.
import { enter } from './panels.js';
import { buildRoom, roomPlan } from './room.js';

export class Visit {
  #page;
  #live = null; // Outside play, or { atlas, room } with room null until placed.
  #mode;
  #expanded = false;

  constructor(page, shown = true) {
    this.#page = page;
    this.#mode = shown ? 'map' : 'hidden';
  }

  get active() { return this.#live !== null; }
  get here() { return this.#live?.room ?? null; }
  get shown() { return this.#mode !== 'hidden'; }
  get inRoom() { return this.#mode === 'room'; }
  get expanded() { return this.#expanded; }
  get canInspect() { return !!(this.here && this.#page.scene.context); }

  // The only path to a live miniature. Recheck on every change of room,
  // identity or equipment. A cleared scene also cancels a pending frame.
  #present(mode = this.#mode, expanded = this.#expanded) {
    const { map, scene, sheet, renderView } = this.#page;
    const previous = { inRoom: this.inRoom, expanded: this.expanded };
    this.#mode = mode === 'room' && !this.canInspect ? 'map' : mode;
    this.#expanded = this.shown && expanded;
    const plan = this.inRoom ? roomPlan(this.here, map.sky) : null;
    if (plan) scene.show({ ...plan, appearance: sheet.report }, buildRoom);
    else if (previous.inRoom) scene.clear();
    renderView(previous, plan);
  }

  toggleMap() {
    this.#present(this.shown ? 'hidden' : 'map');
    if (this.shown && this.here) this.#page.map.follow();
  }

  toggleRoom() {
    if (this.shown && this.canInspect) this.#present(this.inRoom ? 'map' : 'room');
  }

  toggleExpanded() {
    if (this.shown && this.#page.map.part !== null) this.#present(this.#mode, !this.#expanded);
  }

  // The menu, death and disconnection all identify nobody. They leave the
  // owned map in place for editing, without giving it any live authority.
  identify(name, atlas) {
    const { map, sheet, walker, trail } = this.#page;
    this.#live = name ? { atlas, room: null } : null;
    walker.stop('');
    trail.left();
    sheet.identify(name);
    if (map.atlas !== atlas) map.clear();
    map.show(atlas, null);
    this.#present(this.shown ? 'map' : 'hidden', false);
    this.#page.onIdentity(name);
  }

  // Death also ends an unplaced visit and one in a known danger.
  died(num) {
    if (!this.#live) return null;
    const { atlas } = this.#live;
    this.identify('', atlas);
    return atlas.died(num);
  }

  appearance(data) {
    if (!this.active) return;
    this.#page.sheet.update(data);
    this.#present();
  }

  arrive(info) {
    if (!this.#live) return;
    const { map, walker, trail, onArrival } = this.#page;
    const { atlas, room: before } = this.#live;
    // A malformed report gives us no more authority than darkness.
    if (typeof info?.name !== 'string' || !info.name.trim()
        || !info.exits || typeof info.exits !== 'object' || Array.isArray(info.exits)) info = null;
    const { room, way } = info
      ? enter(atlas, before?.num ?? null, info, trail, walker.active)
      : { room: null, way: null };
    this.#live.room = room;
    map.show(atlas, room, info?.sky);
    this.#present();
    onArrival(info, before, way);
    walker.arrived(room?.num ?? null);
  }

  walk(num) {
    if (this.#mode !== 'map' || !this.here || num === this.here.num) return false;
    this.#page.walker.start(this.#live.atlas, this.here.num, num);
    return true;
  }
}
