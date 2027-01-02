// Single authoritative owner for game-to-wiki navigation links.

export const WIKI_TOPICS = Object.freeze({
  home: Object.freeze(['Home']),
  world: Object.freeze(['World-and-Zones']),
  terrain: Object.freeze(['World-and-Zones', 'sectors-and-terrain-movement']),
  weather: Object.freeze(['World-and-Zones', 'time-calendar-and-weather']),
  zones: Object.freeze(['World-and-Zones', 'complete-zone-directory-all-150-zones']),
  atlas: Object.freeze(['Web-Client-Manual', 'the-interactive-atlas-auto-mapper']),
  commands: Object.freeze(['Command-Reference']),
  glossary: Object.freeze(['Glossary']),
  spells: Object.freeze(['Spells-and-Skills']),
  equipment: Object.freeze(['Combat-and-Equipment', 'equipment-slots-and-restrictions']),
  classes: Object.freeze(['Classes-and-Races']),
  guilds: Object.freeze(['Guilds-and-Clans']),
});

export function wikiHref(pageId, anchor = '') {
  if (typeof pageId !== 'string' || !pageId) return '/wiki';
  return '/wiki#' + pageId + (anchor ? '--' + anchor : '');
}

export function wikiSearchHref(query) {
  const trimmed = typeof query === 'string' ? query.trim() : '';
  if (!trimmed) return '/wiki';
  return '/wiki?q=' + encodeURIComponent(trimmed);
}

export function topicHref(topic) {
  if (typeof topic !== 'string' || !Object.hasOwn(WIKI_TOPICS, topic)) return '/wiki';
  const [pageId, anchor = ''] = WIKI_TOPICS[topic];
  return wikiHref(pageId, anchor);
}

export function configureWikiAnchor(anchor, href) {
  if (!anchor) return anchor;
  if (typeof anchor.setAttribute === 'function') {
    anchor.setAttribute('href', href);
    anchor.setAttribute('target', '_blank');
    anchor.setAttribute('rel', 'noopener');
  } else {
    anchor.href = href;
    anchor.target = '_blank';
    anchor.rel = 'noopener';
  }
  return anchor;
}

export function bindWikiLinks(root = document) {
  if (!root || typeof root.querySelectorAll !== 'function') return [];
  const bound = [];
  for (const anchor of root.querySelectorAll('a[data-wiki]')) {
    const topic = anchor.dataset?.wiki ?? anchor.getAttribute?.('data-wiki') ?? '';
    configureWikiAnchor(anchor, topicHref(topic));
    bound.push(anchor);
  }
  return bound;
}
