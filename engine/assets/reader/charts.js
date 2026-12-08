/* Draw only checked chart descriptions. The finding and table are server HTML. */
(() => {
  'use strict';
  const rowHeight = 34;
  const chartPadding = 4;

  function element(tag, className, parent, text) {
    const node = document.createElement(tag);
    node.className = className;
    if (text !== undefined) node.textContent = text;
    parent.append(node);
    return node;
  }

  function rankedBars(root, spec) {
    const panels = root.querySelector('.chart-panels');
    const order = spec.categories.map((_, index) => index)
      .sort((a, b) => spec.series[0].values[b].value - spec.series[0].values[a].value);
    const values = spec.series.flatMap(series => series.values.map(mark => mark.value));
    const scale = Math.max(...values.map(Math.abs)) || 1;
    const min = Math.min(0, ...values) / scale;
    const max = Math.max(0, ...values) / scale || (min === 0 ? 1 : 0);
    const categories = order.map(index => spec.categories[index]);
    const plots = spec.series.map((series, index) => {
      const panel = element('section', 'chart-panel', panels);
      if (spec.series.length > 1) element('h3', 'chart-series-label', panel, series.label);
      const plot = element('div', 'chart-plot', panel);
      const canvas = element('div', 'chart-svg', plot);
      canvas.style.height = (categories.length * rowHeight + 2 * chartPadding) + 'px';
      canvas.setAttribute('aria-hidden', 'true');
      const marks = order.map(index => series.values[index]);
      const controls = element('div', 'chart-mark-controls', plot);
      const readout = element('output', 'chart-readout', plot);
      readout.hidden = true;
      marks.forEach((mark, index) => {
        const label = (spec.series.length > 1 ? series.label + ' · ' : '') +
          categories[index] + ' — ' + mark.display;
        const button = element('button', 'chart-mark', controls);
        button.type = 'button';
        button.setAttribute('aria-label', label);
        const reveal = () => {
          readout.textContent = label;
          readout.style.top = (chartPadding + index * rowHeight) + 'px';
          readout.hidden = false;
        };
        for (const event of ['pointerenter', 'focus', 'click']) button.addEventListener(event, reveal);
      });
      return {series, index, canvas, marks, instance: null};
    });

    function draw() {
      if (!root.clientWidth) return;
      const narrow = root.clientWidth < 500;
      root.dataset.layout = narrow ? 'narrow' : 'wide';
      const css = getComputedStyle(root);
      const token = name => css.getPropertyValue(name).trim();
      for (const plot of plots) {
        const {canvas, marks, series, index} = plot;
        const width = canvas.clientWidth;
        if (!width) continue;
        const left = Math.floor(Math.min(width * (narrow ? .4 : .34), narrow ? 125 : 215));
        if (!plot.instance) {
          plot.instance = echarts.init(canvas, null, {renderer: 'svg'});
        } else {
          plot.instance.resize();
        }
        plot.instance.setOption({
          animation: false,
          textStyle: {fontFamily: css.fontFamily, color: token('--ink')},
          grid: {left, right: 8, top: chartPadding, bottom: chartPadding, outerBoundsMode: 'none'},
          xAxis: {type: 'value', min, max, show: false},
          yAxis: {
            type: 'category', data: categories, inverse: true,
            axisTick: {show: false}, axisLine: {lineStyle: {color: token('--line')}},
            axisLabel: {interval: 0, width: left - 12, overflow: 'truncate', color: token('--ink'), fontSize: narrow ? 12 : 14},
          },
          series: [{
            type: 'bar', silent: true, barWidth: narrow ? 15 : 21,
            data: marks.map((mark, i) => ({
              value: mark.value / scale,
              itemStyle: {
                color: spec.highlight === series.label || spec.highlight === categories[i]
                  ? token('--accent') : token('--fig-' + (index + 1)),
                opacity: mark.illustrative ? .55 : 1,
              },
            })),
          }],
        }, {notMerge: true});
      }
    }

    new ResizeObserver(draw).observe(root);
    new MutationObserver(draw).observe(document.documentElement, {
      attributes: true, attributeFilter: ['data-theme', 'data-look'],
    });
    matchMedia('print').addEventListener('change', draw);
    draw();
  }

  const builders = {ranked_bar: rankedBars};
  document.querySelectorAll('.data-chart').forEach(root => {
    const spec = JSON.parse(root.querySelector('.chart-data').textContent);
    if (Object.hasOwn(builders, spec.form)) builders[spec.form](root, spec);
  });
})();
