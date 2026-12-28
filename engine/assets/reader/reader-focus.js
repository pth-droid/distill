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
    new ResizeObserver(() => {
      const side = column.clientWidth >= 760 && Boolean(notes.querySelector('.chapter-note'));
      main.classList.toggle('focus-side', side);
      const to = side ? holder : home;
      if (box.parentElement !== to) to.append(box);
    }).observe(column);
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
