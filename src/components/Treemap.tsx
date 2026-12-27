import { hierarchy, treemap, type HierarchyRectangularNode } from "d3-hierarchy";
import { useLayoutEffect, useMemo, useRef, useState } from "react";
import type { View } from "../api";
import { age, ageStep, bytes } from "../format";

const HEAD = 22;

export function Treemap({ view, onOpen, onFocus }: { view: View; onOpen: (v: View) => void; onFocus: (v: View | null) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const el = box.current!;
    const o = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    o.observe(el);
    return () => o.disconnect();
  }, []);

  const nodes = useMemo(() => {
    if (!size.w || !size.h) return [];
    // Small folders are drawn as one block; their contents would be unreadable.
    const inside = (v: View) => (v === view || v.size > view.size * 0.025 ? v.children : []);
    const h = hierarchy(view, inside).sum((v) => (inside(v).length ? 0 : v.size)).sort((a, b) => b.value! - a.value!);
    return treemap<View>().size([size.w, size.h]).paddingInner(2)
      .paddingTop((n) => (n.depth === 1 && n.children ? HEAD : 0)).round(true)(h).descendants().slice(1);
  }, [view, size]);

  const place = (n: HierarchyRectangularNode<View>) => ({ left: n.x0, top: n.y0, width: n.x1 - n.x0, height: n.y1 - n.y0 });
  return (
    <div ref={box} className="relative h-full w-full overflow-hidden rounded-xl" onMouseLeave={() => onFocus(null)}>
      {nodes.map((n, i) => {
        const v = n.data, w = n.x1 - n.x0, h = n.y1 - n.y0;
        if (w < 3 || h < 3) return null;
        const group = !!n.children, step = ageStep(v.ageDays);
        const color = group ? { background: "var(--raise)" } : v.kind === "rest" ? { background: "var(--rest)", color: "var(--muted)" } : { background: `var(--a${step})`, color: `var(--t${step})` };
        return (
          <button key={i} type="button" style={{ ...place(n), ...color }}
            aria-label={`${v.name}, ${bytes(v.size)}, last changed ${age(v.ageDays)} ago`}
            onMouseEnter={() => onFocus(v)} onFocus={() => onFocus(v)}
            onClick={() => v.kind === "folder" && onOpen(v)}
            className="absolute overflow-hidden rounded-[4px] text-left hover:brightness-95 focus-visible:z-10 dark:hover:brightness-110">
            {group ? (
              <span className="absolute inset-x-0 top-0 flex justify-between gap-2 px-2 leading-[22px]" style={{ height: HEAD }}>
                <span className="truncate font-medium">{v.name}</span>
                {w > 120 && <span className="num shrink-0 text-muted">{bytes(v.size)}</span>}
              </span>
            ) : w > 46 && h > 20 ? (
              <span className="absolute inset-x-1.5 top-1 text-[11.5px] leading-4">
                <span className="block truncate">{v.name}</span>
                {h > 38 && <span className="num block truncate opacity-85">{bytes(v.size)}</span>}
              </span>
            ) : null}
          </button>
        );
      })}
    </div>
  );
}
