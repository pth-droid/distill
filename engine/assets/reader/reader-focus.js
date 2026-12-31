/* Reading without distraction (change reading-focus). The engine adds this to a page when the app shows it and when it is
   exported (renderer::for_reading and for_export), so a piece made before has it too and the saved page stays as it is.
   - The notes of a text (where it stands, its quotes) wait in the margin until asked for, or stay when pinned.
   - The words of the original look unlike the words Distill wrote (reader-focus.css); a line says which is which.
   - A claim of the study itself carries no label (reader-focus.css). */
(() => {
  'use strict';
  const data = document.getElementById('learning-data'), main = document.getElementById('reader');
  if (!data || !main) return;
  const vi = JSON.parse(data.textContent).knowledge?.language === 'vi', t = (en, vn) => vi ? vn : en;
  const el = (tag, cls, text) => { const node = document.createElement(tag); if (cls) node.className = cls; if (text !== undefined) node.textContent = text; return node; };
  document.documentElement.classList.add('focus-reading');

  // ---------- What a note says ----------
  document.querySelectorAll('.digest-meta .source-link').forEach(place => {
    if (place.textContent.trim()) place.prepend(el('span', 'notes-where', t('Original: ', 'Bài gốc: ')));
  });
  document.querySelectorAll('.quotes-button').forEach(button => {
    const count = Number(button.textContent.match(/\d+/)?.[0] || 1);
    button.textContent = count > 1 ? t(`Show quotes (${count})`, `Xem câu gốc (${count})`) : t('Show quote', 'Xem câu gốc');
  });
  if (JSON.parse(data.textContent).document) document.querySelectorAll('.note-quotes button.source-link').forEach(button => { button.textContent = t('See it in its section', 'Xem câu này trong mục'); });

  // ---------- The choice: notes on demand, or always ----------
  const KEY = 'distill-notes', framed = window.parent !== window;
  const kept = () => { try { return localStorage.getItem(KEY); } catch { return null; } };
  const box = el('fieldset', 'focus-notes'), set = el('div', 'focus-notes-set');
  box.append(el('legend', '', t('Notes and quotes', 'Chú thích và trích dẫn')), set);
  const radios = [['ask', t('On pointing', 'Khi rê chuột')], ['pinned', t('Always shown', 'Luôn hiện')]].map(([value, name]) => {
    const label = el('label'), radio = el('input');
    radio.type = 'radio';
    radio.name = 'focus-notes';
    radio.value = value;
    radio.addEventListener('change', () => choose(value, true));
    label.append(radio, el('span', '', name));
    set.append(label);
    return radio;
  });
  const legend = el('p', 'focus-legend');
  legend.append(el('span', 'focus-original', t('Original words', 'Chữ gốc của bài')), el('span', '', t('Everything else was written by Distill.', 'Còn lại là do Distill viết.')));
  box.append(legend);
  function choose(value, person) {
    document.documentElement.classList.toggle('notes-pinned', value === 'pinned');
    radios.forEach(radio => { radio.checked = radio.value === value; });
    if (!person) return;
    try { localStorage.setItem(KEY, value); } catch {}
    // The app's frame keeps nothing of its own: the app keeps the choice and says it again to the next page.
    if (framed) window.parent.postMessage({type: 'distill-notes-chosen', notes: value}, '*');
  }
  // A page with its route keeps the choice at the route or in its right column. A page without one has it on the chapter
  // notes, under their level of detail.
  const column = main.querySelector('.route-column'), notes = document.getElementById('chapter-notes');
  const tools = column ? null : notes?.querySelector('.mode-toggle');
  const home = document.getElementById('route-depth') || document.getElementById('global-limitations');
  if (tools) { box.classList.add('in-notes'); tools.after(box); }
  else if (home) home.append(box);
  // A page saved before still draws the two boxes about the source under its title: they go to the end.
  (column || main).append(...document.querySelectorAll('#global-limitations > .limitation-box'));
  // Where the notes have their margin (reader-focus.css, the same 760 px), the choice stands at the top of that column and
  // stays there while reading. In a narrower window it goes back under the reading level.
  if (home && column && notes) {
    const holder = el('div', 'focus-side-holder');
    column.prepend(holder);
    // The main column holds only what Distill wrote. The document's own words open in the right column, one at a time, in the
    // place of the notes: the quotes of one text, or the whole text of a stop.
    let open = null;
    const isSide = () => main.classList.contains('focus-side');
    const buttonOf = quotes => document.querySelector(`.quotes-button[aria-controls="${CSS.escape(quotes.id)}"]`);
    const isTexts = node => node.classList.contains('stop-texts');
    const away = new IntersectionObserver(entries => { if (open && entries.some(entry => entry.target === open.text && !entry.isIntersecting)) close(false); });
    const shut = node => {
      if (isTexts(node)) node.querySelectorAll('details[open]').forEach(part => { part.open = false; });
      else if (!node.hidden) buttonOf(node)?.click();
    };
    const release = () => {
      if (!open) return;
      away.disconnect();
      open.node.classList.remove('in-side');
      open.text.classList.remove('is-quoted');
      open = null;
    };
    function close(person) {
      const {node, text} = open, inside = node.contains(document.activeElement);
      const from = isTexts(node) ? node.closest('.chapter-note').querySelector('.side-source') : buttonOf(node);
      release();
      shut(node);
      if (person || inside) from?.focus({preventScroll: true});
    }
    // `anchor` is what the person reads while the column shows a passage: the main column then stays where it is.
    function show(node, anchor) {
      const last = open?.node;
      release();
      if (last && last !== node) shut(last);
      notes.querySelectorAll('.digest-proof>.note-quotes:not([hidden])').forEach(other => { if (other !== node) shut(other); });
      const texts = isTexts(node), own = node.closest(texts ? '.chapter-note' : '.note-idea,.stop-reply,.paper-card dl>div') || node.parentElement, text = anchor || own;
      if (!node.querySelector(':scope>.side-quotes-head')) {
        const head = el('div', 'side-quotes-head'), cross = el('button', '', '✕');
        cross.type = 'button';
        cross.setAttribute('aria-label', t('Close the original words', 'Đóng bản gốc'));
        cross.addEventListener('click', () => close(true));
        head.append(el('span', '', texts ? t('The original of this section', 'Bản gốc của mục này') : t('Original words', 'Câu gốc')), cross);
        node.prepend(head);
      }
      open = {node, text};
      node.classList.add('in-side');
      if (!texts) text.classList.add('is-quoted');
      node.scrollTop = 0;
      if (texts) {
        const box = text.getBoundingClientRect(), found = node.querySelector('.highlight,.app-found');
        if (!anchor && (box.bottom < 0 || box.top > innerHeight)) text.scrollIntoView({block: 'start', behavior: 'instant'});
        if (found) {
          node.scrollTop = found.getBoundingClientRect().top - node.getBoundingClientRect().top - node.clientHeight / 3;
          found.focus({preventScroll: true});
        }
      }
      // Reading on past the text ends it: the notes come back by themselves.
      away.observe(text);
    }
    // A citation, or "see it in its section", opens a part of a text. The person stays at the sentence, so the page's own way
    // back, which this very press brought up, has nothing to go back to.
    const back = () => document.querySelector('.route-back:not([hidden])');
    let pressed = null;
    document.addEventListener('click', event => {
      const link = event.target.closest?.('.inline-citation,.note-quotes button.source-link');
      const inside = link && isSide() && column.contains(link) && !link.closest('.learning-layout,#source-browser,.stop-texts');
      pressed = inside ? {anchor: open?.node.contains(link) ? open.text : link.closest('.note-idea,.stop-reply,dl>div,p,li,section'), back: Boolean(back()), top: scrollY} : null;
    }, true);
    document.addEventListener('click', () => {
      const from = pressed, found = from && notes.querySelector('.stop-texts.to-side .highlight'), texts = found?.closest('.stop-texts');
      pressed = null;
      if (!texts) return;
      found.closest('details').open = true;
      show(texts, from.anchor);
      // After this press is over: the saved file reads the same press for the Back of the browser.
      if (!from.back) setTimeout(() => { if (back() && scrollY === from.top) { back().click(); found.focus({preventScroll: true}); } });
    });
    // Back of the browser gives the place back too.
    addEventListener('popstate', () => { if (open && isTexts(open.node)) close(false); });
    document.addEventListener('click', event => {
      const button = event.target.closest?.('.quotes-button'), quotes = button && document.getElementById(button.getAttribute('aria-controls'));
      if (!quotes || !isSide() || !notes.contains(quotes)) return;
      if (quotes.hidden) { if (open?.node === quotes) release(); return; }
      show(quotes);
      if (event.detail === 0 && event.isTrusted) quotes.querySelector('.side-quotes-head button').focus({preventScroll: true});
    });
    // Each stop has one button in the margin for its whole text. The contents, a search and "see it in its section" open a part
    // of the text themselves: the column follows them.
    notes.querySelectorAll('.stop-texts').forEach(texts => {
      const parts = texts.querySelectorAll('details'), head = texts.closest('.chapter-note')?.querySelector('.chapter-head');
      if (!parts.length || !head) return;
      texts.classList.add('to-side');
      const button = el('button', 'side-source', t('Read the original of this section', 'Đọc bản gốc của mục này'));
      button.type = 'button';
      button.addEventListener('click', event => {
        parts.forEach(part => { part.open = true; });
        show(texts);
        if (event.detail === 0 && event.isTrusted) texts.querySelector('.side-quotes-head button').focus({preventScroll: true});
      });
      head.append(button);
      texts.addEventListener('toggle', event => { if (event.target.open && isSide() && open?.node !== texts) show(texts); }, true);
    });
    addEventListener('keydown', event => { if (event.key === 'Escape' && open && !event.defaultPrevented) close(true); });
    const measure = () => {
      const side = column.clientWidth >= 760 && Boolean(notes.querySelector('.chapter-note')), was = isSide();
      main.classList.toggle('focus-side', side);
      const to = side ? holder : home;
      if (box.parentElement !== to) to.append(box);
      const left = column.getBoundingClientRect().left + Math.min(662, column.clientWidth - 220);
      main.style.setProperty('--side-left', `${left}px`);
      main.style.setProperty('--side-width', `${Math.min(560, document.documentElement.clientWidth - left)}px`);
      if (was && !side) release();
      else if (!was && side) { const first = notes.querySelector('.digest-proof>.note-quotes:not([hidden]),.stop-texts.to-side:has(details[open])'); if (first) show(first); }
    };
    measure();
    new ResizeObserver(measure).observe(column);
    addEventListener('resize', measure);
    // The other views need the whole width: the choice steps aside while they are at the top of the window.
    const views = column.querySelector('.learning-layout');
    if (views) new IntersectionObserver(([entry]) => holder.classList.toggle('away', entry.isIntersecting), {rootMargin: '0px 0px -80% 0px'}).observe(views);
  }
  choose(kept() === 'pinned' ? 'pinned' : 'ask', false);
  addEventListener('message', event => {
    if (event.source === window.parent && framed && event.data?.type === 'distill-notes') choose(event.data.notes === 'pinned' ? 'pinned' : 'ask', false);
  });
  if (framed) window.parent.postMessage({type: 'distill-notes-ask'}, '*');
})();
