/* The reading place of the interactive page, in the app only. The frame is sandboxed, so the app cannot see where the
   person is; this script says it, and goes back there when the page is drawn again. The place is the part in view (a
   view by its id, a chapter by its id, a figure by its title), how far into it, and the idea that is open. */
(() => {
  'use strict';
  const data = JSON.parse(document.getElementById('learning-data').textContent);
  const order = data.presentation.reading_order.length ? data.presentation.reading_order : data.presentation.visuals.map(view => view.id);
  const chapters = data.knowledge.chapters || [];
  const parts = () => [...document.querySelectorAll('#overview, .visual-section, .chapter-note, #source-browser')].filter(part => part.offsetParent);
  function nameOf(part) {
    const [, kind, number] = part.id.match(/^(view|chapter)-(\d+)$/) || [];
    if (kind === 'view') return `view:${order[Number(number)]}`;
    if (kind === 'chapter') return `chapter:${chapters[Number(number) - 1]?.id}`;
    return part.dataset.title ? `figure:${part.dataset.title}` : part.id;
  }
  const openIdea = () => document.querySelector('[data-unit-id][aria-pressed="true"]')?.dataset.unitId || '';
  function place() {
    // The last part whose top is above the first third of the window is the one being read.
    const line = innerHeight / 3, above = parts().filter(part => part.getBoundingClientRect().top <= line);
    const part = above[above.length - 1] || document.getElementById('overview');
    return {part: nameOf(part), offset: Math.round(part.getBoundingClientRect().top), idea: openIdea(), top: Math.round(scrollY)};
  }
  const say = type => window.parent.postMessage({type, place: place()}, '*');
  let waiting = 0;
  const later = () => { clearTimeout(waiting); waiting = setTimeout(() => say('distill-page-place'), 120); };
  addEventListener('scroll', later, {passive: true});
  addEventListener('click', later);
  function go(target) {
    const root = document.documentElement, idea = target.idea && [...document.querySelectorAll('[data-unit-id]')].find(node => node.dataset.unitId === target.idea);
    root.style.scrollBehavior = 'auto';
    if (idea) idea.click();
    const part = parts().find(item => nameOf(item) === target.part);
    const settle = () => scrollTo(0, part ? scrollY + part.getBoundingClientRect().top - (Number(target.offset) || 0) : Number(target.top) || 0);
    settle();
    // Opening an idea may start a smooth scroll of its own; the place wins.
    requestAnimationFrame(() => { settle(); root.style.scrollBehavior = ''; });
  }
  addEventListener('message', event => {
    if (event.source === window.parent && event.data?.type === 'distill-page-go' && event.data.place) go(event.data.place);
  });
  say('distill-page-ready');
})();
