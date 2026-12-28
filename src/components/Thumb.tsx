import { useEffect, useRef, useState } from "react";
import { getThumbnail } from "../api";

/** Loads its picture only once it scrolls into view. */
export function Thumb({ id, alt }: { id: string; alt: string }) {
  const box = useRef<HTMLSpanElement>(null);
  const [url, setUrl] = useState("");
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let made = "", live = true;
    const o = new IntersectionObserver(([e]) => {
      if (!e.isIntersecting) return;
      o.disconnect();
      getThumbnail(id).then((b) => { if (live) setUrl((made = URL.createObjectURL(b))); }, () => live && setFailed(true));
    }, { rootMargin: "300px" });
    o.observe(box.current!);
    return () => { live = false; o.disconnect(); if (made) URL.revokeObjectURL(made); };
  }, [id]);
  return (
    <span ref={box} className="grid aspect-3/2 place-content-center overflow-hidden rounded-xl bg-raise">
      {url ? <img src={url} alt={alt} className="h-full w-full object-contain" /> : <span className="text-[12px] text-muted">{failed ? "No preview" : ""}</span>}
    </span>
  );
}
