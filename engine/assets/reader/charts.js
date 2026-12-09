/* Draw only checked chart descriptions. The finding and table are server HTML. */
(() => {
  'use strict';
  const readerRowHeight = 34;
  const chartPadding = 4;
  const styles = JSON.parse(document.getElementById('distill-chart-styles').textContent);

  function drawingStyle(slide) {
    const look = slide ? document.documentElement.dataset.look : '';
    return {...styles.neutral, ...styles.looks[look]};
  }

  function pattern(style, index, token) {
    if (!style.patterns) return undefined;
    return {
      symbol: 'rect', dashArrayX: [1, 0], dashArrayY: [2 + index % 4, 5],
      rotation: index % 2 ? -Math.PI / 4 : Math.PI / 4, color: token('--surface'),
    };
  }

  function element(tag, className, parent, text) {
    const node = document.createElement(tag);
    node.className = className;
    if (text !== undefined) node.textContent = text;
    parent.append(node);
    return node;
  }

  function showReadout(readout, canvas, text, y) {
    readout.textContent = text;
    readout.hidden = false;
    const height = readout.offsetHeight;
    readout.style.top = Math.max(0, Math.min(y, canvas.clientHeight - height)) + 'px';
  }

  function rankedBars(root, spec) {
    const slide = root.dataset.chartMode === 'slide';
    const panels = root.querySelector('.chart-panels');
    const order = spec.categories.map((_, index) => index)
      .sort((a, b) => spec.series[0].values[b].value - spec.series[0].values[a].value);
    const values = spec.series.flatMap(series => series.values.map(mark => mark.value));
    const scale = Math.max(...values.map(Math.abs)) || 1;
    const min = Math.min(0, ...values) / scale;
    const max = Math.max(0, ...values) / scale || (min === 0 ? 1 : 0);
    const categories = order.map(index => spec.categories[index]);
    const rowHeight = slide ? Math.max(readerRowHeight, Math.floor(384 / categories.length)) : readerRowHeight;
    const plots = spec.series.map((series, index) => {
      const panel = element('section', 'chart-panel', panels);
      if (spec.series.length > 1) element('h3', 'chart-series-label', panel, series.label);
      const plot = element('div', 'chart-plot', panel);
      const canvas = element('div', 'chart-svg', plot);
      canvas.style.height = (categories.length * rowHeight + 2 * chartPadding) + 'px';
      const marks = order.map(index => series.values[index]);
      if (slide) return {series, index, canvas, marks, instance: null};
      canvas.setAttribute('aria-hidden', 'true');
      const controls = element('div', 'chart-mark-controls', plot);
      const readout = element('output', 'chart-readout', plot);
      readout.hidden = true;
      marks.forEach((mark, index) => {
        const label = (spec.series.length > 1 ? series.label + ' · ' : '') +
          categories[index] + ' — ' + mark.display;
        const button = element('button', 'chart-mark', controls);
        button.type = 'button';
        button.setAttribute('aria-label', label);
        const reveal = () => showReadout(readout, canvas, label, chartPadding + index * rowHeight);
        for (const event of ['pointerenter', 'focus', 'click']) button.addEventListener(event, reveal);
      });
      return {series, index, canvas, marks, instance: null};
    });

    const measure = slide ? document.createElement('canvas').getContext('2d') : null;
    const oneLine = text => [text];
    const numberAndUnit = text => {
      const at = text.indexOf(' ');
      return at > 0 ? [text.slice(0, at), text.slice(at + 1)] : [text];
    };
    function draw() {
      if (!root.clientWidth) return;
      const narrow = root.clientWidth < 500;
      root.dataset.layout = narrow ? 'narrow' : 'wide';
      const {style, numeric, label, token, fontSize, textStyle, color, outline} = chartContext(root, spec);
      // Measure each value label with the weight it is drawn with: a highlighted bar's label is bold.
      const labelSize = (text, highlighted) => {
        measure.font = (highlighted ? 700 : label.fontWeight) + ' ' + fontSize + 'px ' + textStyle.fontFamily;
        return measure.measureText(text).width;
      };
      for (const plot of plots) {
        const {canvas, marks, series, index} = plot;
        const width = canvas.clientWidth;
        if (!width) continue;
        const left = Math.floor(Math.min(width * (narrow ? .4 : .34), narrow ? 125 : 215));
        const highlightedAt = i => spec.highlight === series.label || spec.highlight === categories[i];
        const widest = lines => measure ? Math.ceil(Math.max(...marks.map((mark, i) =>
          Math.max(...lines(mark.display).map(text => labelSize(text, highlightedAt(i))))))) : 0;
        const most = Math.floor(width * .58);
        // On a narrow slide a value label that cannot keep one line breaks after
        // the number ("41.200" over "lượt khách"), when the rows have room for two lines.
        const wrapValues = slide && widest(oneLine) + 12 > most && rowHeight >= 2 * (fontSize + 4);
        const lines = wrapValues ? numberAndUnit : oneLine;
        const right = Math.min(widest(lines) + 12, most);
        if (!plot.instance) {
          plot.instance = echarts.init(canvas, null, {renderer: 'svg'});
        } else {
          plot.instance.resize();
        }
        plot.instance.setOption({
          animation: false,
          textStyle,
          grid: {left, right, top: chartPadding, bottom: chartPadding, outerBoundsMode: 'none'},
          xAxis: {...numeric, name: '', min, max, show: slide && numeric.splitLine.show,
            axisLabel: {show: false}, axisLine: {show: false}},
          yAxis: {
            type: 'category', data: categories, inverse: true,
            axisTick: {show: false}, axisLine: {lineStyle: {color: token('--line')}},
            axisLabel: {...label, interval: 0, width: left - 12, overflow: 'truncate'},
          },
          series: [{
            type: 'bar', silent: true, barWidth: slide ? Math.min(style.bar_width * .6, rowHeight - 10) : narrow ? 15 : 21,
            label: {
              ...label, show: slide, position: 'right', distance: 6,
              ...(wrapValues ? {lineHeight: fontSize + 4} : {}),
              formatter: ({dataIndex}) => lines(marks[dataIndex].display).join('\n'),
            },
            data: marks.map((mark, i) => {
              const highlighted = highlightedAt(i);
              return {
                value: mark.value / scale,
                itemStyle: {
                  color: color(index),
                  opacity: mark.illustrative ? .55 : 1,
                  borderRadius: style.radius,
                  decal: pattern(style, index, token),
                  ...(highlighted ? outline : {}),
                },
                ...(highlighted ? {label: {fontWeight: 700}} : {}),
              };
            }),
          }],
        }, {notMerge: true});
      }
    }

    watchChart(root, draw, slide);
  }


  function watchChart(root, draw, slide) {
    new ResizeObserver(draw).observe(root);
    new MutationObserver(draw).observe(document.documentElement, {
      attributes: true, attributeFilter: ['data-theme', 'data-look'],
    });
    matchMedia('print').addEventListener('change', draw);
    if (slide) {
      addEventListener('beforeprint', draw);
      document.fonts.ready.then(draw);
    }
    draw();
  }

  const numberReference = index => String(index + 1);
  const seriesReference = index => 'ABCD'[index];
  const textMeasure = document.createElement('canvas').getContext('2d');

  function chartContext(root, spec, width = root.clientWidth, valueGrid = false) {
    const slide = root.dataset.chartMode === 'slide';
    const narrow = !slide && root.clientWidth < 500;
    const style = drawingStyle(slide);
    const css = getComputedStyle(root);
    const token = name => css.getPropertyValue(name).trim();
    const fontSize = slide ? style.slide_text : narrow ? 12 : 14;
    const label = {fontSize, color: token('--ink'), fontWeight: style.label_mode === 'bold' ? 700 : 400};
    const font = label.fontWeight + ' ' + fontSize + 'px ' + css.fontFamily;
    const measure = text => {
      textMeasure.font = font;
      return textMeasure.measureText(text).width;
    };
    const fit = (text, available) => {
      if (measure(text) <= available) return text;
      const chars = Array.from(text);
      while (chars.length && measure(chars.join('') + '…') > available) chars.pop();
      return chars.join('').trimEnd() + '…';
    };
    // Break at spaces into at most `lines` lines; only the last line can end in "…".
    const wrap = (text, available, lines) => {
      const words = text.split(' ');
      const rows = [];
      while (words.length && rows.length < lines - 1) {
        let row = words.shift();
        while (words.length && measure(row + ' ' + words[0]) <= available) row += ' ' + words.shift();
        rows.push(row);
      }
      if (words.length) rows.push(words.join(' '));
      return rows.map(row => fit(row, available)).join('\n');
    };
    // A mark always keeps its series or category colour, so the key stays true.
    // A highlight adds weight instead: an ink outline, a bold label, a thicker line.
    const color = index => index < 5 ? token('--fig-' + (index + 1)) : token('--muted');
    const outline = {borderColor: token('--ink'), borderWidth: slide ? 3 : 2};
    const axisLine = {show: true, lineStyle: {color: token('--line'), width: style.patterns ? 2 : 1}};
    const gridLines = {
      show: style.grid === 'full' || style.grid === 'soft',
      lineStyle: {color: token('--line'), opacity: style.grid === 'soft' ? .68 : 1},
    };
    const unit = spec.series[0].unit;
    const inset = style.density === 'roomy' ? 23 : style.density === 'dense' ? -12 : 0;
    const grid = {left: narrow ? 46 : 70 + inset, right: narrow ? 24 : valueGrid ? 36 : 78 + inset,
      top: 38 + inset, bottom: 42, outerBoundsMode: 'none'};
    const compactNumber = new Intl.NumberFormat(document.documentElement.lang, {notation: 'compact', maximumFractionDigits: 1});
    const largeScale = spec.series.some(item => item.values.some(mark => Math.abs(mark.value) >= 100000));
    // A Vietnamese piece writes "4,5" and "41.200"; other languages keep the library's own ticks.
    const localNumber = document.documentElement.lang === 'vi'
      ? new Intl.NumberFormat('vi', {maximumFractionDigits: 10}) : null;
    const plainNumber = localNumber ? value => localNumber.format(value) : undefined;
    const numeric = {
      type: 'value', axisLine: {...axisLine, onZero: false}, axisTick: {show: false},
      axisLabel: {...label, show: !spec.series.some(item => item.values.some(mark => mark.illustrative)),
        formatter: style.percent_axis && unit === '%' ? value => (localNumber ? localNumber.format(value) : value) + '%'
          : largeScale ? value => compactNumber.format(value) : plainNumber},
      name: style.axis_titles ? unit : '', nameTextStyle: label,
      splitLine: gridLines,
    };
    const category = (names, left = null, references = numberReference) => {
      const vertical = left !== null;
      const slot = (width - grid.left - grid.right) / names.length;
      const available = vertical ? left - 12 : Math.min(110, Math.max(16, slot - 8));
      const axisLabels = valueGrid || (!vertical && slot < 44 && names.some(name => measure(name) > available))
        ? (_, index) => references(index) : name => fit(name, available);
      return {
        type: 'category', data: names, axisLine: {...axisLine, onZero: false}, axisTick: {show: false},
        axisLabel: {...label, margin: 10, formatter: axisLabels,
          interval: vertical ? 0 : Math.max(0, Math.ceil(25 / slot) - 1)},
      };
    };
    return {
      spec, slide, narrow, style, token, fontSize, label, color, outline, category, numeric, fit, wrap, measure, width, valueGrid, grid,
      textStyle: {...label, fontFamily: css.fontFamily},
    };
  }

  function fillStyle(context, index, highlighted, illustrative) {
    const {style, color, token, outline} = context;
    return {color: color(index), opacity: illustrative ? .55 : 1,
      borderRadius: style.radius, decal: pattern(style, index, token), ...(highlighted ? outline : {})};
  }

  // The value label of a highlighted mark is bold.
  const strongLabel = highlighted => highlighted ? {label: {fontWeight: 700}} : {};

  function markData(context, series, seriesIndex, mark, categoryIndex, seriesHighlight = true) {
    const {spec} = context;
    const category = spec.categories[categoryIndex];
    const name = spec.series.length === 1 ? category : category + ' \u00b7 ' + series.label;
    const highlighted = category === spec.highlight || (seriesHighlight && series.label === spec.highlight);
    return {
      value: mark.value, display: mark.display, readout: name + ' \u00b7 ' + mark.display,
      seriesLabel: spec.series.length > 1 ? series.label : '',
      highlighted,
      itemStyle: fillStyle(context, seriesIndex, highlighted, mark.illustrative),
      ...strongLabel(highlighted),
    };
  }

  function markLabel(context, position, show = context.slide) {
    return {...context.label, show: show && !context.valueGrid, position, lineHeight: context.fontSize + 4, formatter: ({data}) => {
      const direct = context.style.label_mode === 'direct';
      return direct && data.seriesLabel ? data.seriesLabel + '\n' + data.display : data.display;
    }};
  }

  function luminance(color) {
    const rgb = color.match(/^#([\da-f]{2})([\da-f]{2})([\da-f]{2})$/i)?.slice(1);
    if (!rgb) return 0;
    const channels = rgb.map(channel => parseInt(channel, 16) / 255)
      .map(channel => channel <= .04045 ? channel / 12.92 : ((channel + .055) / 1.055) ** 2.4);
    return channels[0] * .2126 + channels[1] * .7152 + channels[2] * .0722;
  }

  function insideLabel(context, color) {
    const {token, style} = context;
    if (style.patterns) {
      return {color: token('--ink'), backgroundColor: token('--surface'), padding: [1, 3]};
    }
    const surface = token('--surface');
    const ink = token('--ink');
    const fill = luminance(color);
    const contrast = color => {
      const text = luminance(color);
      return (Math.max(fill, text) + .05) / (Math.min(fill, text) + .05);
    };
    return {color: contrast(surface) >= contrast(ink) ? surface : ink};
  }

  function columns(context, stack) {
    const {spec, category, numeric, grid, style} = context;
    return {
      grid, xAxis: category(spec.categories), yAxis: numeric,
      series: spec.series.map((item, index) => ({
        name: item.label, type: 'bar', stack, barMaxWidth: style.bar_width,
        label: markLabel(context, stack ? 'inside' : 'top'),
        data: item.values.map((mark, i) => {
          const data = markData(context, item, index, mark, i);
          if (stack) data.label = {...data.label, ...insideLabel(context, data.itemStyle.color)};
          return data;
        }),
      })),
    };
  }

  function groupedColumns(context) { return columns(context); }
  function stackedColumns(context) { return columns(context, 'whole'); }

  function timeSeries(context, fill) {
    const {spec, category, numeric, grid, color, narrow, style} = context;
    return {
      grid, xAxis: {...category(spec.categories), boundaryGap: true}, yAxis: {...numeric, scale: !fill},
      series: spec.series.map((item, index) => ({
        name: item.label, type: 'line', symbol: ['circle', 'rect', 'diamond', 'triangle'][index],
        // Thinned axis labels must not hide the marks a reader hovers or taps.
        showAllSymbol: true,
        symbolSize: narrow ? 11 : style.density === 'dense' ? 11 : 14,
        // A highlighted series is drawn thicker; a highlighted category outlines its points.
        lineStyle: {color: color(index), width: style.line_width * (item.label === spec.highlight ? 1.6 : 1),
          type: style.patterns ? ['solid', 'dashed', 'dotted', [7, 3, 2, 3]][index] : 'solid'},
        itemStyle: {color: color(index)},
        areaStyle: fill ? {opacity: .18} : undefined,
        label: markLabel(context, index % 2 ? 'bottom' : 'top'),
        data: item.values.map((mark, i) => ({
          ...markData(context, item, index, mark, i, false),
          ...strongLabel(spec.categories[i] === spec.highlight || item.label === spec.highlight),
        })),
      })),
    };
  }

  function line(context) { return timeSeries(context, false); }
  function area(context) { return timeSeries(context, true); }

  function beforeAndAfter(context) {
    const {spec, numeric, category, grid, color, token, narrow, style, measure, wrap, width, fontSize} = context;
    // The names get the room they need, up to about a third of the width; a
    // name that still does not fit breaks onto more lines when the rows are few
    // (a third line only on a phone with one to three rows).
    const least = narrow ? 68 : 130;
    const most = Math.max(least, Math.floor(width * (narrow ? .4 : .34)));
    const left = Math.min(most, Math.max(least, Math.ceil(Math.max(...spec.categories.map(measure))) + 12));
    const lines = spec.categories.length > 5 ? 1 : narrow && spec.categories.length <= 3 ? 3 : 2;
    const names = category(spec.categories, left);
    const axes = {
      grid: {...grid, left, right: narrow ? 20 : 100},
      xAxis: {...numeric, scale: true},
      yAxis: {...names, inverse: true, axisLabel: {...names.axisLabel, lineHeight: fontSize + 4,
        formatter: name => wrap(name, left - 12, lines)}},
    };
    const connectors = spec.categories.map((_, i) => ({
      type: 'line', silent: true, symbol: 'none', lineStyle: {color: token('--muted'), width: style.line_width},
      data: spec.series.map(item => [item.values[i].value, i]).sort((a, b) => a[0] - b[0]),
    }));
    const moments = spec.series.map((item, index) => ({
      name: item.label, type: 'scatter', symbol: index ? 'diamond' : 'circle',
      symbolSize: narrow ? 13 : 17, itemStyle: {color: color(index)},
      label: markLabel(context, index ? 'top' : 'bottom'),
      data: item.values.map((mark, i) => ({
        ...markData(context, item, index, mark, i), value: [mark.value, i],
      })),
    }));
    return {...axes, series: [...connectors, ...moments]};
  }

  function waterfall(context) {
    const {spec, category, numeric, grid, style} = context;
    const item = spec.series[0];
    let running = 0;
    const bases = [];
    const slabs = item.values.map((mark, i) => {
      const total = i === 0 || i === item.values.length - 1;
      const from = total ? 0 : running;
      const to = from + mark.value;
      running = to;
      bases.push(Math.min(from, to));
      return {...markData(context, item, mark.value < 0 ? 1 : 0, mark, i), value: Math.abs(to - from)};
    });
    return {
      grid, xAxis: category(spec.categories), yAxis: numeric,
      series: [
        {type: 'bar', stack: 'steps', stackStrategy: 'all', data: bases, silent: true,
          itemStyle: {color: 'transparent'}, emphasis: {disabled: true}},
        {type: 'bar', stack: 'steps', stackStrategy: 'all', data: slabs,
          barMaxWidth: style.bar_width + 21, label: markLabel(context, 'top')},
      ],
    };
  }

  function percent(share) {
    return (share * 100).toLocaleString(document.documentElement.lang, {maximumFractionDigits: 1}) + '%';
  }

  function roundShare(context, ring) {
    const {spec, label, narrow, token, style, fontSize, fit, width} = context;
    const [item] = spec.series;
    const total = item.values.reduce((sum, mark) => sum + mark.value, 0);
    const allStated = item.values.every(mark => !mark.illustrative);
    const data = item.values.map((mark, i) => {
      const name = spec.categories[i];
      const share = allStated ? percent(mark.value / total) : '';
      const valueLabel = share && share !== mark.display ? mark.display + ' \u00b7 ' + share : mark.display;
      const highlighted = name === spec.highlight || item.label === spec.highlight;
      return {
        name, value: mark.value, display: valueLabel, readout: name + ' \u00b7 ' + valueLabel,
        itemStyle: fillStyle(context, i, highlighted, mark.illustrative), ...strongLabel(highlighted),
      };
    });
    const featured = item.values[spec.categories.indexOf(spec.highlight)] ??
      item.values.filter(mark => !mark.illustrative)
        .reduce((largest, mark) => !largest || mark.value > largest.value ? mark : largest, null);
    return {
      series: [{
        type: 'pie', radius: [ring ? (narrow ? '26%' : style.patterns ? '32%' : '37%') : 0, narrow ? '51%' : '73%'],
        avoidLabelOverlap: true, minShowLabelAngle: 0, data,
        label: {...label, show: true, alignTo: 'edge', edgeDistance: narrow ? 4 : 14,
          lineHeight: fontSize + 5,
          formatter: ({data}) => fit(data.name, Math.min(230, width * .24)) + '\n' + data.display},
        labelLine: {length: narrow ? 5 : 15, length2: narrow ? 5 : 14,
          lineStyle: {color: token('--muted'), width: style.patterns ? 2 : 1}},
      }],
      centerLabel: ring && featured && !featured.illustrative ? featured.display : undefined,
    };
  }

  function pie(context) { return roundShare(context, false); }
  function donut(context) { return roundShare(context, true); }

  function shareBar(context) {
    const {spec, category, numeric, grid, style, narrow} = context;
    const totals = spec.series.map(item => item.values.reduce((sum, mark) => sum + mark.value, 0));
    return {
      // The right margin holds half of the centred "100%" end label.
      grid: {...grid, left: narrow ? 58 : 130, right: narrow ? 22 : 28},
      xAxis: {...numeric, min: 0, max: 1, axisLabel: {...numeric.axisLabel, formatter: percent}},
      yAxis: {...category(spec.series.map(item => item.label), narrow ? 58 : 130, seriesReference), inverse: true},
      series: spec.categories.map((name, index) => ({
        name, type: 'bar', stack: 'share', barMaxWidth: Math.min(67, style.bar_width),
        label: markLabel(context, 'inside'),
        data: spec.series.map((item, i) => {
          const mark = item.values[index];
          const value = mark.value / totals[i];
          const share = item.values.every(point => !point.illustrative) ? percent(value) : '';
          const highlighted = item.label === spec.highlight || name === spec.highlight;
          const itemStyle = fillStyle(context, index, highlighted, mark.illustrative);
          return {
            value, display: mark.display,
            readout: item.label + ' \u00b7 ' + name + ' \u00b7 ' + mark.display +
              (share && share !== mark.display ? ' \u00b7 ' + share : ''),
            seriesLabel: style.legend ? '' : name,
            itemStyle, label: {...strongLabel(highlighted).label, ...insideLabel(context, itemStyle.color)},
          };
        }),
      })),
    };
  }

  function scatter(context) {
    const {spec, numeric, grid, label, narrow, style, fit, valueGrid} = context;
    const [x, y, size] = spec.series;
    const maxSize = Math.max(1, ...(size?.values.map(mark => mark.value) ?? []));
    const diameter = value => size ? 12 + Math.sqrt(value[2] / maxSize) * 25 : style.density === 'dense' ? 12 : 16;
    const axisName = item => {
      const unit = item.unit ? ' (' + item.unit + ')' : '';
      return fit(item.label, Math.min(185, context.width * .61) - context.measure(unit)) + unit;
    };
    const padding = ({min, max}) => (max - min || Math.abs(max) || 1) * .08;
    const axis = (item, nameGap) => ({
      ...numeric, scale: true, name: axisName(item), nameLocation: 'middle', nameGap,
      nameTextStyle: label,
      axisLabel: {...numeric.axisLabel, showMinLabel: false, showMaxLabel: false},
      min: range => range.min - padding(range),
      max: range => range.max + padding(range),
    });
    return {
      grid: {...grid, left: narrow ? 73 : 101, top: context.slide ? 66 : grid.top, bottom: 61},
      xAxis: axis(x, 35), yAxis: axis(y, narrow ? 52 : 64),
      series: [{
        type: 'scatter', symbolSize: diameter,
        label: valueGrid ? {...label, show: true, position: 'top', formatter: ({dataIndex}) => numberReference(dataIndex)}
          : {...markLabel(context, 'top'), lineHeight: context.fontSize + 4},
        labelLayout: {moveOverlap: 'shiftY'},
        data: spec.categories.map((category, i) => {
          const parts = spec.series.map(item => item.values[i]);
          return {
            value: parts.map(mark => mark.value),
            display: category + '\n' + parts.map(mark => mark.display).join(' \u00b7 '),
            readout: category + ' \u00b7 ' + spec.series.map((item, j) => item.label + ' ' + parts[j].display).join(' \u00b7 '),
            itemStyle: fillStyle(context, 0, category === spec.highlight, parts.some(mark => mark.illustrative)),
            ...strongLabel(category === spec.highlight),
          };
        }),
      }],
    };
  }

  // When direct labels cannot fit, retain every exact value alongside the
  // plot. The reference numbers follow the source category order.
  function needsValueGrid(context) {
    const {slide, spec, width, grid, measure} = context;
    if (!slide) return false;
    if (spec.form === 'scatter') {
      return spec.categories.length > 8 || spec.categories.some(name => measure(name) > 235);
    }
    if (spec.form === 'share_bar') {
      return spec.series.some(item => {
        const total = item.values.reduce((sum, mark) => sum + mark.value, 0);
        return item.values.some(mark => measure(mark.display) + 6 > (width - 158) * mark.value / total);
      });
    }
    if (!['grouped_column', 'stacked_column', 'line', 'area', 'waterfall'].includes(spec.form)) return false;
    const groupWidth = (width - grid.left - grid.right) / spec.categories.length;
    const slot = spec.form === 'grouped_column' ? groupWidth / spec.series.length : groupWidth;
    return spec.series.some(item => item.values.some(mark => measure(mark.display) + 8 > slot))
      || spec.categories.length * spec.series.length > 24;
  }

  function bareValue(mark, unit) {
    if (!unit || mark.illustrative) return mark.display;
    if (mark.display.endsWith(unit)) return mark.display.slice(0, -unit.length).trim();
    if (mark.display.startsWith(unit)) return mark.display.slice(unit.length).trim();
    return mark.display;
  }

  function slideValues(holder, spec) {
    const vi = document.documentElement.lang === 'vi';
    const units = [...new Set(spec.series.map(item => item.unit))];
    const table = element('table', 'chart-compact-table', holder);
    element('caption', '', table, (vi ? 'Số liệu' : 'Values') + (units.length === 1 && units[0] ? ' · ' + units[0] : ''));
    const head = element('tr', '', element('thead', '', table));
    element('th', '', head, '#').scope = 'col';
    spec.series.forEach((series, i) => {
      const text = seriesReference(i) + (units.length > 1 && series.unit ? ' · ' + series.unit : '');
      const cell = element('th', '', head, text);
      cell.scope = 'col';
      cell.title = series.label;
    });
    const body = element('tbody', '', table);
    spec.categories.forEach((category, i) => {
      const row = element('tr', '', body);
      const ref = element('th', '', row, numberReference(i));
      ref.scope = 'row';
      ref.title = category;
      for (const item of spec.series) {
        const cell = element('td', '', row, bareValue(item.values[i], item.unit));
        cell.title = item.values[i].display;
      }
    });
  }

  function nearestBubble(instance, points, event, fallback) {
    if (!Number.isFinite(event?.offsetX) || !Number.isFinite(event?.offsetY)) return fallback;
    let distance = Infinity;
    let matches = [];
    for (const point of points) {
      const [x, y] = instance.convertToPixel({seriesIndex: 0}, point.value.slice(0, 2));
      const next = Math.hypot(event.offsetX - x, event.offsetY - y);
      if (next < distance - .01) {
        matches = [point.readout];
        distance = next;
      } else if (Math.abs(next - distance) <= .01) {
        matches.push(point.readout);
      }
    }
    return matches.length ? matches.join('\n') : fallback;
  }

  function drawForm(root, spec, builder) {
    const slide = root.dataset.chartMode === 'slide';
    const panels = root.querySelector('.chart-panels');
    const panel = element('section', 'chart-panel', panels);
    const seriesKey = element('div', 'chart-key', panel);
    const plot = element('div', 'chart-plot', panel);
    const canvas = element('div', 'chart-svg chart-svg-form', plot);
    const valueTable = slide ? element('div', 'chart-slide-values', panel) : null;
    const center = element('span', 'chart-center', plot);
    center.hidden = true;
    const readout = slide ? null : element('output', 'chart-readout', plot);
    if (readout) readout.hidden = true;
    const keys = spec.form === 'share_bar' ? spec.categories
      : spec.form !== 'scatter' && spec.series.length > 1 ? spec.series.map(item => item.label) : [];
    let instance;
    let bubbles = [];
    function draw() {
      if (!root.clientWidth) return;
      const valueGrid = needsValueGrid(chartContext(root, spec));
      root.toggleAttribute('data-value-grid', valueGrid);
      if (valueTable) {
        valueTable.hidden = !valueGrid;
        if (valueGrid && !valueTable.firstChild) slideValues(valueTable, spec);
      }
      const context = chartContext(root, spec, canvas.clientWidth, valueGrid);
      root.dataset.layout = context.narrow ? 'narrow' : 'wide';
      seriesKey.replaceChildren();
      if (context.style.legend || valueGrid) {
        keys.forEach((key, index) => {
          const reference = spec.form === 'share_bar' ? numberReference(index) : seriesReference(index);
          const label = valueGrid ? reference + ' · ' + context.fit(key, 145) : key;
          const item = element('span', 'chart-key-item', seriesKey, label);
          item.style.setProperty('--chart-key-color', context.color(index));
          item.title = key;
        });
      }
      if (valueGrid && !keys.length) {
        spec.series.forEach((item, index) => {
          const label = element('span', 'chart-key-item', seriesKey, seriesReference(index) + ' · ' + context.fit(item.label, 145));
          label.style.setProperty('--chart-key-color', context.color(index));
          label.title = item.label;
        });
      }
      if (!instance) {
        instance = echarts.init(canvas, null, {renderer: 'svg'});
        if (readout) {
          const reveal = ({data, dataIndex, event}) => {
            if (!data?.readout) return;
            let text = data.readout;
            if (spec.form === 'scatter') {
              text = nearestBubble(instance, bubbles, event, text);
            } else if (spec.form === 'line' && spec.series.length > 1) {
              text = [spec.categories[dataIndex], ...spec.series.map(item =>
                item.label + ' — ' + item.values[dataIndex].display)].join('\n');
            }
            showReadout(readout, canvas, text, (event?.offsetY ?? 0) - 32);
          };
          instance.on('mousemove', reveal);
          instance.on('mouseover', reveal);
          instance.on('click', reveal);
        }
      } else {
        instance.resize();
      }
      const {centerLabel, ...option} = builder(context);
      if (spec.form === 'scatter') bubbles = option.series[0].data;
      center.textContent = centerLabel ?? '';
      center.hidden = !centerLabel;
      center.style.fontWeight = context.label.fontWeight;
      option.series.forEach(item => { item.emphasis = {disabled: true}; });
      instance.setOption({...option, textStyle: context.textStyle, animation: false}, {notMerge: true});
    }
    watchChart(root, draw, slide);
  }

  const builders = {
    grouped_column: groupedColumns, stacked_column: stackedColumns, line, area,
    before_and_after: beforeAndAfter, waterfall, pie, donut, share_bar: shareBar, scatter,
  };
  document.querySelectorAll('.data-chart').forEach(root => {
    const spec = JSON.parse(root.querySelector('.chart-data').textContent);
    root.dataset.chartForm = spec.form;
    if (spec.form === 'ranked_bar') rankedBars(root, spec);
    else if (Object.hasOwn(builders, spec.form)) drawForm(root, spec, builders[spec.form]);
  });

  const printTables = new Set();
  function showPrintTables() {
    document.querySelectorAll('details.chart-numbers:not([open])').forEach(table => {
      printTables.add(table);
      table.open = true;
    });
  }
  function restorePrintTables() {
    printTables.forEach(table => { table.open = false; });
    printTables.clear();
  }
  matchMedia('print').addEventListener('change', ({matches}) => (matches ? showPrintTables : restorePrintTables)());
  addEventListener('beforeprint', showPrintTables);
  addEventListener('afterprint', restorePrintTables);
})();
