#!/usr/bin/env node
// The same GMCP reader, display names, changes and miniature layers as
// the browser. Spock supplies the visible sources and checks every reply.
import { createInterface } from 'node:readline';
import { Panels } from '../web/panels.js';
import { readAppearance, effectNames } from '../web/appearance.js';
import { effectChanges, effectLayers } from '../web/effects.js';

const onlyFire = process.argv.includes('--only-fire');
const assumeComplete = process.argv.includes('--assume-complete');
const input = {
  FireFlag: 'FIRESHIELD',
  FireSpell: { kind: 'spell', name: 'fireshield' },
  PoisonFlag: 'POISON',
  RageFlag: 'BERSERK',
  RageSkill: { kind: 'skill', name: 'berserk' },
};
const name = text => ({ 'Fire shield': 'Fire', 'Poison': 'Poison', 'Berserk': 'Rage' })[text];
const letter = { condition: 'Flag', spell: 'Spell', skill: 'Skill' };
const art = { fire: 'Fire', venom: 'Poison', speed: 'Rage' };

let current;
const page = new Panels({
  playing() {},
  character() {},
  appearance(data) { current = readAppearance(data); },
});
page.receive('GChar.Name {"name":"Miri"}');

function observe(previous) {
  const sources = current?.effects.flatMap(entry =>
    entry.sources.map(kind => name(entry.name) + letter[kind])) ?? [];
  const shown = current ? effectNames(current).map(name) : [];
  let layers = effectLayers(current).map(layer => art[layer.id]);
  // The original fire-or-poison renderer, and a client which claims
  // expiry even when the game said there is more.
  if (onlyFire && layers.includes('Fire')) layers = layers.filter(layer => layer !== 'Poison');
  const relevant = assumeComplete && current ? { ...current, more: false } : current;
  const { began, ended } = effectChanges(previous, relevant);
  return {
    report: !current ? 'Missing' : current.more ? 'Partial' : 'Full',
    sources, shown, labels: shown.length, layers, began: began.map(name), ended: ended.map(name),
  };
}

function answer({ op, action, args }) {
  if (op === 'reset') {
    current = null;
    return { state: observe(null) };
  }
  const previous = current;
  if (action === 'Effects::clear') page.receive('GChar.Appearance {');
  else if (action === 'Effects::replace') {
    const [offered, more] = args;
    const delivery = { equipment: {}, states: [], effects: [], more };
    for (const id of offered) {
      const entry = input[id];
      if (typeof entry === 'string') delivery.states.push(entry);
      else delivery.effects.push(entry);
    }
    page.receive('GChar.Appearance ' + JSON.stringify(delivery));
  } else throw Error('unrecognised action ' + action);
  return { outcome: 'took', state: observe(previous) };
}

for await (const line of createInterface({ input: process.stdin })) {
  const request = JSON.parse(line);
  if (request.op === 'quit') break;
  process.stdout.write(JSON.stringify(answer(request)) + '\n');
}
