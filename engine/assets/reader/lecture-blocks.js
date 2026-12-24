/* Arranging the blocks of a slide, in edit mode only (change editor-finishing, M1). A click selects a block: an outline
   and a small toolbar lie over it. A block of a list takes a new place in that list by a drag or from the keyboard; a
   part of the slide that stands on its own moves off its layout place, with guides, and can be put back there;
   the workspace saves the new order in the deck's records and loads this page again, so arrows and lines are drawn
   again for it. Loaded after lecture-edit.js, which gives it the deck's fields, blocks and messages (distillEdit). */
(() => {
  'use strict';
  const edit = window.distillEdit;
  if (!edit) return;
  const {frames, deck, blocks, owners, removed, spare, noun, t, tell} = edit;
  const ask = window.distillAsk({t, vi: edit.vi, lock: edit.askLock, lockKeys: true, closed: back => { paint(); if (back) asker?.focus({preventScroll: true}); }});
  const wide = matchMedia('(min-width:761px)');
  const make = (tag, className) => { const node = document.createElement(tag); node.className = className; return node; };
  const icon = path => `<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="${path}"/></svg>`;

  // ---------- What a slide is made of ----------
  // The parts of a slide that stand on their own: its title, its whole list, a picture, a figure, a quotation. Everything
  // a layout joins by arrows, lines or a shared shape is inside one of them. The names are those of lecture-move.css.
  const ACCENT = '.layout-accent-left, .layout-accent-right, .layout-accent-top, .layout-accent-left-fit, .layout-accent-right-fit';
  const PARTS = {
    lead: ['.lead', t('text', 'đoạn chữ')], meta: ['.meta', t('details', 'chi tiết')], parts: ['.parts', t('list of parts', 'danh sách phần')],
    quote: ['.quote', t('quotation', 'trích dẫn')], picture: ['figure', t('picture', 'ảnh')],
  };
  const LIST = t('whole list', 'cả danh sách');
  const known = new Map();
  function unitsOf(slide) {
    if (known.has(slide)) return known.get(slide);
    const units = {}, content = slide.querySelector(':scope > .slide-content');
    const add = (name, element, label) => { if (element) units[name] = {name, element, label}; };
    const part = name => add(name, content?.querySelector(PARTS[name][0]), PARTS[name][1]);
    if (!slide.matches('.kind-screen')) {
      add('title', slide.querySelector(':scope > h1, :scope > h2'), t('title', 'tiêu đề'));
      if (slide.matches('.kind-title')) { part('lead'); part('meta'); }
      else if (slide.matches('.layout-section')) { part('lead'); part('parts'); }
      else if (slide.matches('.layout-quote')) { part('quote'); add('list', content?.querySelector('.quote-points'), LIST); }
      else if (slide.matches('.kind-picture')) { part('picture'); add('list', content?.querySelector('figure')?.previousElementSibling, LIST); }
      else if (slide.matches('.kind-figure')) add('figure', content, t('figure', 'hình'));
      else add('list', slide.matches(ACCENT) ? content?.querySelector('.body') : content, LIST);
    }
    known.set(slide, units);
    return units;
  }

  // What is drawn in an element, as boxes on the screen: each line of text, each picture, each painted box (a fill or a
  // border, its own or that of its ::before and ::after, which draw the layouts' lines and shapes).
  const scaleOf = slide => slide.getBoundingClientRect().width / slide.offsetWidth || 1;
  const SKIP = '.edit-remove, .sr-only, .cut-mark, .chart-data, script, style';
  const clear = colour => !colour || colour === 'transparent' || /,\s*0\)$|\/\s*0\)$/.test(colour);
  const painted = css => !clear(css.backgroundColor) || css.backgroundImage !== 'none'
    || ['Top', 'Right', 'Bottom', 'Left'].some(side => css[`border${side}Style`] !== 'none' && parseFloat(css[`border${side}Width`]) > 0 && !clear(css[`border${side}Color`]));
  const box = rect => ({left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom});
  function ink(root, without = null) {
    const found = {texts: [], media: [], panels: []};
    const visit = node => {
      if (node.nodeType === Node.TEXT_NODE) {
        if (!node.data.trim()) return;
        const range = document.createRange(), css = getComputedStyle(node.parentElement);
        range.selectNodeContents(node);
        // The line as it is set, with its leading: display faces draw higher boxes than the lines they stand in.
        const high = (parseFloat(css.lineHeight) || parseFloat(css.fontSize) * 1.2) * scaleOf(root.closest('.slide')) / 2;
        for (const rect of range.getClientRects()) if (rect.width >= 1) { const middle = (rect.top + rect.bottom) / 2; found.texts.push({left: rect.left, right: rect.right, top: middle - high, bottom: middle + high}); }
        return;
      }
      if (node.nodeType !== Node.ELEMENT_NODE || node === without || node.matches(SKIP)) return;
      const css = getComputedStyle(node);
      if (css.display === 'none' || css.visibility === 'hidden') return;
      const rect = node.getBoundingClientRect();
      if (node.matches('img, svg, canvas, video, iframe')) { if (rect.width && rect.height) found.media.push(box(rect)); return; }
      if (css.display !== 'contents' && rect.width && rect.height && painted(css)) found.panels.push(box(rect));
      for (const side of ['::before', '::after']) {
        const drawn = getComputedStyle(node, side);
        if (drawn.content === 'none' || drawn.content === 'normal' || (!painted(drawn) && /^""$/.test(drawn.content))) continue;
        let within = node;
        if (drawn.position === 'absolute') while (within.parentElement && getComputedStyle(within).position === 'static') within = within.parentElement;
        const outer = within.getBoundingClientRect(), scale = outer.width / within.offsetWidth || 1;
        const [left, top, width, height] = [drawn.left, drawn.top, drawn.width, drawn.height].map(value => parseFloat(value) * scale);
        if (drawn.position === 'absolute' && [left, top, width, height].every(Number.isFinite)) {
          const x = outer.left + within.clientLeft * scale + left, y = outer.top + within.clientTop * scale + top;
          if (width && height) found.panels.push({left: x, top: y, right: x + width, bottom: y + height});
        } else if (rect.width && rect.height) found.panels.push(box(rect));
      }
      node.childNodes.forEach(visit);
    };
    visit(root);
    return found;
  }
  const hull = rects => rects.length ? {left: Math.min(...rects.map(r => r.left)), top: Math.min(...rects.map(r => r.top)),
    right: Math.max(...rects.map(r => r.right)), bottom: Math.max(...rects.map(r => r.bottom))} : null;
  const drawnIn = element => { const {texts, media, panels} = ink(element); return hull([...texts, ...media, ...panels]); };

  // ---------- Selection ----------
  // A selected block is an item of a list (its place in the records) or a unit (one of the parts above).
  const slideOf = node => node.closest?.('.slide-frame .slide');
  const listOf = place => place.replace(/\.\d+$/, ''), indexOf = place => Number(place.match(/\d+$/)[0]);
  // The block's elements on this slide. The band of an accent layout belongs to the layout: its statement is the block.
  const elementsOf = (place, slide) => [...blocks.get(place) || []].filter(element => slide.contains(element)).map(element => element.matches('.accent') ? element.querySelector('.accent-statement') : element);
  function siblings(place, slide) {
    const list = listOf(place), found = [];
    for (let index = 0; blocks.has(`${list}.${index}`); index++) found.push(`${list}.${index}`);
    return found.filter(other => elementsOf(other, slide).length);
  }
  const asItem = (place, slide) => ({slide, key: place, place, elements: elementsOf(place, slide), label: noun(place)});
  const asUnit = (name, slide) => { const unit = unitsOf(slide)[name]; return unit && {slide, key: `unit:${name}`, unit: name, elements: [unit.element], label: unit.label}; };
  const unitOf = (node, slide) => Object.values(unitsOf(slide)).find(unit => unit.element.contains(node))?.name;
  // The blocks a spot of a slide belongs to, innermost first: a point, its column, the whole list. A list of one block is
  // that block, so it stands as the whole list.
  function chainAt(target, x, y) {
    const slide = slideOf(target);
    if (!slide) return [];
    const chain = [], field = target.closest('[data-field]');
    let places = field ? owners.get(field) || [] : [];
    if (!field) {
      const area = place => { const r = hull(elementsOf(place, slide).map(element => element.getBoundingClientRect())); return (r.right - r.left) * (r.bottom - r.top); };
      places = [...blocks.keys()].filter(place => elementsOf(place, slide).some(element => element.contains(target))).sort((a, b) => area(a) - area(b));
    }
    for (const place of places) if (elementsOf(place, slide).length && siblings(place, slide).length > 1) chain.push(asItem(place, slide));
    let name = unitOf(target, slide);
    // An accent layout keeps its first point in the band, outside the rest of the list.
    if (!name && places.length) name = 'list';
    // The room a layout leaves around a list is the slide's background; only what the list draws is the list.
    const loose = name && unitsOf(slide)[name].element.matches('.slide-content, .body');
    if (name && (field || places.length || !loose || within(drawnIn(unitsOf(slide)[name].element), x, y))) { const unit = asUnit(name, slide); if (unit) chain.push(unit); }
    return chain;
  }
  const within = (r, x, y) => Boolean(r) && (x === undefined || (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom));

  const layer = make('div', 'block-layer'), outline = make('div', 'block-outline'), slot = make('div', 'block-slot'), bar = make('div', 'block-tools'), say = make('p', 'block-say');
  bar.setAttribute('role', 'toolbar');
  bar.setAttribute('aria-label', t('Block tools', 'Công cụ của khối'));
  say.setAttribute('role', 'status');
  const guides = make('div', 'block-guides');
  layer.append(slot, guides, outline, bar, say);
  // An Add control stands at the end of each list of the slide in view that has room for one more block. The server names
  // those lists, and checks the room again.
  let room = [];
  try { room = JSON.parse(document.getElementById('distill-addable')?.textContent || '[]'); } catch {}
  const adds = room.filter(list => blocks.has(`${list}.0`)).map(list => {
    const button = make('button', 'block-add');
    button.type = 'button';
    button.dataset.add = list;
    button.innerHTML = icon('M12 5v14M5 12h14');
    button.title = t(`Add a ${noun(`${list}.0`)}`, `Thêm ${noun(`${list}.0`)}`);
    button.setAttribute('aria-label', button.title);
    button.addEventListener('click', () => { flush(); if (ready()) send({type: 'add_block', list}); });
    layer.insertBefore(button, outline);
    return {list, button};
  });
  document.body.append(layer);
  const control = (name, path) => {
    const button = make('button', `block-tool block-${name}`);
    button.type = 'button';
    button.dataset.block = name;
    button.innerHTML = icon(path);
    bar.append(button);
    return button;
  };
  const name = (button, text) => { button.title = text; button.setAttribute('aria-label', text); };
  const grip = control('grip', 'M9 5h.01M15 5h.01M9 12h.01M15 12h.01M9 19h.01M15 19h.01');
  const wider = control('wider', 'M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5');
  const drop = control('remove', 'M6 6l12 12M18 6L6 18');
  const reset = control('reset', 'M9 14L4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3');
  const asks = control('ask', ''), accept = control('accept', 'M5 12.5l4.5 4.5L19 7.5');
  asks.innerHTML = `${ask.spark}<span>${t('Ask AI', 'Hỏi AI')}</span>`;
  accept.insertAdjacentHTML('beforeend', `<span>${t('Accept', 'Chấp nhận')}</span>`);
  name(asks, t('Ask AI to write this text again', 'Nhờ AI viết lại đoạn chữ này'));
  name(accept, t('Accept the AI text: take off the mark AI edit', 'Chấp nhận chữ của AI: bỏ dấu AI sửa'));

  // ---------- Where a part stands ----------
  // The slide's name in the records, the layout it is drawn in, and how far a part is off its place there, in pixels of
  // the 1280x720 canvas. A slide with no name (a frame of the talk) has no parts to move.
  const frameName = slide => { const {slide: at, frame, divider} = slide.closest('.slide-frame').dataset; return at || frame || (divider === undefined ? '' : `part-${divider}`); };
  const drawnOn = slide => { const layout = slide.className.match(/(?:^| )layout-([a-z0-9-]+)/)?.[1], variant = slide.className.match(/(?:^| )variant-(\d+)/)?.[1]; return layout && variant ? `${layout}-${variant}` : ''; };
  const isMoved = (slide, unit) => slide.classList.contains(`moved-${unit}`);
  const offsetOf = (slide, unit) => ['x', 'y'].map(axis => isMoved(slide, unit) ? parseFloat(slide.style.getPropertyValue(`--${unit}-${axis}`)) || 0 : 0);
  // The canvas exists only while the deck presents; the stacked reading has no places to move to.
  const movable = selection => Boolean(selection?.unit) && wide.matches && Boolean(frameName(selection.slide));

  slot.hidden = true;
  let chosen = null, chain = [], busy = false, drag = null;
  const cross = place => [...chosen?.slide.querySelectorAll('.edit-remove') || []].find(button => button.dataset.remove === place);
  const showing = selection => selection.slide.isConnected && (!wide.matches || selection.slide.closest('.slide-frame').classList.contains('is-current'));
  function place(node, rect) {
    node.hidden = !rect;
    if (!rect) return;
    node.style.left = `${rect.left}px`;
    node.style.top = `${rect.top}px`;
    node.style.width = `${rect.right - rect.left}px`;
    node.style.height = `${rect.bottom - rect.top}px`;
  }
  const rectOf = selection => selection.unit ? drawnIn(selection.elements[0]) : hull(selection.elements.map(element => element.getBoundingClientRect()));
  // On a small canvas the lines of a list stand closer than a Remove button is high, and one button would take the clicks of
  // the next. Such a button steps aside by its own width, inward first, to a place with
  // no text where there is one: a button that is not shown yet takes clicks too.
  function spreadRemoves(slide, area) {
    const placed = [];
    let words = null;
    for (const button of slide.querySelectorAll('.edit-remove')) {
      const r = button.getBoundingClientRect(), now = Number(button.style.getPropertyValue('--aside')) || 0, size = r.width;
      if (!size) continue;
      const home = r.left - now * size, near = x => placed.some(([left, top]) => Math.abs(left - x) < size * .75 && Math.abs(top - r.top) < size * .75);
      const free = near(home) ? [-1, 1, -2, 2, -3, -4].filter(n => home + (n + 1) * size <= area.right && !near(home + n * size)) : [0];
      if (free.length > 1) words ||= [...slide.querySelectorAll('[data-field]')].flatMap(node => [...node.getClientRects()]);
      const bare = n => !words.some(w => home + n * size < w.right && home + (n + 1) * size > w.left && r.top < w.bottom && r.bottom > w.top);
      const step = (free.length > 1 && free.find(bare)) || free[0] || 0;
      if (step !== now) button.style.setProperty('--aside', step);
      placed.push([home + step * size, r.top]);
    }
  }
  // Under the last block of a list that runs down the slide, beside the last one of a list that runs across it. Where a
  // Remove button, the title, the foot line or another Add control is there, it takes the nearest free place on the slide:
  // it never lies over one of them, and lies on a text only where the slide has no other room.
  function paintAdds() {
    const slide = frames[edit.position()]?.querySelector('.slide'), area = slide?.getBoundingClientRect();
    if (slide && !drag) spreadRemoves(slide, area);
    const rectsOf = selector => slide ? [...slide.querySelectorAll(selector)].flatMap(node => [...node.getClientRects()]) : [];
    const taken = rectsOf(':scope > h1, :scope > h2, .slide-foot > *, .edit-remove');
    let words = null;
    for (const {list, button} of adds) {
      const all = slide && !drag ? siblings(`${list}.0`, slide) : [];
      button.hidden = !all.length;
      if (!all.length) continue;
      const rects = all.map(at => hull(elementsOf(at, slide).map(element => element.getBoundingClientRect())));
      const last = rects[rects.length - 1], before = rects[rects.length - 2], size = button.offsetWidth;
      const across = before ? last.left >= before.right - 2 && last.top < before.bottom : /columns$/.test(list);
      const beside = [last.right + 4, (last.top + last.bottom - size) / 2], under = [(last.left + last.right - size) / 2, last.bottom + 2];
      const most = [area.right - size - 2, area.bottom - size - 2];
      const inside = ([x, y]) => [Math.max(area.left + 2, Math.min(x, most[0])), Math.max(area.top + 2, Math.min(y, most[1]))];
      const off = found => ([x, y]) => !found.some(r => x < r.right + 1 && x + size > r.left - 1 && y < r.bottom + 1 && y + size > r.top - 1);
      // Along the side of the last block first, so the Add of a column and the Add of its points stay apart.
      const side = [];
      for (let y = last.top; y <= last.bottom - size; y += 3) side.push([beside[0], y]);
      side.sort((a, b) => Math.abs(a[1] - beside[1]) - Math.abs(b[1] - beside[1]));
      let spot = (across ? [beside, ...side, under] : [under, beside]).map(inside).find(off(taken));
      if (!spot) {
        words ||= rectsOf('[data-field]');
        const near = inside(across ? beside : under), places = [];
        for (let x = area.left + 2; x <= most[0]; x += 6) for (let y = area.top + 2; y <= most[1]; y += 6) places.push([x, y]);
        const far = ([x, y]) => Math.hypot(x - near[0], y - near[1]);
        const free = places.filter(off(taken)).sort((a, b) => far(a) - far(b));
        spot = free.find(off(words)) || free[0];
      }
      button.hidden = !spot;
      if (!spot) continue;
      button.style.left = `${spot[0]}px`;
      button.style.top = `${spot[1]}px`;
      taken.push({left: spot[0], top: spot[1], right: spot[0] + size, bottom: spot[1] + size});
    }
  }
  // ---------- Ask AI ----------
  let asker = null, asked = null;
  const textsOf = selection => selection.elements.flatMap(edit.askable);
  const fieldsOf = nodes => [...new Set(nodes.map(node => node.dataset.field))];
  const nameOf = slide => { const {slide: at, divider} = slide.closest('.slide-frame').dataset; return at || divider || ''; };
  function openAsk(selection, label, from) {
    flush();
    const fields = fieldsOf(textsOf(selection));
    if (!fields.length || !ready()) return;
    asker = from;
    asked = selection;
    ask.open({fields, name: label, nodes: () => textsOf(selection), at: nameOf(selection.slide), select: selection.key || ''});
    paint();
  }
  asks.addEventListener('click', () => openAsk(chosen, chosen.label, asks));
  accept.addEventListener('click', () => ask.accept(fieldsOf(textsOf(chosen)).filter(edit.aiText)));
  edit.askSlide = slide => { select(null, false); openAsk({slide, elements: [slide]}, t('whole slide', 'cả slide'), document.querySelector('[data-tool="ask"]')); };
  addEventListener('distill-marks', () => { const had = document.activeElement === accept; if (chosen) describe(); paint(); if (had && chosen) toTools(); });
  // The mark "AI edit" under the end of each text the AI wrote, on the slide in view. It is drawn over the slide, so it
  // takes no room on it. Where an Add control stands there, the mark goes along the line, or down or up, to the nearest
  // place beside it.
  const tags = new Map(edit.written().map(field => {
    const tag = make('span', 'ai-mark block-ai');
    tag.textContent = t('AI edit', 'AI sửa');
    layer.insertBefore(tag, bar);
    return [field, tag];
  }));
  function paintTags() {
    const slide = frames[edit.position()]?.querySelector('.slide');
    const controls = adds.filter(({button}) => !button.hidden).map(({button}) => button.getBoundingClientRect());
    for (const [field, tag] of tags) {
      const nodes = slide && edit.aiText(field) && !drag ? edit.askable(slide).filter(node => node.dataset.field === field) : [];
      const rects = nodes.length ? nodes[nodes.length - 1].getClientRects() : [], last = rects[rects.length - 1];
      tag.hidden = !last;
      if (!last) continue;
      const wide = tag.offsetWidth, high = tag.offsetHeight, most = innerWidth - wide - 4;
      const home = [Math.max(4, Math.min(last.right - wide / 2, most)), last.bottom - high * .3];
      const free = ([x, y]) => x >= 4 && x <= most && !controls.some(r => x < r.right + 2 && x + wide > r.left - 2 && y < r.bottom + 2 && y + high > r.top - 2);
      const far = ([x, y]) => Math.hypot(x - home[0], y - home[1]);
      const beside = controls.flatMap(r => [[r.left - wide - 3, home[1]], [r.right + 3, home[1]], [home[0], r.bottom + 3], [home[0], r.top - high - 3]]);
      const [x, y] = [home, ...beside.sort((a, b) => far(a) - far(b))].find(free) || home;
      tag.style.left = `${x}px`;
      tag.style.top = `${y}px`;
    }
  }
  // The toolbar stands over the block's right end, above it, or under it where there is no room above.
  function paint() {
    paintAdds();
    paintTags();
    ask.place();
    const rect = chosen && showing(chosen) ? rectOf(chosen) : null;
    place(outline, rect && {left: rect.left - 5, top: rect.top - 4, right: rect.right + 5, bottom: rect.bottom + 4});
    bar.hidden = !rect || Boolean(drag) || ask.isOpen();
    if (bar.hidden) return;
    const area = deck.getBoundingClientRect(), high = bar.offsetHeight, low = Math.max(0, area.top);
    const above = rect.top - high - 6;
    bar.style.left = `${Math.max(area.left + 4, Math.min(rect.right + 5, area.right - 4) - bar.offsetWidth)}px`;
    bar.style.top = `${above >= low ? above : Math.min(rect.bottom + 6, innerHeight - high - 4)}px`;
  }
  function describe() {
    const {label, place: at} = chosen, outer = chain[chain.findIndex(other => other.key === chosen.key) + 1];
    if (at) {
      const all = siblings(at, chosen.slide);
      name(grip, t(`Move this ${label} (${all.indexOf(at) + 1} of ${all.length}): drag it, or press an arrow key`, `Chuyển ${label} này (${all.indexOf(at) + 1} trên ${all.length}): kéo, hoặc nhấn phím mũi tên`));
    } else name(grip, t(`Move the ${label}: drag it, or press an arrow key`, `Chuyển ${label}: kéo, hoặc nhấn phím mũi tên`));
    grip.hidden = !at && !movable(chosen);
    reset.hidden = !movable(chosen) || !isMoved(chosen.slide, chosen.unit);
    name(reset, t(`Reset position: put the ${label} back on its layout place`, `Đặt lại vị trí: đưa ${label} về chỗ của bố cục`));
    wider.hidden = !outer;
    if (outer) name(wider, t(`Select the ${outer.label}`, `Chọn ${outer.label}`));
    const own = at && spare(at) ? cross(at) : null, gone = at && removed.has(at);
    drop.hidden = !own;
    drop.setAttribute('aria-pressed', String(Boolean(gone)));
    name(drop, gone ? t(`Put back this ${label}`, `Giữ lại ${label} này`) : t(`Remove this ${label}`, `Xoá ${label} này`));
    const fields = fieldsOf(textsOf(chosen));
    asks.hidden = !fields.length;
    accept.hidden = !fields.some(edit.aiText);
  }
  function select(next, focus = true, from = null) {
    if (nudge && next?.key !== nudge.key) flush();
    if (ask.isOpen() && !ask.locked()) ask.close(false);
    for (const button of document.querySelectorAll('.edit-remove[data-covered]')) delete button.dataset.covered;
    chosen = next;
    chain = from || (next ? [next] : []);
    say.textContent = '';
    if (chosen) {
      const own = chosen.place && cross(chosen.place);
      if (own) own.dataset.covered = '';
      describe();
    }
    paint();
    if (chosen && focus) toTools();
  }
  const toTools = () => ([grip, asks, wider, drop, reset].find(button => !button.hidden) || chosen.elements[0]).focus({preventScroll: true});
  const unselect = () => { if (bar.contains(document.activeElement)) document.activeElement.blur(); select(null); };
  // A short message under the block, such as why a move was refused. It goes with the selection.
  function tellPerson(text) {
    say.textContent = text;
    const rect = chosen && rectOf(chosen);
    if (!rect) return;
    say.style.left = `${Math.max(8, Math.min(rect.left, innerWidth - 340))}px`;
    say.style.top = `${Math.min(rect.bottom + 12, innerHeight - 44)}px`;
  }
  // One edit at a time: the page is loaded again after it, or the workspace says it was refused.
  function send(op) { busy = true; tell(op); }
  function restore() {
    busy = false;
    nudge = null;
    slot.hidden = true;
    guides.replaceChildren();
    delete outline.dataset.unsafe;
    for (const node of document.querySelectorAll('[data-shifted]')) { node.style.translate = ''; delete node.dataset.shifted; delete node.dataset.raised; }
    paint();
  }
  addEventListener('message', event => { if (event.source === window.parent && event.data?.type === 'distill-refused') restore(); });

  // ---------- A new place in the list ----------
  const ready = () => !busy && !edit.adding();
  function reorder(at, to) {
    const list = listOf(at), from = indexOf(at);
    if (removed.has(at)) { tellPerson(t('This block is being removed. Put it back first.', 'Khối này đang bị xoá. Hãy giữ lại trước.')); return false; }
    if (to === from) return false;
    send({type: 'reorder', list, from, gap: to > from ? to + 1 : to});
    return true;
  }
  function step(by) {
    const all = siblings(chosen.place, chosen.slide), to = all.indexOf(chosen.place) + by;
    if (to < 0 || to >= all.length) { tellPerson(by < 0 ? t('Already first in its list.', 'Đã ở đầu danh sách.') : t('Already last in its list.', 'Đã ở cuối danh sách.')); return; }
    reorder(chosen.place, to);
  }
  // Where each block of the list stands when they are in this order: a row or a column of blocks closes up with its own
  // gaps; blocks in a grid or on two sides of a line take each other's places.
  function layOut(rects, order) {
    const down = rects.every((r, i) => !i || r.top >= rects[i - 1].bottom - 2), across = rects.every((r, i) => !i || r.left >= rects[i - 1].right - 2);
    const spots = [];
    if (down === across) { order.forEach((which, index) => { spots[which] = {x: rects[index].left - rects[which].left, y: rects[index].top - rects[which].top}; }); return spots; }
    const [start, end, axis] = down ? ['top', 'bottom', 'y'] : ['left', 'right', 'x'];
    let at = rects[0][start];
    order.forEach((which, index) => {
      spots[which] = {x: 0, y: 0, [axis]: at - rects[which][start]};
      at += rects[which][end] - rects[which][start] + (index + 1 < rects.length ? rects[index + 1][start] - rects[index][end] : 0);
    });
    return spots;
  }
  const shift = (elements, x, y, scale) => { for (const element of elements) { element.dataset.shifted = ''; element.style.translate = `${x / scale}px ${y / scale}px`; } };
  // The moving block lies over the blocks it passes. A block with a translate already is the frame of what is placed in it.
  const raise = element => { if (element.dataset.raised === undefined) element.dataset.raised = getComputedStyle(element).position === 'static' ? 'static' : ''; element.dataset.shifted = 'held'; };
  function startReorder(selection) {
    const all = siblings(selection.place, selection.slide), from = all.indexOf(selection.place);
    const elements = all.map(at => elementsOf(at, selection.slide));
    const rects = elements.map(list => hull(list.map(element => element.getBoundingClientRect())));
    const around = hull(rects), own = rects[from], scale = scaleOf(selection.slide);
    let to = from;
    return {
      move(dx, dy) {
        // The block follows the pointer inside its list: it cannot leave the chain it belongs to.
        const x = Math.max(around.left - own.left, Math.min(around.right - own.right, dx)), y = Math.max(around.top - own.top, Math.min(around.bottom - own.bottom, dy));
        const middle = r => [(r.left + r.right) / 2, (r.top + r.bottom) / 2], [cx, cy] = middle(own);
        const far = rects.map(r => { const [mx, my] = middle(r); return Math.hypot(cx + x - mx, cy + y - my); });
        to = far.indexOf(Math.min(...far));
        const order = rects.map((_, index) => index).filter(index => index !== from);
        order.splice(to, 0, from);
        const spots = layOut(rects, order);
        elements.forEach((list, index) => { if (index !== from) shift(list, spots[index].x, spots[index].y, scale); });
        shift(elements[from], x, y, scale);
        for (const element of elements[from]) raise(element);
        const land = spots[from];
        place(slot, {left: own.left + land.x, top: own.top + land.y, right: own.right + land.x, bottom: own.bottom + land.y});
      },
      // The blocks stay as dropped until the page is drawn again.
      drop() { if (!reorder(selection.place, to)) restore(); },
    };
  }

  // ---------- Moving a part of the slide ----------
  const LEFT = 72, RIGHT = 1208, TOP = 44, BOTTOM = 686, MIDDLE = [640, 360], GRID = 8, NEAR = 7;
  const COVERS = t('Not placed: it would cover other text or a shape. The block is back where it was.', 'Không đặt được: khối sẽ che chữ hoặc hình khác. Khối đã về chỗ cũ.');
  const LEAVES = t('Not placed: it would leave the safe area of the slide. The block is back where it was.', 'Không đặt được: khối sẽ ra ngoài vùng an toàn của slide. Khối đã về chỗ cũ.');
  const by = (r, x, y) => ({left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y});
  const meets = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
  const holds = (outer, r) => r.left >= outer.left - 1 && r.top >= outer.top - 1 && r.right <= outer.right + 1 && r.bottom <= outer.bottom + 1;
  // How a box stands to a painted shape: beside it, on it, round it, or across its edge.
  const stands = (r, shape) => !meets(r, shape) ? 'beside' : holds(shape, r) ? 'on' : holds(r, shape) ? 'round' : 'across';
  // Everything a move is measured against, in canvas pixels, read once: the part's own drawing on its layout place, all
  // else on the slide, and the other parts as boxes.
  function survey({slide, unit, elements}) {
    const frame = slide.getBoundingClientRect(), scale = scaleOf(slide), base = offsetOf(slide, unit);
    const canvas = (r, x = 0, y = 0) => ({left: (r.left - frame.left) / scale - x, top: (r.top - frame.top) / scale - y, right: (r.right - frame.left) / scale - x, bottom: (r.bottom - frame.top) / scale - y});
    const own = ink(elements[0]), rest = {texts: [], shapes: []};
    for (const child of slide.children) if (child !== elements[0]) {
      const found = ink(child, elements[0]);
      rest.texts.push(...[...found.texts, ...found.media].map(r => canvas(r)));
      rest.shapes.push(...found.panels.map(r => canvas(r)));
    }
    const words = [...own.texts, ...own.media].map(r => canvas(r, ...base)), shapes = own.panels.map(r => canvas(r, ...base));
    const others = Object.values(unitsOf(slide)).filter(other => other.name !== unit).map(other => drawnIn(other.element)).filter(Boolean).map(r => canvas(r));
    const edge = name => { const bar = slide.querySelector(`:scope > ${name}`), r = bar && drawnIn(bar); return r ? [canvas(r)] : []; };
    return {scale, base, words, shapes, home: hull([...words, ...shapes]), rest, others, bounds: [...edge('.slide-head'), ...edge('.slide-foot')], screen: r => ({left: r.left * scale + frame.left, top: r.top * scale + frame.top, right: r.right * scale + frame.left, bottom: r.bottom * scale + frame.top})};
  }
  // Why a part may not stand at this offset; empty when it may. What the layout itself lets touch is not a fault.
  function fault({words, shapes, home, rest}, [x, y]) {
    const now = by(home, x, y);
    if (now.left < Math.min(LEFT, home.left) - 1 || now.right > Math.max(RIGHT, home.right) + 1 || now.top < Math.min(TOP, home.top) - 1 || now.bottom > Math.max(BOTTOM, home.bottom) + 1) return LEAVES;
    const covers = [...words, ...shapes].some(r => rest.texts.some(other => meets(by(r, x, y), other) && !meets(r, other)))
      || [...words, ...shapes].some(r => rest.shapes.some(shape => stands(by(r, x, y), shape) !== stands(r, shape)));
    return covers ? COVERS : '';
  }
  // The nearest line a part can stand on along one axis: its own place, the margins and the centre line, the edges and
  // the centres of the other parts, and a gap equal to one that is there. Each is [how far off, the guides to draw].
  function snapAxis(plan, wish, axis) {
    const [start, end] = axis ? ['top', 'bottom'] : ['left', 'right'], own = [plan.home[start] + wish, plan.home[end] + wish], size = own[1] - own[0];
    // Its own place comes first, then a line, then a gap: places a pixel apart must not compete.
    if (Math.abs(wish) * plan.scale <= NEAR) return {value: 0, guides: []};
    const found = [];
    const line = (at, value, reach) => found.push({off: value - at, lines: [{at: value, reach}]});
    line(own[0], [LEFT, TOP][axis]); line(own[1], [RIGHT, BOTTOM][axis]); line((own[0] + own[1]) / 2, MIDDLE[axis]);
    for (const other of plan.others) {
      for (const at of own) for (const side of [start, end]) line(at, other[side], other);
      line((own[0] + own[1]) / 2, (other[start] + other[end]) / 2, other);
    }
    const spans = [...plan.others, ...(axis ? plan.bounds : [])].map(r => [r[start], r[end]]).sort((a, b) => a[0] - b[0]);
    for (const a of spans) for (const b of spans) {
      const gap = b[0] - a[1];
      if (gap < 4) continue;
      if (gap > size + 4) { const room = (gap - size) / 2; found.push({off: a[1] + room - own[0], gaps: [[a[1], a[1] + room], [b[0] - room, b[0]]]}); }
      found.push({off: b[1] + gap - own[0], gaps: [[a[1], b[0]], [b[1], b[1] + gap]]}, {off: a[0] - gap - own[1], gaps: [[a[0] - gap, a[0]], [a[1], b[0]]]});
    }
    const close = found.filter(({off}) => Math.abs(off) * plan.scale <= NEAR), lines = close.filter(({gaps}) => !gaps), near = lines.length ? lines : close;
    if (!near.length) return {value: Math.round(wish / GRID) * GRID, guides: []};
    const best = near.reduce((a, b) => Math.abs(b.off) < Math.abs(a.off) - .01 ? b : a);
    return {value: Math.round(wish + best.off), guides: best.lines || best.gaps.map(gap => ({gap}))};
  }
  function drawGuides(plan, spot, sides) {
    const now = by(plan.home, ...spot), found = [];
    sides.forEach((list, axis) => {
      for (const {at, reach, gap} of list) {
        const node = make('div', gap ? 'block-guide block-gap' : 'block-guide');
        const across = axis ? [now.left, now.right] : [now.top, now.bottom], full = axis ? [0, 1280] : [0, 720];
        const [low, high] = gap ? [(across[0] + across[1]) / 2, (across[0] + across[1]) / 2]
          : reach ? [Math.min(across[0], axis ? reach.left : reach.top) - 12, Math.max(across[1], axis ? reach.right : reach.bottom) + 12] : full;
        const [from, to] = gap || [at, at];
        const r = plan.screen(axis ? {left: low, right: high, top: from, bottom: to} : {left: from, right: to, top: low, bottom: high});
        node.dataset.axis = axis ? 'y' : 'x';
        place(node, r);
        found.push(node);
      }
    });
    guides.replaceChildren(...found);
  }
  // The part is drawn at a new offset: its own transform holds the saved one, so only the difference is added.
  function hold(selection, plan, spot) {
    shift(selection.elements, spot[0] - plan.base[0], spot[1] - plan.base[1], 1);
    raise(selection.elements[0]);
    const why = fault(plan, spot);
    if (why) outline.dataset.unsafe = ''; else delete outline.dataset.unsafe;
    return why;
  }
  const sendOffset = (selection, spot) => send({type: 'offset', frame: frameName(selection.slide), unit: selection.unit, by: spot, on: drawnOn(selection.slide)});
  function startMove(selection) {
    const plan = survey(selection);
    let spot = plan.base;
    return {
      move(dx, dy, event) {
        const wish = [plan.base[0] + dx / plan.scale, plan.base[1] + dy / plan.scale], still = event.shiftKey ? (Math.abs(dx) >= Math.abs(dy) ? 1 : 0) : -1;
        const axes = wish.map((value, axis) => axis === still ? {value: plan.base[axis], guides: []} : event.altKey ? {value: Math.round(value), guides: []} : snapAxis(plan, value, axis));
        spot = axes.map(axis => axis.value);
        drawGuides(plan, spot, axes.map(axis => axis.guides));
        hold(selection, plan, spot);
      },
      drop() {
        guides.replaceChildren();
        const why = fault(plan, spot);
        if (spot.every((value, axis) => value === plan.base[axis])) restore();
        else if (why) { restore(); tellPerson(why); }
        else sendOffset(selection, spot);
      },
    };
  }
  // The arrow keys move a part one grid step. The steps are saved as one edit once the keys rest.
  let nudge = null;
  function push(x, y) {
    if (!nudge) { const plan = survey(chosen); nudge = {key: chosen.key, selection: chosen, plan, spot: plan.base}; }
    const spot = [nudge.spot[0] + x * GRID, nudge.spot[1] + y * GRID];
    clearTimeout(nudge.wait);
    if (hold(chosen, nudge.plan, spot)) {
      const why = fault(nudge.plan, spot);
      hold(chosen, nudge.plan, nudge.spot);
      paint();
      tellPerson(why === LEAVES ? t('It cannot go farther: the safe area of the slide ends here.', 'Không đi tiếp được: hết vùng an toàn của slide.') : t('It cannot go farther: it would cover other text or a shape.', 'Không đi tiếp được: khối sẽ che chữ hoặc hình khác.'));
    } else { nudge.spot = spot; say.textContent = ''; paint(); }
    nudge.wait = setTimeout(flush, 700);
  }
  function flush() {
    if (!nudge) return;
    const {selection, plan, spot, wait} = nudge;
    nudge = null;
    clearTimeout(wait);
    if (spot.some((value, axis) => value !== plan.base[axis])) sendOffset(selection, spot); else restore();
  }
  bar.addEventListener('focusout', event => { if (!bar.contains(event.relatedTarget)) flush(); });
  reset.addEventListener('click', () => { nudge = null; if (ready()) send({type: 'reset', frame: frameName(chosen.slide), unit: chosen.unit}); });

  // ---------- Pointer and keyboard ----------
  let press = null, dragged = false;
  function begin(selection, event) {
    if (chosen?.key !== selection.key || chosen.slide !== selection.slide) select(selection, true, press?.chain);
    const moving = selection.place ? startReorder(selection) : movable(selection) ? startMove(selection) : null;
    if (!moving) return;
    drag = {...moving, x: press.x, y: press.y};
    document.documentElement.dataset.dragging = '';
    paint();
    drag.move(event.clientX - drag.x, event.clientY - drag.y, event);
    paint();
  }
  function finish(keep) {
    if (!drag) return;
    const done = drag;
    drag = null;
    press = null;
    delete outline.dataset.unsafe;
    delete document.documentElement.dataset.dragging;
    slot.hidden = true;
    if (keep) done.drop(); else restore();
    paint();
  }
  addEventListener('pointerdown', event => {
    press = null;
    dragged = false;
    flush();
    if (event.button !== 0 || !ready()) return;
    if (event.target.closest?.('.block-grip')) {
      press = {x: event.clientX, y: event.clientY, chain, hold: chosen, grip: true};
      return;
    }
    const slide = slideOf(event.target);
    if (!slide || event.target.closest('a, button, input, select, textarea, label, summary')) return;
    const field = event.target.closest('[data-field]');
    if (field && field === document.activeElement) return;  // the caret is in this text: the pointer works on the text
    const found = chainAt(event.target, event.clientX, event.clientY);
    const held = found.find(other => other.key === chosen?.key && other.slide === chosen.slide);
    press = {x: event.clientX, y: event.clientY, chain: found, hold: held || found[0], field, still: Boolean(event.target.closest('.figure')), touch: event.pointerType === 'touch'};
  }, true);
  // The press selects or drags; it must not put the caret in the text, select text or drag a picture.
  addEventListener('mousedown', event => {
    if (!press || press.still) return;
    event.preventDefault();
    if (!press.grip) document.activeElement?.blur?.();
  }, true);
  addEventListener('pointermove', event => {
    if (drag) { drag.move(event.clientX - drag.x, event.clientY - drag.y, event); paint(); return; }
    if (!press || Math.hypot(event.clientX - press.x, event.clientY - press.y) < 5) return;
    // On a touch screen a finger on the slide scrolls or turns it; the grip drags.
    if (!press.hold || press.still || (press.touch && !press.grip)) { press = null; return; }
    dragged = true;
    begin(press.hold, event);
  }, true);
  addEventListener('pointerup', event => {
    if (drag) { finish(true); return; }
    const done = press;
    press = null;
    if (!done || done.grip) return;
    const first = done.chain[0];
    if (!first) { if (chosen) unselect(); return; }
    if (done.field && chosen?.key === first.key && chosen.slide === first.slide) caret(done.field, event.clientX, event.clientY);
    else select(first, true, done.chain);
  }, true);
  addEventListener('pointercancel', () => { press = null; finish(false); }, true);
  addEventListener('click', event => { if (dragged) { dragged = false; event.preventDefault(); event.stopPropagation(); } }, true);
  function caret(field, x, y) {
    field.focus({preventScroll: true});
    let range = document.caretRangeFromPoint?.(x, y);
    if (!range || !field.contains(range.startContainer)) { range = document.createRange(); range.selectNodeContents(field); range.collapse(false); }
    const selection = getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
  }
  // Tab reaches every text, and with it the block it is in; Esc in the text goes to the block's toolbar.
  addEventListener('focusin', event => {
    if (!slideOf(event.target) || edit.adding()) return;
    const field = event.target.closest('[data-field]');
    if (!field && !event.target.matches('[data-unit]')) return;
    const found = chainAt(event.target);
    // The part itself has the focus: it stays the selected one, not the first block inside it.
    const own = !field && found.find(other => other.unit === event.target.dataset.unit);
    if (field ? found.length : own && (own.key !== chosen?.key || own.slide !== chosen.slide)) select(own || found[0], false, found);
  });
  wider.addEventListener('click', () => { const outer = chain[chain.findIndex(other => other.key === chosen.key) + 1]; if (outer) select(outer, true, chain); });
  drop.addEventListener('click', () => { cross(chosen.place)?.click(); describe(); paint(); });
  const ARROWS = {ArrowUp: -1, ArrowLeft: -1, ArrowDown: 1, ArrowRight: 1};
  addEventListener('keydown', event => {
    // Alt alone would open the window's menu; during a drag it means "do not snap".
    if (drag && (event.key === 'Alt' || event.key === 'Shift')) { event.preventDefault(); return; }
    if (event.key === 'Escape' && drag) { event.preventDefault(); event.stopPropagation(); finish(false); return; }
    if (!chosen) return;
    const field = event.target.closest?.('[data-field]'), own = !event.target.closest || event.target === document.body || bar.contains(event.target) || (slideOf(event.target) && event.target.matches('[data-unit]'));
    if (!field && !own) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      if (field) select(chosen, true, chain); else unselect();
      return;
    }
    const way = ARROWS[event.key];
    if (!way || event.ctrlKey || event.metaKey || (field && !(event.altKey && /Up|Down/.test(event.key)))) return;
    event.preventDefault();
    if (!ready()) return;
    if (chosen.place) { if (!event.repeat) step(way); }
    else if (movable(chosen) && !field) push(/Left|Right/.test(event.key) ? way : 0, /Up|Down/.test(event.key) ? way : 0);
  }, true);

  // ---------- Keeping the outline on the block ----------
  const follow = () => { if (ask.isOpen() && !ask.locked() && !showing(asked)) ask.close(false); if (chosen && !showing(chosen)) unselect(); else paint(); };
  new MutationObserver(follow).observe(deck, {subtree: true, attributes: true, attributeFilter: ['class']});
  addEventListener('resize', paint);
  // In the stacked view lecture-edit.js finds the slide in view one frame after a scroll; the Add controls follow it.
  addEventListener('scroll', () => { paint(); if (!wide.matches) requestAnimationFrame(paint); }, {capture: true, passive: true});
  document.addEventListener('input', () => { say.textContent = ''; if (chosen) describe(); paint(); });
  document.fonts?.ready.then(paint);
  // A part with no text to edit, such as a picture or a figure, is reached with Tab itself.
  for (const slide of document.querySelectorAll('.slide-frame .slide')) for (const unit of Object.values(unitsOf(slide))) {
    if (unit.element.querySelector('[data-field]') || unit.element.matches('[data-field]')) continue;
    unit.element.dataset.unit = unit.name;
    unit.element.tabIndex = 0;
    unit.element.setAttribute('role', 'group');
    unit.element.setAttribute('aria-label', unit.label);
  }
  // The page is loaded again after an edit; the block that was edited is selected again.
  // The slide this page opened at: in the stacked view it is not scrolled to yet, so the slide in view is not known.
  const opened = place => {
    const at = frames.find(frame => frame.classList.contains('is-current'))?.querySelector('.slide');
    return wide.matches || !at || elementsOf(place, at).length ? at : frames.map(frame => frame.querySelector('.slide')).find(slide => slide && elementsOf(place, slide).length);
  };
  const wanted = new URLSearchParams(location.search).get('select');
  if (wanted) {
    const unit = wanted.match(/^unit:([a-z]+)$/)?.[1], slide = opened(wanted);
    const element = slide && (unit ? unitsOf(slide)[unit]?.element : elementsOf(wanted, slide)[0]);
    if (element) {
      const places = unit ? [] : chainAt(element.querySelector('[data-field]') || element);
      const found = unit ? asUnit(unit, slide) : places.find(other => other.key === wanted);
      if (found) {
        select(found, false, unit ? [found] : places);
        // The workspace gives this page the keyboard once it is loaded; the toolbar takes it then.
        if (document.hasFocus()) toTools(); else addEventListener('focus', () => { if (chosen) toTools(); }, {once: true});
      }
    }
  }
  paint();
})();
