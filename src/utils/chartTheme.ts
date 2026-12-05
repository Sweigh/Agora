/**
 * Colours for the canvas charts (lightweight-charts draws its own pixels, so
 * CSS can't reach it). They are the active theme's --chart-* tokens
 * (styles/tokens.css), read at draw time. Call inside the chart's build effect:
 * `activeThemeId()` is tracked, so a theme change rebuilds the chart.
 */

import { activeThemeId } from "../themes";

export interface ChartColors {
  text: string;
  grid: string;
  axis: string;
  crosshair: string;
  zeroLine: string;
  /** The price line (bronze) and its volume bars */
  price: string;
  volume: string;
  rise: string;
  fall: string;
  /** Overlaid series: distinct, >= 4.5:1 on the panel behind the chart */
  series: string[];
}

export function chartColors(): ChartColors {
  activeThemeId(); // tracked: the caller rebuilds on a theme change
  const css = getComputedStyle(document.documentElement);
  const v = (name: string) => css.getPropertyValue(`--chart-${name}`).trim();
  return {
    text: v("text"),
    grid: v("grid"),
    axis: v("axis"),
    crosshair: v("crosshair"),
    zeroLine: v("zero-line"),
    price: v("price"),
    volume: v("volume"),
    rise: v("rise"),
    fall: v("fall"),
    series: [v("series-1"), v("series-2"), v("series-3"), v("series-4")],
  };
}
