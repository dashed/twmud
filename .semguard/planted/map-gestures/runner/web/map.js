
function hand(element, id) {
  element.setPointerCapture(id); //~ map-gestures
  if (element.hasPointerCapture(id)) element.releasePointerCapture(id); //~ map-gestures
  return element.hasPointerCapture(id);
}
