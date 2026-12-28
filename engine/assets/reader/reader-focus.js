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
    button.textContent = count > 1 ? t(`Show original (${count})`, `Xem nguyên văn (${count})`) : t('Show original', 'Xem nguyên văn');
  });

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
  const home = document.getElementById('route-depth') || document.getElementById('global-limitations');
  if (home) home.append(box);
  // Where the notes have their margin (reader-focus.css, the same 760 px), the choice stands at the top of that column and
  // stays there while reading. In a narrower window it goes back under the reading level.
  const column = main.querySelector('.route-column'), notes = document.getElementById('chapter-notes');
  if (home && column && notes) {
    const holder = el('div', 'focus-side-holder');
    column.prepend(holder);
    // The quotes of one text at a time, in the place of the notes. The page's own button opens and closes them.
    let open = null;
    const isSide = () => main.classList.contains('focus-side');
    const buttonOf = quotes => document.querySelector(`.quotes-button[aria-controls="${CSS.escape(quotes.id)}"]`);
    const away = new IntersectionObserver(entries => { if (open && entries.some(entry => entry.target === open.text && !entry.isIntersecting)) close(false); });
    const release = () => {
      if (!open) return;
      away.disconnect();
      open.quotes.classList.remove('in-side');
      open.text.classList.remove('is-quoted');
      open = null;
    };
    function close(person) {
      const {quotes} = open, button = buttonOf(quotes), inside = quotes.contains(document.activeElement);
      release();
      if (!quotes.hidden) button.click();
      if (person || inside) button.focus({preventScroll: true});
    }
    function show(quotes) {
      release();
      notes.querySelectorAll('.digest-proof>.note-quotes:not([hidden])').forEach(other => { if (other !== quotes) buttonOf(other)?.click(); });
      const text = quotes.closest('.note-idea,.stop-reply,.paper-card dl>div') || quotes.parentElement;
      if (!quotes.querySelector(':scope>.side-quotes-head')) {
        const head = el('div', 'side-quotes-head'), shut = el('button', '', '✕');
        shut.type = 'button';
        shut.setAttribute('aria-label', t('Close the original words', 'Đóng nguyên văn'));
        shut.addEventListener('click', () => close(true));
        head.append(el('span', '', t('Original words', 'Nguyên văn')), shut);
        quotes.prepend(head);
      }
      open = {quotes, text};
      quotes.classList.add('in-side');
      text.classList.add('is-quoted');
      quotes.scrollTop = 0;
      // Reading on past the text ends it: the notes come back by themselves.
      away.observe(text);
    }
    document.addEventListener('click', event => {
      const button = event.target.closest?.('.quotes-button'), quotes = button && document.getElementById(button.getAttribute('aria-controls'));
      if (!quotes || !isSide() || !notes.contains(quotes)) return;
      if (quotes.hidden) { if (open?.quotes === quotes) release(); return; }
      show(quotes);
      if (event.detail === 0 && event.isTrusted) quotes.querySelector('.side-quotes-head button').focus({preventScroll: true});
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
      else if (!was && side) { const first = notes.querySelector('.digest-proof>.note-quotes:not([hidden])'); if (first) show(first); }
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
