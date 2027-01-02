import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
import {
  slugify,
  plainText,
  parseInline,
  parseMarkdown,
  resolveLink,
  parseHash,
  searchPages,
  renderBlocks,
  mountWiki,
} from '../web/wiki.js';
import {
  WIKI_TOPICS,
  wikiHref,
  wikiSearchHref,
  topicHref,
  configureWikiAnchor,
  bindWikiLinks,
} from '../web/wiki-links.js';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = join(HERE, '..', '..');
const WIKI_DIR = join(REPO_ROOT, 'docs', 'wiki');

const PAGE_DEFS = [
  { id: 'Home', file: 'Home.md', title: 'Home', category: 'Start' },
  { id: 'Getting-Started', file: 'Getting-Started.md', title: 'Getting Started', category: 'Player Essentials' },
  { id: 'Web-Client-Manual', file: 'Web-Client-Manual.md', title: 'Web Client Manual', category: 'Player Essentials' },
  { id: 'Command-Reference', file: 'Command-Reference.md', title: 'Command Reference', category: 'Player Essentials' },
  { id: 'Combat-and-Equipment', file: 'Combat-and-Equipment.md', title: 'Combat and Equipment', category: 'Characters, Magic, and Combat' },
  { id: 'Classes-and-Races', file: 'Classes-and-Races.md', title: 'Classes and Races', category: 'Characters, Magic, and Combat' },
  { id: 'Spells-and-Skills', file: 'Spells-and-Skills.md', title: 'Spells and Skills', category: 'Characters, Magic, and Combat' },
  { id: 'Guilds-and-Clans', file: 'Guilds-and-Clans.md', title: 'Guilds and Clans', category: 'Characters, Magic, and Combat' },
  { id: 'World-and-Zones', file: 'World-and-Zones.md', title: 'World and Zones', category: 'World and Reference' },
  { id: 'Glossary', file: 'Glossary.md', title: 'Glossary', category: 'World and Reference' },
  { id: 'Builder-and-Gods-Manual', file: 'Builder-and-Gods-Manual.md', title: 'Builder and Gods Manual', category: 'Staff and Administration' },
];

const REAL_PAGES = PAGE_DEFS.map((def) => ({
  ...def,
  markdown: readFileSync(join(WIKI_DIR, def.file), 'utf8'),
}));

// Minimal DOM fake for Node verification of safe DOM rendering (no innerHTML).
function createFakeDocument() {
  class FakeNode {
    constructor(type) {
      this.nodeType = type;
      this.children = [];
      this.attrs = new Map();
      this.listeners = new Map();
      this.classList = {
        _set: new Set(),
        toggle(name, force) {
          if (force === undefined) {
            if (this._set.has(name)) { this._set.delete(name); return false; }
            this._set.add(name); return true;
          }
          if (force) this._set.add(name); else this._set.delete(name);
          return Boolean(force);
        },
        contains(name) { return this._set.has(name); },
      };
      this.hidden = false;
      this.value = '';
      this.dataset = {};
      this._text = '';
    }
    set id(v) { this.attrs.set('id', v); }
    get id() { return this.attrs.get('id') || ''; }
    set className(v) { this.attrs.set('class', v); }
    get className() { return this.attrs.get('class') || ''; }
    set textContent(v) {
      this.children = [];
      this._text = String(v);
    }
    get textContent() {
      if (this.children.length === 0) return this._text;
      return this.children.map((c) => c.textContent).join('');
    }
    setAttribute(k, v) { this.attrs.set(k, String(v)); }
    getAttribute(k) { return this.attrs.has(k) ? this.attrs.get(k) : null; }
    removeAttribute(k) { this.attrs.delete(k); }
    appendChild(child) {
      if (child.nodeType === 'fragment') {
        for (const c of child.children) this.children.push(c);
        child.children = [];
      } else {
        this.children.push(child);
      }
      return child;
    }
    replaceChildren(...nodes) {
      this.children = [];
      this._text = '';
      for (const n of nodes) this.appendChild(n);
    }
    addEventListener(ev, fn) {
      if (!this.listeners.has(ev)) this.listeners.set(ev, []);
      this.listeners.get(ev).push(fn);
    }
    dispatch(ev, eventObj = {}) {
      for (const fn of this.listeners.get(ev) || []) fn(eventObj);
    }
    focus() {}
    blur() {}
    select() {}
    scrollIntoView() {}
    findAll(pred, acc = []) {
      if (pred(this)) acc.push(this);
      for (const c of this.children) c.findAll(pred, acc);
      return acc;
    }
  }

  class FakeElement extends FakeNode {
    constructor(tag) {
      super('element');
      this.tagName = tag.toUpperCase();
    }
  }

  const byId = new Map();
  const docListeners = new Map();
  const documentElement = new FakeElement('html');

  function makeEl(tag, id) {
    const el = new FakeElement(tag);
    if (id) {
      el.id = id;
      byId.set(id, el);
    }
    return el;
  }

  for (const id of [
    'nav', 'prose', 'breadcrumb', 'pager', 'toc', 'toc-rail',
    'search', 'search-hint', 'search-clear', 'search-panel',
    'page-view', 'sidebar', 'backdrop', 'menu-toggle', 'menu-close',
    'theme', 'theme-name',
  ]) {
    makeEl('div', id);
  }

  return {
    title: '',
    documentElement,
    activeElement: null,
    createElement(tag) { return new FakeElement(tag); },
    createTextNode(text) {
      const n = new FakeNode('text');
      n._text = String(text);
      return n;
    },
    createDocumentFragment() { return new FakeNode('fragment'); },
    getElementById(id) {
      if (byId.has(id)) return byId.get(id);
      const prose = byId.get('prose');
      const found = prose.findAll((n) => n.id === id);
      return found[0] || null;
    },
    addEventListener(ev, fn) {
      if (!docListeners.has(ev)) docListeners.set(ev, []);
      docListeners.get(ev).push(fn);
    },
    dispatch(ev, eventObj = {}) {
      for (const fn of docListeners.get(ev) || []) fn(eventObj);
    },
  };
}

