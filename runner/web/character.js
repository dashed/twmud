// The sheet and the piece on the board use the same live report. No gear
// belongs in the saved map, including the last outfit worn in a room.
import { readAppearance, slots, effectNames } from './appearance.js';
import { portrait } from './figure.js';
import { Miniature } from './miniature.js';

const $ = id => document.getElementById(id);
function label(tag, text) {
  const node = document.createElement(tag);
  node.textContent = text;
  return node;
}

function note(element, text) {
  element.hidden = !text;
  element.textContent = text;
}

export class CharacterSheet {
  report = null;
  dialog = $('character');
  button = $('who');
  view = new Miniature($('character-model'), { yaw: 0.23, tilt: 0.22 });

  constructor() {
    this.button.addEventListener('click', () => {
      if (!this.report || this.dialog.open) return;
      this.dialog.showModal();
      this.display();
      $('outfit').scrollTop = 0;
      this.dialog.scrollTop = 0;
    });
    this.dialog.addEventListener('close', () => {
      if (!this.dialog.open) this.clear();
    });
    $('character-close').addEventListener('click', () => this.dialog.close());
    $('portrait').hidden = !this.view.context;
    $('character-left').addEventListener('click', () => this.view.turn(-Math.PI / 4));
    $('character-right').addEventListener('click', () => this.view.turn(Math.PI / 4));
    $('character-out').addEventListener('click', () => this.view.zoomBy(-1));
    $('character-in').addEventListener('click', () => this.view.zoomBy(1));
    $('character-reset').addEventListener('click', () => this.view.reset());
  }

  identify(name) {
    this.update(null);
    this.button.hidden = !name;
    $('who-name').textContent = name;
    $('character-name').textContent = name;
  }

  update(data) {
    const report = readAppearance(data);
    if (JSON.stringify(this.report) === JSON.stringify(report)) return;
    this.report = report;
    this.button.disabled = !report;
    this.button.title = report ? 'View character, equipment and effects' : '';
    if (!report) {
      this.dialog.close();
      this.clear();
    } else if (this.dialog.open) this.display();
  }

  clear() {
    this.view.clear();
    $('effects').replaceChildren();
    $('equipment').replaceChildren();
    note($('effects-note'), '');
    note($('equipment-note'), '');
  }

  display() {
    const { gear, more } = this.report;
    const names = effectNames(this.report);
    $('effects').replaceChildren(...names.map(name => label('li', name)));
    note($('effects-note'), more ? 'Type “affects” for the full list.' : names.length ? '' : 'None active');
    const worn = [];
    for (const [slot, title] of slots) {
      if (gear && Object.hasOwn(gear, slot)) {
        worn.push(label('dt', title), label('dd', gear[slot] ?? 'Something'));
      }
    }
    $('equipment').replaceChildren(...worn);
    note($('equipment-note'), !gear ? 'Equipment unavailable' : worn.length ? '' : 'Nothing equipped');
    this.view.show(this.report, portrait);
  }
}
