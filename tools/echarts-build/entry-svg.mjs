// Reduced ECharts build for the chart figure forms.
// bar, grouped/stacked column, waterfall, share bar -> BarChart; line, area -> LineChart;
// pie, donut -> PieChart; scatter, dumbbell -> ScatterChart (+ LineChart).
import * as echarts from 'echarts/core';
import { BarChart, LineChart, PieChart, ScatterChart } from 'echarts/charts';
import { GridComponent, TooltipComponent, LegendComponent, MarkLineComponent, AriaComponent } from 'echarts/components';
import { LabelLayout } from 'echarts/features';
import { SVGRenderer } from 'echarts/renderers';

echarts.use([BarChart, LineChart, PieChart, ScatterChart, GridComponent, TooltipComponent, LegendComponent,
  MarkLineComponent, AriaComponent, LabelLayout, SVGRenderer]);
globalThis.echarts = echarts;