function collectLinks(blocks, out = []) {
  const walkInline = (nodes) => {
    for (const n of nodes || []) {
      if (n.type === 'link') {
        out.push(n.href);
        walkInline(n.label);
      } else if (n.children) {
        walkInline(n.children);
      }
    }
  };
  for (const b of blocks || []) {
    if (b.type === 'heading' || b.type === 'paragraph') walkInline(b.children);
    else if (b.type === 'blockquote') collectLinks(b.children, out);
    else if (b.type === 'details') {
      walkInline(b.summary);
      collectLinks(b.children, out);
    } else if (b.type === 'list') {
      for (const item of b.items) {
        walkInline(item.children);
        collectLinks(item.sublists, out);
      }
    } else if (b.type === 'table') {
      for (const cell of b.header) walkInline(cell);
      for (const row of b.rows) for (const cell of row) walkInline(cell);
    }
  }
  return out;
}

test('wiki: all 11 real docs/wiki/*.md pages parse cleanly with non-empty headings', () => {
  assert.equal(REAL_PAGES.length, 11);
  for (const page of REAL_PAGES) {
    const ast = parseMarkdown(page.markdown);
    assert.ok(ast.blocks.length > 5, `${page.id} should produce multiple blocks`);
    assert.ok(ast.headings.length >= 2, `${page.id} should have headings`);
    assert.equal(ast.headings[0].level, 1, `${page.id} should start with an H1`);
    assert.ok(ast.headings[0].text.length > 0, `${page.id} H1 should be non-empty`);
    // Every heading id on a page must be unique
    const ids = ast.headings.map((h) => h.id);
    assert.equal(new Set(ids).size, ids.length, `${page.id} heading IDs must be unique`);
  }
});

test('wiki: World-and-Zones.md parses <details>/<summary> containing the 150-zone table', () => {
  const world = REAL_PAGES.find((p) => p.id === 'World-and-Zones');
  const ast = parseMarkdown(world.markdown);
  const detailsBlocks = ast.blocks.filter((b) => b.type === 'details');
  assert.equal(detailsBlocks.length, 1, 'World-and-Zones should have one details block');

  const details = detailsBlocks[0];
  assert.match(plainText(details.summary), /Expand Full 150-Zone Table \(Zones 0–149\)/);
  assert.equal(details.summary[0].type, 'strong', 'summary <strong> is parsed into a strong node');

  const tables = details.children.filter((b) => b.type === 'table');
  assert.equal(tables.length, 1, 'details block should contain the zone directory table');
  assert.equal(tables[0].rows.length, 150, 'zone directory table should contain all 150 zones');
  assert.equal(plainText(tables[0].rows[0][0]), '0');
  assert.equal(plainText(tables[0].rows[0][2]), 'System Area');
  assert.equal(plainText(tables[0].rows[149][0]), '149');
});

