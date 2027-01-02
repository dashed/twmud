function bypassStream() {
  const post = fetch; //~ browser-transport
  window.fetch('/command'); //~ browser-transport
  navigator.sendBeacon('/command'); //~ browser-transport
  new WebSocket('/ws'); //~ browser-transport
  new EventSource('/events'); //~ browser-transport
  new XMLHttpRequest(); //~ browser-transport
}
