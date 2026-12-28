// Messages of one connection to tw web. All display and input stay with the page.

const SUPPORTS = 'GCore.Supports.Set ["Char 1","Room 1"]';

export class Panels {
  constructor(page) {
    this.page = page;
    this.on = false;
    this.name = null;
  }

  line(text) {
    this.page.send('L' + text);
  }

  ask() {
    if (this.on) this.page.send(SUPPORTS);
  }

  receive(message) {
    if (typeof message !== 'string' || message === '') return;
    const body = message.slice(1);
    switch (message[0]) {
      case 'T': this.page.text(body); break;
      case 'G': this.gmcp(body); break;
      case 'S':
        this.on = true;
        this.page.send('GCore.Hello {"client":"tw web","version":"1"}');
        this.ask();
        break;
      case 'E': this.page.echo(body === '1'); break;
      case 'X': this.page.end(body); break;
      default: break;
    }
  }

  gmcp(body) {
    this.page.playing(); // the game sends these about a character in play only
    const space = body.indexOf(' ');
    const name = (space < 0 ? body : body.slice(0, space)).toLowerCase();
    let data = null;
    if (space >= 0) {
      try {
        data = JSON.parse(body.slice(space + 1));
      } catch {
        return;
      }
    }
    if (name === 'char.name') {
      if (typeof data?.name !== 'string' || data.name === '') return;
      const previous = this.name;
      this.name = data.name.slice(0, 40);
      this.page.character(this.name, previous);
      // A new name has its own map. The game skips an unchanged room.
      if (previous !== null && previous !== this.name) this.ask();
    } else if (name === 'room.info') this.page.room(data);
    else if (name === 'char.died') this.page.died(data?.num);
    else if (name === 'char.vitals') this.page.vitals(data);
  }
}

// A line may explain how one got here, before the room has a place on the map.
// With automatic walking it cannot. There is no trail to follow then.
export function enter(atlas, from, info, trail) {
  const way = from === null || from === info.num || !trail ? null : trail.moved(atlas, from, info.num);
  return { room: atlas.enter(info, from), way };
}

// Which pair the player sees at each meter.
export function meters(v) {
  return [['v-hp', v.hp, v.maxhp], ['v-mana', v.mana, v.maxmana], ['v-move', v.move, v.maxmove]];
}