test('wiki: every relative .md link and #anchor across all 11 real pages resolves to a valid page and heading', () => {
  const headingsByPage = new Map();
  const astByPage = new Map();
  for (const page of REAL_PAGES) {
    const ast = parseMarkdown(page.markdown);
    astByPage.set(page.id, ast);
    headingsByPage.set(page.id, new Set(ast.headings.map((h) => h.id)));
  }

  let totalWikiLinks = 0;
  for (const page of REAL_PAGES) {
    const links = collectLinks(astByPage.get(page.id).blocks);
    for (const href of links) {
      const resolved = resolveLink(href, page.id, REAL_PAGES);
      assert.ok(resolved, `Unresolved link "${href}" in ${page.file}`);
      if (resolved.kind === 'wiki') {
        totalWikiLinks++;
        assert.ok(headingsByPage.has(resolved.pageId), `Target page "${resolved.pageId}" missing for "${href}" in ${page.file}`);
        if (resolved.anchor) {
          assert.ok(
            headingsByPage.get(resolved.pageId).has(resolved.anchor),
            `Anchor "#${resolved.anchor}" not found in ${resolved.pageId} (linked from ${page.file} as "${href}")`
          );
        }
      }
    }
  }
  assert.ok(totalWikiLinks >= 150, `Expected 150+ cross-wiki links, found ${totalWikiLinks}`);
});

test('wiki: raw HTML XSS and unsafe link schemes are treated as plain text or blocked', () => {
  const payload = [
    '# Safety Test',
    '',
    'Hello <script>alert(1)</script> and <img src=x onerror=alert(1)> and `cast <spell> <target>`.',
    '',
    'Bad links: [js](javascript:alert(1)) [JS](JAVASCRIPT:alert(1)) [data](data:text/html,<script>alert(1)</script>) [vb](vbscript:msgbox(1)) [proto](//evil.example/x)',
    '',
    'Good links: [home](Home.md) [ext](https://example.com/path?a=1) [http](http://example.org)',
  ].join('\n');

  const ast = parseMarkdown(payload);
  const doc = createFakeDocument();
  const frag = renderBlocks(doc, ast.blocks, { pageId: 'Home', pages: REAL_PAGES });
  const root = doc.createElement('div');
  root.appendChild(frag);

  // Zero dangerous tags created
  const dangerous = root.findAll((n) => n.nodeType === 'element' && ['SCRIPT', 'IMG', 'SVG', 'IFRAME', 'STYLE'].includes(n.tagName));
  assert.equal(dangerous.length, 0);

  // Raw <script> text is preserved as harmless textContent
  assert.match(root.textContent, /<script>alert\(1\)<\/script>/);
  assert.match(root.textContent, /cast <spell> <target>/);

  // Only safe links become <a> elements; blocked links become <span class="broken-link">
  const anchors = root.findAll((n) => n.nodeType === 'element' && n.tagName === 'A');
  const hrefs = anchors.map((a) => a.getAttribute('href'));
  assert.deepEqual(hrefs, ['#Home', 'https://example.com/path?a=1', 'http://example.org/']);
  assert.equal(anchors[1].getAttribute('rel'), 'noopener noreferrer');
  assert.equal(anchors[1].getAttribute('target'), '_blank');

  const blockedSpans = root.findAll((n) => n.nodeType === 'element' && n.tagName === 'SPAN' && n.className === 'broken-link');
  assert.equal(blockedSpans.length, 5);

  for (const bad of [
    'javascript:alert(1)',
    '  JAVASCRIPT:alert(1)  ',
    'data:text/html,<script>alert(1)</script>',
    'vbscript:msgbox(1)',
    'file:///etc/passwd',
    'javascript:\nalert(1)',
    '//evil.example/path',
    'NonExistent.md',
  ]) {
    assert.equal(resolveLink(bad, 'Home', REAL_PAGES), null, `Must block "${bad}"`);
  }
});

