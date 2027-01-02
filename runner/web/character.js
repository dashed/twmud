// The sheet and the piece on the board use the same live report. No gear
// belongs in the saved map, including the last outfit worn in a room.
import { readAppearance, slots } from './appearance.js';
import { effectChanges, effectColour } from './effects.js';
import { portrait } from './figure.js';
import { Miniature } from './miniature.js';
import { configureWikiAnchor, wikiSearchHref } from './wiki-links.js';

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

function effectBadge(entry, fresh) {
  const badge = document.createElement('li');
  const colour = effectColour(entry);
  if (colour) badge.style.setProperty('--effect', colour);
  if (fresh) badge.classList.add('began');
  const title = configureWikiAnchor(label('a', entry.name), wikiSearchHref(entry.name));
  title.className = 'effect-name';
  title.title = `Look up ${entry.name} in the wiki`;
  const sources = entry.sources.map(kind => kind[0].toUpperCase() + kind.slice(1));
  badge.append(title, label('small', sources.join(' · ')));
  return badge;
}

function change(names, verb) {
  if (!names.length) return '';
  const subject = names.length > 3 ? names.length + ' effects' : names.join(', ');
  return `${subject} ${verb}.`;
}

function showEquipment(gear) {
  const worn = [];
  for (const [slot, title] of slots) {
    if (gear && Object.hasOwn(gear, slot)) {
      worn.push(label('dt', title), label('dd', gear[slot] ?? 'Something'));
    }
  }
  $('equipment').replaceChildren(...worn);
  note($('equipment-note'), !gear ? 'Equipment unavailable' : worn.length ? '' : 'Nothing equipped');
}

export class CharacterSheet {
  #report = null;
  get report() { return this.#report; }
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
    const previous = this.report;
    if (JSON.stringify(previous) === JSON.stringify(report)) return;
    this.#report = report;
    this.button.disabled = !report;
    this.button.title = report ? 'View character, equipment and effects' : '';
    if (!report) {
      this.dialog.close();
      this.clear();
    } else if (this.dialog.open) this.display(previous);
  }

  clear() {
    this.view.clear();
    $('effects').replaceChildren();
    $('effects-change').textContent = '';
    $('equipment').replaceChildren();
    note($('effects-note'), '');
    note($('equipment-note'), '');
  }

  display(previous = null) {
    const { gear, effects, more } = this.report;
    const { began, ended } = effectChanges(previous, this.report);
    if (!previous || JSON.stringify(previous.effects) !== JSON.stringify(effects)) {
      const fresh = new Set(began.slice(0, 3));
      $('effects').replaceChildren(...effects.map(entry => effectBadge(entry, fresh.has(entry.name))));
    }
    const hint = more ? 'Type “affects” for the full list.' : effects.length ? '' : 'None active';
    note($('effects-note'), hint);
    // Announce a change once, only while the sheet is open. Leave the
    // equipment list alone when a spell changes and vice versa.
    $('effects-change').textContent = [
      change(began, 'began'), change(ended, 'ended'), previous && !previous.more && more ? hint : '',
    ].filter(Boolean).join(' ');
    if (!previous || JSON.stringify(previous.gear) !== JSON.stringify(gear)) showEquipment(gear);
    this.view.show(this.report, portrait);
  }
}
