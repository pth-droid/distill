/* The Ask AI box, in edit mode only (change editor-finishing, M3), for the deck editor and the page editor. It stands
   beside the selected text: a request, then the progress with Stop, then the new text in place with Before and After,
   Apply, Try again and Discard. This page sits in a sandbox: it asks the workspace, which makes the requests, shows the
   approval of a provider that may charge, and sends the answer back. Nothing here changes what will be saved. */
(() => {
  'use strict';
  const icon = path => `<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="${path}"/></svg>`;
  const SPARK = 'M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9zM19 15l.8 2.2L22 18l-2.2.8L19 21l-.8-2.2L16 18l2.2-.8z';
  // The app answers in English; a Vietnamese piece shows the reasons of a refused answer in its own language.
  const REASONS = [
    [/holds “(.+)”, which is in neither/, 'Câu trả lời của AI có “$1”, không có trong đoạn chữ lẫn trong nguồn. Chưa có gì thay đổi. Hãy thử lại, hoặc tự gõ nếu điều đó đúng.'],
    [/at most (\d+) characters/, 'Chữ của AI quá dài: chỗ này chứa nhiều nhất $1 ký tự. Chưa có gì thay đổi. Hãy yêu cầu chữ ngắn hơn.'],
    [/gave back an empty text/, 'AI trả về chữ trống. Chưa có gì thay đổi. Hãy thử lại.'],
    [/did not give back the same texts/, 'AI không trả về đúng các đoạn chữ. Chưa có gì thay đổi. Hãy thử lại.'],
    [/changed after you asked/, 'Đoạn chữ đã thay đổi sau khi bạn yêu cầu, nên chưa có gì thay đổi. Hãy yêu cầu lại với chữ hiện tại.'],
    [/after three tries/, 'Sau ba lần thử, AI chưa viết được chữ phù hợp. Chưa có gì thay đổi. Hãy thử lại, hoặc yêu cầu cách khác.'],
  ];

  // `lock(on)` makes the texts read-only and back; `lockKeys` also keeps the keys that turn slides; `closed()` runs when
  // the box goes away.
  window.distillAsk = ({t, vi, lock, lockKeys = false, closed = () => {}}) => {
    const box = document.createElement('section');
    box.className = 'ask-box';
    box.hidden = true;
    box.setAttribute('role', 'dialog');
    box.setAttribute('aria-labelledby', 'ask-title');
    const quick = [['shorter', t('Shorter', 'Ngắn hơn')], ['simpler', t('Simpler', 'Đơn giản hơn')], ['formal', t('More formal', 'Trang trọng hơn')], ['wording', t('Fix the wording', 'Sửa câu chữ')]];
    box.innerHTML = `<header class="ask-head">${icon(SPARK)}<h2 id="ask-title">${t('Ask AI', 'Hỏi AI')}</h2><span class="ask-name"></span>
        <button type="button" class="ask-close" data-ask="close" aria-label="${t('Close Ask AI', 'Đóng Hỏi AI')}" title="${t('Close', 'Đóng')}">${icon('M6 6l12 12M18 6L6 18')}</button></header>
      <p class="ask-error" role="alert"></p>
      <div class="ask-form"><div class="ask-quick" role="group" aria-label="${t('Quick requests', 'Yêu cầu nhanh')}">${quick.map(([key, name]) => `<button type="button" data-quick="${key}">${name}</button>`).join('')}</div>
        <label for="ask-request">${t('Or say what to change', 'Hoặc nói bạn muốn đổi gì')}</label>
        <textarea id="ask-request" rows="2" maxlength="600"></textarea>
        <div class="ask-row"><p class="ask-hint">${t('Only the words change. New numbers and names are refused.', 'Chỉ đổi câu chữ. Số và tên mới sẽ bị từ chối.')}</p><button type="button" class="ask-main" data-ask="send">${t('Ask', 'Gửi')}</button></div></div>
      <div class="ask-running"><p class="ask-note" role="status"></p><div class="ask-line" aria-hidden="true"></div><div class="ask-row"><button type="button" data-ask="stop">${t('Stop', 'Dừng')}</button></div></div>
      <div class="ask-answer"><p class="ask-note" role="status"></p><div class="ask-switch" role="group" aria-label="${t('Which text to show', 'Xem chữ nào')}"><button type="button" data-ask="before">${t('Before', 'Trước')}</button><button type="button" data-ask="after">${t('After', 'Sau')}</button></div>
        <div class="ask-row"><button type="button" class="ask-main" data-ask="apply">${t('Apply', 'Áp dụng')}</button><button type="button" data-ask="again">${t('Try again', 'Thử lại')}</button><button type="button" data-ask="discard">${t('Discard', 'Bỏ')}</button></div></div>`;
    document.body.append(box);
    const find = selector => box.querySelector(selector), press = name => find(`[data-ask="${name}"]`);
    const words = find('textarea'), narrow = matchMedia('(max-width:760px)');
    const post = message => window.parent.postMessage({type: 'distill-ask', ...message}, '*');
    let now = null;  // {fields, name, nodes, at, select, phase: form | running | answer, request, answer}

    // ---------- The new text in place ----------
    // The After text is put in the page only: what it covers is kept and put back. A text that shows in pieces, such as
    // a number and its unit, shows whole in its first piece.
    const covered = new Map();
    function show(after) {
      for (const [node, nodes] of covered) { node.replaceChildren(...nodes); node.classList.remove('ask-after'); }
      covered.clear();
      if (after) for (const {field, text} of now.answer) {
        for (const node of document.querySelectorAll(`[data-field="${CSS.escape(field)}"]`)) {
          covered.set(node, [...node.childNodes]);
          node.replaceChildren(parseInt(node.dataset.span || '0', 10) ? '' : text, ...node.querySelectorAll(':scope > button'));
          node.classList.add('ask-after');
        }
      }
      press('before').setAttribute('aria-pressed', String(!after));
      press('after').setAttribute('aria-pressed', String(after));
      place();
    }

    // ---------- Where the box stands ----------
    // Beside, under or over the selected texts, or in a corner: where it covers the least of them. On a narrow screen it
    // is a sheet at the bottom (ask-ai.css).
    function place() {
      if (!now) return;
      if (narrow.matches) { box.style.left = box.style.top = ''; return; }
      const rects = now.nodes().map(node => node.getBoundingClientRect()).filter(rect => rect.width && rect.height);
      const wide = box.offsetWidth, high = box.offsetHeight, right = innerWidth - wide - 8, low = innerHeight - high - 8;
      const fit = ([x, y]) => [Math.max(8, Math.min(x, right)), Math.max(8, Math.min(y, low))];
      const edge = {left: Math.min(...rects.map(r => r.left)), top: Math.min(...rects.map(r => r.top)), right: Math.max(...rects.map(r => r.right)), bottom: Math.max(...rects.map(r => r.bottom))};
      const spots = rects.length ? [[edge.right + 14, edge.top], [edge.left, edge.bottom + 14], [edge.left - wide - 14, edge.top], [edge.left, edge.top - high - 14], [right, low], [right, 8], [8, low]].map(fit) : [[right, low]];
      const over = ([x, y]) => rects.reduce((sum, r) => sum + Math.max(0, Math.min(x + wide, r.right) - Math.max(x, r.left)) * Math.max(0, Math.min(y + high, r.bottom) - Math.max(y, r.top)), 0);
      const best = spots.reduce((a, b) => over(b) < over(a) - 1 ? b : a);
      box.style.left = `${best[0]}px`;
      box.style.top = `${best[1]}px`;
    }

    // ---------- The steps ----------
    function step(phase, error = '') {
      const held = box.contains(document.activeElement);
      now.phase = phase;
      box.dataset.phase = phase;
      find('.ask-error').textContent = error;
      for (const [name, part] of [['form', '.ask-form'], ['running', '.ask-running'], ['answer', '.ask-answer']]) find(part).hidden = phase !== name;
      press('close').hidden = phase !== 'form';
      hold(phase !== 'form');
      place();
      if (held) ({form: () => words.value ? words : find('[data-quick]'), running: () => press('stop'), answer: () => press(now.answer.length ? 'after' : 'again')})[phase]().focus({preventScroll: true});
    }
    let held = false;
    function hold(on) {
      if (held === on) return;
      held = on;
      document.documentElement.classList.toggle('asking', on);
      lock(on);
    }
    function open({fields, name, nodes, at = '', select = ''}) {
      if (now && now.phase !== 'form') return;
      now = {fields, name, nodes, at, select};
      find('.ask-name').textContent = name;
      words.value = '';
      box.hidden = false;
      document.documentElement.classList.add('ask-open');
      step('form');
      find('[data-quick]').focus({preventScroll: true});
      post({act: 'open'});
      if (narrow.matches) nodes()[0]?.scrollIntoView({block: 'start'});
    }
    function close(back = true) {
      if (!now) return;
      show(false);
      hold(false);
      now = null;
      box.hidden = true;
      document.documentElement.classList.remove('ask-open');
      closed(back);
    }
    function send(request) {
      now.request = request;
      now.answer = [];
      note(t('Sending the request…', 'Đang gửi yêu cầu…'));
      step('running');
      press('stop').disabled = false;
      post({act: 'ask', fields: now.fields, at: now.at, select: now.select, ...request});
    }
    const note = text => { for (const line of box.querySelectorAll('.ask-note')) line.textContent = text; };
    const acts = {
      close: () => close(),
      // Not a form: the sandbox of this page lets none be sent, not even to its own script.
      send: () => {
        const request = words.value.trim();
        if (request) send({request}); else { find('.ask-error').textContent = t('Type what to change, or choose a quick request.', 'Hãy gõ điều cần đổi, hoặc chọn một yêu cầu nhanh.'); words.focus(); }
      },
      stop: () => { press('stop').disabled = true; note(t('Stopping…', 'Đang dừng…')); post({act: 'stop'}); },
      before: () => show(false),
      after: () => show(true),
      apply: () => { for (const name of ['apply', 'again', 'discard']) press(name).disabled = true; note(t('Applying…', 'Đang áp dụng…')); post({act: 'apply'}); },
      again: () => { show(false); send(now.request); },
      discard: () => { post({act: 'discard'}); close(); },
    };
    box.addEventListener('click', event => {
      const act = event.target.closest('[data-ask]'), chip = event.target.closest('[data-quick]');
      if (act) acts[act.dataset.ask]();
      else if (chip) send({quick: chip.dataset.quick});
    });
    words.addEventListener('keydown', event => { if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); acts.send(); } });
    // The keys of the deck and of the page stay out of the box.
    box.addEventListener('keydown', event => event.stopPropagation());
    addEventListener('keydown', event => {
      if (!now) return;
      if (event.key === 'Escape' && !event.isComposing) {
        event.preventDefault();
        event.stopImmediatePropagation();
        if (now.phase === 'form') close(); else if (now.phase === 'answer') { if (!press('discard').disabled) acts.discard(); } else if (!press('stop').disabled) acts.stop();
      } else if (held && lockKeys && !box.contains(event.target) && event.key !== 'Tab' && !event.ctrlKey && !event.metaKey) { event.preventDefault(); event.stopImmediatePropagation(); }
    }, true);
    // While the AI works, and while its answer waits, the page can be read and scrolled, not changed.
    addEventListener('click', event => { if (held && !box.contains(event.target)) { event.preventDefault(); event.stopImmediatePropagation(); } }, true);
    addEventListener('resize', place);
    addEventListener('scroll', place, {capture: true, passive: true});

    addEventListener('message', event => {
      const data = event.data || {};
      if (event.source !== window.parent || data.type !== 'distill-ask' || !now || now.phase === 'form') return;
      if (data.state === 'running') { if (!press('stop').disabled) note(data.paused ? t('The AI service is at its limit. The request waits for it; you can stop it.', 'Dịch vụ AI đã hết hạn mức. Yêu cầu đang chờ; bạn có thể dừng.') : data.queued ? t('Waiting: other AI work runs first.', 'Đang chờ: việc AI khác chạy trước.') : t('The AI is writing. The text cannot be changed until it is done.', 'AI đang viết. Đoạn chữ tạm thời không sửa được.')); }
      if (data.state === 'stopped') { note(''); step('form', String(data.message || (data.quiet ? '' : t('Stopped. Nothing was changed.', 'Đã dừng. Chưa có gì thay đổi.')))); }
      if (data.state === 'refused') {
        const reason = String(data.message || ''), own = vi && REASONS.find(([found]) => found.test(reason));
        show(false);
        step('form', own ? own[1].replace('$1', reason.match(own[0])[1] || '') : reason);
      }
      if (data.state === 'answer') {
        now.answer = data.answer;
        const some = now.answer.length > 0;
        for (const name of ['apply', 'before', 'after']) press(name).hidden = !some;
        find('.ask-switch').hidden = !some;
        for (const name of ['apply', 'again', 'discard']) press(name).disabled = false;
        note(some ? t('Read the new text in its place. Nothing is saved before Apply.', 'Hãy đọc chữ mới ngay tại chỗ. Chưa lưu gì trước khi bạn áp dụng.') : t('The AI kept the text as it is.', 'AI giữ nguyên đoạn chữ.'));
        step('answer');
        show(some);
      }
    });
    return {open, close, place, spark: icon(SPARK), isOpen: () => Boolean(now), locked: () => held, accept: fields => post({act: 'accept', fields})};
  };
})();
