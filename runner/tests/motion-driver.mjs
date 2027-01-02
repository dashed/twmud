#!/usr/bin/env node
// Spock sets the scene and preferences. Only the host and paint callback
// can report the outstanding job or whether the scheduler advanced time.
import { createInterface } from 'node:readline';
import { Motion } from '../web/motion.js';
import { MotionClock } from './motion-clock.mjs';

const forgetCancel = process.argv.includes('--forget-cancel');
const poll = process.argv.includes('--poll');
let clock, motion, scene, visible, enabled, drew, during;

function reset() {
  scene = 'Empty';
  visible = true;
  enabled = false;
  clock = new MotionClock();
  motion = new Motion(seconds => {
    drew = seconds === null ? 'Still' : 'Timed';
    const moving = scene === 'Moving';
    during?.();
    return moving;
  }, clock);
}

const actions = {
  show(moving) {
    scene = moving ? 'Moving' : 'Static';
    motion.show();
  },
  redraw() { motion.redraw(); },
  clear() {
    scene = 'Empty';
    if (!forgetCancel || !clock.job) motion.clear();
  },
  setting(shown, allowed) {
    visible = shown;
    enabled = allowed;
    motion.set({ visible, enabled });
  },
  wake() { clock.fire('Timer'); },
  paint() {
    clock.fire('Frame');
    if (poll) motion.redraw();
  },
  interrupt(replace) {
    during = () => replace ? actions.show(true) : actions.clear();
    clock.fire('Frame');
  },
  late() { clock.late(); },
};

function answer({ op, action, args }) {
  drew = 'Silent';
  during = null;
  if (op === 'reset') reset();
  else actions[action.split('::').pop()](...args);
  const state = { scene, visible, enabled, pending: clock.job?.kind ?? 'Idle', drew };
  return op === 'reset' ? { state } : { outcome: 'took', state };
}

for await (const line of createInterface({ input: process.stdin })) {
  const request = JSON.parse(line);
  if (request.op === 'quit') break;
  process.stdout.write(JSON.stringify(answer(request)) + '\n');
}
