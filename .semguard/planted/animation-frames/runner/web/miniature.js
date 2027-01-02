
function independentAnimation(host, paint, handle) {
  requestAnimationFrame(paint); //~ animation-frames
  cancelAnimationFrame(handle); //~ animation-frames
  host.requestAnimationFrame(paint); //~ animation-frames
  host.cancelAnimationFrame(handle); //~ animation-frames
  const later = host.requestAnimationFrame.bind(host); //~ animation-frames
  const { cancelAnimationFrame: drop } = host; //~ animation-frames
  host.animate([], 80); //~ animation-frames
  new Animation(null); //~ animation-frames
  new KeyframeEffect(host, []); //~ animation-frames
  const wait = host.setTimeout(paint, 120);
  host.clearTimeout(wait);
}
