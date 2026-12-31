/* The route of a piece made from a recording, a video or a transcript (change one-layout), so that every reading page has one
   layout: the chapters at the left, the text in the middle with the chapter notes first and the drawings after, the words of the
   original at the right. The engine adds this when the app shows a page and when it is exported (renderer::with_reading_focus),
   so a piece made before has it too and the saved page stays as it is. The route itself is the one of a document
   (reader-route.js), set into the marked line below: it is changed in one place for both. */
(() => {
  'use strict';
  const node = document.getElementById('learning-data'), main = document.getElementById('reader');
  const notes = document.getElementById('chapter-notes'), list = notes?.querySelector('.chapter-list');
  if (!node || !main || !list || main.classList.contains('has-route')) return;
  const data = JSON.parse(node.textContent), {source, knowledge} = data, chapters = knowledge.chapters || [];
  if (data.document || !chapters.length) return;
  main.classList.add('of-chapters');
  const vi = knowledge.language === 'vi', t = (en, vn) => vi ? vn : en;
  const el = (tag, cls, text) => { const made = document.createElement(tag); if (cls) made.className = cls; if (text !== undefined) made.textContent = text; return made; };
  const button = (label, act, cls = '') => { const made = el('button', cls, label); made.type = 'button'; made.addEventListener('click', act); return made; };
  const snippets = new Map(source.snippets.map((snippet, index) => [snippet.id, {...snippet, index}]));
  const sections = new Map((knowledge.sections || []).map(section => [section.id, section]));
  const clock = value => { const all = Math.floor(value), h = Math.floor(all / 3600), m = Math.floor(all % 3600 / 60), s = String(all % 60).padStart(2, '0'); return h ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`; };
  const timed = value => value !== null && value !== undefined;
  // As the page itself writes a time: a piece joined from several files names the file first.
  const time = value => { if (!timed(value)) return t('Untimed', 'Không có mốc'); const part = source.joined && [...source.joined].reverse().find(item => item.start <= value); return part ? `${part.title}, ${clock(value - part.start)}` : clock(value); };
  const timeLink = value => {
    if (!source.video_id || !timed(value)) return el('span', 'source-link', time(value));
    const link = el('a', 'source-link', time(value));
    link.href = `https://www.youtube.com/watch?v=${encodeURIComponent(source.video_id)}&t=${Math.floor(value)}s`; link.target = '_blank'; link.rel = 'noopener noreferrer';
    return link;
  };
  const passagesOf = chapter => chapter.section_ids.flatMap(id => sections.get(id)?.snippet_ids || []).map(id => snippets.get(id)).filter(Boolean).sort((one, other) => one.index - other.index);

  // ---------- What the route asks of its page ----------
  const doc = {
    stops: chapters.map(chapter => {
      const start = passagesOf(chapter).find(passage => timed(passage.start))?.start;
      return {chapter: chapter.id, number: null, name: chapter.title, title: chapter.title, words: chapter.title, page: null,
        time: timed(start) && !source.joined ? clock(start) : ''};
    }),
    groups: [], figures: [], divided: false
  };
  const docNotes = {route: t('Contents', 'Mục lục'), search: t('Search the transcript', 'Tìm trong bản chép lời')};
  const labelWords = item => item.name;
  const labelNode = item => el('span', 'route-name', item.name);
  const stopId = index => `chapter-${index + 1}`, stopNode = index => document.getElementById(stopId(index));
  const bring = (target, block = 'start') => target.scrollIntoView({block, behavior: Math.abs(target.getBoundingClientRect().top) > innerHeight * 2 ? 'instant' : 'auto'});
  const openAround = target => { for (let box = target.closest('details'); box; box = box.parentElement.closest('details')) box.open = true; };
  const textNodes = [], keptParts = () => {}, renderSource = () => {}, units = new Map(), selectUnit = () => {};
  const announce = message => { const status = document.getElementById('reader-status'); if (status) status.textContent = message; };

  //@route

  // ---------- The words of each chapter ----------
  // The same paragraphs as the full transcript: about half a minute to a sentence's end, and a new one for another speaker.
  function paragraphs(passages) {
    const found = []; let now = null;
    passages.forEach(passage => {
      const span = now && passage.start !== null && now.start !== null ? passage.start - now.start : null;
      const done = now && /[.?!…。]["')\]]?\s*$/.test(now.items[now.items.length - 1].text.trim());
      if (!now || (passage.speaker || '') !== now.speaker || (span !== null ? span >= 45 || (span >= 30 && done) : now.items.length >= 8)) {
        now = {start: passage.start, speaker: passage.speaker || '', items: []};
        found.push(now);
      }
      now.items.push(passage);
    });
    return found;
  }
  const hidden = document.getElementById('source-browser')?.hidden;
  const words = chapters.map((chapter, index) => {
    const texts = el('div', 'stop-texts'), passages = hidden ? [] : passagesOf(chapter);
    if (!passages.length) return texts;
    const box = el('details', 'source-text'), line = el('summary'), lead = el('span', 'source-text-lead', t('Read the transcript of this chapter', 'Đọc lời gốc của chương này'));
    lead.append(el('span', 'sr-only', ` ${doc.stops[index].name}`));
    line.append(lead);
    box.append(line, ...paragraphs(passages).map(group => {
      const row = el('div', 'source-row'), text = el('p');
      if (group.speaker) text.append(el('span', 'source-speaker', group.speaker + ': '));
      group.items.forEach((passage, at) => { const part = el('span', '', (at ? ' ' : '') + passage.text); part.dataset.snippetId = passage.id; text.append(part); });
      row.append(timeLink(group.start), text);
      return row;
    }));
    texts.append(box);
    return texts;
  });
  // Each chapter reads like a stop of a document: its name, then its time, then its ideas, then the original's words.
  function dress() {
    [...list.children].forEach((article, index) => {
      const head = article.querySelector('.chapter-head'), title = head.querySelector('h3'), place = head.querySelector('.source-link');
      title.tabIndex = -1; place.classList.add('stop-place'); head.prepend(title);
      if (words[index].childNodes.length) article.append(words[index]);
    });
  }
  dress();
  // Another level of detail draws the chapters again: the words and the button beside each name move to the new ones.
  new MutationObserver(records => {
    const buttons = new Map();
    records.forEach(record => record.removedNodes.forEach(old => { const found = old.querySelector?.('.side-source'); if (found) buttons.set(old.id, found); }));
    dress();
    buttons.forEach((found, id) => document.querySelector(`#${id} .chapter-head`)?.append(found));
  }).observe(list, {childList: true});
  document.querySelector('#view-nav a[href="#chapter-notes"]')?.remove();

  // ---------- A time in the notes ----------
  // It opens the words of its chapter: beside the text in a wide window, under the chapter in a narrow one. A time anywhere
  // else leads to the full transcript, as before.
  addEventListener('click', event => {
    const link = event.target.closest?.('#chapter-notes .inline-citation');
    if (!link || document.documentElement.classList.contains('editing')) return;
    const found = notes.querySelector(`.stop-texts [data-snippet-id="${CSS.escape(link.getAttribute('href').replace('#source-', ''))}"]`);
    if (!found) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    const texts = found.closest('.stop-texts');
    document.querySelectorAll('.app-found').forEach(part => part.classList.remove('app-found'));
    found.classList.add('app-found');
    found.tabIndex = -1;
    openAround(found);
    if (texts.classList.contains('in-side')) texts.scrollTop += found.getBoundingClientRect().top - texts.getBoundingClientRect().top - texts.clientHeight / 3;
    else if (!main.classList.contains('focus-side')) found.scrollIntoView({block: 'center', behavior: 'instant'});
    found.focus({preventScroll: true});
  }, true);

  // ---------- An idea of a chapter, in the panel below ----------
  // The panel stands with the drawings, under the chapters: it comes into view, and its link leads back.
  let origin = null;
  const chapterOf = target => doc.stops.findIndex((_, index) => stopNode(index)?.contains(target));
  document.addEventListener('click', event => {
    const opened = event.target.closest?.('#chapter-notes .note-idea-title, #chapter-notes .note-leaf-title .note-link');
    const panel = document.getElementById('detail-panel');
    if (opened) {
      origin = opened;
      const index = chapterOf(opened), back = panel.querySelector('.back-link');
      panel.classList.add('active');
      if (back) back.textContent = t('← Back to ', '← Về ') + doc.stops[index].name;
      route.hold(index);
      bring(panel);
    } else if (origin && event.target.matches?.('.back-link')) {
      const from = origin;
      origin = null;
      if (from.isConnected) { route.hold(chapterOf(from)); bring(from, 'center'); from.focus({preventScroll: true}); }
    } else if (!event.target.closest?.('#detail-panel')) origin = null;
  });
})();
