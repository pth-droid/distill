/* "Open the original" (change paper-profile, T5). The engine puts this file only into the page that it gives to the app's
   reader, and only for a piece made from a PDF: a saved, shared or exported page has no trace of it. Every element that
   names a place carries the ids of its passages in data-place-ids; each one gets a button, also when it is drawn later.
   The frame is sandboxed and asks nobody: it only says which passages are meant, and the app window shows the page of the
   original. No button is drawn until the app window says that it can do that (a browser cannot). */
(() => {
  'use strict';
  const data = JSON.parse(document.getElementById('learning-data').textContent), vi = data.knowledge.language === 'vi';
  const words = vi ? 'Xem trang gốc' : 'Open the original';
  const LIMIT = 400;
  const owners = new Map();
  let on = false, opened = null;
  const idsOf = place => [...new Set((place.dataset.placeIds || '').split(/\s+/).filter(Boolean))].slice(0, LIMIT);
  const say = message => window.parent.postMessage(message, '*');
  function shown(button, open) { button?.setAttribute('aria-expanded', String(open)); }
  function draw(place) {
    const button = document.createElement('button'), name = place.textContent.trim();
    button.type = 'button'; button.className = 'open-original'; button.textContent = words;
    if (name) button.setAttribute('aria-label', `${words}: ${name}`);
    shown(button, false);
    button.addEventListener('click', event => {
      event.stopPropagation();
      const ids = idsOf(place);
      if (!ids.length) return;
      shown(opened, false); opened = button; shown(button, true);
      say({type: 'distill-original', ids});
    });
    owners.set(button, place);
    // A place that is itself a button or a link cannot hold another one.
    if (place.closest('button, a, summary')) place.closest('button, a, summary').after(button); else place.append(button);
  }
  function look() {
    if (!on) return;
    const have = new Set();
    owners.forEach((place, button) => {
      if (button.isConnected && place.isConnected && idsOf(place).length) have.add(place);
      else { button.remove(); owners.delete(button); }
    });
    document.querySelectorAll('[data-place-ids]').forEach(place => { if (!have.has(place) && idsOf(place).length) draw(place); });
  }
  let waiting = false;
  const later = () => { if (on && !waiting) { waiting = true; queueMicrotask(() => { waiting = false; look(); }); } };
  new MutationObserver(later).observe(document.body, {childList: true, subtree: true, attributes: true, attributeFilter: ['data-place-ids']});
  addEventListener('message', event => {
    if (event.source !== window.parent) return;
    if (event.data?.type === 'distill-original-on') { on = true; look(); }
    // The panel is closed: the button that opened it has the focus again.
    if (event.data?.type === 'distill-original-closed') {
      const button = opened; opened = null; shown(button, false);
      if (event.data.focus && button?.isConnected) button.focus({preventScroll: true});
    }
  });
  addEventListener('keydown', event => { if (event.key === 'Escape' && opened && !event.defaultPrevented) say({type: 'distill-original-close'}); });
  say({type: 'distill-original-ready'});
})();
