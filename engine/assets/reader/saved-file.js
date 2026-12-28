/* What an exported HTML file does on its own (change export-html-fixes). The engine adds this script when it exports a
   page or a deck (renderer::for_export), so it reaches pieces that were made before it too, and the app's reader never
   has it. It reads the page as it stands and calls nothing of the page's own script. */
(() => {
  'use strict';
  const root = document.documentElement, vi = root.lang === 'vi', t = (en, vn) => vi ? vn : en;
  const el = (tag, cls, text) => { const node = document.createElement(tag); if (cls) node.className = cls; if (text !== undefined) node.textContent = text; return node; };

  // ---------- A deck: the bars come near the edges only ----------
  // The deck's own script shows them at each movement of the pointer, over the head and the foot of the slide. Here a
  // mouse in the middle keeps them away. A touch, and the keyboard, work as before.
  if (document.getElementById('deck')) {
    const EDGE = 80;
    addEventListener('pointermove', event => {
      if (event.pointerType !== 'mouse' || !(event.movementX || event.movementY)) return;
      root.dataset.pointer = event.clientY < EDGE || event.clientY > innerHeight - EDGE ? 'edge' : 'middle';
    }, {capture: true, passive: true});
    const anyPointer = () => { delete root.dataset.pointer; };
    addEventListener('pointerdown', event => { if (event.pointerType !== 'mouse') anyPointer(); }, {capture: true, passive: true});
    addEventListener('keydown', event => { if (event.key === 'Tab') anyPointer(); }, true);
    return;
  }

  const overview = document.getElementById('overview'), title = overview?.querySelector('h1'), record = document.getElementById('learning-data');
  if (!overview || !title || !record) return;
  const {source, document: paper} = JSON.parse(record.textContent);

  // ---------- What this file is ----------
  // Only what the piece holds is said: no author and no year is guessed.
  const made = el('p', 'made-by');
  const kind = paper?.kind;
  const from = source.video_id ? t('from a video', 'từ một video') : kind ? t(`from a ${kind} document`, `từ một tài liệu ${kind}`) : t('from a source text', 'từ một văn bản nguồn');
  made.append(document.createTextNode(t(`AI summary made with Distill ${from}. It is not the original.`, `Bản tóm tắt do AI tạo bằng Distill ${from}. Đây không phải bản gốc.`)));
  if (source.video_id) {
    const link = el('a', '', t('Watch the original video', 'Xem video gốc'));
    link.href = `https://www.youtube.com/watch?v=${encodeURIComponent(source.video_id)}`;
    link.target = '_blank';
    link.rel = 'noopener noreferrer';
    made.append(' ', link);
  }
  title.before(made);

  // ---------- The caveats of the overview have a heading ----------
  // A release copy leaves out the heading that asks to check the source; a box without one reads as a stray remark.
  const caveats = document.querySelector('#global-limitations > .caveat');
  if (caveats && !caveats.querySelector('strong')) caveats.prepend(el('strong', '', t('A note on the overview', 'Lưu ý khi đọc')));

  // ---------- Print: a summary or the whole page ----------
  const print = document.getElementById('print-button');
  if (print) {
    const menu = el('div', 'print-choice');
    menu.hidden = true;
    menu.setAttribute('role', 'group');
    menu.setAttribute('aria-label', t('What to print', 'In phần nào'));
    const close = () => { menu.hidden = true; print.setAttribute('aria-expanded', 'false'); };
    const choice = (name, hint, short) => {
      const button = el('button');
      button.type = 'button';
      button.append(el('strong', '', name), el('span', '', hint));
      button.addEventListener('click', () => { close(); root.classList.toggle('print-short', short); window.print(); });
      menu.append(button);
    };
    choice(t('Summary', 'Bản tóm tắt'), t('The level you are reading, without the appendix of evidence', 'Theo mức đang đọc, không kèm phụ lục bằng chứng'), true);
    choice(t('Full', 'Bản đầy đủ'), t('With every explanation and quote; many pages', 'Kèm mọi giải thích và trích dẫn, rất nhiều trang'), false);
    print.after(menu);
    print.setAttribute('aria-expanded', 'false');
    // Before the page's own listener on the button, which would print at once.
    document.addEventListener('click', event => {
      if (print.contains(event.target)) { event.stopPropagation(); menu.hidden = !menu.hidden; print.setAttribute('aria-expanded', String(!menu.hidden)); }
      else if (!menu.contains(event.target)) close();
    }, true);
    document.addEventListener('keydown', event => { if (event.key === 'Escape' && !menu.hidden) { close(); print.focus(); } });
    // A print from the menu of the browser is the whole page, as before.
    addEventListener('afterprint', () => root.classList.remove('print-short'));
  }

  // ---------- Back of the browser after a jump ----------
  // A link that lands on a passage of the source gets its own entry in the history, so Back (the button, the key or the
  // gesture of a phone) returns to the place and does not leave the file.
  const passage = () => document.activeElement?.closest?.('[data-snippet-id]') || null;
  let before = null;
  document.addEventListener('click', event => {
    const link = event.target.closest?.('a, button');
    before = link && !link.closest('[data-snippet-id], .route-back') ? {top: scrollY, url: location.href, passage: passage()} : null;
  }, true);
  addEventListener('click', () => {
    const place = before, now = passage();
    before = null;
    if (!place || !now || now === place.passage) return;
    try {
      const there = location.href;
      // Said before the new entry, which takes it over: a jump that is instant has moved the page already, and the browser
      // would bring Back to the far place, not to the one that was left.
      history.scrollRestoration = 'manual';
      history.replaceState({distillTop: place.top}, '', place.url);
      history.pushState({distillJump: true}, '', there);
    } catch {}
  });
  addEventListener('popstate', event => {
    const top = event.state?.distillTop;
    if (top === undefined) return;
    // The page's own way back, when it shows, knows the very sentence; else the height of the page is enough.
    const back = document.querySelector('.route-back:not([hidden])');
    if (back) back.click();
    else scrollTo({top, behavior: 'instant'});
  });
})();
