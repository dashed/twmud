
import { roomPlan as stalePlan } from './room.js'; //~ live-visit
import { enter as placeIt } from './panels.js'; //~ live-visit
import { Panels as Raw } from './panels.js'; //~ live-visit
function staleRoom(room, name, outfit) {
  view.show(atlas, room); //~ live-visit
  view.clear(); //~ live-visit
  roomView.show(stalePlan(room)); //~ live-visit
  roomView.clear(); //~ live-visit
  sheet.identify(name); //~ live-visit
  sheet.update(outfit); //~ live-visit
  walker.start(atlas, 1, 2); //~ live-visit
  socket.send('Lnorth'); //~ live-visit
  panels.line('north');
  walker.stop('');
  roomView.reset();
  visit.identify(name, atlas);
}
