// Shared by the specs that check that text on a slide never lies on top of other text (change slide-overflow, and
// task I1 of change ai-illustrations for the picture slide). Run it in the page: `await page.evaluate(measure)`.

// Measures every text line of each slide as the line box it is set in (not the glyph box, which tall display faces
// make overlap by design), clipped by every box that hides its overflow.
function measure() {
  const problems = [];
  const frames = [...document.querySelectorAll('.slide-frame')];
  frames.forEach((frame, index) => {
    const slide = frame.querySelector('.slide');
    const box = slide.getBoundingClientRect();
    const scale = box.width / slide.offsetWidth || 1;
    const local = r => ({left: (r.left - box.left) / scale, right: (r.right - box.left) / scale, top: (r.top - box.top) / scale, bottom: (r.bottom - box.top) / scale});
    const content = slide.querySelector('.slide-content');
    const area = content && getComputedStyle(content).display !== 'contents' ? local(content.getBoundingClientRect()) : null;
    const lines = [];
    const walker = document.createTreeWalker(slide, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (!node.data.trim()) continue;
      const element = node.parentElement;
      // The cut mark sits over the cut content by design (spec point 4).
      if (element.closest('.sr-only, .cut-mark')) continue;
      const style = getComputedStyle(element);
      if (style.visibility === 'hidden') continue;
      let block = element;
      while (block !== slide && /^inline|^contents$/.test(getComputedStyle(block).display)) block = block.parentElement;
      const size = parseFloat(style.fontSize);
      const leading = style.lineHeight === 'normal' ? size * 1.2 : /px$/.test(style.lineHeight) ? parseFloat(style.lineHeight) : parseFloat(style.lineHeight) * size;
      // Boxes between the text and the slide that hide what overflows them, the slide included.
      const clips = [];
      let positioned = false;
      for (let up = element; up && up !== slide.parentElement; up = up.parentElement) {
        const s = getComputedStyle(up);
        if (s.overflowX !== 'visible' || s.overflowY !== 'visible') clips.push(local(up.getBoundingClientRect()));
        if (content && up !== content && content.contains(up) && /absolute|fixed/.test(s.position)) positioned = true;
      }
      const range = document.createRange();
      range.selectNodeContents(node);
      for (const rect of range.getClientRects()) {
        if (rect.width < 1) continue;
        const r = local(rect);
        const middle = (r.top + r.bottom) / 2;
        let line = {left: r.left, right: r.right, top: middle - leading / 2, bottom: middle + leading / 2};
        let cut = false;
        for (const clip of clips) {
          const next = {left: Math.max(line.left, clip.left), right: Math.min(line.right, clip.right), top: Math.max(line.top, clip.top), bottom: Math.min(line.bottom, clip.bottom)};
          if (next.bottom < line.bottom - 2 || next.top > line.top + 2) cut = true;
          line = next;
        }
        const region = element.closest('.slide-head') ? 'header' : element.closest('.slide-foot') ? 'footer'
          : element.closest('h1, h2') && !element.closest('.slide-content') ? 'title' : 'content';
        lines.push({...line, cut, block, region, positioned, text: node.data.trim().slice(0, 40)});
      }
    }
    const found = new Set();
    const report = (kind, line) => {
      const key = `${kind}|${line.text}`;
      if (!found.has(key)) found.add(key), problems.push({slide: index + 1, slideKind: (slide.className.match(/kind-(\S+)/) || [])[1], layout: slide.className.replace(/^slide /, ''), problem: kind, text: line.text});
    };
    for (const line of lines) {
      if (line.cut) report('cut at the slide edge', line);
      if (area && line.region === 'content' && !line.positioned && line.right > line.left && line.top < area.top - 2) report('starts above its content area', line);
    }
    for (let i = 0; i < lines.length; i++) for (let j = i + 1; j < lines.length; j++) {
      const a = lines[i], b = lines[j];
      if (a.block === b.block) continue;
      const width = Math.min(a.right, b.right) - Math.max(a.left, b.left), height = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
      if (width <= 2 || height <= 2) continue;
      const other = a.region === 'content' ? b : a, line = other === a ? b : a;
      report(other.region === 'content' ? 'overlaps text' : `overlaps ${other.region}`, line);
    }
  });
  return problems;
}

module.exports = {measure};
