import { createContext, useContext, useEffect, useState } from "react";
import { preview, readJson, releasePreview, screenshot, type HubState, type Item, type Player, type Slide } from "./hub";
import { isVideo, usePreviewRevision } from "./ui";

/** What's in the library and on the hub, for anything that needs to draw a piece of content. */
export const Stock = createContext<{ hub: HubState; items: Item[] | null }>({ hub: { players: [], content: [], now: 0 }, items: null });

const [W, H] = [960, 540];
const FRESH = 15 * 60; // seconds a screenshot stands in for the live screen
export const freshShot = (p: Player, now: number) => (p.online && p.shot_at && now - p.shot_at < FRESH ? p.shot_at : 0);

/** "light/low-sun" reads as "Low sun". When two share a name, the folder says which. */
export function title(name: string, all: string[] = []) {
  const read = (s: string) => { const t = s.replace(/[-_]+/g, " ").trim() || s; return t.charAt(0).toUpperCase() + t.slice(1); };
  const [last, folder] = name.split("/").reverse();
  return folder && all.some((n) => n !== name && n.split("/").pop() === last) ? `${read(last)}, in ${read(folder)}` : read(last);
}

/** The latest picture from a screen, if it's recent enough to trust. */
export function useShot(p: Player | undefined, now: number) {
  const [url, setUrl] = useState("");
  const fresh = p ? freshShot(p, now) : 0;
  const host = p?.host ?? "";
  useEffect(() => {
    let live = true;
    if (fresh) screenshot(host, fresh).then((u) => live && setUrl(u)).catch(() => live && setUrl(""));
    else setUrl("");
    return () => { live = false; };
  }, [host, fresh]);
  return url;
}

const load = (url: string) => new Promise<HTMLImageElement>((done, fail) => { const i = new Image(); i.onload = () => done(i); i.onerror = fail; i.src = url; });
const frame = (url: string) => new Promise<HTMLVideoElement>((done, fail) => {
  const v = Object.assign(document.createElement("video"), { muted: true, preload: "auto", src: url });
  v.onloadedmetadata = () => { v.currentTime = Math.min(1, (v.duration || 2) / 2); };
  v.onseeked = () => done(v);
  v.onerror = fail;
});
function cover(g: CanvasRenderingContext2D, i: CanvasImageSource, w: number, h: number) {
  const k = Math.max(W / w, H / h);
  g.drawImage(i, (W - w * k) / 2, (H - h * k) / 2, w * k, h * k);
}

async function withFile<T>(name: string, file: string, use: (url: string) => Promise<T>) {
  const request = preview(name, file);
  try { return await use(await request); } finally { releasePreview(name, file, request); }
}

/** A message slide as the screens draw it, near enough for a small picture. */
async function slide(g: CanvasRenderingContext2D, name: string, file: string) {
  const s = await readJson<Slide>(name, file);
  if (!s) throw new Error("missing");
  g.fillStyle = s.background || "#12324a";
  g.fillRect(0, 0, W, H);
  if (s.backgroundImage) await withFile(name, s.backgroundImage, async (u) => { const i = await load(u); cover(g, i, i.naturalWidth || W, i.naturalHeight || H); }).catch(() => {});
  g.fillStyle = s.color || "#fff";
  g.textAlign = s.align === "left" ? "left" : "center";
  g.textBaseline = "middle";
  const x = s.align === "left" ? H * 0.09 : W / 2;
  const wrap = (text: string, size: number, weight: number) => {
    g.font = `${weight} ${size}px system-ui, "Segoe UI", sans-serif`;
    return text.split("\n").flatMap((line) => line.split(" ").reduce<string[]>((rows, word) => {
      const last = rows[rows.length - 1];
      if (last && g.measureText(`${last} ${word}`).width < W - H * 0.18) rows[rows.length - 1] = `${last} ${word}`;
      else rows.push(word);
      return rows;
    }, []));
  };
  const lines = [...wrap(s.title, H * 0.11, 700).map((t) => ({ t, size: H * 0.11, w: 700 })), ...(s.text ? wrap(s.text, H * 0.05, 400).map((t) => ({ t, size: H * 0.05, w: 400 })) : [])].filter((l) => l.t);
  let y = (H - lines.reduce((n, l) => n + l.size * 1.25, 0)) / 2;
  for (const l of lines) {
    g.font = `${l.w} ${l.size}px system-ui, "Segoe UI", sans-serif`;
    g.fillText(l.t, x, y + l.size * 0.62);
    y += l.size * 1.25;
  }
}

/** The file that stands for a playlist. Web links have no picture of their own. */
export const coverFile = (i: Item) => i.media.find((f) => !isVideo(f) && !/\.link$/i.test(f)) ?? i.media.find(isVideo);

const made = new Map<string, Promise<string>>();
function make(name: string, file: string, version: string) {
  const key = JSON.stringify([name, file, version]);
  let url = made.get(key);
  if (!url) {
    url = (async () => {
      const c = Object.assign(document.createElement("canvas"), { width: W, height: H });
      const g = c.getContext("2d")!;
      if (/\.slide$/i.test(file)) await slide(g, name, file);
      else await withFile(name, file, async (u) => {
        if (isVideo(file)) { const v = await frame(u); cover(g, v, v.videoWidth, v.videoHeight); }
        else { const i = await load(u); cover(g, i, i.naturalWidth || W, i.naturalHeight || H); }
      });
      const blob = await new Promise<Blob | null>((done) => c.toBlob(done, "image/jpeg", 0.86));
      if (!blob) throw new Error("no picture");
      return URL.createObjectURL(blob);
    })();
    made.set(key, url);
    url.catch(() => made.delete(key));
  }
  return url;
}

/** One picture for a piece of content: its first image, slide or video frame, or for a web page what a screen showing it looks like. */
export function usePicture(name?: string) {
  const { hub, items } = useContext(Stock);
  const item = items?.find((i) => i.name === name);
  const file = item?.kind === "playlist" ? coverFile(item) : undefined;
  const revision = usePreviewRevision(name);
  const [url, setUrl] = useState("");
  const showing = hub.players.find((p) => !file && !!name && p.synced && (p.showing_content ?? p.content) === name && p.settings.rotate % 180 === 0 && freshShot(p, hub.now));
  const shot = useShot(showing, hub.now);
  const version = `${item?.modified ?? 0}.${revision}`;
  useEffect(() => {
    let live = true;
    if (name && file) make(name, file, version).then((u) => live && setUrl(u), () => live && setUrl(""));
    else setUrl("");
    return () => { live = false; };
  }, [name, file, version]);
  return file ? url : shot;
}
