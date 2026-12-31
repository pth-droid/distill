/* Reading shortcuts and the history of places (change back-and-forth reading). The app's reader adds this script when it shows a
   page (renderer::for_reading), so every page has the same behaviour, one saved by an older engine too, without being made again.
   It reads the page as it stands and calls nothing of the page's own script. A page of a document has shortcuts of its own
   (reader-route.js) for the saved file opened outside the app: here the keys are taken before they reach it, and its single
   "Back" button is hidden (reader-keys.css).
   The history works like that of a web browser: every jump keeps the place it left, "Back" walks back over them one by one,
   "Forward" walks the way again, and a new jump after going back drops the way forward. Scrolling by hand is no jump. */
(() => {
  'use strict';
  const dataNode = document.getElementById('learning-data'), browser = document.getElementById('source-browser');
  if (!dataNode || !browser) return;
  const vi = JSON.parse(dataNode.textContent).knowledge.language === 'vi', t = (en, vn) => vi ? vn : en;
  const root = document.documentElement, editing = () => root.classList.contains('editing');

  // ---------- The keys ----------
  // The same defaults as ui/keys.js, which tells the page what the person chose in the settings.
  const noMods = {alt: true, ctrl: false, shift: false, meta: false};
  const shortcuts = {back: {code: 'Backspace', ...noMods}, forward: {code: 'ArrowRight', ...noMods}, next: {code: 'ArrowDown', ...noMods}, prev: {code: 'ArrowUp', ...noMods}, search: {code: 'KeyF', ...noMods}};
  const keyName = ({code, alt, ctrl, shift, meta}) => [ctrl && 'Ctrl', alt && 'Alt', shift && 'Shift', meta && 'Win', code.replace(/^Key|^Digit/, '').replace('Arrow', '')].filter(Boolean).join('+');

  // ---------- The buttons ----------
  // The pair is part of the route (change calm-trail), so that it covers no text: under the stops when wide, in the thin bar
  // when narrow. A page without a route keeps it in the lower left corner. The key is told by the tooltip of each button.
  const bar = document.createElement('div');
  bar.className = 'app-trail';
  bar.hidden = true;
  function trailButton(cls, arrow, words, first, act) {
    const button = document.createElement('button'), mark = document.createElement('span'), label = document.createElement('span');
    button.type = 'button'; button.className = cls; button.disabled = true;
    mark.textContent = arrow; mark.setAttribute('aria-hidden', 'true'); label.className = 'app-trail-word'; label.textContent = words;
    button.append(...(first ? [mark, label] : [label, mark])); bar.append(button);
    button.addEventListener('click', act);
    return button;
  }
  const back = trailButton('app-back', '←', t('Back', 'Quay lại'), true, () => goBack());
  const forward = trailButton('app-forward', '→', t('Forward', 'Đi tới'), false, () => goForward());
  document.body.append(bar);
  // The route of a recording is drawn by a script that comes after this one: the pair moves into it when it first shows.
  function dock() {
    const route = document.querySelector('nav.route');
    if (route && bar.parentNode !== route) route.append(bar);
  }
  function nameButtons() {
    for (const [button, name, words] of [[back, 'back', t('Back to where I was reading', 'Quay lại chỗ đang đọc')], [forward, 'forward', t('Forward again', 'Đi tới lại')]]) {
      button.title = `${words} (${keyName(shortcuts[name])})`; button.setAttribute('aria-label', button.title);
    }
  }
  nameButtons();

  // ---------- The places ----------
  // A place is the thing being read and its height on the screen, with the height of the page for a thing that is gone or does
  // not move with the page. A place closer than this to where the person stands is no step: no press does nothing.
  const past = [], future = [], MOST_PLACES = 50, NEAR = 40;
  const fixed = 'nav, #detail-panel, .in-side, #transcript-list';
  const inFlow = node => Boolean(node?.isConnected && node.getClientRects().length && !node.closest(fixed));
  const gap = place => inFlow(place.node) ? Math.abs(place.node.getBoundingClientRect().top - place.offset) : Math.abs(scrollY - place.y);
  const placeOf = node => ({node, offset: node ? node.getBoundingClientRect().top : 0, y: scrollY, link: false});
  function here() {
    const column = document.querySelector('.route-column') || document.getElementById('reader');
    if (!column) return placeOf(null);
    const box = column.getBoundingClientRect();
    const node = document.elementFromPoint(Math.max(2, Math.min(innerWidth - 2, box.left + Math.min(box.width / 2, 300))), innerHeight / 3);
    return placeOf(node && node !== column && column.contains(node) && inFlow(node) ? node : null);
  }
  const push = (list, place) => { list.push(place); if (list.length > MOST_PLACES) list.shift(); };
  // The buttons come with the first jump by a link in the text; moving along the route or by the arrow keys alone shows none
  // (the owner's choice), though the keys walk those steps too.
  function show() {
    const linked = past.some(place => place.link) || future.some(place => place.link);
    // Both stand as soon as one can be used, and the other is dimmed: no button moves under the pointer.
    back.disabled = !linked || !past.some(place => gap(place) > NEAR);
    forward.disabled = !linked || !future.some(place => gap(place) > NEAR);
    dock();
    bar.hidden = back.disabled && forward.disabled;
  }
  // A jump from `from` to where the page now stands.
  function keep(from, link) {
    if (Math.abs(scrollY - from.y) > NEAR && gap(from) > NEAR) { from.link = link; push(past, from); future.length = 0; }
    show();
  }

  // ---------- A click that jumps ----------
  // The page scrolls smoothly after a click: the jump is judged when the page has come to rest.
  let pending = null, acting = false;
  function settle() {
    if (!pending) return;
    const {from, link} = pending;
    clearTimeout(pending.timer); pending = null;
    keep(from, link);
  }
  function watch() {
    let last = scrollY, same = 0, waits = 0;
    const tick = () => {
      if (!pending) return;
      same = scrollY === last ? same + 1 : 0; last = scrollY; waits += 1;
      if (same >= 3 || waits >= 25) settle(); else pending.timer = setTimeout(tick, 80);
    };
    pending.timer = setTimeout(tick, 80);
  }
  addEventListener('click', event => {
    const target = event.target.closest?.('a, button, [data-select-unit]');
    // The controls of the reading level and of the notes change the page itself; they are no jump.
    if (acting || editing() || !target || target.closest('.app-trail, .route-back, #route-depth, .focus-notes')) return;
    settle();
    const link = !target.closest('nav');
    pending = {from: link && inFlow(target) && target.closest('#reader') ? placeOf(target) : here(), link, timer: 0};
    watch();
  }, true);

  // ---------- Back and forward ----------
  const openAround = node => { for (let box = node.closest('details'); box; box = box.parentElement.closest('details')) box.open = true; };
  const focusOn = node => { if (!node.hasAttribute('tabindex')) node.tabIndex = -1; node.focus({preventScroll: true}); };
  /** A move by a key or a button happens at once, so that the next press starts from a page at rest. */
  function atOnce(move) {
    const behavior = root.style.scrollBehavior;
    root.style.scrollBehavior = 'auto'; acting = true;
    try { move(); } finally { root.style.scrollBehavior = behavior; acting = false; }
  }
  function restore(place) {
    // The route of a document holds the mark of a stop just gone to until the person scrolls: this is such a move.
    document.body.dispatchEvent(new Event('wheel', {bubbles: true}));
    atOnce(() => {
      if (place.node?.isConnected && !place.node.closest(fixed)) { if (!place.node.getClientRects().length) openAround(place.node); scrollBy({top: place.node.getBoundingClientRect().top - place.offset, behavior: 'instant'}); }
      else scrollTo({top: place.y, behavior: 'instant'});
      if (place.node?.isConnected) focusOn(place.node);
    });
  }
  function walk(from, to, words) {
    settle();
    let place = from.pop();
    while (place && gap(place) <= NEAR) place = from.pop();
    if (place) {
      const left = here(); left.link = place.link; push(to, left);
      restore(place);
      const status = document.getElementById('reader-status'); if (status) status.textContent = words;
    }
    show();
  }
  function goBack() { walk(past, future, t('Back at the place you were reading', 'Đã về chỗ đang đọc')); }
  function goForward() { walk(future, past, t('Forward again', 'Đã đi tới lại')); }

  // ---------- The next and the previous section ----------
  // On a page with a route: the overview and the stops. A recording's page keeps its drawings and its transcript after them,
  // as before it had a route (reader-timeline.js). On other pages: the overview, each view, each chapter (the first one with
  // the heading of its view) and the transcript.
  function sections() {
    const overview = document.getElementById('overview');
    const stops = [...document.querySelectorAll('.route-stop > .route-link')];
    let found;
    if (stops.length) {
      found = [{node: overview}, ...stops.map(link => ({node: document.getElementById(link.getAttribute('href').slice(1)), link}))];
      if (document.querySelector('main.of-chapters')) found.push(...[...document.querySelectorAll('#visuals > .visual-section')].map(node => ({node})), {node: browser});
    } else {
      found = [{node: overview}];
      document.querySelectorAll('#visuals > .visual-section').forEach(view => {
        const chapters = [...view.querySelectorAll('.chapter-note')];
        found.push({node: view}, ...chapters.slice(1).map(node => ({node})));
      });
      found.push({node: browser});
    }
    return found.filter(part => part.node && part.node.getClientRects().length);
  }
  // The section last gone to by a key, while the page still stands where the key left it: the end of a page cannot bring every
  // section to the top.
  let at = null;
  function step(by) {
    const parts = sections(), padding = parseFloat(getComputedStyle(root).scrollPaddingTop) || 0;
    // How far each section is from the height a jump would bring it to; the overview's is the very top of the page.
    const away = parts.map((part, index) => index === 0 ? -scrollY : part.node.getBoundingClientRect().top - padding - (parseFloat(getComputedStyle(part.node).scrollMarginTop) || 0));
    let to = at && Math.abs(scrollY - at.y) <= 4 ? parts.findIndex(part => part.node === at.node) : -1;
    if (to >= 0) to += by;
    else if (by > 0) to = away.findIndex(distance => distance > 8);
    else to = away.reduce((found, distance, index) => distance < -8 ? index : found, -1);
    if (to < 0 || to >= parts.length) return;
    const part = parts[to], from = here();
    atOnce(() => {
      if (to === 0) scrollTo({top: 0, behavior: 'instant'});
      else if (part.link) part.link.click();
      else part.node.scrollIntoView({block: 'start', behavior: 'instant'});
      const title = part.node.querySelector('h1, h2, h3, summary'); if (title) focusOn(title);
    });
    at = {node: part.node, y: scrollY};
    keep(from, false);
  }
  function searchText() {
    if (browser.classList.contains('hidden') || browser.hidden) return;
    const from = here();
    atOnce(() => {
      browser.open = true; browser.scrollIntoView({block: 'start', behavior: 'instant'});
      document.getElementById('source-search')?.focus({preventScroll: true});
    });
    keep(from, false);
  }

  // ---------- Hearing them ----------
  const actions = {back: goBack, forward: goForward, next: () => { settle(); step(1); }, prev: () => { settle(); step(-1); }, search: () => { settle(); searchText(); }};
  // Before the page's own listeners (the capture phase of the window): a key handled here reaches no one else.
  addEventListener('keydown', event => {
    if (editing()) return;
    // The right Alt key of many Windows keyboards is AltGr, which the browser reports as Ctrl+Alt: it counts as Alt here.
    const graph = Boolean(event.getModifierState?.('AltGraph')), alt = event.altKey || graph, ctrl = event.ctrlKey && !graph;
    let name = Object.keys(shortcuts).find(item => { const key = shortcuts[item]; return event.code === key.code && alt === key.alt && ctrl === key.ctrl && event.shiftKey === key.shift && event.metaKey === key.meta; });
    // Alt+Left and Alt+Right are the browser's own back and forward, which would leave the page: here they walk the places
    // (Alt+Left too, beside the key for "back"), and at either end they do nothing.
    const plainAlt = alt && !ctrl && !event.shiftKey && !event.metaKey, sideways = plainAlt && /^Arrow(Left|Right)$/.test(event.code);
    if (!name && sideways && event.code === 'ArrowLeft') name = 'back';
    if (sideways) event.preventDefault();
    if (!name) return;
    event.stopImmediatePropagation();
    // A person who is typing keeps the key. Alt with an arrow types nothing, so in a text box it still moves.
    const moves = alt && !ctrl && /^Arrow/.test(event.code);
    if (event.target.closest?.(moves ? 'select, [contenteditable]:not([contenteditable=false])' : 'input, textarea, select, [contenteditable]:not([contenteditable=false])')) return;
    event.preventDefault(); actions[name]();
  }, true);
  addEventListener('message', event => {
    if (event.source !== window.parent || window.parent === window) return;
    const data = event.data || {};
    if (data.type === 'distill-page-act' && Object.hasOwn(actions, data.action) && !editing()) { event.stopImmediatePropagation(); actions[data.action](); }
    if (data.type === 'distill-page-keys' && data.keys) {
      for (const name of Object.keys(shortcuts)) {
        const key = data.keys[name];
        if (key && typeof key.code === 'string' && ['alt', 'ctrl', 'shift', 'meta'].every(item => typeof key[item] === 'boolean')) shortcuts[name] = {code: key.code, alt: key.alt, ctrl: key.ctrl, shift: key.shift, meta: key.meta};
      }
      nameButtons();
    }
  }, true);
  // Scrolling by hand can bring the person to a kept place, or away from it: the buttons follow.
  let drift = 0;
  addEventListener('scroll', () => { clearTimeout(drift); drift = setTimeout(show, 300); }, {passive: true});
})();
