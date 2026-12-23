// The stage of the summary video: it builds the scenes of a show from the templates and draws any frame of it.
// The picture depends on the frame number alone: no clock, no CSS animation, no CSS transition. The page holds one
// <template data-kind="KIND"> for each template file. The contract is in docs/changes/summary-video-plan.md,
// section 3.4; how to write a template is in .claude/skills/video-design/SKILL.md.
(function () {
  'use strict';

  // ---------- time ----------
  const clamp = (value) => Math.min(1, Math.max(0, value));

  // The curve of CSS cubic-bezier(x1, y1, x2, y2) as a plain function.
  function bezier(x1, y1, x2, y2) {
    const at = (a, b, t) => ((1 - 3 * b + 3 * a) * t + (3 * b - 6 * a)) * t * t + 3 * a * t;
    return (x) => {
      if (x <= 0) return 0;
      if (x >= 1) return 1;
      let low = 0, high = 1;
      for (let i = 0; i < 24; i++) {
        const middle = (low + high) / 2;
        if (at(x1, x2, middle) < x) low = middle; else high = middle;
      }
      return at(y1, y2, (low + high) / 2);
    };
  }
  // The curve for what enters, from the slide-design skill (motion.css).
  const arrive = bezier(0.23, 1, 0.32, 1);

  // How the parts of a scene come in, one after the other. Times in seconds, distance in stage pixels.
  const MOTIONS = {
    rise: { start: 0.2, gap: 0.12, length: 0.55, x: 0, y: 64 },
    stagger: { start: 0.2, gap: 0.14, length: 0.45, x: 0, y: 40 },
    fade: { start: 0.25, gap: 0.16, length: 0.6, x: 0, y: 0 },
  };
  const ENTRANCE_SHARE = 0.3; // All parts stand still after this share of the scene, whatever their number.
  const ENTRANCE_LONGEST = 1.2;
  const OPEN_SECONDS = 1; // The figure of a scene opens in this time (--open).
  const COVER_SECONDS = 0.6; // A scene opens over the one before it, through the figure of the look.
  const WAVE_LEAD = 1.14; // A rim in the second colour runs this much ahead of it.

  // The grounds take turns, dark and light, so two scenes side by side never have the same one. A template may ask for
  // the strong ground, which no other scene has: <style data-ground="pop">.
  const GROUNDS = ['deep', 'tone', 'deep', 'sand'];

  // How far part `index` of `count` has come in, from 0 to 1, `seconds` after the start of its scene.
  function entrance(motion, index, count, seconds, sceneSeconds) {
    const end = Math.min(ENTRANCE_LONGEST, sceneSeconds * ENTRANCE_SHARE);
    const squeeze = Math.min(1, end / (motion.start + motion.length));
    const start = motion.start * squeeze, length = motion.length * squeeze;
    const gap = count > 1 ? Math.min(motion.gap, (end - start - length) / (count - 1)) : 0;
    return arrive(clamp((seconds - start - gap * index) / length));
  }

  // ---------- colour ----------
  const READABLE = 4.8; // A little above the 4.5 of WCAG 2, for the soft edges of letters in a video.
  const VISIBLE = 1.9; // The least contrast between a figure and its ground.

  // The strong ground (--pop) and the text on it, by measured contrast: a deck can bring colours of its own. When no
  // text colour of the look is readable on it, the ground itself moves away from the better one, a step at a time.
  function paint(root) {
    const probe = document.createElement('i');
    root.append(probe);
    const light = (colour) => {
      probe.style.color = colour;
      const read = getComputedStyle(probe).color, full = read.startsWith('color') ? 1 : 255;
      const [r, g, b] = read.match(/[\d.]+/g).slice(0, 3).map((part) => part / full).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const contrast = (a, b) => { const [low, high] = [light(a), light(b)].sort((x, y) => x - y); return (high + 0.05) / (low + 0.05); };
    const texts = ['var(--on-feature)', 'var(--surface)', 'var(--feature)', 'var(--ink)'];
    const readable = (ground) => texts.map((text) => [text, contrast(text, ground)]).find(([, found]) => found >= READABLE)?.[0];
    let pop = 'var(--strong)', on = readable(pop);
    if (!on) {
      const best = texts.reduce((a, b) => (contrast(b, pop) > contrast(a, pop) ? b : a));
      const away = light(best) > light(pop) ? 'var(--ink)' : 'var(--surface)';
      for (let share = 96; share >= 0 && !on; share -= 4) {
        pop = `color-mix(in srgb, var(--strong) ${share}%, ${away})`;
        on = contrast(best, pop) >= READABLE ? best : null;
      }
    }
    root.style.setProperty('--pop', pop);
    root.style.setProperty('--on-pop', on || 'var(--surface)');
    // On a light ground a pale strong colour is no figure; the accent of the look takes its place.
    const pale = Math.min(contrast(pop, 'var(--tone)'), contrast(pop, 'var(--sand)')) < VISIBLE;
    root.style.setProperty('--pop-on-light', pale ? 'var(--accent)' : pop);
    root.style.setProperty('--on-pop-on-light', pale ? 'var(--on-accent)' : on || 'var(--surface)');
    // The material goes the way that takes nothing from the text.
    root.style.setProperty('--grain-on-pop', on && light(on) > light(pop) ? 'var(--ink)' : 'var(--surface)');
    probe.remove();
  }

  // ---------- text ----------
  const pen = document.createElement('canvas').getContext('2d');

  // The box of the letters of each line, marks included, in stage pixels from the corner of the stage.
  function ink(element, stage) {
    const style = getComputedStyle(element);
    pen.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    const letters = pen.measureText(element.textContent);
    const above = letters.fontBoundingBoxAscent - letters.actualBoundingBoxAscent;
    const below = letters.fontBoundingBoxDescent - letters.actualBoundingBoxDescent;
    const range = document.createRange();
    range.selectNodeContents(element);
    return [...range.getClientRects()].filter((line) => line.width > 0).map((line) => {
      const box = inStage(line, stage);
      return { left: box.left, right: box.right, top: box.top + above, bottom: box.bottom - below };
    });
  }

  function inStage(rect, stage) {
    const origin = stage.root.getBoundingClientRect();
    const scale = origin.width / stage.show.width;
    return {
      left: (rect.left - origin.left) / scale, right: (rect.right - origin.left) / scale,
      top: (rect.top - origin.top) / scale, bottom: (rect.bottom - origin.top) / scale,
    };
  }

  const inside = (a, b) => a.left >= b.left - 1 && a.right <= b.right + 1 && a.top >= b.top - 1 && a.bottom <= b.bottom + 1;
  const meet = (a, b) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1;

  function safeArea(show) {
    return { left: show.safe.left, top: show.safe.top, right: show.width - show.safe.right, bottom: show.height - show.safe.bottom };
  }

  // The first text of the group that leaves its box or the safe area, or lies on another text.
  function misfit(texts, stage) {
    const safe = safeArea(stage.show);
    const seen = [];
    for (const text of texts) {
      const box = inStage(text.box.getBoundingClientRect(), stage);
      for (const line of ink(text.element, stage)) {
        if (!inside(line, box)) return { slot: text.slot, reason: 'outside_box' };
        if (!inside(line, safe)) return { slot: text.slot, reason: 'outside_safe_area' };
        if (seen.some((other) => other.element !== text.element && meet(other.line, line))) return { slot: text.slot, reason: 'on_another_text' };
        seen.push({ element: text.element, line });
      }
    }
    return null;
  }

  // A title that breaks into a much shorter line between two others, such as one small word alone.
  function ragged(texts) {
    return texts.some(({ element }) => {
      if (!element.hasAttribute('data-lines')) return false;
      const range = document.createRange();
      range.selectNodeContents(element);
      const widths = [...range.getClientRects()].map((line) => line.width).filter(Boolean);
      return widths.slice(0, -1).some((width) => width < Math.max(...widths) * 0.55);
    });
  }

  // All texts of one box shrink together, from the largest size of the map to the smallest, until they fit. A title
  // with a ragged line may shrink by a quarter more, when that gives better lines.
  function fit(texts, sizes, stage) {
    const ranges = texts.map((text) => sizes[text.slot] || null);
    const steps = Math.max(0, ...ranges.map((range) => (range ? range[0] - range[1] : 0)));
    let fault = null;
    for (const breaks of texts.some((text) => text.element.hasAttribute('data-break')) ? [false, true] : [false]) {
      const wear = (step) => texts.forEach((text, i) => {
        if (breaks && text.element.hasAttribute('data-break')) text.element.style.overflowWrap = 'anywhere';
        if (ranges[i]) text.element.style.fontSize = `${Math.round(ranges[i][0] - ((ranges[i][0] - ranges[i][1]) * step) / (steps || 1))}px`;
      });
      for (let step = 0; step <= steps; step++) {
        wear(step);
        fault = misfit(texts, stage);
        if (fault) continue;
        const size = () => parseFloat(texts[0].element.style.fontSize), first = size();
        for (let less = step; ragged(texts) && less < steps; less++) {
          wear(less + 1);
          if (size() < first * 0.75 || misfit(texts, stage)) { wear(step); break; }
        }
        return null;
      }
    }
    return fault;
  }

  // A giant number or mark: its letters, without the empty room that a typeface has around them, fill the box of the
  // element. --at-x and --at-y (0 to 1) say where it stands when the box has another shape.
  function fillWithGlyph(element) {
    const style = getComputedStyle(element), letter = element.firstElementChild;
    const width = element.clientWidth, height = element.clientHeight, em = 1000;
    pen.font = `${style.fontWeight} ${em}px ${style.fontFamily}`;
    const ink = pen.measureText(letter.textContent);
    const wide = ink.actualBoundingBoxLeft + ink.actualBoundingBoxRight, high = ink.actualBoundingBoxAscent + ink.actualBoundingBoxDescent;
    const scale = Math.min(width / wide, height / high);
    const baseline = (em - ink.fontBoundingBoxAscent - ink.fontBoundingBoxDescent) / 2 + ink.fontBoundingBoxAscent; // at line-height 1
    const at = (name) => Number(style.getPropertyValue(name) || 0.5);
    letter.style.fontSize = `${em * scale}px`;
    letter.style.left = `${(width - wide * scale) * at('--at-x') + ink.actualBoundingBoxLeft * scale}px`;
    letter.style.top = `${(height - high * scale) * at('--at-y') - (baseline - ink.actualBoundingBoxAscent) * scale}px`;
  }

  // The page frame: the title of the piece, the place of the scene in the film, and a line. A title that is too long for
  // the line is left out, never cut: the end card has it in full.
  function pageFrame(scene, index, { show }) {
    const head = document.createElement('div');
    head.className = 'video-head';
    const add = (name, text) => {
      const part = document.createElement('span');
      part.dataset.frame = name;
      part.textContent = text;
      head.append(part);
    };
    const title = show.scenes.find((other) => other.kind === 'source')?.texts.title;
    if (title && scene.kind !== 'source') add('title', title);
    const two = (number) => String(number).padStart(2, '0');
    add('place', `${two(index + 1)} / ${two(show.scenes.length)}`);
    return head;
  }

  // ---------- scenes ----------
  const sheets = new Map();

  // The style of a template holds only inside the scenes of its kind.
  function wear(kind, css) {
    if (sheets.get(kind)?.css === css) return;
    let sheet = sheets.get(kind)?.sheet;
    if (!sheet) {
      sheet = new CSSStyleSheet();
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    }
    sheets.set(kind, { sheet, css });
    sheet.replaceSync(`@scope (.video-scene[data-kind="${kind}"]) {\n${css}\n}`);
  }

  function buildScene(scene, turn, index, stage) {
    const report = (slot, reason) => stage.faults.push({ scene: scene.id, slot, reason });
    const element = document.createElement('section');
    element.className = 'video-scene';
    element.dataset.kind = scene.kind;
    element.dataset.format = stage.show.format;
    element.dataset.ground = GROUNDS[index % GROUNDS.length];
    element.append(pageFrame(scene, index, stage));
    element.style.setProperty('--p', 0);
    element.style.setProperty('--open', 1);
    stage.root.append(element);
    const built = { scene, element, units: [], motion: MOTIONS.fade, texts: [] };

    const template = document.querySelector(`template[data-kind="${CSS.escape(scene.kind)}"]`);
    const kind = stage.show.kinds[scene.kind];
    if (!template || !kind) {
      report(null, 'no_template');
      return built;
    }
    const content = document.importNode(template.content, true);
    wear(scene.kind, [...content.querySelectorAll('style')].map((style) => style.textContent).join('\n'));
    // A template with several compositions says how many: <style data-turns="4">.
    const settings = content.querySelector('style')?.dataset || {};
    element.dataset.turn = turn % Number(settings.turns || 1);
    if (settings.ground) element.dataset.ground = settings.ground;
    for (const style of content.querySelectorAll('style')) style.remove();
    element.prepend(content);

    if (MOTIONS[kind.motion]) built.motion = MOTIONS[kind.motion];
    else report(null, 'no_motion');

    // An element with data-repeat="SLOT" stands once for each text of the list.
    for (const first of element.querySelectorAll('[data-repeat]')) {
      const list = [scene.texts[first.dataset.repeat] ?? []].flat();
      element.style.setProperty('--items', list.length);
      element.dataset.items = list.length;
      list.forEach((text, i) => {
        const copy = first.cloneNode(true);
        copy.style.setProperty('--i', i);
        copy.dataset.item = i + 1;
        const fills = first.dataset.fills?.split(' '); // One fill after the other, for cards.
        if (fills) copy.dataset.fill = fills[i % fills.length];
        for (const slot of copy.querySelectorAll(`[data-slot="${first.dataset.repeat}"]`)) slot.textContent = text;
        first.before(copy);
      });
      first.remove();
    }
    for (const slot of element.querySelectorAll('[data-slot]')) {
      const text = scene.texts[slot.dataset.slot];
      if (typeof text === 'string') slot.textContent = text;
    }

    // data-each="KIND" stands once for each scene of that kind in the film: full up to this scene, pale after it.
    for (const first of element.querySelectorAll('[data-each]')) {
      const places = stage.show.scenes.flatMap((other, place) => (other.kind === first.dataset.each ? [place] : []));
      if (!places.length) places.push(index); // A film without that kind has one, so the scene is not empty.
      element.style.setProperty('--of', places.length);
      element.dataset.of = places.length;
      places.forEach((place, i) => {
        const copy = first.cloneNode(true);
        copy.style.setProperty('--i', i);
        copy.dataset.state = place < index ? 'past' : place === index ? 'now' : 'next';
        if (copy.dataset.state !== 'now') for (const number of copy.querySelectorAll('[data-glyph]')) number.remove();
        first.before(copy);
      });
      first.remove();
    }
    // data-glyph holds one giant sign. Empty: the number of this scene among its kind, or of a list item.
    for (const sign of element.querySelectorAll('[data-glyph]')) {
      const letter = document.createElement('span');
      letter.textContent = sign.textContent || sign.closest('[data-item]')?.dataset.item || turn + 1;
      sign.replaceChildren(letter);
    }

    const chips = document.createElement('div');
    chips.className = 'video-chips';
    for (const name of ['label', 'source']) {
      if (!scene[name]) continue;
      const chip = document.createElement('span');
      chip.className = `video-chip is-${name}`;
      chip.dataset.chip = name;
      chip.textContent = scene[name];
      chips.append(chip);
    }
    if (chips.children.length) {
      chips.setAttribute('data-part', '');
      element.classList.add('has-chips');
      element.append(chips);
    }

    for (const name of Object.keys(scene.texts)) {
      if (!element.querySelector(`[data-slot="${CSS.escape(name)}"]`)) report(name, 'no_slot');
    }
    for (const slot of element.querySelectorAll('[data-slot], [data-chip]')) {
      const name = slot.dataset.slot || slot.dataset.chip;
      if (!slot.textContent.trim()) {
        // A part with data-optional goes away with its text, when the show says that the text is empty.
        const optional = scene.texts[name] === '' && slot.closest('[data-optional]');
        if (optional) optional.remove(); else report(name, 'no_text');
        continue;
      }
      built.texts.push({ slot: name, element: slot, box: slot.closest('[data-box], .video-safe, .video-chips') || element });
    }
    return built;
  }

  // The lines of a fitted text with data-lines, each behind a mask of its own. A text with a broken word stays whole.
  function splitLines(element) {
    const node = element.firstChild;
    if (!node || element.childNodes.length !== 1) return [];
    const range = document.createRange();
    const lines = [];
    let top = null;
    for (const word of node.data.matchAll(/\S+\s*/g)) {
      range.setStart(node, word.index);
      range.setEnd(node, word.index + word[0].trimEnd().length);
      const rects = [...range.getClientRects()];
      if (rects.some((rect) => Math.abs(rect.top - rects[0].top) > 1)) return [];
      if (top === null || Math.abs(rects[0].top - top) > 1) lines.push('');
      top = rects[0].top;
      lines[lines.length - 1] += word[0];
    }
    element.replaceChildren(...lines.map((text) => {
      const mask = document.createElement('span'), line = document.createElement('span');
      mask.className = 'video-line';
      line.textContent = text;
      mask.append(line);
      return mask;
    }));
    return [...element.children];
  }

  // What comes in one after the other: a part, or each line of a part.
  function unitsOf(built, whole) {
    return [...built.element.querySelectorAll('[data-part]')].flatMap((part) => {
      const masks = whole && part.hasAttribute('data-lines') ? splitLines(part) : [];
      return masks.length ? masks.map((mask) => ({ mask, element: mask.firstChild, height: mask.offsetHeight })) : [{ element: part }];
    });
  }

  async function loadFonts(stage) {
    const wanted = new Map();
    for (const { texts } of stage.scenes) {
      for (const { element } of texts) {
        const style = getComputedStyle(element);
        const font = `${style.fontStyle} ${style.fontWeight} 48px ${style.fontFamily}`;
        wanted.set(font, (wanted.get(font) || '') + element.textContent);
      }
    }
    for (const part of stage.root.querySelectorAll('[data-frame], [data-glyph]')) {
      const style = getComputedStyle(part);
      const font = `${style.fontWeight} 48px ${style.fontFamily}`;
      wanted.set(font, (wanted.get(font) || '') + part.textContent);
    }
    await Promise.all([...wanted].map(([font, text]) => document.fonts.load(font, text)));
    await document.fonts.ready;
  }

  async function create(show, root) {
    const stage = { show, root, scenes: [], faults: [] };
    root.replaceChildren();
    root.classList.add('video-stage');
    root.lang = show.language;
    root.dataset.look = show.look;
    root.dataset.format = show.format;
    root.style.width = `${show.width}px`;
    root.style.height = `${show.height}px`;
    for (const side of ['left', 'top', 'right', 'bottom']) root.style.setProperty(`--safe-${side}`, `${show.safe[side]}px`);
    for (const [name, value] of Object.entries(show.colours || {})) root.style.setProperty(name, value);
    paint(root);

    const turns = {};
    show.scenes.forEach((scene, index) => {
      turns[scene.kind] = (turns[scene.kind] ?? -1) + 1;
      stage.scenes.push(buildScene(scene, turns[scene.kind], index, stage));
    });
    stage.wave = document.createElement('div');
    stage.wave.className = 'video-wave';
    root.append(stage.wave);
    await loadFonts(stage);
    for (const { element } of stage.scenes) {
      const title = element.querySelector('[data-frame=title]');
      if (title && title.scrollWidth > title.clientWidth) title.remove();
      for (const sign of element.querySelectorAll('[data-glyph]')) fillWithGlyph(sign);
    }
    for (const built of stage.scenes) {
      const before = stage.faults.length;
      const sizes = (show.kinds[built.scene.kind] || {}).sizes || {};
      for (const box of new Set(built.texts.map((text) => text.box))) {
        const fault = fit(built.texts.filter((text) => text.box === box), sizes, stage);
        if (fault) stage.faults.push({ scene: built.scene.id, ...fault });
      }
      built.units = unitsOf(built, stage.faults.length === before);
    }
    stage.opening = openingOf(stage);
    const drawn = { seek: (frame) => seek(stage, frame), problems: () => stage.faults.map((fault) => ({ ...fault })) };
    drawn.seek(0);
    return drawn;
  }

  // How a new scene opens: a clip in the shape of the look that grows from the place where the figure stands.
  function openingOf({ show: { width, height }, root }) {
    const style = getComputedStyle(root);
    const read = (name) => style.getPropertyValue(name).trim();
    const [atX, atY] = read('--opening-at').split(/\s+/).map(Number); // the place on the stage, 0 to 1
    const [ownX, ownY] = read('--stands-on').split(/\s+/).map(Number); // the same place in the figure, 0 to 1
    const shape = read('--shape'); // Its percents are of the clip, but CSS takes them of the whole scene.
    const x = atX * width, y = atY * height, diamond = parseFloat(read('--turn')) === 45;
    const reach = 2.2 * Math.hypot(Math.max(x, width - x), Math.max(y, height - y));
    return (share) => {
      if (share >= 1) return 'none';
      const size = reach * share, left = x - ownX * size, top = y - ownY * size;
      if (diamond) {
        const half = size * 0.71;
        return `polygon(${x}px ${y - half}px, ${x + half}px ${y}px, ${x}px ${y + half}px, ${x - half}px ${y}px)`;
      }
      return `inset(${top}px ${width - left - size}px ${height - top - size}px ${left}px round ${shape.replace(/([\d.]+)%/g, (_, part) => `${(part / 100) * size}px`)})`;
    };
  }

  function pose(built, frame, fps) {
    const { scene, element, units, motion } = built;
    const seconds = frame / fps;
    element.style.setProperty('--p', scene.frames > 1 ? clamp(frame / (scene.frames - 1)) : 0);
    element.style.setProperty('--open', arrive(clamp(seconds / OPEN_SECONDS)));
    units.forEach(({ element: part, mask, height }, i) => {
      const come = entrance(motion, i, units.length, seconds, scene.frames / fps);
      part.style.setProperty('--in', come);
      if (mask) {
        // The mask goes when the line stands, so it never cuts a mark.
        mask.style.clipPath = come < 1 ? 'inset(-.24em -.2em -.1em)' : 'none';
        part.style.transform = come < 1 ? `translateY(${Math.round(1.4 * height * (1 - come))}px)` : 'none';
        return;
      }
      part.style.opacity = Math.round(come * 255) / 255;
      // Whole pixels: letters keep their shape on the way, and the browser rounds nothing by itself.
      part.style.transform = come < 1 ? `translate(${Math.round(motion.x * (1 - come))}px, ${Math.round(motion.y * (1 - come))}px)` : 'none';
    });
  }

  function seek(stage, wanted) {
    const { show, scenes, wave } = stage;
    const frame = Math.min(show.frames - 1, Math.max(0, Math.floor(wanted)));
    let now = 0;
    scenes.forEach((built, i) => { if (built.scene.start <= frame) now = i; });
    const since = scenes.length ? frame - scenes[now].scene.start : 0;
    const opened = (seconds) => (now === 0 ? 1 : clamp(seconds / COVER_SECONDS) ** 1.8);
    const cover = opened((since + 1) / show.fps);
    scenes.forEach((built, i) => {
      const { element, scene } = built;
      const below = i === now - 1 && cover < 1;
      element.style.display = i === now || below ? '' : 'none';
      element.style.zIndex = i === now ? 2 : 0;
      element.style.clipPath = i === now ? stage.opening(cover) : 'none';
      if (below) pose(built, scene.frames - 1, show.fps);
      if (i === now) pose(built, Math.min(since, scene.frames - 1), show.fps);
    });
    wave.dataset.ground = scenes[now]?.element.dataset.ground;
    wave.style.display = cover < 1 ? '' : 'none';
    wave.style.clipPath = stage.opening(cover * WAVE_LEAD);
  }

  // One show for the whole page: what the drawing page uses. `create` gives a stage of its own to each place of
  // the gallery.
  let current = null;
  window.VideoStage = {
    create,
    async build(show, root) {
      document.documentElement.dataset.look = show.look;
      current = await create(show, root);
    },
    seek(frame) { current.seek(frame); },
    problems() { return current.problems(); },
    motions: Object.keys(MOTIONS),
    entrance: (name, index, count, seconds, sceneSeconds) => entrance(MOTIONS[name], index, count, seconds, sceneSeconds),
  };
})();
