// Task F5 of change video-analysis: the study page shows the screen additions of its piece. An addition is the
// printed text of a slide that the speech does not state (or a figure that only the screen prints), with the
// whole frame it was read from. The picture reader can repeat a mistake that the reader cannot see (a lost tone
// mark, a wrong digit), so the frame stands beside the text and can be enlarged to check it.
//
// The renderer adds this script after reader.js, and only to a page whose piece has additions, so every other page
// keeps its bytes. reader.js draws the ideas; this script finds where each idea is drawn and puts its additions
// under it. Every stored string is data: it is set as text, never as markup, and a link or a picture source is
// built only from what the app made (a video id, a data: picture).
//  - The detail panel: reader.js marks the selected idea by aria-pressed on the [data-unit-id] nodes it knows
//    (selectUnit). This script keeps one hidden node for each idea that has additions, so it learns which idea is
//    selected, and puts the additions in the panel when it shows an idea (a panel with #selected-relationships).
//  - The chapter notes: the li.note-idea of a chapter follow chapters[i].unit_ids in order, and the li.note-leaf of
//    an idea follow its leaf children in order (the shown ones first, then those inside details.note-more).
(() => {
  'use strict';
  const data = JSON.parse(document.getElementById('learning-data').textContent);
  const screen = data.screen;
  if (!screen || !Array.isArray(screen.additions) || !screen.additions.length) return;
  const {source, knowledge} = data, vi = knowledge.language === 'vi';
  const t = (en, vn) => vi ? vn : en;
  const frames = screen.frames || {};
  const units = new Map(knowledge.units.map(u => [u.id, u]));
  const byUnit = new Map();
  screen.additions.forEach(a => {
    if (!byUnit.has(a.unit_id)) byUnit.set(a.unit_id, []);
    byUnit.get(a.unit_id).push(a);
  });
  const PICTURE = /^data:image\/jpeg;base64,[A-Za-z0-9+/]+={0,2}$/;
  const pictureOf = a => typeof frames[a.screen_id] === 'string' && PICTURE.test(frames[a.screen_id]) ? frames[a.screen_id] : null;

  function el(tag, cls, text) { const n = document.createElement(tag); if (cls) n.className = cls; if (text !== undefined && text !== null) n.textContent = text; return n; }
  function clock(s) { const seconds = Math.floor(s), h = Math.floor(seconds / 3600), m = Math.floor(seconds % 3600 / 60), sec = seconds % 60; return h ? `${h}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}` : `${m}:${String(sec).padStart(2, '0')}`; }
  // The time is a link to that second of the video when the page links its captions (it has the video id), else text.
  function when(seconds) {
    const label = clock(seconds);
    if (!source.video_id) return el('span', 'source-link', label);
    const a = el('a', 'source-link', label);
    a.href = `https://www.youtube.com/watch?v=${encodeURIComponent(source.video_id)}&t=${Math.floor(seconds)}s`;
    a.target = '_blank'; a.rel = 'noopener noreferrer';
    return a;
  }

  // ---- the enlarged frame: one dialog for the page, filled when a frame is chosen ----
  let dialog = null, big = null, caption = null;
  function enlarge(uri, second) {
    if (!dialog) {
      dialog = el('dialog', 'screen-dialog');
      dialog.setAttribute('aria-label', t('Original frame, enlarged', 'Khung hình gốc, phóng to'));
      big = document.createElement('img');
      caption = el('p', 'screen-dialog-caption');
      const close = el('button', 'screen-dialog-close', t('Close', 'Đóng'));
      close.type = 'button';
      close.addEventListener('click', () => dialog.close());
      dialog.append(close, big, caption);
      // A click outside the picture (on the backdrop) closes it, as Esc does.
      dialog.addEventListener('click', event => { if (event.target === dialog) dialog.close(); });
      document.body.append(dialog);
    }
    big.src = uri;
    big.alt = t('Original frame at ', 'Khung hình gốc tại ') + clock(second);
    caption.textContent = t('Original frame at ', 'Khung hình gốc tại ') + clock(second);
    if (typeof dialog.showModal === 'function') dialog.showModal(); else dialog.setAttribute('open', '');
  }

  // ---- one addition ----
  // The number and unit of an item, as the column "Số" writes them.
  const figure = r => r.number ? r.number + (r.unit ? ' ' + r.unit : '') : (r.unit || '');
  // The figure adds something only when it is not the printed text again: an item that is only a number and its
  // unit ("210°C") would repeat itself ("210 °C"). Spaces and case do not count.
  const squeezed = value => String(value || '').replace(/\s+/g, '').toLowerCase();
  const adds = r => squeezed(figure(r)) !== '' && squeezed(figure(r)) !== squeezed(r.text);
  function printed(a) {
    const rows = a.items || [];
    const labels = rows.some(r => r.label), numbers = rows.some(adds);
    const table = el('table', 'screen-items');
    table.append(el('caption', 'sr-only', t('Printed on the slide', 'In trên slide')));
    const head = el('tr');
    const columns = [];
    if (labels) columns.push({name: t('Label', 'Nhãn'), read: r => r.label});
    // The printed text always stays: it is the verbatim quote. The number column shows only when it adds something.
    columns.push({name: t('Printed text', 'Chữ in trên slide'), read: r => r.text, notes: true});
    if (numbers) columns.push({name: t('Number', 'Số'), read: figure});
    columns.forEach(c => { const th = el('th', '', c.name); th.scope = 'col'; head.append(th); });
    const thead = el('thead'); thead.append(head); table.append(thead);
    const body = el('tbody');
    rows.forEach(r => {
      const tr = el('tr');
      columns.forEach(c => {
        const td = el('td', '', c.read(r));
        // The notes printed beside a figure (qualifiers) stay with its text, as stored.
        if (c.notes) (r.qualifiers || []).forEach(q => td.append(el('span', 'screen-qualifier', q)));
        tr.append(td);
      });
      body.append(tr);
    });
    table.append(body);
    const wrap = el('div', 'screen-table');
    wrap.append(table);
    return wrap;
  }
  function frameOf(a) {
    const uri = pictureOf(a);
    if (!uri) return el('p', 'screen-noframe', t('The original frame is not kept, so this text cannot be checked against the slide.', 'Khung hình gốc không được lưu, nên chưa thể đối chiếu phần chữ này với slide.'));
    const figure = el('figure', 'screen-frame');
    const zoom = el('button', 'screen-zoom');
    zoom.type = 'button';
    zoom.setAttribute('aria-label', t('Enlarge the original frame at ', 'Phóng to khung hình gốc tại ') + clock(a.second));
    const img = document.createElement('img');
    img.src = uri; img.alt = t('Original frame at ', 'Khung hình gốc tại ') + clock(a.second); img.decoding = 'async';
    zoom.append(img);
    zoom.addEventListener('click', () => enlarge(uri, a.second));
    figure.append(zoom, el('figcaption', '', t('The whole original frame, ' + clock(a.second) + '. The text was read from this picture by software and can hold mistakes: check it here.', 'Toàn bộ khung hình gốc, ' + clock(a.second) + '. Phần chữ do phần mềm đọc từ hình này và có thể sai: hãy đối chiếu tại đây.')));
    return figure;
  }
  // The speech and the slide differ: both values with both times, in neutral words. Nothing says which is right.
  function difference(a, d) {
    const unit = d.unit ? ' ' + d.unit : '';
    const item = (a.items || []).find(r => r.index === d.item_index);
    const p = el('p', 'screen-diff');
    if (item && item.label) p.append(el('strong', '', item.label + ': '));
    p.append(document.createTextNode(t('The speaker says ', 'Người nói nêu ') + d.caption.value + unit + t(' at ', ' lúc ')), when(d.caption.from_s),
      document.createTextNode(t('; the slide prints ', '; slide in ') + d.screen.value + unit + t(' at ', ' lúc ')), when(d.screen.second), document.createTextNode('.'));
    return p;
  }
  function block(a) {
    const root = el('aside', `screen-add screen-${a.kind}`);
    root.dataset.addition = a.id; root.dataset.screenId = a.screen_id;
    root.setAttribute('aria-label', t('From the screen', 'Từ màn hình'));
    const label = el('p', 'screen-label');
    label.append(document.createTextNode(t('From the screen, ', 'Từ màn hình, ')), when(a.second));
    root.append(label);
    if (a.kind === 'new_idea' && a.title) root.append(el('h4', 'screen-title', a.title));
    const body = el('div', 'screen-body');
    body.append(printed(a), frameOf(a));
    root.append(body);
    (a.differences || []).forEach(d => root.append(difference(a, d)));
    return root;
  }
  // A new idea follows the idea it belongs to; the others sit under it.
  const ordered = list => [...list.filter(a => a.kind !== 'new_idea'), ...list.filter(a => a.kind === 'new_idea')];

  // ---- the summary line: one line where the piece tells about its source ----
  (function summary() {
    const meta = document.getElementById('source-meta');
    if (!meta) return;
    const count = screen.additions.length, from = new Set(screen.additions.map(a => a.screen_id)).size;
    const without = new Set(screen.additions.filter(a => !pictureOf(a)).map(a => a.screen_id)).size;
    let line = vi ? `Từ màn hình: ${count} mục, từ ${from} khung hình` : `From the screen: ${count} ${count === 1 ? 'addition' : 'additions'}, from ${from} ${from === 1 ? 'frame' : 'frames'}`;
    if (without) line += vi ? `; ${without} khung hình gốc không được lưu` : `; the original frame is not kept for ${without}`;
    const span = el('span', 'screen-summary', line);
    meta.append(span);
  })();

  // ---- the detail panel ----
  const detail = document.getElementById('detail-content'), reader = document.getElementById('reader');
  const probes = el('div', 'screen-probes');
  probes.hidden = true; probes.setAttribute('aria-hidden', 'true');
  byUnit.forEach((list, id) => { const node = el('button'); node.type = 'button'; node.tabIndex = -1; node.dataset.unitId = id; probes.append(node); });
  if (reader) reader.append(probes);
  function inDetail() {
    if (!detail || detail.querySelector('.screen-additions') || !detail.querySelector('#selected-relationships')) return;
    const pressed = probes.querySelector('[aria-pressed="true"]');
    const list = pressed && byUnit.get(pressed.dataset.unitId);
    if (!list) return;
    const section = el('section', 'screen-additions');
    section.append(el('h3', '', t('From the screen', 'Từ màn hình')));
    ordered(list).forEach(a => section.append(block(a)));
    detail.insertBefore(section, detail.querySelector('#selected-relationships'));
  }
  if (detail) new MutationObserver(inDetail).observe(detail, {childList: true});

  // ---- the chapter notes ----
  const notes = document.querySelector('#chapter-notes .chapter-list');
  function inNotes() {
    if (!notes) return;
    const chapters = knowledge.chapters || [];
    [...notes.children].forEach((article, i) => {
      const chapter = chapters[i];
      if (!chapter) return;
      const ideas = chapter.unit_ids.filter(id => units.has(id));
      const items = article.querySelectorAll(':scope > .note-ideas > li.note-idea');
      ideas.forEach((id, k) => {
        const li = items[k];
        if (!li) return;
        put(li, id, li.querySelector(':scope > .note-summary'));
        const unit = units.get(id);
        const leaves = unit.child_ids.map(cid => units.get(cid)).filter(x => x && !x.child_ids.length);
        const leafItems = li.querySelectorAll(':scope > .note-leaves > li.note-leaf, :scope > .note-more > .note-leaves > li.note-leaf');
        leaves.forEach((leaf, j) => { if (leafItems[j]) put(leafItems[j], leaf.id, null); });
      });
    });
  }
  // The additions of an idea go under its summary, before its details; those of a detail go after all that the detail
  // shows. A new idea goes last, after everything that its idea shows.
  function put(item, id, summaryLine) {
    const list = byUnit.get(id);
    if (!list) return;
    const plain = list.filter(a => a.kind !== 'new_idea'), added = list.filter(a => a.kind === 'new_idea');
    let after = summaryLine;
    plain.forEach(a => { const b = block(a); if (after) { after.after(b); after = b; } else item.append(b); });
    added.forEach(a => item.append(block(a)));
  }
  inNotes();
  // The detail level toggle draws the notes again; a new draw has none of the blocks, so they are put in again.
  if (notes) new MutationObserver(() => { if (!notes.querySelector('.screen-add')) inNotes(); }).observe(notes, {childList: true});
})();
