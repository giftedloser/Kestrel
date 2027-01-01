import { useEffect, useRef, useState } from "react";
import { preview, releasePreview, readJson, uploadId, type Slide, type Upload } from "./hub";
import { Modal, Seg, Thumb, usePreviewRevision } from "./ui";

export const blankSlide = (): Slide => ({ title: "", text: "", background: "#12324a", color: "#ffffff", align: "center", clock: false });

/** Reads one picked image as an upload, so a slide can carry its own logo or background. */
function readImage(file: File): Promise<Upload> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve({ path: file.name.replace(/[^A-Za-z0-9._-]+/g, "-").slice(-160), data: String(r.result).split(",", 2)[1] ?? "" });
    r.onerror = () => reject(new Error(`Couldn't read ${file.name}.`));
    r.readAsDataURL(file);
  });
}

/** How a slide looks on a screen. Sizes scale with the box, so the same component works as a thumbnail. */
const noImages: Record<string, string> = {};
export function SlidePreview({ slide, name, images = noImages }: { slide: Slide; name?: string; images?: Record<string, string> }) {
  const [urls, setUrls] = useState<Record<string, string>>({});
  const revision = usePreviewRevision(name);
  useEffect(() => {
    let live = true;
    setUrls({});
    const requests: [string, Promise<string>][] = [];
    for (const f of new Set([slide.logo, slide.backgroundImage])) {
      if (f && !images[f] && name) {
        const request = preview(name, f);
        requests.push([f, request]);
        request.then((u) => live && setUrls((x) => ({ ...x, [f]: u }))).catch(() => {});
      }
    }
    return () => {
      live = false;
      for (const [f, request] of requests) releasePreview(name!, f, request);
    };
  }, [name, slide.logo, slide.backgroundImage, images, revision]);
  const src = (f?: string) => (f ? images[f] ?? urls[f] : undefined);
  const bg = src(slide.backgroundImage);
  return (
    <div className="slide-preview" style={{ background: slide.background, color: slide.color, backgroundImage: bg ? `url("${bg}")` : undefined }}>
      <div className={`sp-inner ${slide.align}`}>
        {slide.clock && <span className="sp-clock">{new Date().toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}</span>}
        {src(slide.logo) && <img className="sp-logo" src={src(slide.logo)} alt="" />}
        {slide.title && <b className="sp-title">{slide.title}</b>}
        {slide.text && <span className="sp-text">{slide.text}</span>}
      </div>
    </div>
  );
}

/** Thumbnail for any playlist item: images and videos, slides, and web links. */
export function ItemThumb({ name, file, className = "" }: { name: string; file: string; className?: string }) {
  const [data, setData] = useState<Slide | { url: string } | null>(null);
  const kind = /\.slide$/i.test(file) ? "slide" : /\.link$/i.test(file) ? "link" : "media";
  const revision = usePreviewRevision(name);
  useEffect(() => {
    let live = true;
    setData(null);
    if (kind !== "media") readJson<Slide | { url: string }>(name, file).then((data) => { if (live) setData(data); }).catch(() => {});
    return () => { live = false; };
  }, [name, file, kind, revision]);
  if (kind === "media") return <Thumb name={name} file={file} className={className} />;
  if (kind === "slide") return <div className={`thumb ${className}`}>{data && <SlidePreview slide={{ ...blankSlide(), ...(data as Slide) }} name={name} />}</div>;
  let host = "";
  try {
    host = new URL((data as { url: string } | null)?.url ?? "").host;
  } catch {}
  return (
    <div className={`thumb link-thumb ${className}`}>
      <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
        <path d="M10 14a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-1 1" />
        <path d="M14 10a5 5 0 0 0-7 0l-3 3a5 5 0 0 0 7 7l1-1" />
      </svg>
      <span>{host || "Web link"}</span>
    </div>
  );
}

