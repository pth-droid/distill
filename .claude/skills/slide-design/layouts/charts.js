/* charts.js — draws slide charts from the table inside <figure class="chart" data-chart="column|bar|line|pie|donut">.
   Dependency-free. The table is the single source of the numbers: the first column holds categories, every other
   column is a series, <thead> names the series. Printed values are the cell text exactly as written; the geometry
   uses data-value="" on a cell when present, otherwise the number parsed from the text (1,234.5 / 1.234,5 / 12,5 %).
   Options on the figure: data-unit="%" (tick suffix), data-min / data-max (axis domain).
   Emphasis: tr.is-key marks a category (column, bar, pie, donut); th.is-key in <thead> marks a series (line).
   The slide's variant picks the form: variant-3 = key emphasis + callout, bar variant-4 = stacked to 100%,
   line variant-4 = small multiples, pie variant-4 = two wholes, donut variant-4 = half donut.
   Call SlideCharts.draw(root) after adding slides; drawing also follows size changes. */
(function () {
  'use strict';
  var NS = 'http://www.w3.org/2000/svg';
  var MAX_SERIES = 5;

  function parseNum(cell) {
    var d = cell.getAttribute('data-value');
    if (d != null && d !== '') return parseFloat(d);
    var t = cell.textContent.replace(/[\s  ]/g, '').replace(/[−–]/g, '-');
    var hasDot = t.indexOf('.') >= 0, hasComma = t.indexOf(',') >= 0;
    if (hasDot && hasComma) {
      if (t.lastIndexOf(',') > t.lastIndexOf('.')) t = t.replace(/\./g, '').replace(',', '.');
      else t = t.replace(/,/g, '');
    } else if (hasComma) {
      t = /,\d{3}(?!\d)/.test(t) && !/,\d{1,2}(?!\d)/.test(t) ? t.replace(/,/g, '') : t.replace(',', '.');
    } else if (hasDot && (t.match(/\./g) || []).length > 1) {
      t = t.replace(/\./g, '');
    }
    var m = t.match(/-?\d+(?:\.\d+)?/);
    return m ? parseFloat(m[0]) : NaN;
  }

  function readTable(fig) {
    var table = fig.querySelector('table');
    if (!table || !table.tBodies.length) return null;
    var headRow = table.tHead && table.tHead.rows[0];
    var series = [];
    if (headRow) {
      for (var i = 1; i < headRow.cells.length; i++) {
        series.push({ name: headRow.cells[i].textContent.trim(), key: headRow.cells[i].classList.contains('is-key') });
      }
    }
    var rows = [];
    var body = table.tBodies[0].rows;
    for (var r = 0; r < body.length; r++) {
      var cells = [];
      for (var c = 1; c < body[r].cells.length; c++) {
        cells.push({ v: parseNum(body[r].cells[c]), text: body[r].cells[c].textContent.trim() });
      }
      rows.push({ label: body[r].cells[0].textContent.trim(), key: body[r].classList.contains('is-key'), cells: cells });
      while (series.length < cells.length) series.push({ name: '', key: false });
    }
    return { series: series.slice(0, MAX_SERIES), rows: rows };
  }

  function el(name, attrs, parent) {
    var n = document.createElementNS(NS, name);
    for (var k in attrs) if (attrs[k] != null) n.setAttribute(k, attrs[k]);
    if (parent) parent.appendChild(n);
    return n;
  }
  function txt(parent, str, x, y, cls, anchor) {
    var t = el('text', { x: x, y: y, 'class': cls, 'text-anchor': anchor || 'start' }, parent);
    t.textContent = str;
    return t;
  }
  /* A label inside a filled mark takes whichever text token reads best on that fill. */
  function rgb(str) { var m = String(str).match(/[\d.]+/g); return m ? [m[0] / 255, m[1] / 255, m[2] / 255] : [1, 1, 1]; }
  function lumi(c) { return c.map(function (v) { return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }).reduce(function (a, v, i) { return a + v * [0.2126, 0.7152, 0.0722][i]; }, 0); }
  function onFill(mark, probeParent) {
    var f = lumi(rgb(getComputedStyle(mark).fill)), best = 'var(--on-data)', bestR = 0;
    ['--on-data', '--ink', '--surface'].forEach(function (t) {
      var p = document.createElement('span'); p.style.color = 'var(' + t + ')'; probeParent.appendChild(p);
      var l = lumi(rgb(getComputedStyle(p).color)); p.remove();
      var r = (Math.max(l, f) + 0.05) / (Math.min(l, f) + 0.05);
      if (r > bestR) { bestR = r; best = 'var(' + t + ')'; }
    });
    return best;
  }
  function colour(i) { return i < MAX_SERIES ? 'var(--data-' + (i + 1) + ')' : 'var(--mark-muted)'; }
  function setC(node, c) { node.style.setProperty('--c', c); return node; }

  function niceStep(span, count) {
    var raw = span / Math.max(1, count), mag = Math.pow(10, Math.floor(Math.log10(raw))), f = raw / mag;
    return (f <= 1 ? 1 : f <= 2 ? 2 : f <= 2.5 ? 2.5 : f <= 5 ? 5 : 10) * mag;
  }
  function scale(lo, hi, count) {
    if (hi === lo) hi = lo + 1;
    var step = niceStep(hi - lo, count);
    var a = Math.floor(lo / step + 1e-9) * step, b = Math.ceil(hi / step - 1e-9) * step, list = [];
    for (var v = a; v <= b + step / 2; v += step) list.push(Math.round(v / step) * step);
    var dec = Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
    if (step % 1 !== 0 && dec === 0) dec = 1;
    return { lo: a, hi: b, step: step, list: list, dec: Math.min(dec, 3) };
  }
  function formatter(fig, sc) {
    var holder = fig.closest('[lang]'), lang = (holder && holder.getAttribute('lang')) || 'en';
    var big = Math.max(Math.abs(sc.lo), Math.abs(sc.hi)) >= 10000;
    var nf;
    try { nf = new Intl.NumberFormat(lang, big ? { notation: 'compact', maximumFractionDigits: 1 } : { maximumFractionDigits: sc.dec }); }
    catch (e) { nf = new Intl.NumberFormat('en', { maximumFractionDigits: sc.dec }); }
    var unit = fig.getAttribute('data-unit') || '';
    return function (v) { return nf.format(v) + unit; };
  }
  function domain(fig, values, includeZero) {
    var lo = Math.min.apply(null, values), hi = Math.max.apply(null, values);
    if (includeZero) { lo = Math.min(0, lo); hi = Math.max(0, hi); }
    if (fig.hasAttribute('data-min')) lo = parseFloat(fig.getAttribute('data-min'));
    if (fig.hasAttribute('data-max')) hi = parseFloat(fig.getAttribute('data-max'));
    return [lo, hi];
  }

  function makeMeasure(svg) {
    var probe = el('text', { x: -9999, y: -9999 }, svg);
    var fn = function (str, cls) { probe.setAttribute('class', cls); probe.textContent = str; return probe.getComputedTextLength(); };
    fn.done = function () { probe.remove(); };
    return fn;
  }
  function wrap(measure, str, cls, maxW, maxLines) {
    var words = String(str).split(/\s+/), lines = [], line = '';
    for (var i = 0; i < words.length; i++) {
      var next = line ? line + ' ' + words[i] : words[i];
      if (line && measure(next, cls) > maxW) { lines.push(line); line = words[i]; } else line = next;
    }
    if (line) lines.push(line);
    if (lines.length > maxLines) { lines = lines.slice(0, maxLines); lines[maxLines - 1] += '…'; }
    return lines;
  }
  function multiline(parent, lines, x, y, lh, cls, anchor) {
    var t = el('text', { x: x, y: y, 'class': cls, 'text-anchor': anchor }, parent);
    lines.forEach(function (ln, i) { var s = el('tspan', { x: x, dy: i ? lh : 0 }, t); s.textContent = ln; });
    return t;
  }
  /* A bar with a 4px rounded data end and a square end on the baseline. dir: up, down, right, left */
  function barPath(x, y, w, h, dir) {
    var r = Math.max(0, Math.min(4, w / 2, h / 2));
    if (dir === 'up') return 'M' + x + ',' + (y + h) + 'V' + (y + r) + 'Q' + x + ',' + y + ' ' + (x + r) + ',' + y + 'H' + (x + w - r) + 'Q' + (x + w) + ',' + y + ' ' + (x + w) + ',' + (y + r) + 'V' + (y + h) + 'Z';
    if (dir === 'down') return 'M' + x + ',' + y + 'V' + (y + h - r) + 'Q' + x + ',' + (y + h) + ' ' + (x + r) + ',' + (y + h) + 'H' + (x + w - r) + 'Q' + (x + w) + ',' + (y + h) + ' ' + (x + w) + ',' + (y + h - r) + 'V' + y + 'Z';
    if (dir === 'right') return 'M' + x + ',' + y + 'H' + (x + w - r) + 'Q' + (x + w) + ',' + y + ' ' + (x + w) + ',' + (y + r) + 'V' + (y + h - r) + 'Q' + (x + w) + ',' + (y + h) + ' ' + (x + w - r) + ',' + (y + h) + 'H' + x + 'Z';
    return 'M' + (x + w) + ',' + y + 'H' + (x + r) + 'Q' + x + ',' + y + ' ' + x + ',' + (y + r) + 'V' + (y + h - r) + 'Q' + x + ',' + (y + h) + ' ' + (x + r) + ',' + (y + h) + 'H' + (x + w) + 'Z';
  }

  function legend(fig, data, opts) {
    var old = fig.querySelector(':scope > .chart-legend[data-auto]');
    if (old) old.remove();
    if (data.series.length < 2) return;
    var ul = document.createElement('ul');
    ul.className = 'chart-legend';
    ul.setAttribute('data-auto', '');
    ul.setAttribute('aria-hidden', 'true');
    data.series.forEach(function (s, i) {
      var li = document.createElement('li'), sw = document.createElement('span');
      sw.className = 'sw' + (opts.line ? ' ln' : '');
      sw.style.setProperty('--c', opts.keyIndex != null && opts.keyIndex !== i ? 'var(--mark-muted)' : colour(i));
      li.appendChild(sw);
      li.appendChild(document.createTextNode(s.name));
      ul.appendChild(li);
    });
    fig.insertBefore(ul, fig.firstChild);
  }
  function callout(fig, value, label) {
    var old = fig.querySelector(':scope > .chart-callout[data-auto]');
    if (old) old.remove();
    fig.classList.remove('has-callout');
    if (value == null) return;
    var d = document.createElement('div');
    d.className = 'chart-callout';
    d.setAttribute('data-auto', '');
    var v = document.createElement('span');
    v.className = 'callout-value' + (value.length > 5 ? ' long' : '');
    v.textContent = value;
    var l = document.createElement('span');
    l.className = 'callout-label';
    l.textContent = label;
    d.appendChild(v); d.appendChild(l);
    fig.insertBefore(d, fig.firstChild);
    fig.classList.add('has-callout');
  }

  /* ---------- column ---------- */
  function drawColumn(c) {
    var svg = c.svg, W = c.W, H = c.H, d = c.data, m = c.measure, S = d.series.length, N = d.rows.length;
    var vals = [];
    d.rows.forEach(function (r) { r.cells.slice(0, S).forEach(function (x) { if (!isNaN(x.v)) vals.push(x.v); }); });
    var dm = domain(c.fig, vals, true), sc = scale(dm[0], dm[1], 4), f = formatter(c.fig, sc);
    var tickW = Math.max.apply(null, sc.list.map(function (v) { return m(f(v), 'tick'); }));
    var left = tickW + 16, band = (W - left) / N;
    var cats = d.rows.map(function (r) { return wrap(m, r.label, 'cat', band - 10, 2); });
    var lines = Math.max.apply(null, cats.map(function (l) { return l.length; }));
    var top = 32, bottom = 16 + lines * 24, ph = H - top - bottom;
    var y = function (v) { return top + (sc.hi - v) / (sc.hi - sc.lo) * ph; };
    sc.list.forEach(function (v) {
      el('line', { x1: left, x2: W, y1: y(v), y2: y(v), 'class': v === 0 ? 'base' : 'grid' }, svg);
      txt(svg, f(v), left - 14, y(v) + 6, 'tick', 'end');
    });
    var gap = 2, bw = S === 1 ? Math.min(44, band * 0.56) : Math.min(30, (band * 0.74 - gap * (S - 1)) / S);
    var gw = S * bw + (S - 1) * gap;
    // Value labels only where they fit: one series, a label no wider than its band; grouped bars, a smaller
    // label no wider than its own bar plus the gap. Otherwise the axis (and the table) carry the values.
    var widest = function (cls) { var w = 0; d.rows.forEach(function (r) { r.cells.slice(0, S).forEach(function (x) { w = Math.max(w, m(x.text, cls)); }); }); return w; };
    var valCls = S === 1 ? 'val' : 'val sm';
    var labelAll = S === 1 ? widest('val') <= band - 8 : widest('val sm') <= bw + gap - 2;
    var anyKey = c.keyMode && d.rows.some(function (r) { return r.key; });
    d.rows.forEach(function (r, i) {
      var gx = left + band * i + (band - gw) / 2;
      r.cells.slice(0, S).forEach(function (cell, j) {
        if (isNaN(cell.v)) return;
        var x = gx + j * (bw + gap), y0 = y(0), y1 = y(cell.v), up = cell.v >= 0;
        var on = !anyKey || r.key;
        setC(el('path', { d: barPath(x, Math.min(y0, y1), bw, Math.abs(y0 - y1), up ? 'up' : 'down'), 'class': 'mark' }, svg), on ? colour(j) : 'var(--mark-muted)');
        if (labelAll || (anyKey && r.key && S === 1)) txt(svg, cell.text, x + bw / 2, up ? y1 - 10 : y1 + 24, valCls + (on ? '' : ' dim'), 'middle');
      });
      multiline(svg, cats[i], left + band * i + band / 2, H - bottom + 30, 24, 'cat' + (anyKey && !r.key ? ' dim' : ''), 'middle');
    });
  }

  /* ---------- bar (horizontal), and stacked to 100% ---------- */
  function drawBar(c) {
    var svg = c.svg, W = c.W, H = c.H, d = c.data, m = c.measure, S = d.series.length, N = d.rows.length;
    var stacked = c.variant === 4 && S > 1;
    var labelW = Math.min(W * 0.34, Math.max.apply(null, d.rows.map(function (r) { return m(r.label, 'cat'); })));
    var x0 = labelW + 22, band = H / N, gap = 2;
    var anyKey = c.keyMode && d.rows.some(function (r) { return r.key; });
    if (stacked) {
      var pw = W - x0, th = Math.min(40, band * 0.56);
      d.rows.forEach(function (r, i) {
        var total = r.cells.slice(0, S).reduce(function (a, x) { return a + (isNaN(x.v) ? 0 : Math.max(0, x.v)); }, 0) || 1;
        var cy = band * i + band / 2, x = x0;
        multiline(svg, wrap(m, r.label, 'cat', labelW, 2), labelW, cy + 7 - (wrap(m, r.label, 'cat', labelW, 2).length - 1) * 12, 24, 'cat', 'end');
        var segs = r.cells.slice(0, S);
        segs.forEach(function (cell, j) {
          if (isNaN(cell.v) || cell.v <= 0) return;
          var w = cell.v / total * pw, last = j === segs.length - 1;
          var ww = Math.max(1, w - (last ? 0 : gap));
          var p = el('path', { d: j === 0 ? 'M' + x + ',' + (cy - th / 2) + 'h' + ww + 'v' + th + 'h' + (-ww) + 'Z' : (last ? barPath(x, cy - th / 2, ww, th, 'right') : 'M' + x + ',' + (cy - th / 2) + 'h' + ww + 'v' + th + 'h' + (-ww) + 'Z'), 'class': 'mark' }, svg);
          setC(p, colour(j));
          if (m(cell.text, 'val') + 18 <= ww) txt(svg, cell.text, x + ww / 2, cy + 7, 'val in', 'middle').style.fill = onFill(p, c.fig);
          x += w;
        });
      });
      return;
    }
    var vals = [];
    d.rows.forEach(function (r) { r.cells.slice(0, S).forEach(function (x) { if (!isNaN(x.v)) vals.push(x.v); }); });
    var dm = domain(c.fig, vals, true);
    var valW = Math.max.apply(null, d.rows.map(function (r) { return Math.max.apply(null, r.cells.slice(0, S).map(function (x) { return m(x.text, 'val'); })); }));
    var labelAll = S === 1 || N * S <= 10;
    var neg = dm[0] < 0;
    var pw = W - x0 - (labelAll ? valW + 14 : 0) - (neg && labelAll ? valW + 14 : 0);
    var xs = x0 + (neg && labelAll ? valW + 14 : 0);
    var X = function (v) { return xs + (v - dm[0]) / (dm[1] - dm[0]) * pw; };
    var bh = S === 1 ? Math.min(32, band * 0.5) : Math.min(24, (band * 0.72 - gap * (S - 1)) / S);
    var gh = S * bh + (S - 1) * gap;
    d.rows.forEach(function (r, i) {
      var top = band * i + (band - gh) / 2, cy = band * i + band / 2;
      var lab = wrap(m, r.label, 'cat', labelW, 2);
      multiline(svg, lab, labelW, cy + 7 - (lab.length - 1) * 12, 24, 'cat' + (anyKey && !r.key ? ' dim' : ''), 'end');
      r.cells.slice(0, S).forEach(function (cell, j) {
        if (isNaN(cell.v)) return;
        var yb = top + j * (bh + gap), a = X(0), b = X(cell.v), pos = cell.v >= 0, on = !anyKey || r.key;
        setC(el('path', { d: barPath(Math.min(a, b), yb, Math.max(1, Math.abs(b - a)), bh, pos ? 'right' : 'left'), 'class': 'mark' }, svg), on ? colour(j) : 'var(--mark-muted)');
        if (labelAll) txt(svg, cell.text, pos ? b + 12 : b - 12, yb + bh / 2 + 7, 'val' + (on ? '' : ' dim'), pos ? 'start' : 'end');
      });
    });
    el('line', { x1: X(0), x2: X(0), y1: 0, y2: H, 'class': 'base' }, svg);
  }

  /* ---------- line, and small multiples ---------- */
  function drawLine(c) {
    var svg = c.svg, W = c.W, H = c.H, d = c.data, m = c.measure, S = d.series.length, N = d.rows.length;
    var vals = [];
    d.rows.forEach(function (r) { r.cells.slice(0, S).forEach(function (x) { if (!isNaN(x.v)) vals.push(x.v); }); });
    var dm = domain(c.fig, vals, false);
    if (!c.fig.hasAttribute('data-min')) dm[0] = Math.min(0, dm[0]);
    var keyIndex = c.keyMode ? keySeries(d) : null;
    var lastRow = d.rows[N - 1];

    if (c.variant === 4 && S > 1) { smallMultiples(c, dm); return; }

    var sc = scale(dm[0], dm[1], 4), f = formatter(c.fig, sc);
    var tickW = Math.max.apply(null, sc.list.map(function (v) { return m(f(v), 'tick'); }));
    var left = tickW + 16, top = 16, bottom = 40;
    var endLabels = d.series.map(function (s, i) {
      var t = lastRow.cells[i] ? lastRow.cells[i].text : '';
      return S === 1 ? t : s.name + '  ' + t;
    });
    var room = Math.min(W * 0.3, Math.max.apply(null, endLabels.map(function (t) { return m(t, 'end-name'); })) + 34);
    var pw = W - left - room - 12, ph = H - top - bottom;
    var X = function (i) { return left + 12 + (N === 1 ? pw / 2 : i * pw / (N - 1)); };
    var Y = function (v) { return top + (sc.hi - v) / (sc.hi - sc.lo) * ph; };
    sc.list.forEach(function (v) {
      el('line', { x1: left, x2: left + pw + 24, y1: Y(v), y2: Y(v), 'class': v === sc.lo ? 'base' : 'grid' }, svg);
      txt(svg, f(v), left - 14, Y(v) + 6, 'tick', 'end');
    });
    var stepX = N <= 8 ? 1 : Math.ceil(N / 7);
    d.rows.forEach(function (r, i) {
      if (i % stepX === 0 || i === N - 1) txt(svg, r.label, X(i), H - 10, 'tick', N > 1 && i === 0 ? 'start' : (i === N - 1 && N > 1 ? 'end' : 'middle'));
    });
    var order = d.series.map(function (s, i) { return i; });
    if (keyIndex != null) order = order.filter(function (i) { return i !== keyIndex; }).concat([keyIndex]);
    var ends = [];
    order.forEach(function (j) {
      var on = keyIndex == null || keyIndex === j, col = on ? colour(j) : 'var(--mark-muted)';
      var pts = [];
      d.rows.forEach(function (r, i) { var cell = r.cells[j]; if (cell && !isNaN(cell.v)) pts.push([X(i), Y(cell.v)]); });
      if (!pts.length) return;
      var dd = 'M' + pts.map(function (p) { return p[0].toFixed(1) + ',' + p[1].toFixed(1); }).join('L');
      if ((S === 1 || keyIndex === j) && pts.length > 1) {
        setC(el('path', { d: dd + 'L' + pts[pts.length - 1][0] + ',' + Y(sc.lo) + 'L' + pts[0][0] + ',' + Y(sc.lo) + 'Z', 'class': 'area' }, svg), col);
      }
      setC(el('path', { d: dd, 'class': 'line' }, svg), col);
      var last = pts[pts.length - 1];
      setC(el('circle', { cx: last[0], cy: last[1], r: 5, 'class': 'dot' }, svg), col);
      ends.push({ j: j, y: last[1], x: last[0], on: on });
    });
    // End labels: series name and its last value, nudged apart with a short leader when lines converge.
    ends.sort(function (a, b) { return a.y - b.y; });
    var minGap = 26, ly = ends.map(function (e) { return e.y; });
    for (var i = 1; i < ly.length; i++) if (ly[i] - ly[i - 1] < minGap) ly[i] = ly[i - 1] + minGap;
    var over = ly.length ? ly[ly.length - 1] - (top + ph) : 0;
    if (over > 0) ly = ly.map(function (v) { return v - over; });
    ends.forEach(function (e, i) {
      var lx = e.x + 22;
      if (Math.abs(ly[i] - e.y) > 3) el('line', { x1: e.x + 8, y1: e.y, x2: lx - 4, y2: ly[i], 'class': 'lead' }, svg);
      var t = el('text', { x: lx, y: ly[i] + 7, 'class': 'end-name' + (e.on ? '' : ' dim') }, svg);
      if (S === 1) { t.setAttribute('class', 'val'); t.textContent = lastRow.cells[e.j].text; }
      else {
        var a = el('tspan', {}, t); a.textContent = d.series[e.j].name + '  ';
        var b = el('tspan', { 'class': 'val' + (e.on ? '' : ' dim') }, t); b.textContent = lastRow.cells[e.j] ? lastRow.cells[e.j].text : '';
        if (!e.on) t.setAttribute('class', 'end-name cat dim');
      }
    });
  }
  function smallMultiples(c, dm) {
    var svg = c.svg, W = c.W, H = c.H, d = c.data, m = c.measure, S = d.series.length, N = d.rows.length;
    var cols = S === 4 ? 2 : S, rows = S === 4 ? 2 : 1, gx = 40, gy = 26;
    var cw = (W - gx * (cols - 1)) / cols, ch = (H - gy * (rows - 1)) / rows;
    var sc = scale(dm[0], dm[1], 2), f = formatter(c.fig, sc);
    var tickW = Math.max.apply(null, sc.list.map(function (v) { return m(f(v), 'tick'); }));
    var head = 58, foot = 30;
    d.series.forEach(function (s, j) {
      var ox = (j % cols) * (cw + gx), oy = Math.floor(j / cols) * (ch + gy);
      var left = ox + tickW + 14, pw = cw - tickW - 14 - 16, top = oy + head, ph = ch - head - foot;
      var X = function (i) { return left + 8 + (N === 1 ? pw / 2 : i * (pw - 16) / (N - 1)); };
      var Y = function (v) { return top + (sc.hi - v) / (sc.hi - sc.lo) * ph; };
      txt(svg, s.name, ox, oy + 22, 'end-name');
      var last = d.rows[N - 1].cells[j];
      if (last) { var bt = txt(svg, last.text, ox + cw, oy + 40, 'big', 'end'); bt.style.fontSize = '40px'; }
      sc.list.forEach(function (v) {
        el('line', { x1: left, x2: ox + cw, y1: Y(v), y2: Y(v), 'class': v === sc.lo ? 'base' : 'grid' }, svg);
        txt(svg, f(v), left - 12, Y(v) + 6, 'tick', 'end');
      });
      txt(svg, d.rows[0].label, X(0), oy + ch - 4, 'tick', 'start');
      if (N > 1) txt(svg, d.rows[N - 1].label, X(N - 1), oy + ch - 4, 'tick', 'end');
      var pts = [];
      d.rows.forEach(function (r, i) { var cell = r.cells[j]; if (cell && !isNaN(cell.v)) pts.push([X(i), Y(cell.v)]); });
      if (!pts.length) return;
      var dd = 'M' + pts.map(function (p) { return p[0].toFixed(1) + ',' + p[1].toFixed(1); }).join('L');
      setC(el('path', { d: dd + 'L' + pts[pts.length - 1][0] + ',' + Y(sc.lo) + 'L' + pts[0][0] + ',' + Y(sc.lo) + 'Z', 'class': 'area' }, svg), colour(j));
      setC(el('path', { d: dd, 'class': 'line' }, svg), colour(j));
      var p = pts[pts.length - 1];
      setC(el('circle', { cx: p[0], cy: p[1], r: 5, 'class': 'dot' }, svg), colour(j));
    });
  }

  /* ---------- pie and donut ---------- */
  function arc(cx, cy, r, r0, a0, a1) {
    var large = a1 - a0 > Math.PI ? 1 : 0;
    var p = function (rr, a) { return (cx + rr * Math.cos(a)).toFixed(2) + ',' + (cy + rr * Math.sin(a)).toFixed(2); };
    if (a1 - a0 >= Math.PI * 2 - 1e-6) a1 = a0 + Math.PI * 2 - 1e-4;
    if (!r0) return 'M' + cx + ',' + cy + 'L' + p(r, a0) + 'A' + r + ',' + r + ' 0 ' + large + ' 1 ' + p(r, a1) + 'Z';
    return 'M' + p(r, a0) + 'A' + r + ',' + r + ' 0 ' + large + ' 1 ' + p(r, a1) + 'L' + p(r0, a1) + 'A' + r0 + ',' + r0 + ' 0 ' + large + ' 0 ' + p(r0, a0) + 'Z';
  }
  function drawPie(c, donut) {
    var svg = c.svg, W = c.W, H = c.H, d = c.data, m = c.measure;
    var rows = d.rows.slice(0, MAX_SERIES);
    var anyKey = c.keyMode && rows.some(function (r) { return r.key; });
    var half = donut && c.variant === 4, two = !donut && c.variant === 4 && d.series.length > 1;
    var wholes = two ? 2 : 1;
    for (var w = 0; w < wholes; w++) {
      var cx, cy, r, a0 = -Math.PI / 2, span = Math.PI * 2;
      if (two) { r = Math.min(W / 4 - 26, (H - 50) / 2); cx = W / 4 + w * W / 2; cy = (H - 50) / 2 + 2; }
      else if (half) { r = Math.min(W / 2, H) - 4; cx = W / 2; cy = H - 2; a0 = Math.PI; span = Math.PI; }
      else { r = Math.min(W, H) / 2 - 3; cx = W / 2; cy = H / 2; }
      var r0 = donut ? r * (half ? 0.58 : 0.6) : 0;
      var total = rows.reduce(function (a, row) { var x = row.cells[w]; return a + (x && !isNaN(x.v) ? Math.max(0, x.v) : 0); }, 0) || 1;
      var a = a0;
      rows.forEach(function (row, i) {
        var cell = row.cells[w];
        if (!cell || isNaN(cell.v) || cell.v <= 0) return;
        var b = a + cell.v / total * span;
        setC(el('path', { d: arc(cx, cy, r, r0, a, b), 'class': 'slice' }, svg), anyKey && !row.key ? 'var(--mark-muted)' : colour(i));
        a = b;
      });
      if (two) txt(svg, d.series[w].name, cx, cy + r + 38, 'end-name', 'middle');
      if (w === 0) c.center = { x: cx, y: half ? cy - 10 : cy };
    }
    // Centre text: authored .chart-center, or for variant-3 the key slice's own value and label.
    var center = c.fig.querySelector('.chart-center');
    if (!center && donut && anyKey) {
      var k = rows.filter(function (r) { return r.key; })[0];
      center = document.createElement('p');
      center.className = 'chart-center';
      center.setAttribute('data-auto', '');
      var b1 = document.createElement('b'); b1.textContent = k.cells[0].text;
      var s1 = document.createElement('span'); s1.textContent = k.label;
      center.appendChild(b1); center.appendChild(s1);
    }
    if (center && donut) {
      c.plot.appendChild(center);
      center.style.left = c.center.x + 'px';
      center.style.top = c.center.y + 'px';
    }
  }

  function variantOf(fig) {
    var s = fig.closest('.slide'), m = s && s.className.match(/\bvariant-(\d)\b/);
    return m ? +m[1] : 1;
  }
  function keySeries(d) { var k = 0; d.series.forEach(function (s, i) { if (s.key) k = i; }); return k; }
  function keyRow(d) { return d.rows.filter(function (r) { return r.key; })[0] || null; }
  /* Legend and callout first: they take room from the plot, so they exist before the plot is measured. */
  function prepare(fig, type, variant, d) {
    var S = d.series.length, key = variant === 3, k = keyRow(d), last = d.rows[d.rows.length - 1];
    var multiples = type === 'line' && variant === 4 && S > 1;
    if (type === 'column' || type === 'bar' || (type === 'line' && !multiples)) {
      legend(fig, d, { line: type === 'line', keyIndex: type === 'line' && key ? keySeries(d) : null });
    } else legend(fig, { series: [] }, {});
    if (key && (type === 'column' || type === 'bar' || type === 'pie') && k && !(type === 'bar' && variant === 4)) {
      callout(fig, k.cells[0].text, k.label + (type === 'column' && S > 1 ? ' · ' + d.series[0].name : ''));
    } else if (key && type === 'line') {
      var j = keySeries(d);
      callout(fig, last.cells[j] ? last.cells[j].text : '', (S > 1 ? d.series[j].name + ' · ' : '') + last.label);
    } else callout(fig, null);
  }
  function drawOne(fig) {
    var data = readTable(fig);
    if (!data || !data.rows.length || !data.series.length) return;
    var type = fig.getAttribute('data-chart'), variant = variantOf(fig);
    var plot = fig.querySelector(':scope > .chart-plot');
    if (!plot) {
      plot = document.createElement('div');
      plot.className = 'chart-plot';
      plot.setAttribute('aria-hidden', 'true');
      fig.insertBefore(plot, fig.querySelector(':scope > table') || null);
      prepare(fig, type, variant, data);
    }
    var keep = plot.querySelector('.chart-center');
    if (keep && keep.hasAttribute('data-auto')) { keep.remove(); keep = null; }
    if (keep) fig.appendChild(keep);
    plot.textContent = '';
    fig.classList.add('is-drawn');
    var W = plot.clientWidth, H = plot.clientHeight;
    if (W < 40 || H < 40) return;
    var svg = el('svg', { viewBox: '0 0 ' + W + ' ' + H, width: W, height: H, focusable: 'false' }, plot);
    var c = { fig: fig, plot: plot, svg: svg, W: W, H: H, data: data, measure: makeMeasure(svg), variant: variant, keyMode: variant === 3 };
    if (type === 'column') drawColumn(c);
    else if (type === 'bar') drawBar(c);
    else if (type === 'line') drawLine(c);
    else if (type === 'pie') drawPie(c, false);
    else if (type === 'donut') drawPie(c, true);
    c.measure.done();
  }

  var observer = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(function (entries) {
    entries.forEach(function (e) {
      var fig = e.target.closest('figure.chart'), svg = e.target.querySelector('svg');
      if (!svg || +svg.getAttribute('width') !== Math.round(e.contentRect.width) || +svg.getAttribute('height') !== Math.round(e.contentRect.height)) drawOne(fig);
    });
  }) : null;

  function draw(root) {
    (root || document).querySelectorAll('figure.chart[data-chart]').forEach(function (fig) {
      drawOne(fig);
      var plot = fig.querySelector(':scope > .chart-plot');
      if (observer && plot && !plot.__observed) { plot.__observed = true; observer.observe(plot); }
    });
  }

  window.SlideCharts = { draw: draw, parse: parseNum };
  // A look change (data-theme / data-look / data-deck-theme on <html>) can change which label colour reads best: redraw.
  if (typeof MutationObserver !== 'undefined') new MutationObserver(function () { draw(document); })
    .observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'data-look', 'data-deck-theme', 'class'] });
  function start() { draw(document); }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start); else start();
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(start);
})();
