/* What the app's reader adds to a page when it shows it (change reader-design-fixes, renderer::for_reading). The saved file
   and the exported file do not get it, and a page made before it has it without being made again. It reads the page as it
   stands and calls nothing of the page's own script.
   - The top is short: the app has its own bar, and the long conclusion opens on request.
   - The search needs no accents, looks through the whole page and keeps its hits after a jump.
   - A sentence about two linked ideas lights their two boxes in the drawing. */
(() => {
  'use strict';
  const dataNode = document.getElementById('learning-data'), main = document.getElementById('reader');
  if (!dataNode || !main) return;
  const {source, knowledge} = JSON.parse(dataNode.textContent), vi = knowledge.language === 'vi', t = (en, vn) => vi ? vn : en;
  const el = (tag, cls, text) => { const node = document.createElement(tag); if (cls) node.className = cls; if (text !== undefined) node.textContent = text; return node; };

  // ---------- The top ----------
  // The app's bar stands above the page: the page's own header goes, and its print button moves to the foot.
  const print = document.getElementById('print-button'), footer = document.querySelector('body > footer');
  if (print && footer) footer.append(print);
  // Where the first stop asks the question and answers it, the long conclusion above it says the same a second time.
  const overview = document.getElementById('overview'), first = document.querySelector('.chapter-note');
  const conclusion = overview?.querySelector(':scope > .conclusion');
  if (conclusion && first?.querySelector('.stop-question') && first.querySelector('.stop-answer')) {
    const box = el('details', 'app-conclusion');
    box.append(el('summary', '', t('Read the full conclusion', 'Đọc kết luận đầy đủ')));
    conclusion.before(box);
    const question = overview.querySelector(':scope > .main-question');
    if (question) box.append(question);
    box.append(conclusion);
    addEventListener('beforeprint', () => { box.open = true; });
  }

  // ---------- The drawing of linked ideas ----------
  const relations = new Map((knowledge.relationships || []).map(relation => [relation.id, relation]));
  const light = (event, on) => {
    const line = event.target.closest?.('[data-relationship-id]');
    if (!line || (!on && line.contains(event.relatedTarget))) return;
    const relation = relations.get(line.dataset.relationshipId), view = line.closest('.visual-section');
    if (!relation || !view) return;
    view.querySelectorAll('.graph-grid [data-unit-id]').forEach(node => {
      if (node.dataset.unitId === relation.source || node.dataset.unitId === relation.target) node.classList.toggle('app-linked', on);
    });
  };
  ['mouseover', 'focusin'].forEach(kind => document.addEventListener(kind, event => light(event, true)));
  ['mouseout', 'focusout'].forEach(kind => document.addEventListener(kind, event => light(event, false)));

  // ---------- The search ----------
  const input = document.getElementById('source-search'), browser = document.getElementById('source-browser');
  const list = document.getElementById('transcript-list'), count = document.getElementById('source-result-count');
  if (!input || !browser || !list || !count) return;
  input.placeholder = ' ';  // the style sheet tells by it whether the field holds anything
  const label = browser.querySelector('.search-label');
  if (label) label.textContent = t('Search the whole page (accents not needed)', 'Tìm trong cả bài (gõ không dấu cũng được)');
  const hits = el('div', 'app-hits');
  list.before(hits);
  const back = el('button', 'app-search-return');
  back.type = 'button'; back.hidden = true;
  document.body.append(back);

  // A text without accents, with the place of each of its letters in the text it came from.
  function fold(text) {
    const letters = Array.from(text.normalize('NFC')), at = [];
    let out = '';
    letters.forEach((letter, place) => {
      const bare = letter.normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[đĐ]/g, 'd').toLowerCase();
      for (let index = 0; index < bare.length; index += 1) at.push(place);
      out += bare;
    });
    return {out, at, letters};
  }
  const BLOCKS = [
    '#overview :is(h1, .main-question, .conclusion, .caveat, li)',
    '#chapter-notes :is(h3, h4, .stop-question, .stop-answer, .note-idea-title, .note-summary, .note-explanation, .note-leaf-title, .card-text, .technical-terms, .caveat)',
    '#visuals > .visual-section:not(.chapter-notes) :is(h2, h3, .idea-node, td)'
  ].join(',');
  const SOURCE_PARTS = '.note-quotes, .stop-texts, #source-browser, .evidence-block, .print-reference';
  function wordsOf(node) {
    const copy = node.cloneNode(true);
    copy.querySelectorAll('.inline-citations, .node-index').forEach(part => part.remove());
    const parts = copy.matches('.idea-node') ? [...copy.children].map(part => part.textContent) : [copy.textContent];
    return parts.join(' ').replace(/\s+/g, ' ').trim();
  }
  function placeName(node) {
    const stop = node.closest('.chapter-note');
    if (stop) return stop.querySelector('.chapter-head h3')?.textContent || '';
    if (node.closest('#overview')) return t('Overview', 'Toàn cảnh');
    return node.closest('.visual-section')?.querySelector('h2')?.textContent || '';
  }
  function ownWords() {
    const seen = new Set(), found = [];
    document.querySelectorAll(BLOCKS).forEach(node => {
      if (node.closest(SOURCE_PARTS)) return;
      const text = wordsOf(node);
      if (!text || seen.has(text)) return;
      seen.add(text);
      found.push({text, place: () => placeName(node), target: () => node});
    });
    return found;
  }
  const passage = id => document.querySelector(`.stop-texts [data-snippet-id="${CSS.escape(id)}"]`) || document.querySelector(`[data-snippet-id="${CSS.escape(id)}"]`);
  function passagePlace(id) {
    const node = passage(id);
    if (!node) return '';
    const row = node.closest('.source-row'), where = row?.querySelector('.source-link')?.textContent || '';
    const name = node.closest('.chapter-note')?.querySelector('.chapter-head h3')?.textContent || node.closest('.source-group')?.querySelector('.source-group-title')?.firstChild?.textContent || '';
    return [name, where].filter(Boolean).join(' · ');
  }
  const sourceWords = () => source.snippets.filter(snippet => passage(snippet.id)).map(snippet => ({text: snippet.text.replace(/\s+/g, ' ').trim(), place: () => passagePlace(snippet.id), target: () => passage(snippet.id)}));

  // The hits with the accents as typed come first, then those that differ only by accents.
  function find(entries, query) {
    const wanted = fold(query).out, exact = query.normalize('NFC').toLowerCase();
    const found = [];
    entries.forEach(entry => {
      const folded = fold(entry.text), at = folded.out.indexOf(wanted);
      if (at < 0) return;
      found.push({...entry, folded, from: folded.at[at], to: folded.at[at + wanted.length - 1] + 1, exact: entry.text.normalize('NFC').toLowerCase().includes(exact)});
    });
    return found.sort((one, other) => Number(other.exact) - Number(one.exact));
  }
  function cut(hit) {
    const {letters} = hit.folded, start = Math.max(0, hit.from - 60), end = Math.min(letters.length, hit.to + 120);
    const words = el('span', 'app-hit-text');
    words.append((start ? '…' : '') + letters.slice(start, hit.from).join(''), el('mark', '', letters.slice(hit.from, hit.to).join('')), letters.slice(hit.to, end).join('') + (end < letters.length ? '…' : ''));
    return words;
  }

  let last = null;
  const openAround = node => { for (let box = node.closest('details'); box; box = box.parentElement.closest('details')) box.open = true; };
  function jump(hit, row) {
    let target = hit.target();
    if (!target) return;
    openAround(target);
    const more = target.closest('.idea-more');
    if (more && !target.getClientRects().length) more.closest('.note-idea')?.querySelector('.note-idea-title')?.click();
    // A part of a deeper reading level shows only at the deepest level.
    if (!target.getClientRects().length) [...document.querySelectorAll('.depth input')].at(-1)?.click();
    browser.classList.toggle('app-show-list', list.contains(target));
    if (!target.getClientRects().length) target = target.closest('article, section') || target;
    document.querySelectorAll('.app-found').forEach(node => node.classList.remove('app-found'));
    target.classList.add('app-found');
    if (!target.hasAttribute('tabindex')) target.tabIndex = -1;
    target.scrollIntoView({block: 'center', behavior: 'instant'});
    target.focus({preventScroll: true});
    last = row;
    back.textContent = t(`← Search results (${hits.querySelectorAll('.app-hit').length})`, `← Kết quả tìm (${hits.querySelectorAll('.app-hit').length})`);
    back.hidden = false;
  }
  back.addEventListener('click', event => {
    event.stopPropagation();
    back.hidden = true;
    browser.open = true;
    if (!last?.isConnected) return;
    last.scrollIntoView({block: 'center', behavior: 'instant'});
    last.focus({preventScroll: true});
  });

  const MOST = 30;
  function group(title, found) {
    if (!found.length) return;
    hits.append(el('h3', 'app-hits-group', `${title} (${found.length})`));
    let shown = 0;
    const more = el('button', 'app-hits-more', t('Show more', 'Hiện thêm'));
    more.type = 'button';
    const draw = () => {
      found.slice(shown, shown + MOST).forEach(hit => {
        const row = el('button', 'app-hit');
        row.type = 'button';
        row.append(el('span', 'app-hit-place', hit.place()), cut(hit));
        // The click stops here, so that the page's own "Back" does not count this jump a second time.
        row.addEventListener('click', event => { event.stopPropagation(); jump(hit, row); });
        more.before(row);
      });
      shown += MOST;
      more.hidden = shown >= found.length;
    };
    hits.append(more);
    more.addEventListener('click', draw);
    draw();
  }
  function search() {
    const query = input.value.trim();
    hits.replaceChildren();
    back.hidden = true;
    browser.classList.remove('app-show-list');
    const own = find(ownWords(), query), original = find(sourceWords(), query);
    group(t('In the page', 'Trong bài'), own);
    group(source.video_id || !knowledge.document && !document.querySelector('.stop-texts') ? t('In the transcript', 'Trong bản chép lời') : t('In the original text', 'Trong tài liệu gốc'), original);
    count.textContent = own.length + original.length ? t(`${own.length + original.length} hits`, `${own.length + original.length} kết quả`) : '';
    if (!own.length && !original.length) hits.append(el('p', 'app-hits-none', t(`Nothing found for “${query}”. Try a shorter word.`, `Không thấy “${query}”. Thử từ ngắn hơn.`)));
  }
  // Heard before the page's own search: with a word in the field, this search stands in for it; an empty field is the page's.
  document.addEventListener('input', event => {
    if (event.target !== input) return;
    if (input.value.trim()) { event.stopImmediatePropagation(); search(); return; }
    hits.replaceChildren();
    back.hidden = true;
    browser.classList.remove('app-show-list');
  }, true);
  // A link of the page that empties the field (a citation, a part not read) ends this search.
  addEventListener('click', () => setTimeout(() => { if (!input.value) back.hidden = true; }, 0));
})();
