// The order of the numbered slots printed by equipment. The keys are
// private to the drawings. The labels also distinguish the paired slots.
export const slots = [
  ['light', 'Light'], ['rightRing', 'Right finger'], ['leftRing', 'Left finger'],
  ['neck', 'Neck'], ['pendant', 'Neck'], ['body', 'Body'], ['head', 'Head'],
  ['legs', 'Legs'], ['feet', 'Feet'], ['hands', 'Hands'], ['arms', 'Arms'],
  ['shield', 'Shield'], ['cloak', 'About body'], ['waist', 'Waist'],
  ['rightWrist', 'Right wrist'], ['leftWrist', 'Left wrist'], ['weapon', 'Wielded'],
  ['held', 'Held'], ['loaded', 'Loaded'],
];

function name(text) {
  return text.replace(/\$C[a-z]/gi, '').replace(/[\x00-\x1f\x7f-\x9f]/g, ' ').trim();
}

// Replace a whole report, never merge it into the previous one. An absent
// slot is empty. A null slot is occupied but the item can't be identified.
export function readAppearance(data) {
  const valid = value => typeof value === 'string' && value.length <= 51;
  const list = values => Array.isArray(values) && values.length <= 1024 && values.every(valid);
  if (!list(data?.states) || !list(data.effects) || typeof data.more !== 'boolean') return null;
  const { equipment, states, effects, more } = data;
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
    states: states.filter(word => /^[A-Z0-9-]+$/.test(word)),
    effects: effects.map(name).filter(Boolean),
    more,
  };
}

const words = {
  FIRESHIELD: 'Fire shield', ELECSHIELD: 'Electric shield', POISONSHIELD: 'Poison shield',
  ENERGYSHIELD: 'Energy shield', VAMPSHIELD: 'Vampire shield', MANASHIELD: 'Mana shield',
  ACIDSHIELD: 'Acid shield', COLDSHIELD: 'Cold shield', MOVESHIELD: 'Move shield',
  MINDPROTECT: 'Mind protection', TRUESIGHT: 'True sight',
};

// A spell and the condition it gives can have the same name.
export function effectNames({ states, effects }) {
  const title = text => text[0].toUpperCase() + text.slice(1);
  const names = states.map(word => words[word] ?? title(word.toLowerCase().replaceAll('-', ' ')));
  const unique = new Map();
  for (const name of [...names, ...effects.map(title)]) {
    const key = name.toLowerCase();
    if (!unique.has(key)) unique.set(key, name);
  }
  return [...unique.values()];
}