test('wiki: searchPages finds real Thieves\' World terms with accurate matches and snippets', () => {
  const cases = [
    ['Sanctuary', 'World-and-Zones'],
    ['reincarnate', null],
    ['Tabletop', 'Web-Client-Manual'],
    ['instazone', 'Builder-and-Gods-Manual'],
    ['Last-Event-ID', 'Web-Client-Manual'],
  ];

  for (const [query, expectedPageId] of cases) {
    const results = searchPages(REAL_PAGES, query);
    assert.ok(results.length >= 1, `Expected results for "${query}"`);
    for (const r of results) {
      assert.ok(r.pageId && r.title, `Result for "${query}" has pageId and title`);
      assert.ok(r.snippet.length > 0, `Result for "${query}" has non-empty snippet`);
      assert.ok(r.score > 0, `Result for "${query}" has positive score`);
    }
    if (expectedPageId) {
      assert.ok(
        results.some((r) => r.pageId === expectedPageId),
        `Expected "${expectedPageId}" in search results for "${query}", got: ${results.map((r) => r.pageId).join(', ')}`
      );
    }
  }

  assert.deepEqual(searchPages(REAL_PAGES, '   '), []);
  assert.deepEqual(searchPages(REAL_PAGES, 'xyzzynotarealword999'), []);
});

test('wiki: parser handles escaped pipes in tables, nested lists, blockquotes, code fences, <br>, and slugify', () => {
  assert.equal(slugify('Practicing & Buying Practices'), 'practicing--buying-practices');
  assert.equal(slugify('3D Character Sheet, Equipment, and Effects'), '3d-character-sheet-equipment-and-effects');

  const sample = [
    '# Title',
    '',
    '> Quote line 1',
    '> Quote **bold**',
    '',
    '---',
    '',
    '```sh',
    'tw web --port 6002',
    '```',
    '',
    '- Parent A',
    '  - Child A1',
    '  - Child A2',
    '- Parent B',
    '  1. Ordered sub 1',
    '  2. Ordered sub 2',
    '',
    '| Cmd | Syntax | Notes |',
    '| :--- | :---: | ---: |',
    '| `open` | `open\\|close <door>` | Line 1<br>Line 2 |',
  ].join('\n');

  const ast = parseMarkdown(sample);
  assert.equal(ast.blocks[0].type, 'heading');
  assert.equal(ast.blocks[1].type, 'blockquote');
  assert.equal(ast.blocks[2].type, 'hr');
  assert.equal(ast.blocks[3].type, 'code');
  assert.equal(ast.blocks[3].lang, 'sh');
  assert.equal(ast.blocks[3].code, 'tw web --port 6002');

  const list = ast.blocks[4];
  assert.equal(list.type, 'list');
  assert.equal(list.ordered, false);
  assert.equal(list.items.length, 2);
  assert.equal(list.items[0].sublists[0].ordered, false);
  assert.equal(list.items[0].sublists[0].items.length, 2);
  assert.equal(list.items[1].sublists[0].ordered, true);
  assert.equal(list.items[1].sublists[0].items.length, 2);

  const table = ast.blocks[5];
  assert.equal(table.type, 'table');
  assert.deepEqual(table.alignments, ['left', 'center', 'right']);
  assert.equal(table.rows.length, 1);
  assert.equal(plainText(table.rows[0][1]), 'open|close <door>');
  assert.ok(table.rows[0][2].some((n) => n.type === 'br'), '<br> parsed inside table cell');

  assert.deepEqual(parseHash('#Glossary--sanctuary', REAL_PAGES), { pageId: 'Glossary', anchor: 'sanctuary' });
  assert.deepEqual(parseHash('', REAL_PAGES), { pageId: 'Home', anchor: '' });
  assert.deepEqual(parseHash('#UnknownPage', REAL_PAGES), { pageId: 'Home', anchor: '' });
});

