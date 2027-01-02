// Thieves' World Wiki: pure Markdown parser, link resolver, search engine,
// and safe DOM renderer (zero HTML string injection, zero network calls).

const SAFE_EXTERNAL_SCHEMES = new Set(['http:', 'https:']);
const THEMES = ['auto', 'light', 'dark'];
const THEME_WORDS = { auto: 'Auto', light: 'Light', dark: 'Dark' };

/**
 * GitHub-style heading anchor slug.
 * Strips inline formatting, lowercases, removes punctuation outside letters,
 * digits, spaces, and hyphens, and turns spaces into hyphens.
 */
export function slugify(text) {
  if (typeof text !== 'string') return '';
  return text
    .replace(/<\/?strong>/gi, '')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/[`*_~]/g, '')
    .toLowerCase()
    .trim()
    .replace(/[^\p{L}\p{N}\s-]/gu, '')
    .replace(/ /g, '-');
}

/**
 * Extract plain readable text from inline AST nodes.
 */
export function plainText(inlines) {
  if (!Array.isArray(inlines)) return '';
  let out = '';
  for (const node of inlines) {
    if (!node) continue;
    if (node.type === 'text' || node.type === 'code') {
      out += node.text;
    } else if (node.type === 'br') {
      out += ' ';
    } else if (node.type === 'link') {
      out += plainText(node.label);
    } else if (node.children) {
      out += plainText(node.children);
    }
  }
  return out;
}

/**
 * Parse inline Markdown formatting into safe AST nodes.
 * Supports: code spans, links, bold (** / __ / <strong>), italic (* / _),
 * explicit <br>, and backslash escapes. All other <...> sequences are kept as
 * literal plain text.
 */
export function parseInline(input) {
  if (typeof input !== 'string' || input.length === 0) return [];
  const nodes = [];
  let buf = '';
  let i = 0;
  const len = input.length;

  const flush = () => {
    if (buf.length > 0) {
      nodes.push({ type: 'text', text: buf });
      buf = '';
    }
  };

  while (i < len) {
    const ch = input[i];

    // Backslash escape for ASCII punctuation
    if (ch === '\\' && i + 1 < len && /[\\`*_{}[\]()#+\-.!|<>~]/.test(input[i + 1])) {
      buf += input[i + 1];
      i += 2;
      continue;
    }

    // Inline code span: `...` or ``...``
    if (ch === '`') {
      let ticks = 1;
      while (i + ticks < len && input[i + ticks] === '`') ticks++;
      const delim = '`'.repeat(ticks);
      const close = input.indexOf(delim, i + ticks);
      if (close !== -1) {
        flush();
        let code = input.slice(i + ticks, close);
        if (code.length >= 2 && code.startsWith(' ') && code.endsWith(' ') && code.trim().length > 0) {
          code = code.slice(1, -1);
        }
        nodes.push({ type: 'code', text: code });
        i = close + ticks;
        continue;
      }
      buf += delim;
      i += ticks;
      continue;
    }

    // Explicit benign <br> or <strong>...</strong>
    if (ch === '<') {
      const rest = input.slice(i);
      const brMatch = rest.match(/^<br\s*\/?>/i);
      if (brMatch) {
        flush();
        nodes.push({ type: 'br' });
        i += brMatch[0].length;
        continue;
      }
      const strongMatch = rest.match(/^<strong>([\s\S]*?)<\/strong>/i);
      if (strongMatch) {
        flush();
        nodes.push({ type: 'strong', children: parseInline(strongMatch[1]) });
        i += strongMatch[0].length;
        continue;
      }
      // Everything else (including <script>, <vnum>, <target>) is literal text
      buf += ch;
      i++;
      continue;
    }

    // Markdown link: [label](href)
    if (ch === '[') {
      const parsed = matchLink(input, i);
      if (parsed) {
        flush();
        nodes.push({
          type: 'link',
          label: parseInline(parsed.label),
          href: parsed.href,
        });
        i = parsed.nextIndex;
        continue;
      }
      buf += ch;
      i++;
      continue;
    }

    // Bold: **text** or __text__
    if ((ch === '*' && input[i + 1] === '*') || (ch === '_' && input[i + 1] === '_')) {
      const delim = ch + ch;
      const close = findClosingDelim(input, i + 2, delim);
      if (close !== -1) {
        flush();
        nodes.push({ type: 'strong', children: parseInline(input.slice(i + 2, close)) });
        i = close + 2;
        continue;
      }
      buf += delim;
      i += 2;
      continue;
    }

    // Italic: *text* or word-bounded _text_
    if (ch === '*' || (ch === '_' && (i === 0 || !/[A-Za-z0-9]/.test(input[i - 1])))) {
      if (i + 1 < len && input[i + 1] !== ' ' && input[i + 1] !== ch) {
        const close = findClosingSingleDelim(input, i + 1, ch);
        if (close !== -1) {
          flush();
          nodes.push({ type: 'em', children: parseInline(input.slice(i + 1, close)) });
          i = close + 1;
          continue;
        }
      }
      buf += ch;
      i++;
      continue;
    }

    buf += ch;
    i++;
  }

  flush();
  return nodes;
}

function matchLink(input, start) {
  let depth = 0;
  let i = start;
  const len = input.length;
  let inCode = false;
  while (i < len) {
    const ch = input[i];
    if (ch === '\\' && !inCode) {
      i += 2;
      continue;
    }
    if (ch === '`') {
      inCode = !inCode;
      i++;
      continue;
    }
    if (!inCode) {
      if (ch === '[') depth++;
      else if (ch === ']') {
        depth--;
        if (depth === 0) break;
      }
    }
    i++;
  }
  if (depth !== 0 || i + 1 >= len || input[i + 1] !== '(') return null;

  const label = input.slice(start + 1, i);
  let j = i + 2;
  let parenDepth = 1;
  while (j < len && parenDepth > 0) {
    const ch = input[j];
    if (ch === '\\') {
      j += 2;
      continue;
    }
    if (ch === '(') parenDepth++;
    else if (ch === ')') parenDepth--;
    if (parenDepth > 0) j++;
  }
  if (parenDepth !== 0) return null;
  const rawHref = input.slice(i + 2, j).trim();
  // Strip optional title part: url "title"
  const titleSplit = rawHref.match(/^(\S+)(?:\s+["'][^"']*["'])?$/);
  const href = titleSplit ? titleSplit[1] : rawHref;
  return { label, href, nextIndex: j + 1 };
}

