// One recording of the browser for everystate conform, spec/visit/Visit.tla.
// Explore every enabled input from each observed state. To continue from
// another state, replay already observed steps on the same live page.
import assert from 'node:assert/strict';
import { visiting } from './drawing.mjs';

const page = visiting(null, 2);
const { clock, scene, map, sheet, walker, visit, arrive, identify, send, dress } = page;
let name = 'Era';
const actions = {
  Reset(event) {
    if (event === 'death') return send('Char.Died {"num":null}');
    if (event === 'leave') return visit.identify('', page.atlas);
    if (event === 'fresh') name = name === 'Era' ? 'Sal' : 'Era';
    identify(name);
  },
  Look: room => room ? arrive(room) : send('Room.Info {'),
  Appearance: has => has ? dress() : send('Char.Appearance {'),
  Walk: () => visit.walk(visit.here?.num === 1 ? 2 : 1),
  ToggleMap: () => visit.toggleMap(),
  ToggleRoom: () => visit.toggleRoom(),
  Expand: () => visit.toggleExpanded(),
  Turn: () => scene.turn(0.1),
  Paint: clock.flush,
};

function inputs({ surface, frame }) {
  const steps = [
    ['Reset', 'fresh'], ['Reset', 'refresh'], ['Reset', 'death'], ['Reset', 'leave'],
    ['Look', 0], ['Look', 1], ['Look', 2], ['Appearance', true], ['Appearance', false],
    ['Walk'], ['ToggleMap'], ['ToggleRoom'], ['Expand'],
  ];
  if (surface === 'room') steps.push(['Turn']);
  if (frame === 'pending') steps.push(['Paint']);
  return steps;
}

const graph = new Map();
function observe() {
  assert.equal(visit.here, map.here);
  if (visit.inRoom) {
    const plan = JSON.parse(scene.sceneKey);
    assert.equal(plan.seed, map.here.num);
    assert.deepEqual(plan.appearance, sheet.report);
    assert.deepEqual(plan.sky, map.sky);
  } else assert.equal(scene.sceneKey, null);
  const state = {
    named: visit.active, here: map.here?.num ?? 0, known: map.part !== null,
    sky: !!map.sky, outfit: !!sheet.report, walking: walker.active,
    surface: visit.shown ? visit.inRoom ? 'room' : 'map' : 'hidden',
    expanded: visit.expanded,
    frame: clock.pending ? 'pending' : clock.canvas.width ? 'drawn' : 'clear',
  };
  const key = JSON.stringify(state);
  if (!graph.has(key)) graph.set(key, { state, unused: inputs(state), edges: new Map() });
  return graph.get(key);
}

// Find a shortest route to a state with an input left to try.
function next(start) {
  const queue = new Map([[start, null]]);
  for (const [at, first] of queue) {
    if (at.unused.length) return first ?? at.unused.shift();
    for (const [input, to] of at.edges) if (!queue.has(to)) queue.set(to, first ?? input);
  }
}

let at = observe();
const trace = [{ state: at.state }];
for (let input; (input = next(at));) {
  const [action, ...params] = input;
  actions[action](...params);
  const after = observe();
  if (at.edges.has(input)) assert.ok(at.edges.get(input) === after, 'repeating a step gave a different state');
  at.edges.set(input, after);
  trace.push({ action, params: params.length ? params : undefined, state: after.state });
  at = after;
}
walker.stop('');
// Visit.cfg reaches 71 states and generates 972 observations including
// Init. Detect a missing input even when the remaining steps still agree.
const nodes = [...graph.values()];
assert.deepEqual([nodes.length, nodes.reduce((n, node) => n + node.edges.size, 0)], [71, 971]);
process.stdout.write(JSON.stringify(trace));