test('wiki: mountWiki wires navigation, TOC, prev/next pager, search highlighting, and hash routing', () => {
  const doc = createFakeDocument();
  const winListeners = new Map();
  const win = {
    location: { hash: '#Getting-Started' },
    scrollTo() {},
    addEventListener(ev, fn) {
      if (!winListeners.has(ev)) winListeners.set(ev, []);
      winListeners.get(ev).push(fn);
    },
  };

  const api = mountWiki(doc, REAL_PAGES, win);
  assert.equal(doc.title, "Getting Started — Thieves' World Wiki");
  assert.ok(doc.getElementById('prose').children.length > 5);
  assert.ok(doc.getElementById('toc').findAll((n) => n.tagName === 'A').length > 0);
  const pagerLinks = doc.getElementById('pager').findAll((n) => n.tagName === 'A');
  assert.equal(pagerLinks.length, 2);
  assert.equal(pagerLinks[0].getAttribute('href'), '#Home');
  assert.equal(pagerLinks[1].getAttribute('href'), '#Web-Client-Manual');

  // Search renders <mark> highlights without touching innerHTML
  api.search('Tabletop');
  assert.equal(doc.getElementById('search-panel').hidden, false);
  assert.equal(doc.getElementById('page-view').hidden, true);
  assert.ok(doc.getElementById('search-panel').findAll((n) => n.tagName === 'MARK').length >= 1);

  // Hash navigation clears search and switches page
  win.location.hash = '#World-and-Zones--complete-zone-directory-all-150-zones';
  for (const fn of winListeners.get('hashchange') || []) fn();
  assert.equal(doc.getElementById('search-panel').hidden, true);
  assert.equal(doc.getElementById('page-view').hidden, false);
  assert.equal(doc.title, "World and Zones — Thieves' World Wiki");
  assert.ok(doc.getElementById('prose').findAll((n) => n.tagName === 'DETAILS').length === 1);
});

test('wiki: mountWiki supports ?q= query string search on initial load', () => {
  const doc = createFakeDocument();
  const win = {
    location: { hash: '', search: '?q=Sanctuary' },
    scrollTo() {},
    addEventListener() {},
  };

  mountWiki(doc, REAL_PAGES, win);
  assert.equal(doc.getElementById('search').value, 'Sanctuary');
  assert.equal(doc.getElementById('search-panel').hidden, false);
  assert.equal(doc.getElementById('page-view').hidden, true);
  const cards = doc.getElementById('search-panel').findAll((n) => n.tagName === 'A' && n.className === 'search-card');
  assert.ok(cards.length >= 1, 'Expected search result cards for ?q=Sanctuary');
  assert.ok(
    cards.some((a) => (a.getAttribute('href') || '').startsWith('#World-and-Zones')),
    'Expected World-and-Zones in ?q=Sanctuary results'
  );
  assert.ok(doc.getElementById('search-panel').findAll((n) => n.tagName === 'MARK').length >= 1);

  // Clicking the clear button hides search results and reveals the rendered fallback page
  doc.getElementById('search-clear').dispatch('click');
  assert.equal(doc.getElementById('search').value, '');
  assert.equal(doc.getElementById('search-panel').hidden, true);
  assert.equal(doc.getElementById('page-view').hidden, false);
  assert.equal(doc.title, "Home — Thieves' World Wiki");
});

