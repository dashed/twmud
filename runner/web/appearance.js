import { activeEffects } from './effects.js';

// The order of the numbered slots printed by equipment. The keys are
// private to the drawings. Disambiguate repeated labels by the number
// used by remove, even when only the second slot is occupied.
export const slots = [
  ['light', 'Light'], ['rightRing', 'Right finger'], ['leftRing', 'Left finger'],
  ['neck', 'Neck'], ['pendant', 'Neck'], ['body', 'Body'], ['head', 'Head'],
  ['legs', 'Legs'], ['feet', 'Feet'], ['hands', 'Hands'], ['arms', 'Arms'],
  ['shield', 'Shield'], ['cloak', 'About body'], ['waist', 'Waist'],
  ['rightWrist', 'Right wrist'], ['leftWrist', 'Left wrist'], ['weapon', 'Wielded'],
  ['held', 'Held'], ['loaded', 'Loaded'],
].map(([key, title], number, all) => {
  const repeated = all.some(([, other], i) => i !== number && other === title);
  return [key, repeated ? `${title} [${number}]` : title];
});

function name(text) {
  return text.replace(/\$C[a-z]/gi, '').replace(/[\x00-\x1f\x7f-\x9f]/g, ' ').trim();
}

// Replace a whole report, never merge it into the previous one. An absent
// slot is empty. A null slot is occupied but the item can't be identified.
export function readAppearance(data) {
  const valid = value => typeof value === 'string' && value.length <= 51;
  const list = values => Array.isArray(values) && values.length <= 1024;
  if (!list(data?.states) || !list(data.effects) || typeof data.more !== 'boolean') return null;
  const { equipment, states, effects, more } = data;
  for (const word of states) if (!valid(word) || !/^[A-Z0-9-]+$/.test(word)) return null;
  const named = [];
  for (const item of effects) {
    // Older reports give a name alone. Do not guess its kind.
    const legacy = typeof item === 'string';
    const text = legacy ? item : item?.name;
    if (!valid(text) || (!legacy && item.kind !== 'spell' && item.kind !== 'skill')) return null;
    const label = name(text);
    if (!label) return null;
    named.push({ name: label, kind: legacy ? 'effect' : item.kind });
  }
  const gear = {};
  if (equipment !== null) {
    if (typeof equipment !== 'object' || Array.isArray(equipment)) return null;
    for (const [key, value] of Object.entries(equipment)) {
      const index = Number(key);
      if (String(index) !== key || !Number.isInteger(index) || !slots[index]) return null;
      if (value !== null && !valid(value)) return null;
      gear[slots[index][0]] = value === null ? null : name(value) || null;
    }
  }
  return {
    gear: equipment === null ? null : gear,
    effects: activeEffects(states, named),
    more,
  };
}

export function effectNames({ effects }) {
  return effects.map(entry => entry.name);
}
