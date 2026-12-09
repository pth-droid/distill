// Y4b: the reading page marks each timeline section whose time overlaps a part of the video that
// viewers replayed most. The renderer adds this script, after reader.js, only to a page with such a
// section; it finds the sections in the order reader.js draws them.
(() => {
  'use strict';
  const data = JSON.parse(document.getElementById('learning-data').textContent);
  const marked = new Set((data.reader && data.reader.replayed_sections) || []);
  const {presentation, knowledge} = data, vi = knowledge.language === 'vi';
  const t = (en, vn) => vi ? vn : en;
  const label = t('Often replayed', 'Được xem lại nhiều');
  const meaning = t('Viewers replayed this part of the video more than the rest. This shows viewer behaviour, not importance.',
    'Người xem đã xem lại đoạn này của video nhiều hơn các đoạn khác. Đây là hành vi của người xem, không phải mức độ quan trọng.');
  const order = presentation.reading_order.length ? presentation.reading_order : presentation.visuals.map(v => v.id);
  order.forEach((id, index) => {
    const view = presentation.visuals.find(v => v.id === id);
    if (!view || view.type !== 'timeline') return;
    const ids = view.section_ids.length ? view.section_ids : knowledge.sections.map(s => s.id);
    const items = document.querySelectorAll(`#view-${index} .timeline > li`);
    ids.forEach((sectionId, position) => {
      const time = items[position] && items[position].querySelector(':scope > time');
      if (!marked.has(sectionId) || !time) return;
      const mark = document.createElement('span');
      mark.className = 'replayed';
      mark.title = meaning;
      mark.textContent = label;
      const hidden = document.createElement('span');
      hidden.className = 'sr-only';
      hidden.textContent = ` (${meaning})`;
      mark.append(hidden);
      time.after(mark);
    });
  });
})();
