/* Edit mode, in the app only. The renderer marks each text a person may change with data-field; this script makes
   those texts editable in place, gives each block a person may take out a round remove control, and reports every
   change to the workspace, which saves them. It also draws the slide rail and the slide tools: a structure edit (hide,
   move, delete, ...) is a message to the workspace, which makes the edit and loads this page again at the slide it
   names (#at-P.S, counted from 0). The deck sits in a sandbox, so it never reaches the server itself. */
(() => {
  'use strict';
  const root = document.documentElement;
  const fields = [...document.querySelectorAll('[data-field]')];
  const frames = [...document.querySelectorAll('.slide-frame')];
  const deck = document.getElementById('deck');
  let version = document.querySelector('meta[name="distill-version"]')?.content || '';
  const lines = node => node.hasAttribute('data-lines');
  // Text as saved: notes keep their paragraphs, every other text is one line. Read from the markup, not innerText,
  // which is empty on slides that are not in view.
  function read(node) {
    if (!lines(node)) return node.textContent.replace(/\s+/g, ' ').trim();
    let text = '';
    const walk = parent => {
      for (const child of parent.childNodes) {
        if (child.nodeType === Node.TEXT_NODE) text += child.data;
        else if (child.nodeName === 'BR') text += '\n';
        else { text += '\n'; walk(child); text += '\n'; }
      }
    };
    walk(node);
    return text.split('\n').map(line => line.replace(/\s+/g, ' ').trim()).filter(Boolean).join('\n');
  }
  // One text can show in several places, such as a part title on the agenda and on its section slide.
  const place = node => `${node.dataset.field}|${node.dataset.span || ''}`;
  const current = () => Math.max(0, frames.findIndex(frame => frame.classList.contains('is-current'))) + 1;

  root.classList.add('editing');
  function editable(node) { try { node.contentEditable = 'plaintext-only'; } catch { node.contentEditable = 'true'; } }
  for (const node of fields) {
    editable(node);
    node.spellcheck = true;
    node.setAttribute('role', 'textbox');
    if (lines(node)) node.setAttribute('aria-multiline', 'true');
    node.dataset.original = read(node);
  }

  // ---------- Removing blocks and titles ----------
  // The lists a block can leave, with how many each holds and how few it must keep (deck_edits::keeps); the save
  // checks the same rules. Labels inside the deck follow its language.
  let rules = {};
  try { rules = JSON.parse(document.getElementById('distill-removable')?.textContent || '{}'); } catch {}
  const vi = root.lang === 'vi', t = (en, vn) => vi ? vn : en;
  // Blocks a text belongs to, innermost first: a cell of a table is in its row and its column, a point of a column in
  // that column. Places name the saved records, as the save's removals do.
  function blocksOf(node) {
    const field = node.dataset.field, table = node.closest('.slide')?.classList.contains('kind-table');
    if (/^(?:objectives|takeaways)\.\d+$/.test(field)) return [field];
    const m = field.match(/^(parts\.\d+\.slides\.\d+)\.(points|entries|columns)\.(\d+)(?:\.(heading|points)(?:\.(\d+))?)?/);
    if (!m) return [];
    const [, at, list, index, inner, row] = m, column = `${at}.columns.${index}`;
    if (list !== 'columns') return [`${at}.${list}.${index}`];
    if (inner !== 'points') return [column];
    return table ? [`${at}.rows.${row}`, column] : [`${column}.points.${row}`, column];
  }
  const owners = new Map(fields.map(node => [node, blocksOf(node)]));
  // A block's elements: from each of its texts, the largest element that holds no text of another block.
  const blocks = new Map();
  for (const [node, places] of owners) {
    for (const block of places) {
      const owns = element => [...element.querySelectorAll('[data-field]')].every(other => owners.get(other)?.includes(block));
      let element = node;
      while (element.parentElement && !element.parentElement.matches('.slide-content, .slide, .slide-box') && owns(element.parentElement)) element = element.parentElement;
      if (!blocks.has(block)) blocks.set(block, new Set());
      blocks.get(block).add(element);
    }
  }
  const removed = new Set(), titles = new Map();
  const noun = block => ({points: t('point', 'ý'), entries: t('entry', 'mục'), columns: t('column', 'cột'), rows: t('row', 'hàng'),
    objectives: t('objective', 'mục tiêu'), takeaways: t('takeaway', 'điều cần nhớ')})[block.match(/(points|entries|columns|rows|objectives|takeaways)\.\d+$/)[1]];
  const svg = path => `<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="${path}"/></svg>`;
  const cross = svg('M6 6l12 12M18 6L6 18'), putBack = svg('M9 14L4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3');
  // A list that holds no more than it must keep, such as the two columns of a compare slide, offers no control.
  const spare = block => { const rule = rules[block.replace(/\.\d+$/, '')]; return Boolean(rule) && rule.count > rule.keep; };
  for (const [block, elements] of blocks) {
    if (!spare(block)) continue;
    // A table row holds only cells, so its control goes in the row's first cell.
    const [first] = elements, anchor = first.matches('tr') ? first.firstElementChild : first;
    if (getComputedStyle(anchor).position === 'static') anchor.classList.add('edit-anchor');
    const button = document.createElement('button');
    button.className = 'edit-remove';
    button.type = 'button';
    button.dataset.remove = block;
    anchor.append(button);
  }
  // ---------- Adding slides ----------
  // Insert bars: a dashed line with a round + pill on the top and bottom edge of a slide, where the server says a slide
  // can go (deck_edits::insert_points): both edges of a content slide, the bottom of a part's opening slide, none on a
  // full part. The pill asks the workspace, which offers a blank slide from a template or slides by the AI.
  let points = {};
  try { points = JSON.parse(document.getElementById('distill-insert')?.textContent || '{}'); } catch {}
  const plus = svg('M12 5v14M5 12h14');
  for (const [number, bars] of Object.entries(points)) {
    const box = frames[Number(number) - 1]?.querySelector('.slide-box');
    if (!box) continue;
    for (const edge of ['before', 'after']) {
      if (!Array.isArray(bars[edge])) continue;
      const bar = document.createElement('div');
      bar.className = `insert-bar insert-${edge}`;
      const button = document.createElement('button');
      button.type = 'button';
      button.className = 'insert-add';
      [button.dataset.part, button.dataset.at] = bars[edge].map(String);
      button.setAttribute('aria-label', edge === 'before' ? t('Insert a slide before this one', 'Chèn slide trước slide này') : t('Insert a slide after this one', 'Chèn slide sau slide này'));
      button.innerHTML = `${plus}<span class="insert-label">${t('Insert a slide here', 'Chèn slide ở đây')}</span>`;
      bar.append(button);
      box.append(bar);
    }
  }
  // Texts still holding a blank slide's placeholder are marked until the person types over them.
  let placeholders = [];
  try { placeholders = JSON.parse(document.getElementById('distill-placeholders')?.textContent || '[]'); } catch {}
  const held = new Set(placeholders);
  for (const node of fields) if (held.has(node.dataset.field)) node.classList.add('placeholder-text');
  // Texts the AI wrote (Ask AI) are marked until the person types in them or accepts them.
  let written = new Set();
  try { written = new Set(JSON.parse(document.getElementById('distill-ai-texts')?.textContent || '[]')); } catch {}
  const typedIn = new Set();
  const aiText = field => written.has(field) && !typedIn.has(field);
  const insertAt = (number, edge) => {
    const spotAt = points[number]?.[edge];
    if (spotAt && !adding) window.parent.postMessage({type: 'distill-insert', part: spotAt[0], at: spotAt[1], slide: shownNumber(number - 1), edge, ...(deck.dataset.summary && {front: true})}, '*');
  };
  addEventListener('click', event => {
    const add = event.target.closest?.('.insert-add');
    if (!add) return;
    event.preventDefault();
    insertAt(frames.indexOf(add.closest('.slide-frame')) + 1, add.closest('.insert-bar').classList.contains('insert-before') ? 'before' : 'after');
  });
  // While the AI writes slides for this deck the slides are read-only, so the edit page it reloads at loses nothing.
  // They are read-only too while Ask AI works or shows its answer: the answer stands in the page then, and is no typing,
  // so the work not saved yet is read before it.
  let adding = false, frozen = null;
  function readOnly(on) {
    adding = on;
    for (const node of fields) if (on) node.contentEditable = 'false'; else editable(node);
    for (const control of document.querySelectorAll('.insert-add, .edit-remove')) control.disabled = on;
    sync();
  }
  function askLock(on) { frozen = on ? collect() : null; readOnly(on); report(); }
  addEventListener('message', event => {
    if (event.source !== window.parent) return;
    if (event.data?.type === 'distill-adding' && !frozen) {
      root.classList.toggle('adding', Boolean(event.data.busy));
      readOnly(Boolean(event.data.busy));
    }
    if (event.data?.type === 'distill-ask' && event.data.state === 'accepted') {
      version = event.data.version;
      for (const field of event.data.fields) written.delete(field);
      report();
      dispatchEvent(new Event('distill-marks'));
    }
  });

  const titled = frame => frame.querySelector('.slide h2');
  // A title's state: as the person set it, else as saved.
  const titleHidden = frame => titles.has(frame.dataset.slide) ? titles.get(frame.dataset.slide) : Boolean(titled(frame)?.classList.contains('title-hidden'));
  function paint() {
    for (const button of document.querySelectorAll('.slide-frame [data-remove]')) {
      const on = removed.has(button.dataset.remove), name = noun(button.dataset.remove);
      button.setAttribute('aria-pressed', String(on));
      button.innerHTML = on ? putBack : cross;
      button.title = on ? t(`Put back this ${name}`, `Giữ lại ${name} này`) : t(`Remove this ${name}`, `Xoá ${name} này`);
      button.setAttribute('aria-label', button.title);
      for (const block of blocks.get(button.dataset.remove)) block.classList.toggle('removed', on);
    }
    for (const frame of frames.filter(frame => frame.dataset.slide)) titled(frame)?.classList.toggle('title-removed', titleHidden(frame));
  }
  // A removal or title change waits for the save, like a text change; problems show at once.
  function pending() {
    const problems = [], taken = new Map();
    // A point inside a removed column goes with its column, so it does not count against the column's points.
    const removals = [...removed].filter(block => ![...removed].some(other => block.startsWith(`${other}.`)));
    for (const block of removals) { const list = block.replace(/\.\d+$/, ''); taken.set(list, [...taken.get(list) || [], block]); }
    for (const [list, gone] of taken) {
      const rule = rules[list];
      if (rule && rule.count - gone.length < rule.keep) problems.push({slide: frames.indexOf([...blocks.get(gone[0])][0].closest('.slide-frame')) + 1, problem: 'removal', message: rule.message});
    }
    // A frame names its slide P.S; the records name it parts.P.slides.S.
    const changed = Object.fromEntries([...titles].filter(([at, on]) => {
      const frame = frames.find(item => item.dataset.slide === at);
      return frame && on !== Boolean(titled(frame)?.classList.contains('title-hidden'));
    }).map(([at, on]) => { const [part, place] = at.split('.'); return [`parts.${part}.slides.${place}`, on]; }));
    return {removals, titles: changed, problems};
  }

  function collect() {
    if (frozen) return frozen;
    const changes = new Map(), problems = [];
    for (const node of fields) {
      const text = read(node), changed = text !== node.dataset.original, limit = Number(node.dataset.limit) || 0;
      node.classList.toggle('edited', changed);
      const problem = !text && !lines(node) ? 'empty' : limit && text.length > limit ? 'long' : '';
      node.setAttribute('aria-invalid', String(Boolean(problem)));
      if (problem) problems.push({slide: frames.indexOf(node.closest('.slide-frame')) + 1, problem, length: text.length, limit});
      if (changed) changes.set(place(node), {field: node.dataset.field, span: node.dataset.span || '', text});
    }
    // A text typed over in any of its pieces (a figure's number and unit, say) no longer holds its placeholder.
    const typed = new Set([...changes.values()].map(change => change.field));
    for (const node of fields) if (held.has(node.dataset.field)) node.classList.toggle('placeholder-text', !typed.has(node.dataset.field));
    typedIn.clear();
    for (const field of typed) typedIn.add(field);
    const waiting = pending();
    // Placeholder texts left, by field (one text can show in several pieces), not counting those being removed.
    const left = new Set(fields.filter(node => node.classList.contains('placeholder-text') && !node.closest('.removed')).map(node => node.dataset.field));
    return {changes: [...changes.values()], removals: waiting.removals, titles: waiting.titles, problems: [...problems, ...waiting.problems], placeholders: left.size};
  }
  // The editor counts every slide, hidden ones too; the deck leaves them out. The workspace keeps the deck's number, so
  // the same slide is in view when editing ends, and in edit mode opens where the deck was.
  const shownNumber = index => index + 1 - frames.slice(0, index).filter(frame => frame.dataset.hidden).length;
  const shownIndex = number => {
    let seen = 0;
    const found = frames.findIndex(frame => !frame.dataset.hidden && ++seen === number);
    return found < 0 ? frames.length - 1 : found;
  };
  function report() {
    window.parent.postMessage({type: 'distill-edit', version, ...collect(), slide: shownNumber(current() - 1)}, '*');
  }

  document.addEventListener('input', event => {
    const node = event.target.closest?.('[data-field]');
    if (!node) return;
    for (const twin of fields) if (twin !== node && place(twin) === place(node)) twin.textContent = read(node);
    report();
  });
  // Typing stays in the text: the deck's keys (arrows, space, N, F, B) wait outside it. Enter ends a one-line text;
  // Esc puts the text back as it was.
  addEventListener('keydown', event => {
    // Esc on a pressed remove control puts its block back.
    const control = event.target.closest?.('.edit-remove');
    if (control && event.key === 'Escape' && control.getAttribute('aria-pressed') === 'true') {
      event.preventDefault();
      event.stopPropagation();
      control.click();
      return;
    }
    const node = event.target.closest?.('[data-field]');
    if (!node) return;
    event.stopPropagation();
    if (event.key === 'Escape') {
      event.preventDefault();
      for (const twin of fields) if (place(twin) === place(node)) twin.textContent = twin.dataset.original;
      report();
      node.blur();
    } else if (event.key === 'Enter' && !lines(node)) {
      event.preventDefault();
      node.blur();
    }
  }, true);
  // A click on a slide places the caret instead of advancing. Links, controls and figures keep their clicks.
  addEventListener('click', event => {
    if (event.target.closest?.('.slide-frame') && !event.target.closest('a, button, input, select, label, summary, .figure')) event.preventDefault();
  }, true);
  // A remove control is a toggle, so the same press puts the block back.
  addEventListener('click', event => {
    const button = event.target.closest?.('.edit-remove');
    if (!button) return;
    event.preventDefault();
    if (removed.has(button.dataset.remove)) removed.delete(button.dataset.remove); else removed.add(button.dataset.remove);
    paint();
    draw(frames.indexOf(button.closest('.slide-frame')));
    report();
  });
  // Notes are text to edit too, so they show.
  if (!document.body.classList.contains('show-notes')) document.getElementById('notes-toggle')?.click();

  // ---------- Structure: the slide rail, the slide tools, drag and drop ----------
  const tell = op => window.parent.postMessage({type: 'distill-structure', op}, '*');
  const history = (document.querySelector('meta[name="distill-history"]')?.content || '0,0').split(',').map(Number);
  const at = frame => frame.dataset.slide || frame.dataset.divider || '';
  const spot = value => value.split('.').map(Number);
  const kind = frame => frame.dataset.slide ? 'slide' : frame.dataset.divider ? 'divider' : 'frame';
  const sizes = {};  // slides in each part
  for (const frame of frames) if (frame.dataset.slide) { const [part] = spot(frame.dataset.slide); sizes[part] = (sizes[part] || 0) + 1; }
  const parts = Object.keys(sizes).length;
  // A deck that opens with its short version holds it as the first part, which has no number for the audience.
  const front = deck.dataset.summary ? 1 : 0;
  const partName = part => part < front ? 'summary' : `part ${part + 1 - front}`;
  const element = (tag, className, text) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text) node.textContent = text;
    return node;
  };
  // The browser reports a new address later, and the deck can draw its old slide before that: a new page often learns
  // its real width only then, and the deck shows its current slide again and puts that one's address back. So the deck
  // hears of the new address here, at once; the browser's own report then finds the slide in view already.
  const jump = number => {
    if (location.hash === `#slide-${number}`) return;
    location.hash = `#slide-${number}`;
    dispatchEvent(new Event('hashchange'));
  };

  // The workspace loads this page at #at-P.S after an edit. The deck's own script has replaced the hash by now, so the
  // address the page was opened at is read from the navigation entry.
  const address = performance.getEntriesByType?.('navigation')[0]?.name || location.href;
  const opened = address.match(/#at-(\d+(?:\.\d+)?)$/), numbered = address.match(/#slide-(\d+)$/);
  if (opened) {
    const start = frames.findIndex(frame => at(frame) === opened[1]);
    if (start >= 0) jump(start + 1);
  } else if (numbered && frames.some(frame => frame.dataset.hidden)) jump(shownIndex(Number(numbered[1])) + 1);
  // The browser tells the deck about the new address a moment later. When the page gets its size in that moment, the deck
  // shows its first slide again and writes that address over this one, so the deck is told now.
  dispatchEvent(new Event('hashchange'));

  const tools = element('div', 'edit-tools');
  tools.setAttribute('role', 'toolbar');
  tools.setAttribute('aria-label', 'Slide tools');
  const label = element('span', 'tools-name');
  tools.append(label);
  const buttons = {};
  const tool = (name, text, title, run) => {
    const button = element('button', `tool tool-${name}`, text);
    button.type = 'button';
    button.title = title;
    button.dataset.tool = name;
    button.addEventListener('click', run);
    buttons[name] = button;
    tools.append(button);
  };
  // On a phone the slides stand in one scrolling list, so the tools act on the slide at the top of the view, under the
  // tools bar, not on the deck's current slide.
  const phone = matchMedia('(max-width:760px)');
  let inView = 0;
  const position = () => phone.matches ? inView : current() - 1;
  const selected = () => frames[position()];
  const here = () => spot(at(selected()));
  // One place earlier or later, across a part's edge into the next part. The deck's first and last places have no move,
  // so the buttons are off there and a grip's keys do nothing.
  const moveBy = ([part, index], by) => {
    if (by < 0) return part === 0 && index === 0 ? null : {type: 'move', slide: [part, index], to: index > 0 ? [part, index - 1] : [part - 1, sizes[part - 1]]};
    return part === parts - 1 && index === sizes[part] - 1 ? null : {type: 'move', slide: [part, index], to: index < sizes[part] - 1 ? [part, index + 1] : [part + 1, 0]};
  };
  const moveOne = (slide, by) => { const op = moveBy(slide, by); if (op) tell(op); };
  tool('up', 'Move up', 'Move this slide earlier in the deck', () => moveOne(here(), -1));
  tool('down', 'Move down', 'Move this slide later in the deck', () => moveOne(here(), 1));
  tool('hide', 'Hide', 'Leave this slide out when presenting and exporting', () => tell({type: selected().dataset.hidden ? 'show' : 'hide', slide: here()}));
  // The title waits for the save like a text change; the outline and screen readers still name the slide by it.
  tool('title', 'Remove title', 'Show this slide without its heading; its title still names it in the outline', () => {
    const frame = selected();
    titles.set(frame.dataset.slide, !titleHidden(frame));
    paint();
    draw(position());
    sync();
    report();
  });
  tool('duplicate', 'Duplicate', 'Copy this slide just after itself', () => tell({type: 'duplicate', slide: here()}));
  tool('layout', 'Layout…', 'Show this slide in another layout, with a preview', () => window.parent.postMessage({type: 'distill-layout', slide: here()}, '*'));
  tool('delete', 'Delete', 'Delete this slide; Undo brings it back', () => tell({type: 'delete', slide: here()}));
  // A picture for the slide (change ai-illustrations). The page lists the places that take one, and whether the slide
  // has one already (deck_structure::picture_offers): a slide of points, steps or a quote, or a picture slide. A figure,
  // a chart, a screen and the frames made from the deck are not listed, so they show no command. The workspace asks for
  // the wish and the yes, and makes the picture; this page only asks. Remove picture is a structure edit, so Undo takes it back.
  let offers = {};
  try { offers = JSON.parse(document.getElementById('distill-picture')?.textContent || '{}'); } catch {}
  tool('picture', t('Add illustration', 'Thêm ảnh minh họa'), '', () => {
    const offer = offers[at(selected())];
    if (offer && !adding) window.parent.postMessage({type: 'distill-picture', slide: here(), number: position() + 1, again: Boolean(offer.has), vi}, '*');
  });
  tool('unpicture', t('Remove picture', 'Xóa ảnh'), t('Take the picture off this slide; Undo brings it back', 'Bỏ ảnh khỏi slide này; Hoàn tác sẽ đưa ảnh trở lại'),
    () => { if (offers[at(selected())]?.has && !adding) tell({type: 'picture_clear', slide: here()}); });
  // The texts of a slide that the AI may write again: those a person can type over, without the notes, the blocks being
  // removed and a title that does not show.
  const askable = root => [...root.querySelectorAll('[data-field]')].concat(root.matches('[data-field]') ? root : [])
    .filter(node => node.closest('.slide') && !node.closest('.removed, .title-removed, .title-hidden, .notes') && read(node));
  tool('ask', t('Ask AI', 'Hỏi AI'), t('Have the AI write the texts of this slide again: shorter, simpler, or as you ask', 'Nhờ AI viết lại chữ của slide này: ngắn hơn, đơn giản hơn, hoặc theo ý bạn'),
    () => { if (!adding) window.distillEdit.askSlide(selected().querySelector('.slide')); });
  // The same choice as the bar on the bottom edge of the slide in view: a blank template, or slides by the AI.
  // Parts of the slide that a person moved off their layout places (lecture-blocks.js) go back there.
  const movedHere = () => /(^| )moved-/.test(selected().querySelector('.slide').className);
  tool('reset', 'Reset positions', 'Put every moved block of this slide back on its layout place', () => {
    const {slide, frame, divider} = frames[position()].dataset;
    tell({type: 'reset', frame: slide || frame || `part-${divider}`});
  });
  tool('add', 'Add slide', 'Add a slide after this one: a blank template or slides written by the AI', () => insertAt(position() + 1, 'after'));
  tools.append(element('span', 'tools-gap'));
  tool('undo', `Undo${history[0] ? ` (${history[0]})` : ''}`, 'Undo the last saved edit', () => tell({type: 'undo'}));
  tool('redo', `Redo${history[1] ? ` (${history[1]})` : ''}`, 'Redo the edit you undid', () => tell({type: 'redo'}));
  buttons.undo.disabled = !history[0];
  buttons.redo.disabled = !history[1];

  const rail = element('nav', 'edit-rail');
  rail.setAttribute('aria-label', 'Slides');
  const list = element('ol', 'rail-list');
  rail.append(list);
  const items = frames.map((frame, index) => {
    const item = element('li', `rail-item rail-${kind(frame)}`);
    item.dataset.at = at(frame);
    if (frame.dataset.hidden) item.classList.add('is-hidden');
    const open = element('button', 'rail-open');
    open.type = 'button';
    open.setAttribute('aria-label', `Slide ${index + 1}: ${frame.getAttribute('aria-label').replace(/^[^:]*: /, '')}${frame.dataset.hidden ? ' (hidden)' : ''}`);
    open.addEventListener('click', event => choose(event, index));
    open.append(element('span', 'rail-number', String(index + 1).padStart(2, '0')), element('span', 'rail-shot'),
                element('span', 'rail-title', frame.querySelector('h1, h2')?.textContent || ''));
    if (frame.dataset.hidden) open.append(element('span', 'rail-tag', 'Hidden'));
    item.append(open);
    // A content slide drags by its thumbnail; a click still opens it. Touch has no drag here: on a touch screen Move up
    // and Move down move a slide.
    if (kind(frame) === 'slide') {
      item.draggable = true;
      open.title = 'Drag to move this slide. Shift or Ctrl and a click selects several; Alt+Up and Alt+Down move them one place.';
      open.setAttribute('aria-pressed', 'false');
    }
    list.append(item);
    return item;
  });
  // A thumbnail is a copy of the slide, scaled down and inert, with the editing marks taken off it.
  function draw(index) {
    const copy = frames[index].querySelector('.slide-box').cloneNode(true);
    for (const control of copy.querySelectorAll('.edit-remove, .insert-bar')) control.remove();
    for (const node of copy.querySelectorAll('[data-field], [id], [contenteditable], [data-unit]')) {
      for (const name of ['data-field', 'data-span', 'data-limit', 'data-original', 'id', 'contenteditable', 'role', 'spellcheck', 'aria-invalid', 'aria-multiline', 'data-unit', 'tabindex']) node.removeAttribute(name);
    }
    copy.inert = true;
    copy.setAttribute('aria-hidden', 'true');
    items[index].querySelector('.rail-shot').replaceChildren(copy);
  }
  frames.forEach((_, index) => draw(index));
  // The 1280 px slide is scaled to the shot's real width, which the rail's scroll bar can narrow.
  const firstShot = items[0]?.querySelector('.rail-shot');
  if (firstShot) new ResizeObserver(() => {
    if (firstShot.clientWidth) rail.style.setProperty('--rail-scale', (firstShot.clientWidth / 1280).toFixed(4));
  }).observe(firstShot);
  let redraw = 0;
  document.addEventListener('input', event => {
    const index = frames.indexOf(event.target.closest?.('.slide-frame'));
    if (index < 0) return;
    clearTimeout(redraw);
    redraw = setTimeout(() => draw(index), 300);
  });

  const shell = element('div', 'edit-shell');
  deck.before(shell);
  shell.append(rail, deck);
  document.querySelector('.deck-bar').after(tools);
  function sync() {
    const shown = position(), frame = selected(), type = kind(frame);
    const [part, index] = type === 'slide' ? spot(at(frame)) : [Number(at(frame)), 0];
    items.forEach((item, number) => {
      const open = item.querySelector('.rail-open'), on = number === shown;
      item.classList.toggle('is-current', on);
      if (on) { open.setAttribute('aria-current', 'true'); item.scrollIntoView({block: 'nearest'}); } else open.removeAttribute('aria-current');
    });
    label.textContent = type === 'slide' ? `Slide ${shown + 1} · ${partName(part)}` : type === 'divider' ? `Part ${part + 1 - front} divider` : `Slide ${shown + 1} · made from the deck`;
    for (const name of ['up', 'down', 'hide', 'title', 'duplicate', 'layout', 'delete']) buttons[name].disabled = type !== 'slide';
    const untitled = type === 'slide' && titleHidden(frame);
    buttons.title.setAttribute('aria-pressed', String(untitled));
    buttons.title.textContent = untitled ? 'Show title' : 'Remove title';
    buttons.title.title = untitled ? 'Show this slide with its heading again' : 'Show this slide without its heading; its title still names it in the outline';
    buttons.add.disabled = adding || !points[shown + 1]?.after;
    buttons.add.title = points[shown + 1]?.after ? 'Add a slide after this one: a blank template or slides written by the AI'
      : type === 'frame' ? 'Slides go into a part: use a slide of a part' : 'This part already holds 12 slides';
    if (type === 'slide') {
      buttons.up.disabled = part === 0 && index === 0;
      buttons.down.disabled = part === parts - 1 && index === sizes[part] - 1;
      buttons.hide.textContent = frame.dataset.hidden ? 'Show' : 'Hide';
      buttons.hide.title = frame.dataset.hidden ? 'Put this slide back into the deck' : 'Leave this slide out when presenting and exporting';
    }
    // The picture commands show only on a slide that takes a picture; Remove picture only where there is one.
    const offer = type === 'slide' ? offers[at(frame)] : null;
    buttons.picture.hidden = !offer;
    buttons.unpicture.hidden = !offer?.has;
    buttons.picture.textContent = offer?.has ? t('Make the picture again', 'Tạo lại ảnh') : t('Add illustration', 'Thêm ảnh minh họa');
    buttons.picture.title = offer?.has ? t('Draw this slide’s picture again; Undo brings the earlier one back', 'Vẽ lại ảnh của slide này; Hoàn tác sẽ đưa ảnh cũ trở lại')
      : t('Have the AI draw a picture for this slide', 'Nhờ AI vẽ một ảnh minh họa cho slide này');
    // While the AI writes slides for this deck, no other edit can start.
    buttons.reset.disabled = adding || !movedHere();
    buttons.ask.disabled = adding || !askable(frame).length;
    buttons.picture.disabled = buttons.unpicture.disabled = adding;
    if (adding) for (const name of ['up', 'down', 'hide', 'title', 'duplicate', 'layout', 'delete', 'undo', 'redo']) buttons[name].disabled = true;
    else { buttons.undo.disabled = !history[0]; buttons.redo.disabled = !history[1]; }
  }
  // The slide in view changed: the tools follow it, and the workspace is told which slide to reopen at.
  let moved = 0;
  new MutationObserver(() => { sync(); clearTimeout(moved); moved = setTimeout(report, 30); }).observe(deck, {subtree: true, attributes: true, attributeFilter: ['class']});
  // On a phone the tools stay at the top while the list scrolls, and follow the first slide below them.
  let looking = 0;
  addEventListener('scroll', () => {
    if (!phone.matches || looking) return;
    looking = requestAnimationFrame(() => {
      looking = 0;
      const line = tools.getBoundingClientRect().bottom + 24;
      const found = frames.findIndex(frame => frame.getBoundingClientRect().bottom > line);
      if (found >= 0 && found !== inView) { inView = found; sync(); }
    });
  }, {capture: true, passive: true});
  sync();
  // The deck was moved beside the rail, so it fits itself to the room it has now.
  dispatchEvent(new Event('resize'));

  // Several content slides move together (RM-D9). Shift and a click (or Shift+Space or Shift+Enter) selects the content
  // slides from the anchor, the slide clicked last or else the current one, to this one; Ctrl and a click adds or takes
  // out one. A plain click opens the slide and clears the selection, and so does Esc. The slide tools still act on the
  // current slide only. The selection lives in this page, so the page drawn after a move starts without one.
  const chosen = new Set();  // rail indexes of the selected content slides
  let anchor = null;
  const content = index => kind(frames[index]) === 'slide';
  function paintChoice() {
    items.forEach((item, index) => {
      if (!content(index)) return;
      item.classList.toggle('is-selected', chosen.has(index));
      item.querySelector('.rail-open').setAttribute('aria-pressed', String(chosen.has(index)));
    });
  }
  const clearChoice = () => { chosen.clear(); paintChoice(); };
  function extend(index) {
    const from = anchor ?? position();
    chosen.clear();
    for (let k = Math.min(from, index); k <= Math.max(from, index); k++) if (content(k)) chosen.add(k);
    paintChoice();
  }
  function choose(event, index) {
    if (event.shiftKey) { extend(index); return; }
    if ((event.ctrlKey || event.metaKey) && content(index)) {
      if (chosen.has(index)) chosen.delete(index); else chosen.add(index);
      anchor = index;
      paintChoice();
      return;
    }
    anchor = index;
    clearChoice();
    jump(index + 1);
  }
  // The selected slides as [part, place], in deck order.
  const block = () => [...chosen].sort((a, b) => a - b).map(index => spot(items[index].dataset.at));
  addEventListener('keydown', event => { if (event.key === 'Escape' && chosen.size) clearChoice(); });

  // Drag a content slide in the rail by its thumbnail. The pointer names a gap in the deck as it is now: the upper half
  // of a slide is the gap before it, the lower half the gap after it, and a part's divider the gap at the part's start.
  // One drop line marks where the slide will land; it shows nothing for a drop that changes nothing or that the 1 to 12
  // slides per part rule refuses (the server checks that rule again).
  const PART_CAP = 12;
  const line = element('div', 'rail-drop-line');
  line.setAttribute('aria-hidden', 'true');
  line.hidden = true;
  rail.append(line);
  let dragging = null, gap = null;
  const order = (a, b) => a[0] - b[0] || a[1] - b[1];
  // Where the moving slides land when they go in at the gap: the place of the first one after the move, or null.
  function landing(moving, [part, at]) {
    if (!(part in sizes) || at > sizes[part]) return null;
    const keys = new Set(moving.map(slide => slide.join('.')));
    const now = Array.from({length: parts}, (_, p) =>Array.from({length: sizes[p]}, (_, i) => `${p}.${i}`));
    const after = now.map(slides => slides.filter(key => !keys.has(key)));
    const first = now[part].slice(0, at).filter(key => !keys.has(key)).length;
    after[part].splice(first, 0, ...[...moving].sort(order).map(slide => slide.join('.')));
    if (after.some(slides => slides.length < 1 || slides.length > PART_CAP)) return null;
    if (after.every((slides, p) => slides.join() === now[p].join())) return null;
    return [part, first];
  }
  function gapAt(event) {
    const item = event.target.closest?.('.rail-item');
    if (!item) return event.target.closest?.('.rail-list') ? gap : null;  // between two items: keep the last gap
    if (item.classList.contains('rail-slide')) {
      const [part, index] = spot(item.dataset.at), box = item.getBoundingClientRect();
      return [part, index + (event.clientY > box.top + box.height / 2 ? 1 : 0)];
    }
    return item.classList.contains('rail-divider') ? [Number(item.dataset.at), 0] : null;
  }
  // The line sits in the middle of the space between two thumbnails, as wide as a thumbnail, laid over the rail.
  function showLine([part, at]) {
    const before = items.find(item => item.dataset.at === `${part}.${at}`);
    const after = before ? null : items.find(item => item.dataset.at === `${part}.${at - 1}`);
    const edge = before || after;
    if (!edge) { line.hidden = true; return; }
    const box = edge.getBoundingClientRect(), frame = rail.getBoundingClientRect();
    const near = before ? before.previousElementSibling?.getBoundingClientRect() : after.nextElementSibling?.getBoundingClientRect();
    const y = before ? (near ? (near.bottom + box.top) / 2 : box.top) : (near ? (box.bottom + near.top) / 2 : box.bottom);
    const shot = edge.querySelector('.rail-shot').getBoundingClientRect();
    line.style.setProperty('--drop-x', `${shot.left - frame.left + rail.scrollLeft}px`);
    line.style.setProperty('--drop-y', `${y - frame.top + rail.scrollTop}px`);
    line.style.setProperty('--drop-width', `${shot.width}px`);
    line.hidden = false;
  }
  const stopDrag = () => {
    line.hidden = true;
    dragging = null;
    gap = null;
    rail.querySelectorAll('.dragging').forEach(node => node.classList.remove('dragging'));
    document.querySelectorAll('.rail-ghost').forEach(node => node.remove());
  };
  // A selected slide carries the whole selection; any other slide goes alone and clears the selection.
  list.addEventListener('dragstart', event => {
    const item = event.target.closest?.('.rail-slide');
    if (!item) { event.preventDefault(); return; }
    const index = items.indexOf(item);
    if (chosen.has(index) && chosen.size > 1) dragging = block();
    else { dragging = [spot(item.dataset.at)]; clearChoice(); }
    event.dataTransfer.effectAllowed = 'move';
    // Not text/plain: a slide dropped on a text of the deck must not type its address there.
    event.dataTransfer.setData('application/x-distill-slide', dragging.map(slide => slide.join('.')).join(' '));
    const keys = new Set(dragging.map(slide => slide.join('.')));
    items.forEach(node => { if (keys.has(node.dataset.at)) node.classList.add('dragging'); });
    if (dragging.length > 1) {
      // The drag image: the thumbnail under the pointer with the number of slides it carries. It stays in the page,
      // off screen, until the drag ends.
      const ghost = element('div', 'rail-ghost');
      ghost.append(item.querySelector('.rail-shot').cloneNode(true), element('span', 'rail-count', `${dragging.length} slides`));
      document.body.append(ghost);
      ghost.style.setProperty('--rail-scale', (ghost.querySelector('.rail-shot').clientWidth / 1280).toFixed(4));
      event.dataTransfer.setDragImage(ghost, 24, 24);
    }
  });
  // Entering a thumbnail moves the line as well as moving over it: a browser may send dragover only now and then.
  const follow = event => {
    if (!dragging) return;
    gap = gapAt(event);
    const lands = gap && landing(dragging, gap);
    if (!lands) { line.hidden = true; return; }
    event.preventDefault();
    event.dataTransfer.dropEffect = 'move';
    showLine(gap);
  };
  rail.addEventListener('dragenter', follow);
  rail.addEventListener('dragover', follow);
  rail.addEventListener('dragleave', event => { if (dragging && !rail.contains(event.relatedTarget)) line.hidden = true; });
  rail.addEventListener('drop', event => {
    const moving = dragging, at = moving && gapAt(event), lands = at && landing(moving, at);
    stopDrag();
    if (!lands) return;
    event.preventDefault();
    tell(moving.length > 1 ? {type: 'move', slides: moving, to: at} : {type: 'move', slide: moving[0], to: lands});
  });
  list.addEventListener('dragend', stopDrag);
  // The keyboard way to drag: Alt+Up and Alt+Down on a content slide's thumbnail, the same move as the buttons; on a
  // selected thumbnail the whole selection moves one place, across a part's edge like one slide. The deck leaves Alt
  // keys alone.
  function moveBlock(up) {
    const slides = block(), [part, first] = slides[0], [end, last] = slides[slides.length - 1];
    const to = up ? (first > 0 ? [part, first - 1] : part > 0 ? [part - 1, sizes[part - 1]] : null)
      : (last < sizes[end] - 1 ? [end, last + 2] : end < parts - 1 ? [end + 1, 0] : null);
    if (to && landing(slides, to)) tell({type: 'move', slides, to});
  }
  list.addEventListener('keydown', event => {
    const item = event.target.closest?.('.rail-slide');
    if (!item) return;
    // Shift+Space and Shift+Enter extend the selection like Shift and a click; the button's own click is held back.
    if (event.shiftKey && !event.altKey && (event.key === ' ' || event.key === 'Enter')) {
      event.preventDefault();
      extend(items.indexOf(item));
      return;
    }
    if (!event.altKey || event.ctrlKey || event.metaKey || (event.key !== 'ArrowUp' && event.key !== 'ArrowDown')) return;
    event.preventDefault();
    if (adding) return;
    const index = items.indexOf(item);
    if (chosen.has(index) && chosen.size > 1) moveBlock(event.key === 'ArrowUp');
    else moveOne(spot(item.dataset.at), event.key === 'ArrowUp' ? -1 : 1);
  });
  list.addEventListener('keyup', event => { if (event.shiftKey && event.key === ' ' && event.target.closest?.('.rail-slide')) event.preventDefault(); });
  paint();
  report();
  // What lecture-blocks.js, loaded next, needs to arrange the blocks inside a slide.
  window.distillEdit = {frames, deck, blocks, owners, removed, spare, noun, t, vi, tell, position, adding: () => adding, askable, askLock, aiText, written: () => [...written]};
})();