function findClosingDelim(input, from, delim) {
  let i = from;
  const len = input.length;
  while (i < len) {
    if (input[i] === '\\') {
      i += 2;
      continue;
    }
    if (input[i] === '`') {
      const endCode = input.indexOf('`', i + 1);
      if (endCode === -1) return -1;
      i = endCode + 1;
      continue;
    }
    if (input.startsWith(delim, i) && i > from && input[i - 1] !== ' ') {
      return i;
    }
    i++;
  }
  return -1;
}

function findClosingSingleDelim(input, from, ch) {
  let i = from;
  const len = input.length;
  while (i < len) {
    if (input[i] === '\\') {
      i += 2;
      continue;
    }
    if (input[i] === '`') {
      const endCode = input.indexOf('`', i + 1);
      if (endCode === -1) return -1;
      i = endCode + 1;
      continue;
    }
    if (input[i] === ch && input[i + 1] !== ch && input[i - 1] !== ' ') {
      if (ch === '_' && i + 1 < len && /[A-Za-z0-9]/.test(input[i + 1])) {
        i++;
        continue;
      }
      return i;
    }
    i++;
  }
  return -1;
}

const TABLE_SEP_RE = /^\s*\|?\s*:?-{3,}:?\s*(?:\|\s*:?-{3,}:?\s*)*\|?\s*$/;
const HR_RE = /^\s*(?:---+|\*\*\*+|___+)\s*$/;
const HEADING_RE = /^(#{1,6})\s+(.+?)(?:\s+#+)?\s*$/;
const FENCE_RE = /^(\s*)(`{3,}|~{3,})\s*(\S*)\s*$/;
const LIST_ITEM_RE = /^(\s*)([-*+]|\d+\.)\s+(.*)$/;
const DETAILS_OPEN_RE = /^\s*<details(\s+open)?>\s*$/i;
const DETAILS_CLOSE_RE = /^\s*<\/details>\s*$/i;
const SUMMARY_LINE_RE = /^\s*<summary>([\s\S]*?)<\/summary>\s*$/i;

function splitTableRow(line) {
  let trimmed = line.trim();
  if (trimmed.startsWith('|')) trimmed = trimmed.slice(1);
  if (trimmed.endsWith('|') && !trimmed.endsWith('\\|')) trimmed = trimmed.slice(0, -1);

  const cells = [];
  let cur = '';
  for (let i = 0; i < trimmed.length; i++) {
    const ch = trimmed[i];
    if (ch === '\\' && trimmed[i + 1] === '|') {
      cur += '|';
      i++;
      continue;
    }
    if (ch === '|') {
      cells.push(cur.trim());
      cur = '';
      continue;
    }
    cur += ch;
  }
  cells.push(cur.trim());
  return cells;
}

function parseTableAlignments(sepLine) {
  return splitTableRow(sepLine).map((cell) => {
    const left = cell.startsWith(':');
    const right = cell.endsWith(':');
    if (left && right) return 'center';
    if (right) return 'right';
    if (left) return 'left';
    return null;
  });
}

function isTableStart(lines, idx) {
  if (idx + 1 >= lines.length) return false;
  const head = lines[idx];
  const sep = lines[idx + 1];
  if (!head.includes('|')) return false;
  if (!TABLE_SEP_RE.test(sep)) return false;
  return splitTableRow(head).length >= 1 && splitTableRow(sep).length >= 1;
}

function parseList(lines, startIdx) {
  const firstMatch = lines[startIdx].match(LIST_ITEM_RE);
  if (!firstMatch) return { block: null, nextIndex: startIdx };

  const baseIndent = firstMatch[1].length;
  const ordered = /\d+\./.test(firstMatch[2]);
  const startNum = ordered ? parseInt(firstMatch[2], 10) : 1;
  const items = [];
  let i = startIdx;

  while (i < lines.length) {
    const line = lines[i];
    if (line.trim() === '') {
      // Check if another list item at same or deeper indent follows
      let look = i + 1;
      while (look < lines.length && lines[look].trim() === '') look++;
      if (look < lines.length) {
        const nextMatch = lines[look].match(LIST_ITEM_RE);
        if (nextMatch && nextMatch[1].length >= baseIndent) {
          const sameType = /\d+\./.test(nextMatch[2]) === ordered;
          if (nextMatch[1].length > baseIndent || sameType) {
            i = look;
            continue;
          }
        }
      }
      break;
    }

    const m = line.match(LIST_ITEM_RE);
    if (!m) break;
    const indent = m[1].length;
    const itemOrdered = /\d+\./.test(m[2]);

    if (indent < baseIndent) break;

    if (indent > baseIndent) {
      // Nested sublist attached to previous item
      if (items.length === 0) break;
      const sub = parseList(lines, i);
      if (sub.block) {
        items[items.length - 1].sublists.push(sub.block);
        i = sub.nextIndex;
        continue;
      }
      break;
    }

    if (itemOrdered !== ordered) break;

    // Collect item text + indented continuation lines (non-list)
    const parts = [m[3].trim()];
    i++;
    while (i < lines.length) {
      const next = lines[i];
      if (next.trim() === '') break;
      if (LIST_ITEM_RE.test(next)) break;
      if (HEADING_RE.test(next) || FENCE_RE.test(next) || HR_RE.test(next) || DETAILS_OPEN_RE.test(next)) break;
      const leadSpaces = next.match(/^(\s*)/)[1].length;
      if (leadSpaces >= baseIndent + 2) {
        parts.push(next.trim());
        i++;
      } else {
        break;
      }
    }

    items.push({
      children: parseInline(parts.join(' ')),
      sublists: [],
    });
  }

  return {
    block: { type: 'list', ordered, start: startNum, items },
    nextIndex: i,
  };
}

function parseBlocks(lines, headingState) {
  const blocks = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];

    // Blank line
    if (line.trim() === '') {
      i++;
      continue;
    }

    // Fenced code block
    const fenceMatch = line.match(FENCE_RE);
    if (fenceMatch) {
      const markerChar = fenceMatch[2][0];
      const markerLen = fenceMatch[2].length;
      const lang = fenceMatch[3] || '';
      const codeLines = [];
      i++;
      while (i < lines.length) {
        const closeMatch = lines[i].match(FENCE_RE);
        if (closeMatch && closeMatch[2][0] === markerChar && closeMatch[2].length >= markerLen && closeMatch[3] === '') {
          i++;
          break;
        }
        codeLines.push(lines[i]);
        i++;
      }
      blocks.push({ type: 'code', lang, code: codeLines.join('\n') });
      continue;
    }

    // <details> ... </details>
    const detailsOpen = line.match(DETAILS_OPEN_RE);
    if (detailsOpen) {
      const open = Boolean(detailsOpen[1]);
      let depth = 1;
      const inner = [];
      i++;
      while (i < lines.length && depth > 0) {
        if (DETAILS_OPEN_RE.test(lines[i])) {
          depth++;
          inner.push(lines[i]);
        } else if (DETAILS_CLOSE_RE.test(lines[i])) {
          depth--;
          if (depth > 0) inner.push(lines[i]);
        } else {
          inner.push(lines[i]);
        }
        i++;
      }

      let summary = [{ type: 'text', text: 'Details' }];
      let bodyStart = 0;
      while (bodyStart < inner.length && inner[bodyStart].trim() === '') bodyStart++;
      if (bodyStart < inner.length) {
        const sm = inner[bodyStart].match(SUMMARY_LINE_RE);
        if (sm) {
          summary = parseInline(sm[1].trim());
          bodyStart++;
        }
      }
      const children = parseBlocks(inner.slice(bodyStart), headingState);
      blocks.push({ type: 'details', open, summary, children });
      continue;
    }

    // ATX heading
    const headingMatch = line.match(HEADING_RE);
    if (headingMatch) {
      const level = headingMatch[1].length;
      const raw = headingMatch[2].trim();
      const children = parseInline(raw);
      const text = plainText(children);
      const baseSlug = slugify(raw) || `section-${headingState.headings.length + 1}`;
      const seen = headingState.counts.get(baseSlug) || 0;
      headingState.counts.set(baseSlug, seen + 1);
      const id = seen === 0 ? baseSlug : `${baseSlug}-${seen}`;
      headingState.headings.push({ level, text, id });
      blocks.push({ type: 'heading', level, id, text, children });
      i++;
      continue;
    }

    // GFM pipe table (check before HR since `---` may be part of a separator)
    if (isTableStart(lines, i)) {
      const rawHeader = splitTableRow(lines[i]);
      const alignments = parseTableAlignments(lines[i + 1]);
      const colCount = rawHeader.length;
      const header = rawHeader.map((cell) => parseInline(cell));
      const rows = [];
      i += 2;
      while (i < lines.length) {
        const rowLine = lines[i];
        if (rowLine.trim() === '' || !rowLine.includes('|')) break;
        if (HEADING_RE.test(rowLine) || FENCE_RE.test(rowLine) || DETAILS_CLOSE_RE.test(rowLine)) break;
        const cells = splitTableRow(rowLine);
        while (cells.length < colCount) cells.push('');
        rows.push(cells.slice(0, colCount).map((cell) => parseInline(cell)));
        i++;
      }
      blocks.push({ type: 'table', alignments, header, rows });
      continue;
    }

    // Horizontal rule
    if (HR_RE.test(line)) {
      blocks.push({ type: 'hr' });
      i++;
      continue;
    }

    // Blockquote
    if (/^\s*>/.test(line)) {
      const quoteLines = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) {
        quoteLines.push(lines[i].replace(/^\s*>\s?/, ''));
        i++;
      }
      blocks.push({ type: 'blockquote', children: parseBlocks(quoteLines, headingState) });
      continue;
    }

    // List
    if (LIST_ITEM_RE.test(line)) {
      const { block, nextIndex } = parseList(lines, i);
      if (block) {
        blocks.push(block);
        i = nextIndex;
        continue;
      }
    }

    // Paragraph: collect lines until blank line or next block opener
    const paraLines = [];
    while (i < lines.length) {
      const cur = lines[i];
      if (cur.trim() === '') break;
      if (paraLines.length > 0) {
        if (
          FENCE_RE.test(cur) ||
          HEADING_RE.test(cur) ||
          HR_RE.test(cur) ||
          DETAILS_OPEN_RE.test(cur) ||
          DETAILS_CLOSE_RE.test(cur) ||
          /^\s*>/.test(cur) ||
          LIST_ITEM_RE.test(cur) ||
          isTableStart(lines, i)
        ) {
          break;
        }
      }
      paraLines.push(cur.trim());
      i++;
    }
    if (paraLines.length > 0) {
      blocks.push({ type: 'paragraph', children: parseInline(paraLines.join(' ')) });
    }
  }

  return blocks;
}

/**
 * Parse Markdown text into a structured AST and heading index.
 * Returns { blocks, headings }.
 */
export function parseMarkdown(markdown) {
  const text = typeof markdown === 'string' ? markdown : '';
  const lines = text.replace(/\r\n?/g, '\n').split('\n');
  const headingState = { headings: [], counts: new Map() };
  const blocks = parseBlocks(lines, headingState);
  return { blocks, headings: headingState.headings };
}

/**
 * Resolve a Markdown link href safely.
 * - Relative wiki links (`Getting-Started.md`, `Glossary.md#sanctuary`, `#anchor`)
 *   resolve to `{ kind: 'wiki', pageId, anchor, href }`.
 * - External URLs are permitted ONLY for `http:` and `https:`.
 * - Unsafe schemes (`javascript:`, `data:`, `vbscript:`, etc.) and unknown
 *   relative targets return `null`.
 */
export function resolveLink(href, currentPageId, pages) {
  if (typeof href !== 'string') return null;
  const trimmed = href.trim();
  if (!trimmed || /[\x00-\x1f\x7f]/.test(trimmed)) return null;

  // Same-page anchor: #section
  if (trimmed.startsWith('#')) {
    const anchor = trimmed.slice(1);
    const pageId = currentPageId || (pages && pages[0] ? pages[0].id : 'Home');
    return {
      kind: 'wiki',
      pageId,
      anchor,
      href: anchor ? `#${pageId}--${anchor}` : `#${pageId}`,
    };
  }

  // Scheme check (external URLs vs unsafe schemes)
  const schemeMatch = trimmed.match(/^([a-zA-Z][a-zA-Z0-9+.-]*):/);
  if (schemeMatch) {
    const scheme = `${schemeMatch[1].toLowerCase()}:`;
    if (!SAFE_EXTERNAL_SCHEMES.has(scheme)) return null;
    try {
      const parsed = new URL(trimmed);
      if (!SAFE_EXTERNAL_SCHEMES.has(parsed.protocol)) return null;
      return { kind: 'external', href: parsed.href };
    } catch {
      return null;
    }
  }

  // Protocol-relative URLs (//example.com) are rejected to keep external links explicit
  if (trimmed.startsWith('//')) return null;

  // Relative wiki page link: Page.md or Page.md#anchor
  const hashIdx = trimmed.indexOf('#');
  const rawTarget = (hashIdx === -1 ? trimmed : trimmed.slice(0, hashIdx)).replace(/^\.\//, '');
  const anchor = hashIdx === -1 ? '' : trimmed.slice(hashIdx + 1);
  const normalizedTarget = rawTarget.replace(/\.md$/i, '').toLowerCase();
  const list = Array.isArray(pages) ? pages : [];

  const match = list.find((p) => {
    if (!p) return false;
    const idMatch = typeof p.id === 'string' && p.id.toLowerCase() === normalizedTarget;
    const fileMatch = typeof p.file === 'string' && p.file.toLowerCase() === rawTarget.toLowerCase();
    return idMatch || fileMatch;
  });

  if (!match) return null;
  return {
    kind: 'wiki',
    pageId: match.id,
    anchor,
    href: anchor ? `#${match.id}--${anchor}` : `#${match.id}`,
  };
}

/**
 * Parse a location hash (`#PageId` or `#PageId--anchor`) into `{ pageId, anchor }`.
 */
export function parseHash(hash, pages) {
  const list = Array.isArray(pages) ? pages : [];
  const fallbackId = list[0] ? list[0].id : 'Home';
  const raw = typeof hash === 'string' ? hash.replace(/^#/, '').trim() : '';
  if (!raw) return { pageId: fallbackId, anchor: '' };

  const sepIdx = raw.indexOf('--');
  const rawPage = sepIdx === -1 ? raw : raw.slice(0, sepIdx);
  const anchor = sepIdx === -1 ? '' : raw.slice(sepIdx + 2);
  const found = list.find((p) => p.id.toLowerCase() === rawPage.toLowerCase());
  if (found) return { pageId: found.id, anchor };

  return { pageId: fallbackId, anchor: '' };
}

function blocksToPlainText(blocks) {
  const parts = [];
  for (const b of blocks) {
    if (!b) continue;
    if (b.type === 'heading' || b.type === 'paragraph') {
      parts.push(plainText(b.children));
    } else if (b.type === 'code') {
      parts.push(b.code);
    } else if (b.type === 'blockquote') {
      parts.push(blocksToPlainText(b.children));
    } else if (b.type === 'details') {
      parts.push(plainText(b.summary));
      parts.push(blocksToPlainText(b.children));
    } else if (b.type === 'list') {
      for (const item of b.items) {
        parts.push(plainText(item.children));
        if (item.sublists.length > 0) parts.push(blocksToPlainText(item.sublists));
      }
    } else if (b.type === 'table') {
      parts.push(b.header.map(plainText).join(' '));
      for (const row of b.rows) {
        parts.push(row.map(plainText).join(' '));
      }
    }
  }
  return parts.join('\n');
}

function makeSnippet(body, terms, phrase) {
  const clean = body.replace(/\s+/g, ' ').trim();
  if (!clean) return '';
  const lower = clean.toLowerCase();

  let pos = phrase ? lower.indexOf(phrase) : -1;
  if (pos === -1) {
    for (const term of terms) {
      const idx = lower.indexOf(term);
      if (idx !== -1 && (pos === -1 || idx < pos)) pos = idx;
    }
  }
  if (pos === -1) pos = 0;

  const radius = 72;
  let start = Math.max(0, pos - radius);
  let end = Math.min(clean.length, pos + radius + (phrase ? phrase.length : 12));

  if (start > 0) {
    const space = clean.indexOf(' ', start);
    if (space !== -1 && space < pos) start = space + 1;
  }
  if (end < clean.length) {
    const space = clean.lastIndexOf(' ', end);
    if (space > pos) end = space;
  }

  let snippet = clean.slice(start, end);
  if (start > 0) snippet = `…${snippet}`;
  if (end < clean.length) snippet = `${snippet}…`;
  return snippet;
}

/**
 * Search across wiki page titles, headings, and body text.
 * Returns ranked matches with context snippets and section anchors.
 */
export function searchPages(pages, query) {
  if (!Array.isArray(pages) || typeof query !== 'string') return [];
  const trimmed = query.trim().toLowerCase();
  if (!trimmed) return [];
  const terms = trimmed.split(/\s+/).filter(Boolean);
  if (terms.length === 0) return [];

  const results = [];
  for (const page of pages) {
    if (!page) continue;
    const ast = page._ast || parseMarkdown(page.markdown || '');
    const title = page.title || page.id;
    const titleLower = title.toLowerCase();
    const body = page._plainText ?? blocksToPlainText(ast.blocks);
    const bodyLower = body.toLowerCase();
    const headings = ast.headings || [];
    const combinedLower = `${titleLower}\n${headings.map((h) => h.text.toLowerCase()).join('\n')}\n${bodyLower}`;

    // Every query term must appear somewhere on the page
    if (!terms.every((t) => combinedLower.includes(t))) continue;

    let score = 0;
    if (titleLower === trimmed) score += 120;
    else if (titleLower.includes(trimmed)) score += 70;
    for (const t of terms) {
      if (titleLower.includes(t)) score += 25;
    }

    let bestHeading = null;
    let bestHeadingScore = 0;
    for (const h of headings) {
      const hl = h.text.toLowerCase();
      let hScore = 0;
      if (hl === trimmed) hScore += 80;
      else if (hl.includes(trimmed)) hScore += 45;
      for (const t of terms) {
        if (hl.includes(t)) hScore += 15;
      }
      if (hScore > bestHeadingScore) {
        bestHeadingScore = hScore;
        bestHeading = h;
      }
    }
    score += bestHeadingScore;

    if (bodyLower.includes(trimmed)) score += 24;
    for (const t of terms) {
      // Count up to 10 occurrences for relevance ranking
      let count = 0;
      let idx = 0;
      while (count < 10) {
        idx = bodyLower.indexOf(t, idx);
        if (idx === -1) break;
        count++;
        idx += t.length;
      }
      score += count * 3;
    }

    const snippet = makeSnippet(body, terms, trimmed);
    results.push({
      pageId: page.id,
      title,
      category: page.category || '',
      anchor: bestHeading && bestHeading.level > 1 ? bestHeading.id : '',
      heading: bestHeading && bestHeading.level > 1 ? bestHeading.text : '',
      snippet,
      score,
    });
  }

  results.sort((a, b) => b.score - a.score || a.title.localeCompare(b.title));
  return results;
}

/**
 * Render inline AST nodes into a parent DOM element using safe DOM APIs only.
 */
export function renderInline(doc, nodes, ctx) {
  const frag = doc.createDocumentFragment();
  for (const node of nodes || []) {
    if (!node) continue;
    if (node.type === 'text') {
      frag.appendChild(doc.createTextNode(node.text));
    } else if (node.type === 'br') {
      frag.appendChild(doc.createElement('br'));
    } else if (node.type === 'code') {
      const code = doc.createElement('code');
      code.textContent = node.text;
      frag.appendChild(code);
    } else if (node.type === 'strong') {
      const strong = doc.createElement('strong');
      strong.appendChild(renderInline(doc, node.children, ctx));
      frag.appendChild(strong);
    } else if (node.type === 'em') {
      const em = doc.createElement('em');
      em.appendChild(renderInline(doc, node.children, ctx));
      frag.appendChild(em);
    } else if (node.type === 'link') {
      const resolved = resolveLink(node.href, ctx?.pageId, ctx?.pages);
      if (resolved) {
        const a = doc.createElement('a');
        a.setAttribute('href', resolved.href);
        if (resolved.kind === 'external') {
          a.setAttribute('target', '_blank');
          a.setAttribute('rel', 'noopener noreferrer');
        }
        a.appendChild(renderInline(doc, node.label, ctx));
        frag.appendChild(a);
      } else {
        const span = doc.createElement('span');
        span.className = 'broken-link';
        span.appendChild(renderInline(doc, node.label, ctx));
        frag.appendChild(span);
      }
    }
  }
  return frag;
}

function renderList(doc, block, ctx) {
  const el = doc.createElement(block.ordered ? 'ol' : 'ul');
  if (block.ordered && block.start && block.start !== 1) {
    el.setAttribute('start', String(block.start));
  }
  for (const item of block.items) {
    const li = doc.createElement('li');
    li.appendChild(renderInline(doc, item.children, ctx));
    for (const sub of item.sublists || []) {
      li.appendChild(renderList(doc, sub, ctx));
    }
    el.appendChild(li);
  }
  return el;
}

/**
 * Render block AST nodes into a DocumentFragment using strictly createElement
 * and textContent (zero raw HTML injection).
 */
export function renderBlocks(doc, blocksOrAst, ctx = {}) {
  const blocks = Array.isArray(blocksOrAst) ? blocksOrAst : blocksOrAst?.blocks || [];
  const frag = doc.createDocumentFragment();
  const pageId = ctx.pageId || '';

  for (const block of blocks) {
    if (!block) continue;

    if (block.type === 'heading') {
      const tag = `h${Math.min(6, Math.max(1, block.level))}`;
      const h = doc.createElement(tag);
      const domId = pageId ? `${pageId}--${block.id}` : block.id;
      h.id = domId;
      h.setAttribute('data-anchor', block.id);
      h.appendChild(renderInline(doc, block.children, ctx));
      if (block.level >= 2 && block.level <= 4 && pageId) {
        const anchorLink = doc.createElement('a');
        anchorLink.className = 'heading-anchor';
        anchorLink.setAttribute('href', `#${pageId}--${block.id}`);
        anchorLink.setAttribute('aria-label', `Link to ${block.text}`);
        anchorLink.textContent = '#';
        h.appendChild(anchorLink);
      }
      frag.appendChild(h);
    } else if (block.type === 'paragraph') {
      const p = doc.createElement('p');
      p.appendChild(renderInline(doc, block.children, ctx));
      frag.appendChild(p);
    } else if (block.type === 'code') {
      const pre = doc.createElement('pre');
      pre.className = 'code-block';
      if (block.lang) pre.setAttribute('data-lang', block.lang);
      const code = doc.createElement('code');
      code.textContent = block.code;
      pre.appendChild(code);
      frag.appendChild(pre);
    } else if (block.type === 'hr') {
      frag.appendChild(doc.createElement('hr'));
    } else if (block.type === 'blockquote') {
      const bq = doc.createElement('blockquote');
      bq.appendChild(renderBlocks(doc, block.children, ctx));
      frag.appendChild(bq);
    } else if (block.type === 'list') {
      frag.appendChild(renderList(doc, block, ctx));
    } else if (block.type === 'table') {
      const wrap = doc.createElement('div');
      wrap.className = 'table-wrap';
      const table = doc.createElement('table');

      const thead = doc.createElement('thead');
      const headRow = doc.createElement('tr');
      block.header.forEach((cellNodes, colIdx) => {
        const th = doc.createElement('th');
        const align = block.alignments?.[colIdx];
        if (align) th.className = `align-${align}`;
        th.appendChild(renderInline(doc, cellNodes, ctx));
        headRow.appendChild(th);
      });
      thead.appendChild(headRow);
      table.appendChild(thead);

      const tbody = doc.createElement('tbody');
      for (const row of block.rows) {
        const tr = doc.createElement('tr');
        row.forEach((cellNodes, colIdx) => {
          const td = doc.createElement('td');
          const align = block.alignments?.[colIdx];
          if (align) td.className = `align-${align}`;
          td.appendChild(renderInline(doc, cellNodes, ctx));
          tr.appendChild(td);
        });
        tbody.appendChild(tr);
      }
      table.appendChild(tbody);
      wrap.appendChild(table);
      frag.appendChild(wrap);
    } else if (block.type === 'details') {
      const details = doc.createElement('details');
      if (block.open) details.setAttribute('open', '');
      const summary = doc.createElement('summary');
      summary.appendChild(renderInline(doc, block.summary, ctx));
      details.appendChild(summary);
      const body = doc.createElement('div');
      body.className = 'details-body';
      body.appendChild(renderBlocks(doc, block.children, ctx));
      details.appendChild(body);
      frag.appendChild(details);
    }
  }

  return frag;
}

function appendHighlighted(doc, container, text, terms) {
  if (!terms || terms.length === 0) {
    container.textContent = text;
    return;
  }
  const escaped = terms.map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
  const re = new RegExp(`(${escaped.join('|')})`, 'gi');
  let last = 0;
  let match;
  while ((match = re.exec(text)) !== null) {
    if (match.index > last) {
      container.appendChild(doc.createTextNode(text.slice(last, match.index)));
    }
    const mark = doc.createElement('mark');
    mark.textContent = match[0];
    container.appendChild(mark);
    last = match.index + match[0].length;
    if (match[0].length === 0) break;
  }
  if (last < text.length) {
    container.appendChild(doc.createTextNode(text.slice(last)));
  }
}

/**
 * Mount the interactive wiki shell onto a document.
 */
export function mountWiki(doc, rawPages, win = globalThis) {
  const pages = (Array.isArray(rawPages) ? rawPages : []).map((p) => {
    const ast = parseMarkdown(p.markdown || '');
    return {
      ...p,
      _ast: ast,
      _plainText: blocksToPlainText(ast.blocks),
    };
  });

  const navEl = doc.getElementById('nav');
  const proseEl = doc.getElementById('prose');
  const breadcrumbEl = doc.getElementById('breadcrumb');
  const pagerEl = doc.getElementById('pager');
  const tocEl = doc.getElementById('toc');
  const tocRailEl = doc.getElementById('toc-rail');
  const searchInput = doc.getElementById('search');
  const searchHint = doc.getElementById('search-hint');
  const searchClear = doc.getElementById('search-clear');
  const searchPanel = doc.getElementById('search-panel');
  const pageView = doc.getElementById('page-view');
  const sidebar = doc.getElementById('sidebar');
  const backdrop = doc.getElementById('backdrop');
  const menuToggle = doc.getElementById('menu-toggle');
  const menuClose = doc.getElementById('menu-close');
  const themeBtn = doc.getElementById('theme');
  const themeName = doc.getElementById('theme-name');

  const navLinks = new Map();
  let currentPageId = null;

  // Theme sync with main game client (`tw.theme`)
  function readStoredTheme() {
    try {
      return win.localStorage?.getItem('tw.theme') || 'auto';
    } catch {
      return 'auto';
    }
  }

  function applyTheme(theme) {
    const next = THEMES.includes(theme) ? theme : 'auto';
    if (doc.documentElement) {
      if (next === 'auto') delete doc.documentElement.dataset.theme;
      else doc.documentElement.dataset.theme = next;
    }
    if (themeName) themeName.textContent = THEME_WORDS[next];
    if (themeBtn) {
      const label = next === 'auto' ? 'Auto colours follow the system' : `${THEME_WORDS[next]} colours`;
      themeBtn.title = label;
      themeBtn.setAttribute('aria-label', label);
    }
    try {
      win.localStorage?.setItem('tw.theme', next);
    } catch {
      // Storage unavailable (private mode or tests)
    }
  }

  applyTheme(readStoredTheme());
  if (themeBtn) {
    themeBtn.addEventListener('click', () => {
      const cur = readStoredTheme();
      const idx = THEMES.indexOf(cur);
      applyTheme(THEMES[(idx + 1) % THEMES.length]);
    });
  }

  // Mobile drawer
  function setDrawerOpen(open) {
    if (!sidebar) return;
    sidebar.classList.toggle('open', open);
    if (backdrop) backdrop.hidden = !open;
    if (menuToggle) menuToggle.setAttribute('aria-expanded', open ? 'true' : 'false');
    if (open && menuClose) menuClose.focus();
  }

  if (menuToggle) menuToggle.addEventListener('click', () => setDrawerOpen(!sidebar?.classList.contains('open')));
  if (menuClose) menuClose.addEventListener('click', () => setDrawerOpen(false));
  if (backdrop) backdrop.addEventListener('click', () => setDrawerOpen(false));

  // Build categorized sidebar navigation
  if (navEl) {
    const groups = new Map();
    for (const page of pages) {
      const cat = page.category || 'Guide';
      if (!groups.has(cat)) groups.set(cat, []);
      groups.get(cat).push(page);
    }

    const navFrag = doc.createDocumentFragment();
    for (const [category, items] of groups) {
      const section = doc.createElement('div');
      section.className = 'nav-group';

      const heading = doc.createElement('p');
      heading.className = 'nav-category';
      heading.textContent = category;
      section.appendChild(heading);

      const ul = doc.createElement('ul');
      ul.className = 'nav-list';
      for (const page of items) {
        const li = doc.createElement('li');
        const a = doc.createElement('a');
        a.className = 'nav-link';
        a.setAttribute('href', `#${page.id}`);
        a.textContent = page.title;
        a.addEventListener('click', () => {
          clearSearch();
          setDrawerOpen(false);
        });
        navLinks.set(page.id, a);
        li.appendChild(a);
        ul.appendChild(li);
      }
      section.appendChild(ul);
      navFrag.appendChild(section);
    }
    navEl.replaceChildren(navFrag);
  }

  function renderBreadcrumb(page) {
    if (!breadcrumbEl) return;
    const frag = doc.createDocumentFragment();
    const homeLink = doc.createElement('a');
    homeLink.setAttribute('href', '#Home');
    homeLink.textContent = 'Wiki';
    frag.appendChild(homeLink);

    if (page.category) {
      const sep1 = doc.createElement('span');
      sep1.className = 'breadcrumb-sep';
      sep1.setAttribute('aria-hidden', 'true');
      sep1.textContent = '/';
      frag.appendChild(sep1);

      const catSpan = doc.createElement('span');
      catSpan.textContent = page.category;
      frag.appendChild(catSpan);
    }

    const sep2 = doc.createElement('span');
    sep2.className = 'breadcrumb-sep';
    sep2.setAttribute('aria-hidden', 'true');
    sep2.textContent = '/';
    frag.appendChild(sep2);

    const curSpan = doc.createElement('span');
    curSpan.setAttribute('aria-current', 'page');
    curSpan.textContent = page.title;
    frag.appendChild(curSpan);

    breadcrumbEl.replaceChildren(frag);
  }

  function renderToc(page) {
    if (!tocEl) return;
    const tocHeadings = page._ast.headings.filter((h) => h.level === 2 || h.level === 3);
    if (tocRailEl) tocRailEl.hidden = tocHeadings.length === 0;
    const ul = doc.createElement('ul');
    ul.className = 'toc-list';
    for (const h of tocHeadings) {
      const li = doc.createElement('li');
      const a = doc.createElement('a');
      a.className = `toc-link depth-${h.level}`;
      a.setAttribute('href', `#${page.id}--${h.id}`);
      a.textContent = h.text;
      li.appendChild(a);
      ul.appendChild(li);
    }
    tocEl.replaceChildren(ul);
  }

  function renderPager(pageIndex) {
    if (!pagerEl) return;
    const frag = doc.createDocumentFragment();
    const prev = pageIndex > 0 ? pages[pageIndex - 1] : null;
    const next = pageIndex >= 0 && pageIndex + 1 < pages.length ? pages[pageIndex + 1] : null;

    if (prev) {
      const a = doc.createElement('a');
      a.className = 'pager-link prev';
      a.setAttribute('href', `#${prev.id}`);
      const dir = doc.createElement('span');
      dir.className = 'pager-dir';
      dir.textContent = '← Previous';
      const title = doc.createElement('span');
      title.className = 'pager-title';
      title.textContent = prev.title;
      a.appendChild(dir);
      a.appendChild(title);
      frag.appendChild(a);
    }

    if (next) {
      const a = doc.createElement('a');
      a.className = 'pager-link next';
      a.setAttribute('href', `#${next.id}`);
      const dir = doc.createElement('span');
      dir.className = 'pager-dir';
      dir.textContent = 'Next →';
      const title = doc.createElement('span');
      title.className = 'pager-title';
      title.textContent = next.title;
      a.appendChild(dir);
      a.appendChild(title);
      frag.appendChild(a);
    }

    pagerEl.replaceChildren(frag);
  }

  function scrollToAnchor(pageId, anchor) {
    if (anchor) {
      const target = doc.getElementById(`${pageId}--${anchor}`);
      if (target && typeof target.scrollIntoView === 'function') {
        target.scrollIntoView({ block: 'start' });
        return;
      }
    }
    if (typeof win.scrollTo === 'function') {
      win.scrollTo(0, 0);
    }
  }

  function showPage(pageId, anchor) {
    const pageIndex = pages.findIndex((p) => p.id === pageId);
    const page = pageIndex === -1 ? pages[0] : pages[pageIndex];
    if (!page) return;

    const changedPage = currentPageId !== page.id;
    currentPageId = page.id;

    for (const [id, link] of navLinks) {
      if (id === page.id) link.setAttribute('aria-current', 'page');
      else link.removeAttribute('aria-current');
    }

    if (changedPage) {
      doc.title = `${page.title} — Thieves' World Wiki`;
      renderBreadcrumb(page);
      if (proseEl) {
        proseEl.replaceChildren(renderBlocks(doc, page._ast.blocks, { pageId: page.id, pages }));
      }
      renderToc(page);
      renderPager(pageIndex === -1 ? 0 : pageIndex);
    }

    scrollToAnchor(page.id, anchor);
  }

  function renderSearch(query) {
    const trimmed = query.trim();
    const active = trimmed.length > 0;
    if (searchHint) searchHint.hidden = active;
    if (searchClear) searchClear.hidden = !active;
    if (searchPanel) searchPanel.hidden = !active;
    if (pageView) pageView.hidden = active;

    if (!active || !searchPanel) return;

    const terms = trimmed.toLowerCase().split(/\s+/).filter(Boolean);
    const matches = searchPages(pages, trimmed);
    const frag = doc.createDocumentFragment();

    const header = doc.createElement('div');
    header.className = 'search-summary';
    const h2 = doc.createElement('h2');
    h2.className = 'search-heading';
    h2.textContent = `Search results for “${trimmed}”`;
    const count = doc.createElement('span');
    count.className = 'search-count';
    count.textContent = matches.length === 1 ? '1 page' : `${matches.length} pages`;
    header.appendChild(h2);
    header.appendChild(count);
    frag.appendChild(header);

    if (matches.length === 0) {
      const empty = doc.createElement('p');
      empty.className = 'search-empty';
      empty.textContent = 'No matching wiki pages found. Try a command name, class, spell, or zone.';
      frag.appendChild(empty);
      searchPanel.replaceChildren(frag);
      return;
    }

    const list = doc.createElement('ul');
    list.className = 'search-results';
    for (const match of matches) {
      const li = doc.createElement('li');
      const card = doc.createElement('a');
      card.className = 'search-card';
      const targetHash = match.anchor ? `#${match.pageId}--${match.anchor}` : `#${match.pageId}`;
      card.setAttribute('href', targetHash);
      card.addEventListener('click', () => {
        clearSearch();
      });

      const meta = doc.createElement('div');
      meta.className = 'search-card-meta';

      const titleSpan = doc.createElement('span');
      titleSpan.className = 'search-card-title';
      appendHighlighted(doc, titleSpan, match.title, terms);
      meta.appendChild(titleSpan);

      if (match.heading) {
        const sec = doc.createElement('span');
        sec.className = 'search-card-section';
        sec.textContent = `§ ${match.heading}`;
        meta.appendChild(sec);
      }

      if (match.category) {
        const cat = doc.createElement('span');
        cat.className = 'search-card-cat';
        cat.textContent = match.category;
        meta.appendChild(cat);
      }

      const snippet = doc.createElement('p');
      snippet.className = 'search-snippet';
      appendHighlighted(doc, snippet, match.snippet, terms);

      card.appendChild(meta);
      card.appendChild(snippet);
      li.appendChild(card);
      list.appendChild(li);
    }

    frag.appendChild(list);
    searchPanel.replaceChildren(frag);
  }

  function clearSearch() {
    if (!searchInput) return;
    if (searchInput.value !== '') {
      searchInput.value = '';
      renderSearch('');
    }
  }

  if (searchInput) {
    searchInput.addEventListener('input', () => renderSearch(searchInput.value));
  }
  if (searchClear) {
    searchClear.addEventListener('click', () => {
      clearSearch();
      searchInput?.focus();
    });
  }

  // Keyboard shortcuts: `/` focuses search, `Escape` clears search or closes drawer
  doc.addEventListener('keydown', (event) => {
    const tag = event.target && event.target.tagName ? event.target.tagName.toLowerCase() : '';
    const typing = tag === 'input' || tag === 'textarea' || tag === 'select' || event.target?.isContentEditable;

    if (event.key === '/' && !typing && !event.ctrlKey && !event.metaKey && !event.altKey) {
      if (searchInput) {
        event.preventDefault();
        searchInput.focus();
        searchInput.select();
      }
    } else if (event.key === 'Escape') {
      if (sidebar?.classList.contains('open')) {
        event.preventDefault();
        setDrawerOpen(false);
        menuToggle?.focus();
      } else if (searchInput && (searchInput.value !== '' || doc.activeElement === searchInput)) {
        event.preventDefault();
        clearSearch();
        searchInput.blur();
      }
    }
  });

  function syncFromHash() {
    const { pageId, anchor } = parseHash(win.location?.hash || '', pages);
    clearSearch();
    showPage(pageId, anchor);
  }

  if (typeof win.addEventListener === 'function') {
    win.addEventListener('hashchange', syncFromHash);
  }

  syncFromHash();

  const initialQuery = (new URLSearchParams(win.location?.search || '').get('q') || '').trim();
  if (initialQuery) {
    if (searchInput) searchInput.value = initialQuery;
    renderSearch(initialQuery);
  }

  return {
    navigate(pageId, anchor = '') {
      clearSearch();
      showPage(pageId, anchor);
    },
    search(query) {
      if (searchInput) searchInput.value = query;
      renderSearch(query);
    },
  };
}

// Browser bootstrap (skipped when imported in Node tests)
if (typeof document !== 'undefined' && typeof window !== 'undefined' && document.getElementById('prose')) {
  import('/wiki-data.js')
    .then(({ WIKI_PAGES }) => {
      mountWiki(document, WIKI_PAGES, window);
    })
    .catch((err) => {
      const prose = document.getElementById('prose');
      if (prose) {
        const p = document.createElement('p');
        p.className = 'error-note';
        p.textContent = `Could not load wiki content: ${err && err.message ? err.message : String(err)}`;
        prose.replaceChildren(p);
      }
    });
}
