/* Arranging the blocks of a slide, in edit mode only (change editor-finishing, M1). A click selects a block: an outline
   and a small toolbar lie over it. A block of a list takes a new place in that list by a drag or from the keyboard;
   the workspace saves the new order in the deck's records and loads this page again, so arrows and lines are drawn
   again for it. Loaded after lecture-edit.js, which gives it the deck's fields, blocks and messages (distillEdit). */
(() => {
  'use strict';
  const edit = window.distillEdit;
  if (!edit) return;
  const {frames, deck, blocks, owners, removed, spare, noun, t, tell} = edit;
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
  const SKIP = '.edit-remove, .sr-only, .cut-mark, .chart-data, script, style';
  const clear = colour => !colour || colour === 'transparent' || /,\s*0\)$|\/\s*0\)$/.test(colour);
  const painted = css => !clear(css.backgroundColor) || css.backgroundImage !== 'none'
    || ['Top', 'Right', 'Bottom', 'Left'].some(side => css[`border${side}Style`] !== 'none' && parseFloat(css[`border${side}Width`]) > 0 && !clear(css[`border${side}Color`]));
  const box = rect => ({left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom});
  function ink(root) {
    const found = {texts: [], media: [], panels: []};
    const visit = node => {
      if (node.nodeType === Node.TEXT_NODE) {
        if (!node.data.trim()) return;
        const range = document.createRange();
        range.selectNodeContents(node);
        // A line box is higher than its letters; the letters are what covers or is covered.
        for (const rect of range.getClientRects()) if (rect.width >= 1) found.texts.push({left: rect.left, right: rect.right, top: rect.top + rect.height * .16, bottom: rect.bottom - rect.height * .16});
        return;
      }
      if (node.nodeType !== Node.ELEMENT_NODE || node.matches(SKIP)) return;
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
  layer.append(slot, outline, bar, say);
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
  reset.hidden = true;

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
  // The toolbar stands over the block's right end, above it, or under it where there is no room above.
  function paint() {
    const rect = chosen && showing(chosen) ? rectOf(chosen) : null;
    place(outline, rect && {left: rect.left - 5, top: rect.top - 4, right: rect.right + 5, bottom: rect.bottom + 4});
    bar.hidden = !rect || Boolean(drag);
    if (!rect || drag) return;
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
    } else name(grip, t(`The ${label}`, `Khối: ${label}`));
    grip.hidden = !at;
    wider.hidden = !outer;
    if (outer) name(wider, t(`Select the ${outer.label}`, `Chọn ${outer.label}`));
    const own = at && spare(at) ? cross(at) : null, gone = at && removed.has(at);
    drop.hidden = !own;
    drop.setAttribute('aria-pressed', String(Boolean(gone)));
    name(drop, gone ? t(`Put back this ${label}`, `Giữ lại ${label} này`) : t(`Remove this ${label}`, `Xoá ${label} này`));
  }
  function select(next, focus = true, from = null) {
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
  const toTools = () => ([grip, wider, drop, reset].find(button => !button.hidden) || chosen.elements[0]).focus({preventScroll: true});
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
    slot.hidden = true;
    for (const node of document.querySelectorAll('[data-shifted]')) { node.style.translate = ''; delete node.dataset.shifted; }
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
  const scaleOf = slide => slide.getBoundingClientRect().width / slide.offsetWidth || 1;
  const shift = (elements, x, y, scale) => { for (const element of elements) { element.dataset.shifted = ''; element.style.translate = `${x / scale}px ${y / scale}px`; } };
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
        for (const element of elements[from]) element.dataset.shifted = 'held';
        const land = spots[from];
        place(slot, {left: own.left + land.x, top: own.top + land.y, right: own.right + land.x, bottom: own.bottom + land.y});
      },
      // The blocks stay as dropped until the page is drawn again.
      drop() { if (!reorder(selection.place, to)) restore(); },
    };
  }

  // ---------- Pointer and keyboard ----------
  let press = null, dragged = false;
  function begin(selection, event) {
    if (chosen?.key !== selection.key || chosen.slide !== selection.slide) select(selection, true, press?.chain);
    const moving = selection.place ? startReorder(selection) : null;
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
    delete document.documentElement.dataset.dragging;
    slot.hidden = true;
    if (keep) done.drop(); else restore();
    paint();
  }
  addEventListener('pointerdown', event => {
    press = null;
    dragged = false;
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
    if (event.key === 'Escape' && drag) { event.preventDefault(); event.stopPropagation(); finish(false); return; }
    if (!chosen) return;
    const field = event.target.closest?.('[data-field]'), own = !event.target.closest || event.target === document.body || bar.contains(event.target) || (slideOf(event.target) && event.target.matches('[data-unit]'));
    if (!field && !own) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      if (field) select(chosen, true, chain); else unselect();
      return;
    }
    const by = ARROWS[event.key];
    if (!by || event.ctrlKey || event.metaKey || (field && !(event.altKey && /Up|Down/.test(event.key)))) return;
    event.preventDefault();
    if (!event.repeat && ready() && chosen.place) step(by);
  }, true);

  // ---------- Keeping the outline on the block ----------
  const follow = () => { if (chosen && !showing(chosen)) unselect(); else paint(); };
  new MutationObserver(follow).observe(deck, {subtree: true, attributes: true, attributeFilter: ['class']});
  addEventListener('resize', paint);
  addEventListener('scroll', paint, {capture: true, passive: true});
  document.addEventListener('input', () => { say.textContent = ''; paint(); });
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
  const wanted = new URLSearchParams(location.search).get('select');
  if (wanted) {
    const unit = wanted.match(/^unit:([a-z]+)$/)?.[1], slide = frames[edit.position()]?.querySelector('.slide');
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
