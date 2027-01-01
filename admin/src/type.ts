import { useEffect, useLayoutEffect, useRef, useState } from "react";

/** Names set as big as the window allows. Widths are measured at 1px and scaled, so nothing has to be laid out twice. */
const TRACK = -0.06;
const GAP = 0.25;
export const LEAD = 0.84;
const TAIL = 0.2; // room for the last row's g and y
let g: CanvasRenderingContext2D | undefined;
export function widthOf(text: string) {
  g ??= document.createElement("canvas").getContext("2d")!;
  g.font = '900 100px "Schibsted Grotesk"';
  return Math.max(0.3, g.measureText(text).width / 100 + TRACK * text.length);
}

export function useFont() {
  const [ready, setReady] = useState(() => document.fonts.check('900 40px "Schibsted Grotesk"'));
  useEffect(() => { let live = true; document.fonts.load('900 40px "Schibsted Grotesk"').then(() => live && setReady(true)); return () => { live = false; }; }, []);
  return ready;
}

export function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const read = () => { const css = getComputedStyle(el); setWidth(el.clientWidth - parseFloat(css.paddingLeft) - parseFloat(css.paddingRight)); };
    read();
    const ro = new ResizeObserver(read);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, width] as const;
}

export type Row = { from: number; to: number; size: number; full: boolean; air: number };

/** Breaks names into rows that each fill the width, using as many rows as fit the height. */
export function setRows(widths: number[], W: number, H: number, min: number): Row[] {
  const n = widths.length;
  if (!n || W <= 0) return [];
  const total = widths.reduce((a, b) => a + b + GAP, 0);
  const build = (r: number) => {
    const rows: Row[] = [];
    let [sum, from, line] = [0, 0, 0];
    for (let i = 0; i < n; i++) {
      line += widths[i] + (i > from ? GAP : 0);
      sum += widths[i] + GAP;
      const ahead = i + 1 < n ? sum + (widths[i + 1] + GAP) / 2 : Infinity;
      if (ahead > (total * (rows.length + 1)) / r || n - i - 1 <= r - rows.length - 1) {
        rows.push({ from, to: i + 1, size: W / line, full: true, air: 0 });
        [from, line] = [i + 1, 0];
      }
    }
    return rows;
  };
  const height = (rows: Row[]) => rows.reduce((h, r) => h + r.size * LEAD, 0) + rows[rows.length - 1].size * TAIL;
  let best = build(1);
  for (let r = 2; r <= n; r++) {
    const next = build(r);
    // Past the height only when the letters would otherwise be too small to read. Then the page scrolls.
    if (height(next) > H && Math.min(...best.map((x) => x.size)) >= min) break;
    best = next;
  }
  const over = height(best) / H;
  if (over > 1) return best.every((r) => r.size / over >= min) ? best.map((r) => ({ ...r, size: r.size / over, full: false })) : best;
  const spare = (H * (1 - over)) / best.length; // what's left opens the rows up a little
  return best.map((r) => ({ ...r, air: Math.min(spare, r.size * 0.16) }));
}
