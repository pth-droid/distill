/* Reading shortcuts for a page whose own script has none (change back-and-forth reading): every page made from a transcript
   (subtitles, video, audio, several files joined), and a page saved before the shortcuts existed. The app's reader adds this
   script when it shows the page (renderer::for_reading), so an old page has the shortcuts too, without being made again.
   A page made from a document has its own (reader-route.js) and does not get this one.
   It reads the page as it stands and calls nothing of the page's own script. */
(() => {
  'use strict';
  const dataNode = document.getElementById('learning-data'), browser = document.getElementById('source-browser');
  if (!dataNode || !browser) return;
  const vi = JSON.parse(dataNode.textContent).knowledge.language === 'vi', t = (en, vn) => vi ? vn : en;
  const root = document.documentElement;

  // ---------- The keys ----------
  // The same defaults as ui/keys.js, which tells the page what the person chose in the settings.
  const noMods = {alt: true, ctrl: false, shift: false, meta: false};
  const shortcuts = {back: {code: 'Backspace', ...noMods}, next: {code: 'ArrowDown', ...noMods}, prev: {code: 'ArrowUp', ...noMods}, search: {code: 'KeyF', ...noMods}};
  const keyName = ({code, alt, ctrl, shift, meta}) => [ctrl && 'Ctrl', alt && 'Alt', shift && 'Shift', meta && 'Win', code.replace(/^Key|^Digit/, '').replace('Arrow', '')].filter(Boolean).join('+');

  // ---------- The button ----------
  const back = document.createElement('button'), label = document.createElement('span'), hint = document.createElement('kbd');
  back.type = 'button'; back.className = 'route-back'; back.hidden = true;
  label.textContent = t('← Back', '← Quay lại'); hint.className = 'route-back-key'; back.append(label, hint); document.body.append(back);
  function nameBack() {
    hint.textContent = keyName(shortcuts.back);
    back.title = `${t('Back to where I was reading', 'Về chỗ đang đọc')} (${hint.textContent})`; back.setAttribute('aria-label', back.title);
  }
  nameBack();
  const openAround = node => { for (let box = node.closest('details'); box; box = box.parentElement.closest('details')) box.open = true; };
  const focusOn = node => { if (!node.hasAttribute('tabindex')) node.tabIndex = -1; node.focus({preventScroll: true}); };

  // ---------- Back to the place ----------
  // A link or button that lands on a passage of the source keeps where it was clicked first: the link itself and its height on
  // the screen. The height of the page is kept too, for a link that is gone when the person comes back (a panel drawn anew) and
  // for one in the panel beside the text, which does not move with the page.
  const trail = [], MOST_PLACES = 5;
  let candidate = null;
  const passageInFocus = () => document.activeElement?.closest?.('[data-snippet-id]') || null;
  const showBack = () => { back.hidden = !trail.length; };
  document.addEventListener('click', event => {
    at = null;
    const link = event.target.closest?.('a, button');
    candidate = link && link !== back && !back.contains(link) && !link.closest('[data-snippet-id]')
      ? {node: link, offset: link.getBoundingClientRect().top, top: scrollY, before: passageInFocus()} : null;
  }, true);
  addEventListener('click', () => {
    const place = candidate, passage = passageInFocus(); candidate = null;
    if (!place || !passage || passage === place.before) return;
    trail.push(place); if (trail.length > MOST_PLACES) trail.shift(); showBack();
  });
  const inFlow = place => place.node.isConnected && !place.node.closest('#detail-panel');
  function comeBack() {
    const place = trail.pop(); showBack(); if (!place) return;
    if (inFlow(place)) { openAround(place.node); scrollBy({top: place.node.getBoundingClientRect().top - place.offset, behavior: 'instant'}); }
    else scrollTo({top: place.top, behavior: 'instant'});
    if (place.node.isConnected) focusOn(place.node);
    const status = document.getElementById('reader-status'); if (status) status.textContent = t('Back at the place you were reading', 'Đã về chỗ đang đọc');
  }
  back.addEventListener('click', comeBack);
  // A person who scrolls back to the place by hand has no use for the button.
  let drift = 0;
  addEventListener('scroll', () => {
    clearTimeout(drift);
    drift = setTimeout(() => {
      const last = trail[trail.length - 1];
      if (last && Math.abs(inFlow(last) ? last.node.getBoundingClientRect().top - last.offset : scrollY - last.top) < 60) { trail.pop(); showBack(); }
    }, 300);
  }, {passive: true});

  // ---------- The next and the previous section ----------
  // The sections are the overview, each view, each chapter (the first one with the heading of its view) and the transcript.
  function sections() {
    const found = [document.getElementById('overview')];
    document.querySelectorAll('#visuals > .visual-section').forEach(view => {
      const chapters = [...view.querySelectorAll('.chapter-note')];
      found.push(view, ...chapters.slice(1));
    });
    found.push(browser);
    return found.filter(part => part && part.getClientRects().length);
  }
  // The section last gone to by a key, until the person moves the page: the end of a page cannot bring every section to the top.
  let at = null;
  ['wheel', 'touchmove', 'pointerdown'].forEach(kind => addEventListener(kind, () => { at = null; }, {passive: true}));
  function step(by) {
    // A page of a document saved with its route: the route moves, so that its mark follows.
    const links = [...document.querySelectorAll('.route-link')];
    if (links.length) {
      const here = links.findIndex(link => link.getAttribute('aria-current')), to = Math.max(0, Math.min(links.length - 1, Math.max(0, here) + by));
      if (to !== here) links[to].click();
      return;
    }
    const parts = sections(), line = parseFloat(getComputedStyle(root).scrollPaddingTop) || 0, tops = parts.map(part => part.getBoundingClientRect().top);
    let to;
    if (at && parts.includes(at)) to = parts.indexOf(at) + by;
    else if (by > 0) to = tops.findIndex(top => top > line + 8);
    else to = tops.reduce((found, top, index) => top < line - 8 ? index : found, -1);
    if (to < 0 || to >= parts.length) return;
    at = parts[to]; at.scrollIntoView({block: 'start'});
    const title = at.querySelector('h1, h2, h3, summary'); if (title) focusOn(title);
  }
  function searchText() {
    if (browser.classList.contains('hidden') || browser.hidden) return;
    at = null; browser.open = true; browser.scrollIntoView({block: 'start'});
    document.getElementById('source-search')?.focus({preventScroll: true});
  }

  // ---------- Hearing them ----------
  const actions = {back: () => { if (trail.length) comeBack(); }, next: () => step(1), prev: () => step(-1), search: searchText};
  document.addEventListener('keydown', event => {
    // The right Alt key of many Windows keyboards is AltGr, which the browser reports as Ctrl+Alt: it counts as Alt here.
    const graph = Boolean(event.getModifierState?.('AltGraph')), alt = event.altKey || graph, ctrl = event.ctrlKey && !graph;
    const name = Object.keys(shortcuts).find(item => { const key = shortcuts[item]; return event.code === key.code && alt === key.alt && ctrl === key.ctrl && event.shiftKey === key.shift && event.metaKey === key.meta; });
    if (!name || (name === 'back' && !trail.length)) return;
    // A person who is typing keeps the key. Alt+Up and Alt+Down type nothing, so in a text box they still move.
    const moves = alt && !ctrl && /^Arrow(Up|Down)$/.test(event.code) && (name === 'next' || name === 'prev');
    if (event.target.closest?.(moves ? 'select, [contenteditable]:not([contenteditable=false])' : 'input, textarea, select, [contenteditable]:not([contenteditable=false])')) return;
    event.preventDefault(); actions[name]();
  });
  addEventListener('message', event => {
    if (event.source !== window.parent || window.parent === window) return;
    const data = event.data || {};
    if (data.type === 'distill-page-act' && Object.hasOwn(actions, data.action)) actions[data.action]();
    if (data.type === 'distill-page-keys' && data.keys) {
      for (const name of Object.keys(shortcuts)) {
        const key = data.keys[name];
        if (key && typeof key.code === 'string' && ['alt', 'ctrl', 'shift', 'meta'].every(item => typeof key[item] === 'boolean')) shortcuts[name] = {code: key.code, alt: key.alt, ctrl: key.ctrl, shift: key.shift, meta: key.meta};
      }
      nameBack();
    }
  });
})();
