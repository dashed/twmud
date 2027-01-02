// The game reports conditions and the spells and skills affecting a
// character. They can coincide. A name is a display identity, never an
// item, a caster, the strength of a spell or how long it has to run.
const aliases = new Map([
  // Exact spell and flag pairs in spells/gives.rs. The source survives
  // even when a spell and its condition have different printed names.
  ['blindness', 'blind'], ['regenerate', 'regeneration'], ['fly', 'flying'],
  ['invisibility', 'invisible'], ['detect invisibility', 'detect invisible'],
  ['fireshield', 'fire shield'], ['elecshield', 'electric shield'],
  ['poisonshield', 'poison shield'], ['energyshield', 'energy shield'],
  ['vampshield', 'vampire shield'], ['manashield', 'mana shield'],
  ['acidshield', 'acid shield'], ['coldshield', 'cold shield'],
  ['moveshield', 'move shield'], ['mindprotect', 'mind protection'],
  ['truesight', 'true sight'], ['waterbreath', 'water breath'],
  ['poisongas breath', 'poison gas breath'],
]);

// Keep the order of the first mention and each source just once. Matching
// whole names keeps Detect poison and Poison shield separate from Poison.
export function activeEffects(states, effects) {
  const entries = new Map();
  function add(text, kind) {
    const label = aliases.get(text.toLowerCase()) ?? text;
    const key = label.toLowerCase();
    let entry = entries.get(key);
    if (!entry) {
      entry = { name: label[0].toUpperCase() + label.slice(1), sources: [] };
      entries.set(key, entry);
    }
    if (!entry.sources.includes(kind)) entry.sources.push(kind);
  }
  for (const word of states) add(word.toLowerCase().replaceAll('-', ' '), 'condition');
  for (const { name, kind } of effects) add(name, kind);
  return [...entries.values()];
}

// Missing from a partial list means unknown. A fresh report always replaces
// the whole display, but only a complete list can establish absence. The
// first report and the loss of the character are silent.
export function effectChanges(previous, current) {
  function only(here, there) {
    if (!here || !there || there.more) return [];
    const known = new Set(there.effects.map(entry => entry.name.toLowerCase()));
    return here.effects.filter(entry => !known.has(entry.name.toLowerCase())).map(entry => entry.name);
  }
  return { began: only(current, previous), ended: only(previous, current) };
}

// Each visual family has one place in the miniature, however many names
// supply it. Order is independent of packet order. The first active family
// also supplies the small marker on the map. All colours are local constants.
const motifs = [
  ['blind', 0xcaa7ff, ['blind']],
  ['venom', 0x9fee65, ['poison', 'poison shield', 'acid shield', 'acid ward', 'acid breath', 'poison gas breath']],
  ['hex', 0xe180fe, ['curse', 'despair', 'paralysis', 'fear', 'slow', 'sleep', 'vampire shield']],
  ['fire', 0xff753d, ['fire shield', 'fire breath', 'fire ward']],
  ['frost', 0x81dfff, ['cold shield', 'frost breath', 'cold ward']],
  ['speed', 0xffc054, ['haste', 'berserk', 'rage', 'lightning breath', 'electric shield', 'electric ward']],
  ['halo', 0xffe399, ['sanctuary', 'life protection', 'continual light', 'bless']],
  ['wings', 0x9beced, ['flying', 'flight', 'wings', 'group fly']],
  ['ward', 0x83a9ff, ['armor', 'shield', 'group armor', 'energy shield', 'mana shield', 'move shield',
    'mind protection', 'spell shield', 'stone skin', 'energy ward']],
  ['veil', 0xb8abff, ['invisible', 'group invisible', 'illusion', 'illusionary shroud', 'blur']],
  ['growth', 0x53eab4, ['regeneration', 'meditate']],
  ['spark', 0xd8beff, []],
].map(([id, colour, names]) => Object.freeze({ id, colour, names: Object.freeze(names) }));

const byName = new Map(motifs.flatMap(motif => motif.names.map(name => [name, motif])));
const unnamed = motifs.find(motif => motif.id === 'spark');

function motifFor({ name, sources }) {
  const motif = byName.get(name.toLowerCase());
  if (motif && (motif.id !== 'blind' || sources.includes('condition'))) return motif;
  // An unfamiliar condition (e.g. following another player) need not be
  // magical. Give an unrecognised spell or skill a neutral spark.
  return sources.some(kind => kind !== 'condition') ? unnamed : null;
}

export function effectLayers(report) {
  if (!report?.effects.length) return [];
  const present = new Set(report.effects.map(motifFor));
  return motifs.filter(motif => present.has(motif));
}

const ink = motif => motif ? '#' + motif.colour.toString(16).padStart(6, '0') : null;
export const effectColour = entry => ink(motifFor(entry));
export const effectCue = report => ink(effectLayers(report)[0]);
