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

  // Slow at both ends: for what moves from place to place.
  const glide = (share) => { const t = clamp(share); return t < 0.5 ? 8 * t ** 4 : 1 - (2 - 2 * t) ** 4 / 2; };
  // The same, softer: for a ground that takes the whole picture.
  const swell = (share) => { const t = clamp(share); return t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2; };
  // Goes a little too far and comes back: for a number.
  const spring = (share) => { const t = clamp(share) - 1; return 1 + 2.4 * t ** 3 + 1.4 * t ** 2; };
  const mix = (a, b, share) => a + (b - a) * share;

  // How the words of a scene come in, one after the other. Times in seconds, `rise` in stage pixels.
  const MOTIONS = {
    open: { start: 0.1, length: 0.5, rise: 46 }, // The first scene: no other one is in the way.
    rise: { start: 0.45, length: 0.5, rise: 46 },
    stagger: { start: 0.45, length: 0.4, rise: 30 },
    fade: { start: 0.55, length: 0.6, rise: 16 },
  };
  // A viewer must have time to read: the last word stands after this share of the scene, and at this second at the latest.
  const READ_SHARE = 0.45;
  const READ_LATEST = 2.4;
  const LEAVE = 0.43; // The words leave in the last part of the scene, in seconds. The last scene keeps them.
  // The body, the far body and the ground move while a scene changes: seconds before and after the change.
  const MOVE = [0.37, 0.75];
  const FLOOD = [0.3, 0.8];

  // How far word `index` of `count` has come in, from 0 to 1, `seconds` after the start of its scene.
  function begins(motion, index, count, sceneSeconds) {
    const last = Math.min(READ_LATEST, sceneSeconds * READ_SHARE) - motion.length;
    return mix(Math.min(motion.start, last), last, count > 1 ? index / (count - 1) : 0);
  }
  const entrance = (motion, index, count, seconds, sceneSeconds) => arrive(clamp((seconds - begins(motion, index, count, sceneSeconds)) / motion.length));

  // ---------- colour ----------
  const READABLE = 5.6; // Above the 4.5 of WCAG 2: two lights can meet, and a video softens the letters.
  const STACKED = 5.3; // The same where several lights meet.
  const VISIBLE = 1.9; // The least contrast between a sign and its ground.

  // The grounds take turns, dark and light, so two scenes side by side never have the same one. Only a template can ask
  // for the strong ground: <style data-ground="strong">. A ground goes from one tone to another, and lights lie on it:
  // [x, y, reach, tone, strength], in shares of the picture; one at 0, 0 stands behind the body. `sway` is how far they go.
  const TURNS = ['night', 'dawn', 'deep', 'mist'];
  const GROUNDS = {
    night: { from: 'night', to: 'deep', text: 'on-feature', lights: [[0, 0, 0.36, 'glow', 0.5], [0.04, 0.92, 0.57, 'second', 0.8], [1, 0.6, 0.38, 'second', 0.35]] },
    deep: { from: 'deep', to: 'night', text: 'on-feature', lights: [[0, 0, 0.36, 'glow', 0.5], [0.06, 0.03, 0.57, 'second', 0.85], [1, 0.36, 0.38, 'second', 0.4]] },
    dawn: { from: 'dawn', to: 'mist', text: 'ink', lights: [[0, 0, 0.48, 'peach', 0.95], [0.93, 0.91, 0.59, 'leaf', 0.9], [0.83, 0.16, 0.38, 'cream', 0.8]] },
    mist: { from: 'mist', to: 'dawn', text: 'ink', lights: [[0, 0, 0.48, 'peach', 0.95], [0.93, 0.09, 0.55, 'leaf', 0.95], [0.83, 0.8, 0.42, 'cream', 0.8]] },
    // The strong ground has more tones and moves more: no other thing fills it. Its tones go to the side that keeps the
    // text readable: darker below light text, lighter below dark text.
    strong: { from: 'strong', to: 'ember', text: 'on-strong', sway: 2.4, lights: [[0.88, 0.1, 0.6, 'glow', 0.8], [0.06, 0.96, 0.62, 'umber', 0.9], [0.2, 0.36, 0.4, 'strong', 0.6]] },
    'strong-pale': { from: 'strong', to: 'pale', text: 'on-strong', sway: 2.4, lights: [[0.88, 0.14, 0.62, 'cream', 0.95], [0.1, 0.9, 0.5, 'strong', 1], [0.16, 0.2, 0.42, 'ember', 0.9]] },
  };
  const DARK = (ground) => ground === 'night' || ground === 'deep';
  // How a light fades from its middle to its edge: soft, with no ring.
  const FADE = [[0, 1], [18, 0.86], [36, 0.6], [54, 0.33], [72, 0.13], [88, 0.03], [100, 0]];

  const paper = document.createElement('canvas');
  paper.width = paper.height = 1;
  const drop = paper.getContext('2d', { willReadFrequently: true });
  // A colour of the style sheet as three numbers.
  function numbers(probe, colour) {
    probe.style.color = colour;
    drop.fillStyle = getComputedStyle(probe).color;
    drop.fillRect(0, 0, 1, 1);
    return [...drop.getImageData(0, 0, 1, 1).data].slice(0, 3);
  }
  function light(colour) {
    const [r, g, b] = colour.map((part) => part / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  }
  function contrast(a, b) {
    const [low, high] = [light(a), light(b)].sort((x, y) => x - y);
    return (high + 0.05) / (low + 0.05);
  }
  const blend = (a, b, share) => a.map((part, i) => Math.round(mix(part, b[i], share)));

  // The tones of this film, from the tokens of the look or of the deck, by measured contrast: a tone moves away from the
  // text that stands on it, and a light gets weaker, until the text is readable.
  function paint(root) {
    const probe = document.createElement('i');
    root.append(probe);
    const read = (name) => numbers(probe, `var(--${name})`);
    const tone = Object.fromEntries(['night', 'deep', 'dawn', 'mist', 'second', 'glow', 'peach', 'leaf', 'cream', 'strong', 'ember', 'umber', 'pale', 'ink', 'on-feature', 'surface', 'feature'].map((name) => [name, read(name)]));
    probe.remove();
    const away = (colour, text) => {
      const far = light(text) > light(colour) ? [0, 0, 0] : [255, 255, 255];
      for (let share = 0; share < 1; share += 0.04) { const found = blend(colour, far, share); if (contrast(found, text) >= READABLE) return found; }
      return far;
    };
    const better = (ground, names) => names.map((name) => tone[name]).find((text) => contrast(text, ground) >= READABLE) || names.map((name) => tone[name]).sort((a, b) => contrast(b, ground) - contrast(a, ground))[0];
    tone['on-strong'] = better(tone.strong, ['on-feature', 'surface', 'ink', 'feature']);
    tone.strong = away(tone.strong, tone['on-strong']);
    const dark = light(tone['on-strong']) < light(tone.strong), grounds = {};
    for (const [name, { from, to, text, lights, sway = 2.2 }] of Object.entries(GROUNDS)) {
      const on = text === 'on-strong' ? tone[text] : better(tone[from], [text, 'ink', 'on-feature', 'surface']);
      const ends = [from, to].map((end) => away(tone[end], on));
      grounds[name] = { on, ends, sway, lights: lights.map(([x, y, reach, colour, strength]) => {
        let share = strength;
        while (share > 0.02 && ends.some((end) => contrast(blend(end, tone[colour], share), on) < READABLE)) share -= 0.02;
        return { x, y, reach, colour: tone[colour], share };
      }) };
      // Lights move and can lie on each other. Together they also leave the text readable.
      const all = grounds[name].lights, stack = (end) => all.reduceRight((under, { colour, share }) => {
        const over = blend(under, colour, share * 0.7);
        return contrast(over, on) < contrast(under, on) ? over : under;
      }, end);
      while (all.some(({ share }) => share > 0.02) && ends.some((end) => contrast(stack(end), on) < STACKED)) for (const one of all) one.share *= 0.95;
      // A sign, such as a quotation mark, in the strong colour of the look, when a viewer can see it on this ground.
      const least = (colour) => Math.min(...ends.map((end) => contrast(colour, end)));
      const seen = [tone.glow, tone.strong, tone.ember].sort((x, y) => least(y) - least(x))[0];
      grounds[name].mark = text === 'on-strong' || least(seen) < VISIBLE ? on : seen;
    }
    if (dark) grounds.strong = grounds['strong-pale'];
    // A dark number needs the light part of the body to reach further, a light number the shade to begin sooner.
    const [shine, lit, core] = dark ? ['30% 19%', '25%', '68%'] : ['25% 14%', '17%', '38%'];
    for (const [name, value] of [['--shine', shine], ['--lit', lit], ['--core', core]]) root.style.setProperty(name, value);
    for (const name of ['strong', 'on-strong']) root.style.setProperty(`--${name}`, rgb(tone[name]));
    return grounds;
  }
  const rgb = (colour) => `rgb(${colour.join()})`;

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
      return { left: box.left, right: box.right, top: box.top + above, bottom: box.bottom - below, start: box.top };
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
  // Two texts one above the other keep a distance, so that a reader sees two things.
  const APART = 22;
  const meet = (a, b) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom + APART && b.top < a.bottom + APART;

  // A title and the text below it, in this box or in another one, keep room for each other: this share of the title's size,
  // from the line on which its last letters stand to the top of a capital in the text.
  const NEAR = 0.6;
  function tooNear(title, stage) {
    const linesOf = (element) => {
      const lines = ink(element, stage), { fontBoundingBoxAscent, actualBoundingBoxAscent } = pen.measureText('H');
      return lines.map((line) => ({ left: line.left, right: line.right, foot: line.start + fontBoundingBoxAscent, head: line.start + fontBoundingBoxAscent - actualBoundingBoxAscent }));
    };
    const lines = linesOf(title), last = lines.at(-1), size = parseFloat(getComputedStyle(title).fontSize);
    return last && [...title.closest('.video-scene').querySelectorAll('.video-text')].some((text) => {
      const under = linesOf(text), first = under[0];
      const above = first && under.at(-1).foot <= lines[0].head; // The whole text stands above the title.
      return first && !above && first.left < last.right && last.left < first.right && first.head - last.foot < size * NEAR;
    });
  }

  function safeArea(show) {
    return { left: show.safe.left, top: show.safe.top, right: show.width - show.safe.right, bottom: show.height - show.safe.bottom };
  }

  // The first text of the group that leaves its box or the safe area, lies on another text, or is a title too near to its text.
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
    const title = texts.find(({ element }) => element.matches('.video-title') && tooNear(element, stage));
    return title ? { slot: title.slot, reason: 'too_near' } : null;
  }

  // A line that is much shorter than the line above it and the line below it.
  function waisted(element, stage) {
    const wide = ink(element, stage).map((line) => line.right - line.left);
    return wide.some((width, i) => i > 0 && i < wide.length - 1 && width < 0.75 * Math.min(wide[i - 1], wide[i + 1]));
  }

  // All texts of one box shrink together, from the largest size of the map to the smallest, until they fit.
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
        // Short texts with data-lines="1" get a slightly smaller size when each of them then stands on one line. So does a
        // title with its text in another box, when it then has no short line between two longer ones.
        const short = texts.filter((text) => text.element.dataset.lines === '1');
        const whole = () => short.every((text) => new Set(ink(text.element, stage).map((line) => Math.round(line.top))).size === 1);
        const [{ element }] = texts, alone = texts.length === 1 && element.matches('.video-title') && element.closest('.video-scene').querySelector('.video-text') && waisted(element, stage);
        const [lead] = short.length ? short : texts, better = short.length ? whole : () => !waisted(lead.element, stage);
        const size = () => parseFloat(lead.element.style.fontSize), first = size();
        for (let less = step; (short.length || alone) && less <= steps; less++) {
          wear(less);
          if (size() < first * 0.84) break;
          if (better() && !misfit(texts, stage)) return null;
        }
        wear(step);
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
    // A canvas knows only the old-style figures of some typefaces, and the page shows lining ones. Lining figures are all
    // as high as the 8, which is the same in both; their width comes from the page.
    const figure = /^\d+$/.test(letter.textContent);
    letter.style.fontSize = `${em}px`;
    const ink = pen.measureText(figure ? '8' : letter.textContent), before = figure ? 0 : ink.actualBoundingBoxLeft;
    const wide = figure ? letter.offsetWidth : ink.actualBoundingBoxLeft + ink.actualBoundingBoxRight, high = ink.actualBoundingBoxAscent + ink.actualBoundingBoxDescent;
    const scale = Math.min(width / wide, height / high);
    const baseline = (em - ink.fontBoundingBoxAscent - ink.fontBoundingBoxDescent) / 2 + ink.fontBoundingBoxAscent; // at line-height 1
    const at = (name) => Number(style.getPropertyValue(name) || 0.5);
    letter.style.fontSize = `${em * scale}px`;
    letter.style.left = `${(width - wide * scale) * at('--at-x') + before * scale}px`;
    letter.style.top = `${(height - high * scale) * at('--at-y') - (baseline - ink.actualBoundingBoxAscent) * scale}px`;
  }

  // The head of the film: the title of the piece and a line that shows how far the film is. A title that is too long for
  // one line is left out, never cut: the end card has it in full.
  function headOf(stage) {
    const head = document.createElement('div'), line = document.createElement('i');
    head.className = 'video-head';
    const text = stage.show.scenes.find((scene) => scene.kind === 'source')?.texts.title;
    if (text) {
      const title = document.createElement('span');
      title.dataset.frame = 'title';
      title.textContent = text;
      head.append(title);
    }
    line.append(document.createElement('b'));
    head.append(line);
    stage.root.append(head);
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
    element.dataset.ground = TURNS[index % TURNS.length];
    element.style.setProperty('--p', 0);
    stage.root.append(element);
    const built = { scene, element, units: [], signs: [], motion: MOTIONS.fade, texts: [] };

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
    if (GROUNDS[settings.ground]) element.dataset.ground = settings.ground;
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
        for (const slot of copy.querySelectorAll(`[data-slot="${first.dataset.repeat}"]`)) slot.textContent = text;
        first.before(copy);
      });
      first.remove();
    }
    for (const slot of element.querySelectorAll('[data-slot]')) {
      const text = scene.texts[slot.dataset.slot];
      if (typeof text === 'string') slot.textContent = text;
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
    const { on, ends, mark } = stage.grounds[element.dataset.ground];
    for (const [name, colour] of [['--on', on], ['--ground', ends[0]], ['--mark', mark]]) element.style.setProperty(name, rgb(colour));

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

  // A fitted text in words. Each line stays the line that it was: it is a block that does not break. A text with a broken
  // word stays whole.
  function splitWords(element) {
    const node = element.firstChild;
    if (!node || element.childNodes.length !== 1) return [element];
    const range = document.createRange(), lines = [];
    let top = null;
    for (const word of node.data.matchAll(/\S+\s*/g)) {
      range.setStart(node, word.index);
      range.setEnd(node, word.index + word[0].trimEnd().length);
      const rects = [...range.getClientRects()];
      if (rects.some((rect) => Math.abs(rect.top - rects[0].top) > 1)) return [element];
      if (top === null || Math.abs(rects[0].top - top) > 1) lines.push([]);
      top = rects[0].top;
      lines.at(-1).push(word[0]);
    }
    const words = [];
    element.replaceChildren(...lines.map((texts) => {
      const line = document.createElement('span');
      line.className = 'video-line';
      for (const text of texts) {
        const place = document.createElement('span'), word = document.createElement('span'), end = text.trimEnd();
        place.className = 'video-word';
        word.textContent = end;
        place.append(word);
        line.append(place, text.slice(end.length));
        words.push(word);
      }
      return line;
    }));
    return words;
  }

  // What comes in one after the other: each word, then the chips. A number comes with the first word beside it.
  function unitsOf(built, whole) {
    const parts = [...built.element.querySelectorAll('[data-slot], .video-chips, [data-glyph], [data-part]:not([data-slot])')];
    for (const part of parts) {
      if (part.matches('[data-glyph]')) {
        const body = part.closest('[data-body]');
        built.signs.push({ element: part.firstChild, body: body ? built.places.findIndex(({ anchor }) => anchor === body) : -1, unit: part.closest('[data-item]') ? built.units.length : null });
      } else if (part.matches('[data-slot]') && whole) built.units.push(...splitWords(part));
      else if (part.matches('[data-slot]') || !part.querySelector('[data-slot]')) built.units.push(part);
    }
  }

  // ---------- the body ----------
  // Where the body and the far body stand in a scene. A template says it with empty elements: data-body (one, or one in
  // each item of a list) and data-far. A template that says nothing gets a horizon below the text.
  function placesOf({ element }, stage) {
    const { width, height } = stage.show;
    const read = (anchor) => {
      const box = inStage(anchor.getBoundingClientRect(), stage), style = getComputedStyle(anchor);
      const number = (name) => parseFloat(style.getPropertyValue(name)) || 0;
      return { anchor, x: (box.left + box.right) / 2, y: (box.top + box.bottom) / 2, size: box.right - box.left, rise: number('--rise'), grow: number('--grow'), ring: number('--ring') };
    };
    const own = (name) => [...element.querySelectorAll(`[${name}]`)].filter((anchor) => anchor.offsetWidth).map(read);
    const low = Math.max(width, height) * 0.6;
    let places = own('data-body');
    if (element.dataset.ground === 'strong') places = [stage.cover];
    if (!places.length) places = [{ x: width / 2, y: height - stage.show.safe.bottom + low / 2 + 24, size: low, rise: 0, grow: 0 }];
    return { places, far: own('data-far')[0] || { x: width / 2, y: height + low, size: low, rise: 0, grow: 0, away: true } };
  }

  // The shape of the look as a test: does a body at this place hold this point? All shapes are a box with round corners,
  // turned and made smaller.
  function shapeOf(root) {
    const probe = document.createElement('div');
    probe.className = 'video-body';
    probe.append(document.createElement('i'));
    root.append(probe);
    const style = getComputedStyle(probe.firstChild), own = getComputedStyle(root);
    const corners = ['TopLeft', 'TopRight', 'BottomRight', 'BottomLeft'].map((corner) => { const [x, y = x] = style[`border${corner}Radius`].split(' ').map((part) => parseFloat(part) / 100); return [x, y]; });
    const turn = (-(parseFloat(own.getPropertyValue('--turn')) || 0) * Math.PI) / 180, fit = Number(own.getPropertyValue('--fit')) || 1;
    probe.remove();
    return ({ x, y, size }, px, py) => {
      const dx = (px - x) / size / fit, dy = (py - y) / size / fit;
      const u = dx * Math.cos(turn) - dy * Math.sin(turn), v = dx * Math.sin(turn) + dy * Math.cos(turn);
      if (Math.abs(u) > 0.5 || Math.abs(v) > 0.5) return false;
      // A round corner can be larger than a quarter of the box, so each corner looks at the point.
      return corners.every(([rx, ry], i) => {
        const ex = rx - (i === 0 || i === 3 ? u + 0.5 : 0.5 - u), ey = ry - (i < 2 ? v + 0.5 : 0.5 - v);
        return ex <= 0 || ey <= 0 || (ex / rx) ** 2 + (ey / ry) ** 2 <= 1;
      });
    };
  }
  const covers = (holds, place, { width, height }) => [[0, 0], [width, 0], [0, height], [width, height]].every(([x, y]) => holds(place, x, y));

  // The smallest place at which the body covers the whole picture, and a fifth more.
  function coverOf(holds, show) {
    let best = null;
    for (let across = -0.3; across <= 0.301; across += 0.05) for (let down = -0.3; down <= 0.301; down += 0.05) {
      const at = (size) => ({ x: show.width / 2 - across * size, y: show.height / 2 - down * size, size });
      let low = 500, high = 20000;
      if (!covers(holds, at(high), show)) continue;
      while (high - low > 10) { const middle = (low + high) / 2; if (covers(holds, at(middle), show)) high = middle; else low = middle; }
      if (!best || high < best.high) best = { high, across, down };
    }
    const size = best.high * 1.2;
    return { x: show.width / 2 - best.across * size, y: show.height / 2 - best.down * size, size, rise: 0, grow: 0 };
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
    for (const part of stage.root.querySelectorAll('[data-frame=title], [data-glyph]')) {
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
    stage.grounds = paint(root);
    stage.holds = shapeOf(root);
    stage.cover = coverOf(stage.holds, show);
    const add = (name, count = 1) => Array.from({ length: count }, () => {
      const part = document.createElement('div');
      part.className = `video-${name}`;
      root.append(part);
      return part;
    });
    stage.skies = add('sky', 2);
    [stage.far] = add('far');
    for (const name of ['far-dark', 'far-light']) stage.far.append(Object.assign(document.createElement('i'), { className: name }));
    [stage.ring] = add('ring');
    [stage.moon] = add('moon');

    const turns = {};
    show.scenes.forEach((scene, index) => {
      turns[scene.kind] = (turns[scene.kind] ?? -1) + 1;
      stage.scenes.push(buildScene(scene, turns[scene.kind], index, stage));
    });
    stage.head = headOf(stage);
    await loadFonts(stage);
    const title = stage.head.querySelector('[data-frame=title]');
    if (title && title.scrollWidth > title.clientWidth) title.remove();
    for (const built of stage.scenes) {
      for (const sign of built.element.querySelectorAll('[data-glyph]')) if (sign.offsetWidth) fillWithGlyph(sign);
      const before = stage.faults.length;
      const sizes = (show.kinds[built.scene.kind] || {}).sizes || {};
      // The boxes with a title come last: what stands below it has its place then.
      const titled = (box) => Number(Boolean(box.querySelector('.video-title')));
      for (const box of [...new Set(built.texts.map((text) => text.box))].sort((a, b) => titled(a) - titled(b))) {
        const fault = fit(built.texts.filter((text) => text.box === box), sizes, stage);
        if (fault) stage.faults.push({ scene: built.scene.id, ...fault });
      }
      Object.assign(built, placesOf(built, stage));
      unitsOf(built, stage.faults.length === before);
    }
    // The parts of the body lie one behind the other: the first one is in front.
    stage.bodies = Array.from({ length: Math.max(1, ...stage.scenes.map(({ places }) => places.length)) }, () => {
      const part = document.createElement('div');
      part.className = 'video-body';
      part.append(document.createElement('i'));
      return part;
    });
    stage.bodies[0].classList.add('is-first');
    for (const part of [...stage.bodies].reverse()) stage.ring.before(part);
    const drawn = { seek: (frame) => seek(stage, frame), problems: () => stage.faults.map((fault) => ({ ...fault })) };
    drawn.seek(0);
    return drawn;
  }

  // ---------- one picture ----------
  // The place of a part of the body at a moment of a scene. It rises and grows a little until the scene ends.
  function rest(built, part, seconds, fps) {
    const place = part === 'far' ? built.far : built.places[Math.min(part, built.places.length - 1)];
    const share = clamp((seconds * fps) / built.scene.frames);
    return { x: place.x, y: place.y - place.rise * share, size: place.size * (1 + place.grow * share) };
  }

  // The place on the way from scene `from` to scene `to`. A part that has no task there goes behind the first one.
  function onTheWay(stage, part, { from, to, share, since }) {
    const { fps } = stage.show, [a, b] = [from, to].map((index) => stage.scenes[index]);
    const at = (built, seconds, other) => {
      const place = rest(built, part, seconds, fps);
      if (part !== 'far' && part >= built.places.length) place.size = Math.min(place.size, other) * 0.6;
      return place;
    };
    const end = from === to ? since : since + a.scene.frames / fps;
    const lag = part === 'far' ? 0 : part * 0.06, way = glide(clamp((share - lag) / (1 - lag)));
    const start = at(a, end, Infinity), goal = at(b, since, Infinity);
    if (from === to) return goal;
    return { x: mix(start.x, goal.x, way), y: mix(start.y, goal.y, way), size: mix(start.size, goal.size, way) };
  }

  function sky(ground, body, seconds, turned, { width, height }) {
    const across = Math.hypot(width, height);
    const lights = ground.lights.map(({ x, y, reach, colour, share }, i) => {
      const pace = 1 + i * 0.4, own = x === 0 && y === 0, way = across * (own ? 1 : ground.sway);
      const left = (own ? body.x : (turned ? 1 - x : x) * width) + Math.sin(seconds * pace + i * 2) * way * 0.043;
      const top = (own ? body.y : y * height) + Math.cos(seconds * 0.84 * pace + i) * way * 0.05;
      const far = Math.max(reach * across, own ? Math.min(body.size, across) * 0.8 : 0) * (1 + 0.07 * Math.sin(seconds * 1.1 + i));
      return `radial-gradient(circle ${far.toFixed(1)}px at ${left.toFixed(1)}px ${top.toFixed(1)}px,${FADE.map(([at, part]) => `rgba(${colour.join()},${(share * part).toFixed(4)}) ${at}%`).join()})`;
    });
    return `${lights.join()},linear-gradient(${(168 + 14 * Math.sin(seconds * 0.3)).toFixed(2)}deg,${ground.ends.map(rgb).join()})`;
  }

  function seek(stage, wanted) {
    const { show, scenes, skies, head } = stage, { fps } = show;
    const frame = Math.min(show.frames - 1, Math.max(0, Math.floor(wanted)));
    let now = 0;
    scenes.forEach((built, i) => { if (built.scene.start <= frame) now = i; });
    if (!scenes.length) return;
    const time = frame / fps, { scene } = scenes[now], since = (frame - scene.start) / fps, left = scene.frames / fps - since;
    // The change that is on its way: into this scene, or already into the next one.
    const next = now + 1 < scenes.length && left <= MOVE[0];
    const change = next ? { from: now, to: now + 1, since: -left } : now && since <= MOVE[1] ? { from: now - 1, to: now, since } : { from: now, to: now, since };
    change.share = change.from === change.to ? 1 : (change.since + MOVE[0]) / (MOVE[0] + MOVE[1]);

    // The body: it breathes and sways, and a step beats when its words come.
    const enter = arrive(clamp((time + 0.2) / 1.3));
    const beat = (part) => {
      const sign = scenes[now].signs.find(({ body, unit }) => body === part && unit !== null);
      return sign ? 0.14 * Math.sin(clamp((since - startOf(scenes[now], sign.unit, fps)) / 0.9) * Math.PI) ** 2 : 0;
    };
    const several = Math.max(scenes[change.from].places.length, scenes[change.to].places.length);
    const places = stage.bodies.map((element, part) => {
      const place = onTheWay(stage, part, change), sway = Math.min(18, place.size * 0.022);
      place.x += Math.sin(time * 0.9 + part) * sway;
      place.y += Math.cos(time * 1.1 + part) * sway * 1.2;
      place.size *= (1 + 0.03 * Math.sin(time * 1.5 + part * 0.7) + beat(part)) * enter;
      element.style.display = part === 0 || (part < several && (change.share < 1 || part < scenes[now].places.length)) ? '' : 'none';
      element.style.transform = `translate(${(place.x - 500).toFixed(2)}px,${(place.y - 500).toFixed(2)}px) scale(${(place.size / 1000).toFixed(5)})`;
      return place;
    });
    const [body] = places;

    // Into the strong ground and out of it, the body itself covers the picture, and the ground changes behind it. Into
    // every other scene the new ground floods out from the body.
    const { from, to } = change, strong = (index) => scenes[index].element.dataset.ground === 'strong';
    const full = covers(stage.holds, body, show);
    let under = from, flood = 0, solid = 1;
    if (from === to) under = now;
    else if (strong(to)) under = full && change.share > 0.5 ? to : from;
    else if (strong(from)) under = to;
    else flood = swell((change.since + FLOOD[0]) / (FLOOD[0] + FLOOD[1]));
    if (flood === 1) { under = to; flood = 0; }
    if (strong(now) && !next) solid = Math.max(1 - clamp((since - 0.4) / 0.5), clamp((MOVE[0] + 0.09 - left) / 0.25));
    if (strong(now) && now === scenes.length - 1) solid = 1 - clamp((since - 0.4) / 0.5);
    stage.bodies[0].style.opacity = strong(now) ? solid.toFixed(3) : '';
    if (strong(now)) stage.bodies.slice(1).forEach((element) => { if (solid < 1) element.style.display = 'none'; });
    const wear = (element, index) => {
      element.dataset.ground = scenes[index].element.dataset.ground;
      element.style.backgroundImage = sky(stage.grounds[element.dataset.ground], body, time, Math.floor(index / TURNS.length) % 2, show);
    };
    wear(skies[0], under);
    skies[1].style.display = flood ? '' : 'none';
    if (flood) {
      // It begins behind the body, so that also a very large body lets it out slowly.
      const corner = Math.hypot(Math.max(body.x, show.width - body.x), Math.max(body.y, show.height - body.y));
      const far = mix(body.size * 0.22, corner, flood) / 0.62;
      wear(skies[1], to);
      skies[1].style.maskImage = `radial-gradient(circle ${far.toFixed(1)}px at ${body.x.toFixed(1)}px ${body.y.toFixed(1)}px,currentColor 62%,color-mix(in srgb,currentColor 50%,transparent) 80%,transparent 100%)`;
    }

    // The far body.
    const way = glide(change.share), far = onTheWay(stage, 'far', change);
    stage.far.style.transform = `translate(${(far.x + Math.sin(time * 0.6) * 26 - 500).toFixed(2)}px,${(far.y + Math.cos(time * 0.75) * 16 - 500).toFixed(2)}px) scale(${(far.size / 1000).toFixed(5)})`;
    const lit = (index) => (DARK(scenes[index].element.dataset.ground) ? 0 : 1);
    stage.far.lastChild.style.opacity = mix(lit(from), lit(to), from === to ? 1 : way).toFixed(3);

    // The ring around a small body, and what goes round on it.
    const ring = scenes[now].places[0].ring ? arrive(clamp((since - 0.75) / 0.9)) * (now === scenes.length - 1 ? 1 : clamp((left - 0.1) / 0.33)) : 0;
    for (const element of [stage.ring, stage.moon]) { element.style.display = ring ? '' : 'none'; element.style.opacity = ring.toFixed(3); element.style.color = scenes[now].element.style.getPropertyValue('--mark'); }
    if (ring) {
      const reach = body.size * 0.78 * (0.7 + 0.3 * ring), turn = time * 1.15;
      stage.ring.style.transform = `translate(${(body.x - 500).toFixed(2)}px,${(body.y - 500).toFixed(2)}px) scale(${(reach / 500).toFixed(5)})`;
      stage.ring.style.borderWidth = `${(2000 / reach).toFixed(2)}px`;
      stage.moon.style.transform = `translate(${(body.x + reach * Math.cos(turn) - 21).toFixed(2)}px,${(body.y + reach * Math.sin(turn) - 21).toFixed(2)}px)`;
    }

    scenes.forEach(({ element }, i) => { element.style.display = i === now ? '' : 'none'; });
    pose(scenes[now], since, now === scenes.length - 1 ? Infinity : left, fps, places);

    // The head changes its colour while the new ground goes past it.
    const there = (index) => index > 0 && scenes[index].scene.kind !== 'source';
    const passed = from === to ? 1 : strong(from) || strong(to) ? way : flood || (under === to ? 1 : 0);
    const shown = passed > 0.35 ? clamp((passed - 0.35) / 0.45) : 1 - passed / 0.35;
    const owner = passed > 0.35 ? to : from;
    head.style.opacity = (there(owner) ? shown : 0).toFixed(3);
    head.style.color = scenes[owner].element.style.getPropertyValue('--on');
    head.lastChild.firstChild.style.transform = `scaleX(${((frame + 1) / show.frames).toFixed(5)})`;
  }

  // The time at which a word of a scene comes, in seconds.
  const startOf = ({ units, motion, scene }, index, fps) => begins(motion, Math.min(index, units.length - 1), units.length, scene.frames / fps);

  // The words and signs of a scene, `since` seconds after its start and `left` seconds before its end.
  function pose(built, since, left, fps, places) {
    const { scene, element, units, signs, motion } = built, seconds = scene.frames / fps;
    element.style.setProperty('--p', clamp(since / (seconds - 1 / fps)).toFixed(5));
    // The upper words leave first, all within the same moment.
    const gone = (i, count) => glide((LEAVE - left - (0.1 * i) / Math.max(1, count - 1)) / 0.3);
    units.forEach((unit, i) => {
      const come = entrance(motion, i, units.length, since, seconds), go = gone(i, units.length);
      unit.style.setProperty('--in', come);
      unit.style.opacity = (come * (1 - go)).toFixed(3);
      // Whole pixels: letters keep their shape on the way.
      const up = Math.round(motion.rise * (1 - come) - 50 * go);
      unit.style.transform = up ? `translateY(${up}px)` : 'none';
    });
    signs.forEach(({ element: sign, body, unit }) => {
      const start = unit === null ? Math.min(0.6, seconds * READ_SHARE - 0.75) : startOf(built, unit, fps) - 0.1;
      const come = clamp((since - start) / 0.65);
      sign.style.opacity = (arrive(clamp(come * 1.6)) * (1 - glide((LEAVE - left) / 0.3))).toFixed(3);
      if (body < 0) { sign.style.transform = `translateY(${Math.round(60 * (1 - arrive(come)) - 26 * clamp(since / seconds))}px)`; return; }
      // A number stands in the body and goes with it.
      const { anchor, x, y, size } = built.places[body], at = places[body];
      sign.style.transform = `scale(${(0.6 + 0.4 * spring(come)).toFixed(4)})`;
      anchor.style.transform = `translate(${(at.x - x).toFixed(2)}px,${(at.y - y).toFixed(2)}px) scale(${(at.size / size).toFixed(5)})`;
    });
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