/** Builds or edits a message slide. Returns the slide plus any images it needs uploaded. */
export function SlideEditor({ initial, name, onSave, onClose }: { initial?: Slide; name?: string; onSave: (slide: Slide, files: Upload[]) => Promise<void>; onClose: () => void }) {
  const [slide, setSlide] = useState<Slide>(initial ?? blankSlide());
  const [uploads, setUploads] = useState<Record<string, Upload>>({});
  const [local, setLocal] = useState<Record<string, string>>({});
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const owner = useRef(uploadId());
  const localUrls = useRef(new Set<string>());
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; for (const url of localUrls.current) URL.revokeObjectURL(url); };
  }, []);
  const logo = useRef<HTMLInputElement>(null);
  const bg = useRef<HTMLInputElement>(null);
  const set = (change: Partial<Slide>) => setSlide({ ...slide, ...change });

  async function pickImage(e: React.ChangeEvent<HTMLInputElement>, field: "logo" | "backgroundImage") {
    const f = e.target.files?.[0];
    e.target.value = "";
    if (!f) return;
    try {
      const up = await readImage(f);
      if (!mounted.current) return;
      const path = `assets/${owner.current}/${field}-${uploadId()}-${up.path}`;
      const url = URL.createObjectURL(f);
      localUrls.current.add(url);
      const previous = slide[field];
      if (previous && local[previous]) { URL.revokeObjectURL(local[previous]); localUrls.current.delete(local[previous]); }
      setUploads((all) => ({ ...all, [path]: { ...up, path } }));
      setLocal((all) => ({ ...all, [path]: url }));
      set({ [field]: path });
    } catch (e) { setError(String(e)); }
  }

  function removeImage(field: "logo" | "backgroundImage") {
    const path = slide[field];
    if (path && local[path]) {
      URL.revokeObjectURL(local[path]);
      localUrls.current.delete(local[path]);
      setLocal((all) => { const next = { ...all }; delete next[path]; return next; });
      setUploads((all) => { const next = { ...all }; delete next[path]; return next; });
    }
    set({ [field]: undefined });
  }

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (!slide.title.trim() && !slide.text.trim() && !slide.logo) return setError("Add a headline, some text, or a logo.");
    setBusy(true);
    try {
      await onSave({ ...slide, title: slide.title.trim(), text: slide.text.trim() }, Object.values(uploads).filter((u) => u.path === slide.logo || u.path === slide.backgroundImage));
    } catch (err) {
      setError(String(err));
      setBusy(false);
    }
  }

  return (
    <Modal title={initial ? "Edit slide" : "New slide"} onClose={onClose}>
      <form className="modal-body" onSubmit={submit} noValidate>
        <div className="slide-stage"><SlidePreview slide={slide} name={name} images={local} /></div>
        <label className="field">
          <span>Headline</span>
          <input value={slide.title} onChange={(e) => { set({ title: e.target.value }); setError(""); }} placeholder="Open late tonight" maxLength={80} autoFocus />
        </label>
        <label className="field">
          <span>Text <em>optional</em></span>
          <textarea rows={2} value={slide.text} onChange={(e) => set({ text: e.target.value })} placeholder="Doors close at ten" maxLength={240} />
        </label>
        <div className="two">
          <label className="field">
            <span>Background</span>
            <div className="color-row"><input type="color" value={slide.background} onChange={(e) => set({ background: e.target.value })} /><code>{slide.background}</code></div>
          </label>
          <label className="field">
            <span>Text color</span>
            <div className="color-row"><input type="color" value={slide.color} onChange={(e) => set({ color: e.target.value })} /><code>{slide.color}</code></div>
          </label>
        </div>
        <div className="two">
          <Seg label="Alignment" value={slide.align} onChange={(align) => set({ align })} options={[["center", "Centered"], ["left", "Left"]]} />
          <div className="field">
            <span>Images <em>optional</em></span>
            <input ref={logo} type="file" accept="image/*" hidden onChange={(e) => pickImage(e, "logo")} />
            <input ref={bg} type="file" accept="image/*" hidden onChange={(e) => pickImage(e, "backgroundImage")} />
            <div className="pair">
              {slide.logo ? <button type="button" className="btn" onClick={() => removeImage("logo")}>Remove logo</button> : <button type="button" className="btn" onClick={() => logo.current?.click()}>Add logo</button>}
              {slide.backgroundImage ? <button type="button" className="btn" onClick={() => removeImage("backgroundImage")}>Remove photo</button> : <button type="button" className="btn" title="Background photo" onClick={() => bg.current?.click()}>Add photo</button>}
            </div>
          </div>
        </div>
        <label className="check">
          <input type="checkbox" checked={slide.clock} onChange={(e) => set({ clock: e.target.checked })} />
          Show the time in the corner
        </label>
        {error && <p className="error" role="alert">{error}</p>}
        <div className="modal-actions">
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button className="btn primary" disabled={busy}>{busy ? "Saving…" : "Save slide"}</button>
        </div>
      </form>
    </Modal>
  );
}

/** Adds a web page by its address: a weather page, a dashboard, or published Google Slides. */
export function LinkEditor({ onSave, onClose }: { onSave: (url: string) => Promise<void>; onClose: () => void }) {
  const [url, setUrl] = useState("https://");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  async function submit(e: React.FormEvent) {
    e.preventDefault();
    let ok = false;
    try {
      ok = ["http:", "https:"].includes(new URL(url.trim()).protocol);
    } catch {}
    if (!ok) return setError("Enter a full web address that starts with https://.");
    setBusy(true);
    try {
      await onSave(url.trim());
    } catch (err) {
      setError(String(err));
      setBusy(false);
    }
  }
  return (
    <Modal title="Add a web link" onClose={onClose}>
      <form className="modal-body" onSubmit={submit} noValidate>
        <p className="copy-sm muted">Screens show the page live, so they need internet access. On a smart TV's browser some sites refuse to appear. Published Google Slides and most weather and dashboard pages work everywhere.</p>
        <label className="field">
          <span>Web address</span>
          <input value={url} onChange={(e) => { setUrl(e.target.value); setError(""); }} placeholder="https://" autoFocus spellCheck={false} inputMode="url" />
        </label>
        {error && <p className="error" role="alert">{error}</p>}
        <div className="modal-actions">
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button className="btn primary" disabled={busy}>{busy ? "Adding…" : "Add link"}</button>
        </div>
      </form>
    </Modal>
  );
}
