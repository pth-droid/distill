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
  // The two curves of the slide-design skill (motion.css).
  const arrive = bezier(0.23, 1, 0.32, 1);
  const change = bezier(0.77, 0, 0.175, 1);

  // How the parts of a scene come in, one after the other. Times in seconds, distance in stage pixels.
  const MOTIONS = {
    rise: { start: 0.2, gap: 0.12, length: 0.55, x: 0, y: 64 },
    stagger: { start: 0.2, gap: 0.14, length: 0.45, x: 0, y: 40 },
    fade: { start: 0.25, gap: 0.16, length: 0.6, x: 0, y: 0 },
  };
  const ENTRANCE_SHARE = 0.3; // All parts stand still after this share of the scene, whatever their number.
  const ENTRANCE_LONGEST = 1.2;
  const COVER_SECONDS = 0.4; // A scene slides over the one before it.

  // How far part `index` of `count` has come in, from 0 to 1, `seconds` after the start of its scene.
  function entrance(motion, index, count, seconds, sceneSeconds) {
    const end = Math.min(ENTRANCE_LONGEST, sceneSeconds * ENTRANCE_SHARE);
    const squeeze = Math.min(1, end / (motion.start + motion.length));
    const start = motion.start * squeeze, length = motion.length * squeeze;
    const gap = count > 1 ? Math.min(motion.gap, (end - start - length) / (count - 1)) : 0;
    return arrive(clamp((seconds - start - gap * index) / length));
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

  // All texts of one box shrink together, from the largest size of the map to the smallest, until they fit.
  function fit(texts, sizes, stage) {
    const ranges = texts.map((text) => sizes[text.slot] || null);
    const steps = Math.max(0, ...ranges.map((range) => (range ? range[0] - range[1] : 0)));
    let fault = null;
    for (const breaks of texts.some((text) => text.element.hasAttribute('data-break')) ? [false, true] : [false]) {
      for (let step = 0; step <= steps; step++) {
        texts.forEach((text, i) => {
          if (breaks && text.element.hasAttribute('data-break')) text.element.style.overflowWrap = 'anywhere';
          if (ranges[i]) text.element.style.fontSize = `${Math.round(ranges[i][0] - ((ranges[i][0] - ranges[i][1]) * step) / (steps || 1))}px`;
        });
        fault = misfit(texts, stage);
        if (!fault) return null;
      }
    }
    return fault;
  }

  // ---------- scenes ----------
  const sheets = new Map();

  // The style of a template holds only inside the scenes of its kind.
  function wear(kind, css) {
    let sheet = sheets.get(kind);
    if (!sheet) {
      sheet = new CSSStyleSheet();
      sheets.set(kind, sheet);
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    }
    sheet.replaceSync(`@scope (.video-scene[data-kind="${kind}"]) {\n${css}\n}`);
  }

  function buildScene(scene, turn, stage) {
    const report = (slot, reason) => stage.faults.push({ scene: scene.id, slot, reason });
    const element = document.createElement('section');
    element.className = 'video-scene';
    element.dataset.kind = scene.kind;
    element.dataset.format = stage.show.format;
    element.dataset.turn = turn % 2;
    element.style.setProperty('--p', 0);
    stage.root.append(element);
    const built = { scene, element, parts: [], motion: MOTIONS.fade, texts: [] };

    const template = document.querySelector(`template[data-kind="${CSS.escape(scene.kind)}"]`);
    const kind = stage.show.kinds[scene.kind];
    if (!template || !kind) {
      report(null, 'no_template');
      return built;
    }
    const content = document.importNode(template.content, true);
    wear(scene.kind, [...content.querySelectorAll('style')].map((style) => style.textContent).join('\n'));
    for (const style of content.querySelectorAll('style')) style.remove();
    element.append(content);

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
        for (const slot of copy.querySelectorAll(`[data-slot="${first.dataset.repeat}"]`)) slot.textContent = text;
        first.before(copy);
      });
      first.remove();
    }
    for (const slot of element.querySelectorAll('[data-slot]')) {
      const text = scene.texts[slot.dataset.slot];
      if (typeof text === 'string') slot.textContent = text;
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
    built.parts = [...element.querySelectorAll('[data-part]')];
    return built;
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

    const turns = {};
    for (const scene of show.scenes) {
      turns[scene.kind] = (turns[scene.kind] ?? -1) + 1;
      stage.scenes.push(buildScene(scene, turns[scene.kind], stage));
    }
    await loadFonts(stage);
    for (const built of stage.scenes) {
      const sizes = (show.kinds[built.scene.kind] || {}).sizes || {};
      for (const box of new Set(built.texts.map((text) => text.box))) {
        const fault = fit(built.texts.filter((text) => text.box === box), sizes, stage);
        if (fault) stage.faults.push({ scene: built.scene.id, ...fault });
      }
    }
    const drawn = { seek: (frame) => seek(stage, frame), problems: () => stage.faults.map((fault) => ({ ...fault })) };
    drawn.seek(0);
    return drawn;
  }

  function pose(built, frame, fps) {
    const { scene, element, parts, motion } = built;
    element.style.setProperty('--p', scene.frames > 1 ? clamp(frame / (scene.frames - 1)) : 0);
    parts.forEach((part, i) => {
      const come = entrance(motion, i, parts.length, frame / fps, scene.frames / fps);
      part.style.setProperty('--in', come);
      part.style.opacity = Math.round(come * 255) / 255;
      // Whole pixels: letters keep their shape on the way, and the browser rounds nothing by itself.
      part.style.transform = come < 1 ? `translate(${Math.round(motion.x * (1 - come))}px, ${Math.round(motion.y * (1 - come))}px)` : 'none';
    });
  }

  function seek(stage, wanted) {
    const { show, scenes } = stage;
    const frame = Math.min(show.frames - 1, Math.max(0, Math.floor(wanted)));
    let now = 0;
    scenes.forEach((built, i) => { if (built.scene.start <= frame) now = i; });
    const since = scenes.length ? frame - scenes[now].scene.start : 0;
    const cover = now === 0 ? 1 : change(clamp((since + 1) / (COVER_SECONDS * show.fps)));
    scenes.forEach((built, i) => {
      const { element, scene } = built;
      const below = i === now - 1 && cover < 1;
      element.style.display = i === now || below ? '' : 'none';
      element.style.clipPath = 'none';
      if (below) pose(built, scene.frames - 1, show.fps);
      if (i !== now) return;
      pose(built, Math.min(since, scene.frames - 1), show.fps);
      if (cover < 1) {
        const rest = `${(1 - cover) * 100}%`;
        element.style.clipPath = show.format === 'wide' ? `inset(0 0 0 ${rest})` : `inset(${rest} 0 0 0)`;
      }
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