test('wiki: static CSP and semguard hygiene checks on wiki.js, wiki-links.js, and wiki.html', () => {
  const html = readFileSync(join(REPO_ROOT, 'runner', 'web', 'wiki.html'), 'utf8');

  for (const file of ['wiki.js', 'wiki-links.js']) {
    const js = readFileSync(join(REPO_ROOT, 'runner', 'web', file), 'utf8');
    for (const forbidden of [
      /\binnerHTML\b/,
      /\bouterHTML\b/,
      /\binsertAdjacentHTML\b/,
      /\bfetch\b/,
      /\bXMLHttpRequest\b/,
      /\bWebSocket\b/,
      /\bEventSource\b/,
      /\bsendBeacon\b/,
      /\brequestAnimationFrame\b/,
      /\bcancelAnimationFrame\b/,
      /\.animate\s*\(/,
    ]) {
      assert.doesNotMatch(js, forbidden, `${file} must not contain ${forbidden}`);
    }
  }

  assert.doesNotMatch(html, /<style[\s>]/i, 'wiki.html must not contain inline <style>');
  assert.doesNotMatch(html, /<script(?![^>]*\bsrc=)[^>]*>/i, 'wiki.html must not contain inline <script>');
});

test('wiki: every WIKI_TOPICS entry and every data-wiki anchor in index.html resolves to a real page and heading', () => {
  const headingsByPage = new Map(
    REAL_PAGES.map((p) => [p.id, new Set(parseMarkdown(p.markdown).headings.map((h) => h.id))])
  );

  // Verify helper functions and edge cases
  assert.equal(wikiHref('Home'), '/wiki#Home');
  assert.equal(wikiHref('World-and-Zones', 'sanctuary'), '/wiki#World-and-Zones--sanctuary');
  assert.equal(wikiHref(''), '/wiki');
  assert.equal(wikiSearchHref('Fire Shield'), '/wiki?q=Fire%20Shield');
  assert.equal(wikiSearchHref('   '), '/wiki');
  assert.equal(topicHref('nonexistent'), '/wiki');
  assert.equal(topicHref('toString'), '/wiki');

  const plainAnchor = {};
  configureWikiAnchor(plainAnchor, '/wiki?q=Haste');
  assert.deepEqual(plainAnchor, { href: '/wiki?q=Haste', target: '_blank', rel: 'noopener' });

  // Every WIKI_TOPICS entry must target a real page and heading
  const topicKeys = Object.keys(WIKI_TOPICS);
  assert.ok(topicKeys.length >= 12, `Expected at least 12 topics, found ${topicKeys.length}`);
  for (const topic of topicKeys) {
    const [pageId, anchor = ''] = WIKI_TOPICS[topic];
    assert.ok(headingsByPage.has(pageId), `WIKI_TOPICS.${topic} references unknown page "${pageId}"`);
    if (anchor) {
      assert.ok(
        headingsByPage.get(pageId).has(anchor),
        `WIKI_TOPICS.${topic} references unknown anchor "#${anchor}" in ${pageId}`
      );
    }
    const href = topicHref(topic);
    assert.equal(href, anchor ? `/wiki#${pageId}--${anchor}` : `/wiki#${pageId}`);
  }

  // index.html must route every contextual wiki link through data-wiki + bindWikiLinks
  const index = readFileSync(join(REPO_ROOT, 'runner', 'web', 'index.html'), 'utf8');
  assert.doesNotMatch(index, /href="\/wiki#/, 'index.html must not hardcode /wiki# hashes; use data-wiki');

  const dataWikiTags = [...index.matchAll(/<a\b[^>]*\bdata-wiki="([^"]+)"[^>]*>/g)];
  assert.ok(dataWikiTags.length >= 12, `Expected 12+ data-wiki anchors in index.html, found ${dataWikiTags.length}`);

  const doc = createFakeDocument();
  const anchors = dataWikiTags.map(([tag, topic]) => {
    assert.match(tag, /\bhref="\/wiki"/, `data-wiki="${topic}" must have fallback href="/wiki"`);
    assert.match(tag, /\btarget="_blank"/, `data-wiki="${topic}" must open in a new tab`);
    assert.match(tag, /\brel="[^"]*\bnoopener\b/, `data-wiki="${topic}" must set rel="noopener"`);
    assert.ok(Object.hasOwn(WIKI_TOPICS, topic), `index.html references unknown data-wiki topic "${topic}"`);
    const el = doc.createElement('a');
    el.dataset.wiki = topic;
    el.setAttribute('href', '/wiki');
    return el;
  });

  const fakeRoot = {
    querySelectorAll(selector) {
      assert.equal(selector, 'a[data-wiki]');
      return anchors;
    },
  };
  const bound = bindWikiLinks(fakeRoot);
  assert.equal(bound.length, anchors.length);

  for (const el of bound) {
    const href = el.getAttribute('href');
    assert.equal(el.getAttribute('target'), '_blank');
    assert.equal(el.getAttribute('rel'), 'noopener');
    assert.ok(href && href.startsWith('/wiki#'), `Expected bound hash href, got "${href}"`);
    const hash = href.slice('/wiki'.length);
    const { pageId, anchor } = parseHash(hash, REAL_PAGES);
    assert.equal(hash.slice(1).split('--')[0], pageId, `Unknown wiki page in ${href}`);
    if (anchor) {
      assert.ok(
        headingsByPage.get(pageId)?.has(anchor),
        `Anchor "#${anchor}" not found in ${pageId} for ${href}`
      );
    }
  }
});
