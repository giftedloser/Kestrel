import { useEffect, useRef, useState } from "react";
import { blankSlide, ItemThumb, LinkEditor, SlideEditor } from "./Editors";
import {
  act, deleteContent, demoParam, droppedFiles, forgetPreviews, jsonUpload, putContent, readFiles, readJson, removeFile, uploadId,
  type HubState, type Item, type PlaylistPlan, type Slide, type Upload,
} from "./hub";
import { Foot } from "./Foot";
import { count } from "./Now";
import { coverFile, title } from "./picture";
import { Field } from "./relief";
import { Stage } from "./Stage";
import { useWidth } from "./type";
import { ago, ConfirmButton, ContextMenu, each, isVideo, Modal, PagePreview, Seg, size, Thumb, type MenuAt, type Say } from "./ui";

const NAME = /^[A-Za-z0-9][A-Za-z0-9._-]{0,62}(\/[A-Za-z0-9][A-Za-z0-9._-]{0,62})?$/;
const ACCEPT = "image/png,image/jpeg,image/gif,image/webp,image/avif,image/svg+xml,video/mp4,video/webm,application/pdf,.pdf,.html,.htm,.css,.js,.json,.woff,.woff2,.ttf,.otf";
const kindLabel = (i: Item) => (i.kind === "page" ? `Web page, ${i.files} files` : `Playlist, ${i.media.length} ${i.media.length === 1 ? "item" : "items"}`);
const stamp = uploadId;

/** Scripts and styles a page asks for that weren't picked with it. Without them it shows a blank screen. */
function missingFiles(page: Upload, picked: Upload[]) {
  const html = new TextDecoder().decode(Uint8Array.from(atob(page.data), (c) => c.charCodeAt(0)));
  const doc = new DOMParser().parseFromString(html, "text/html");
  const refs = [...doc.querySelectorAll("script[src], link[rel~=stylesheet][href]")].map((e) => e.getAttribute("src") ?? e.getAttribute("href") ?? "");
  const have = new Set(picked.map((u) => u.path.toLowerCase()));
  return refs.flatMap((ref) => {
    try {
      const url = new URL(ref, "http://page.invalid/");
      const path = decodeURIComponent(url.pathname.slice(1));
      return url.host === "page.invalid" && path && !have.has(path.toLowerCase()) ? [path] : [];
    } catch { return []; }
  });
}

/** Page folders retain their paths and PDFs; playlist PDFs become images. */
async function prepareFiles(list: File[], folder: boolean, kind?: "playlist" | "page"): Promise<Upload[]> {
  if (kind === "page" && !list.some((f) => /\.html?$/i.test(f.name))) return readFiles(list, folder);
  if (kind !== "playlist" && list.some((f) => /\.html?$/i.test(f.name))) {
    const out = await readFiles(list, folder);
    const pages = out.filter((u) => /\.html?$/i.test(u.path));
    const entries = pages.filter((u) => /^index\.html?$/i.test(u.path));
    const entry = entries.length === 1 ? entries[0] : pages.length === 1 && !pages[0].path.includes("/") ? pages[0] : null;
    if (!entry) throw new Error("Choose a page folder with one index.html at its root, or a single HTML entry at its root. Nested-only and ambiguous HTML entries are unsupported.");
    const missing = folder || kind ? [] : missingFiles(entry, out);
    if (missing.length) throw new Error(`${entry.path} needs other files too, like ${missing[0]}. Use Choose folder and pick the whole folder it's in.`);
    // Retain the original name as an alias so links to it still work.
    if (entry.path !== "index.html") out.push({ ...entry, path: "index.html" });
    return out;
  }
  if (kind === "playlist" && list.some((f) => /\.html?$/i.test(f.name))) throw new Error("HTML files belong in a web page. Create or replace a web page with its complete folder.");
  const out = await readFiles(list.filter((f) => !/\.pdf$/i.test(f.name)), folder);
  const pdfs = list.filter((f) => /\.pdf$/i.test(f.name));
  if (pdfs.length) {
    const { pdfToImages } = await import("./pdf");
    for (const f of pdfs) out.push(...await pdfToImages(f));
  }
  return out;
}

/** Lets files dragged from Explorer land on an element; it gets an outline while they hover. */
function useDrop(onFiles: (list: File[], folder: boolean) => void, onError: (why: string) => void) {
  const [over, setOver] = useState(false);
  const hasFiles = (e: React.DragEvent) => e.dataTransfer.types.includes("Files");
  return {
    over,
    props: {
      onDragOver: (e: React.DragEvent) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        setOver(true);
      },
      onDragLeave: (e: React.DragEvent) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node)) setOver(false);
      },
      onDrop: (e: React.DragEvent) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        setOver(false);
        droppedFiles(e.dataTransfer).then(({ list, folder }) => { if (list.length) onFiles(list, folder); }, () => onError("Couldn't read what you dropped. Use Choose folder instead."));
      },
    },
  };
}

/** Hidden file inputs behind two buttons: pick files, or pick a whole folder. */
function Pickers({ onPick, filesLabel = "Choose files", folderLabel = "Choose folder" }: { onPick: (f: File[], folder: boolean) => void; filesLabel?: string; folderLabel?: string | null }) {
  const files = useRef<HTMLInputElement>(null);
  const folder = useRef<HTMLInputElement>(null);
  useEffect(() => folder.current?.setAttribute("webkitdirectory", ""), []);
  const pick = (folderPick: boolean) => (e: React.ChangeEvent<HTMLInputElement>) => {
    // Copy the files out first: clearing the input below empties its live file list.
    if (e.target.files?.length) onPick([...e.target.files], folderPick);
    e.target.value = "";
  };
  return (
    <>
      <input ref={files} type="file" multiple accept={ACCEPT} hidden onChange={pick(false)} />
      <input ref={folder} type="file" hidden onChange={pick(true)} />
      <button type="button" className="btn" onClick={() => files.current?.click()}>{filesLabel}</button>
      {folderLabel && <button type="button" className="btn" onClick={() => folder.current?.click()}>{folderLabel}</button>}
    </>
  );
}

type Kind = "files" | "slide" | "link";

function NewContent({ onClose, onNext, onDone, say, dropped, names }: { onClose: () => void; onNext: (name: string, kind: "slide" | "link") => void; onDone: (name: string) => void; say: Say; dropped?: { list: File[]; folder: boolean }; names: string[] }) {
  const [name, setName] = useState("");
  const [kind, setKind] = useState<Kind>("files");
  const [picked, setPicked] = useState<{ list: File[]; folder: boolean } | null>(dropped ?? null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    const n = name.trim().replace(/^\/+|\/+$/g, "");
    if (!NAME.test(n)) return setError("Name it like folder/name, for example lobby/hello. Letters, numbers, dots, dashes, and underscores only.");
    if (names.includes(n)) return setError(`${n} already exists. Pick a different name or replace it from its details.`);
    if (kind !== "files") return onNext(n, kind);
    if (!picked) return setError("Choose the files or folder to upload.");
    setBusy(true);
    try {
      const files = await prepareFiles(picked.list, picked.folder);
      await putContent(n, files, true, true);
      say(`Added ${n} to the library.`);
      onDone(n);
      onClose();
    } catch (err) {
      setError(String(err));
      setBusy(false);
    }
  }

  return (
    <Modal title="New content" onClose={onClose}>
      <form className="modal-body" onSubmit={submit} noValidate>
        <Seg label="What are you adding?" value={kind} onChange={(k) => { setKind(k); setError(""); }} options={[["files", "Files"], ["slide", "Message slide"], ["link", "Web link"]]} />
        <p className="hint">
          {kind === "files" ? "Images, videos, and PDFs make a playlist, and each PDF page becomes a slide. An HTML file, or a folder with an index.html, makes a web page."
            : kind === "slide" ? "A slide with a headline, text, colors, and an optional logo. Add more slides or images to the playlist later."
            : "A live web page shown by its address, like a weather page or published Google Slides."}
        </p>
        <label className="field">
          <span>Name</span>
          <input value={name} onChange={(e) => { setName(e.target.value); setError(""); }} placeholder="lobby/hello" autoFocus spellCheck={false} />
        </label>
        {kind === "files" && (
          <div className="field">
            <span>Files</span>
            <div className="row-actions start">
              <Pickers onPick={(list, folder) => { setPicked({ list, folder }); setError(""); }} />
            </div>
            <p className="hint">{picked ? `${picked.list.length} ${picked.list.length === 1 ? "file" : "files"} selected${picked.folder ? " from a folder" : ""}.` : "For a web page, choose its whole folder. You can also drag files or a folder onto the library. Reorder the playlist and set timing after you add it."}</p>
          </div>
        )}
        {error && <p className="error" role="alert">{error}</p>}
        <div className="modal-actions">
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button className="btn primary" disabled={busy}>{busy ? "Uploading…" : kind === "files" ? "Add to library" : "Next"}</button>
        </div>
      </form>
    </Modal>
  );
}

type Row = { file: string; seconds?: number };

/** The playlist in play order, with per-item seconds. Saved as playlist.json next to the items. */
function PlaylistEditor({ item, say, reload }: { item: Item; say: Say; reload: () => void }) {
  const [saved, setSaved] = useState<Row[] | null>(null);
  const [rows, setRows] = useState<Row[]>([]);
  const [editing, setEditing] = useState<{ file: string; slide: Slide } | null>(null);
  const [adding, setAdding] = useState<"slide" | "link" | null>(null);
  const [busy, setBusy] = useState("");

  useEffect(() => {
    let live = true;
    readJson<PlaylistPlan>(item.name, "playlist.json").then((plan) => {
      if (!live) return;
      const listed = (plan?.items ?? []).filter((r) => item.media.includes(r.file));
      const order = [...listed, ...item.media.filter((f) => !listed.some((r) => r.file === f)).map((file) => ({ file }))];
      setSaved(order);
      setRows(order);
    }).catch((e) => { if (live) { setSaved(null); setRows([]); say(String(e), true); } });
    return () => {
      live = false;
    };
  }, [item.name, item.media.join("|")]);

  const dirty = saved !== null && JSON.stringify(rows) !== JSON.stringify(saved);
  const badSeconds = rows.some((r) => r.seconds !== undefined && (!Number.isInteger(r.seconds) || r.seconds < 2 || r.seconds > 3600));
  const move = (i: number, by: number) => {
    const next = [...rows];
    [next[i], next[i + by]] = [next[i + by], next[i]];
    setRows(next);
  };

  async function save(extra: Upload[] = [], order = rows, message = "Playlist order and timing saved. Send it to screens to show the change.") {
    setBusy("Saving…");
    try {
      const plan: PlaylistPlan = { items: order.map((r) => (r.seconds ? { file: r.file, seconds: r.seconds } : { file: r.file })) };
      await putContent(item.name, [...extra, jsonUpload("playlist.json", plan)], false);
      setSaved(order);
      setRows(order);
      forgetPreviews(item.name);
      say(message);
      reload();
    } finally {
      setBusy("");
    }
  }

  async function addFiles(list: File[]) {
    setBusy("Uploading…");
    try {
      const files = await prepareFiles(list, false, "playlist");
      await save(files, [...rows, ...files.map((f) => ({ file: f.path })).filter((f) => !rows.some((r) => r.file === f.file))], `Added ${files.length} ${files.length === 1 ? "item" : "items"} to ${item.name}.`);
    } catch (e) {
      say(String(e), true);
      setBusy("");
    }
  }

  const drop = useDrop((l) => addFiles(l), (why) => say(why, true));
  const label = (f: string) => (/\.slide$/i.test(f) ? "Slide" : /\.link$/i.test(f) ? "Web link" : isVideo(f) ? "Video" : "Image");

  return (
    <>
      <ul className={`playlist ${drop.over ? "drop-hover" : ""}`} {...drop.props}>
        {rows.map((r, i) => (
          <li key={r.file}>
            <ItemThumb name={item.name} file={r.file} className="sm" />
            <div className="pl-main">
              <span className="file-name">{r.file}</span>
              <div className="pl-row">
                <span className="hint">{label(r.file)}</span>
                <div className="pl-actions">
                  <button className="icon-btn" aria-label="Move up" disabled={i === 0} onClick={() => move(i, -1)}>
                    <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M6 15l6-6 6 6" stroke="currentColor" strokeWidth="2" fill="none" strokeLinecap="round" strokeLinejoin="round" /></svg>
                  </button>
                  <button className="icon-btn" aria-label="Move down" disabled={i === rows.length - 1} onClick={() => move(i, 1)}>
                    <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M6 9l6 6 6-6" stroke="currentColor" strokeWidth="2" fill="none" strokeLinecap="round" strokeLinejoin="round" /></svg>
                  </button>
                  {/\.slide$/i.test(r.file) && (
                    <button className="icon-btn" aria-label={`Edit ${r.file}`} title="Edit slide" onClick={async () => {
                      try {
                        const slide = await readJson<Slide>(item.name, r.file);
                        if (!slide) throw new Error("That slide is missing. Reload the library before editing.");
                        setEditing({ file: r.file, slide: { ...blankSlide(), ...slide } });
                      } catch (e) { say(String(e), true); }
                    }}>
                      <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M4 20h4L18.5 9.5a2.8 2.8 0 0 0-4-4L4 16v4zM13.5 6.5l4 4" stroke="currentColor" strokeWidth="2" fill="none" strokeLinecap="round" strokeLinejoin="round" /></svg>
                    </button>
                  )}
                  <ConfirmButton className="icon-btn danger" ariaLabel={`Remove ${r.file}`} title="Remove" confirm="Remove?" label={<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M5 7l1 12a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2l1-12M9 7V4h6v3" stroke="currentColor" strokeWidth="2" fill="none" strokeLinecap="round" strokeLinejoin="round" /></svg>} onConfirm={async () => {
                    try {
                      await removeFile(item.name, r.file);
                      forgetPreviews(item.name);
                      say(`Removed ${r.file}.`);
                      reload();
                    } catch (e) {
                      say(String(e), true);
                    }
                  }} />
                </div>
              </div>
            </div>
            <label className="pl-secs" title={isVideo(r.file) ? "Videos play to the end" : "Seconds on screen. Blank uses the screen's setting."}>
              <input type="number" min={2} max={3600} placeholder={isVideo(r.file) ? "full" : "auto"} disabled={isVideo(r.file)} value={r.seconds ?? ""}
                aria-label={`Seconds for ${r.file}`}
                onChange={(e) => setRows(rows.map((x, j) => (j === i ? { file: x.file, ...(e.target.value ? { seconds: Number(e.target.value) } : {}) } : x)))} />
              <span>s</span>
            </label>
          </li>
        ))}
      </ul>
      {badSeconds && <p className="error">Use whole seconds from 2 to 3600, or leave it blank.</p>}
      {busy ? (
        <p className="copy-sm muted">{busy}</p>
      ) : (
        <>
          <div className="row-actions start">
            <Pickers onPick={(l) => addFiles(l)} filesLabel="Add files" folderLabel={null} />
            <button className="btn" onClick={() => setAdding("slide")}>Add slide</button>
            <button className="btn" onClick={() => setAdding("link")}>Add link</button>
          </div>
          <p className="hint">Drag files onto the list to add them.</p>
          <button className="btn primary own" disabled={saved === null || !dirty || badSeconds} onClick={() => save().catch((e) => say(String(e), true))}>Save order and timing</button>
        </>
      )}
      {editing && (
        <SlideEditor initial={editing.slide} name={item.name} onClose={() => setEditing(null)} onSave={async (slide, files) => {
          await putContent(item.name, [...files, jsonUpload(editing.file, slide)], false);
          forgetPreviews(item.name);
          setEditing(null);
          say("Slide saved. Send it to screens to show the change.");
          reload();
        }} />
      )}
      {adding === "slide" && (
        <SlideEditor name={item.name} onClose={() => setAdding(null)} onSave={async (slide, files) => {
          const file = `slide-${stamp()}.slide`;
          await save([...files, jsonUpload(file, slide)], [...rows, { file }], "Slide added. Send it to screens to show it.");
          setAdding(null);
        }} />
      )}
      {adding === "link" && (
        <LinkEditor onClose={() => setAdding(null)} onSave={async (url) => {
          const file = `link-${stamp()}.link`;
          await save([jsonUpload(file, { url })], [...rows, { file, seconds: 30 }], "Link added. Send it to screens to show it.");
          setAdding(null);
        }} />
      )}
    </>
  );
}

/** The item full size in the app: a web page running, or a playlist stepping through its files. */
function Preview({ item, onClose }: { item: Item; onClose: () => void }) {
  const [i, setI] = useState(0);
  const n = item.media.length;
  const file = item.media[i];
  const step = (d: number) => setI((x) => (x + d + n) % n);
  useEffect(() => {
    if (item.kind !== "playlist" || n < 2) return;
    const t = setTimeout(() => step(1), isVideo(file) ? 15000 : 5000);
    return () => clearTimeout(t);
  }, [i, n]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => (e.key === "ArrowRight" ? step(1) : e.key === "ArrowLeft" ? step(-1) : null);
    if (n > 1) addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [n]);
  return (
    <Modal title={item.name} onClose={onClose} wide>
      <div className="modal-body">
        <div className="preview-stage">
          {item.kind === "page" ? (
            <PagePreview name={item.name} />
          ) : !n ? (
            <span className="glass-empty">Nothing in this playlist yet</span>
          ) : isVideo(file) ? (
            <Thumb key={file} name={item.name} file={file} play />
          ) : (
            <ItemThumb key={file} name={item.name} file={file} />
          )}
        </div>
        {item.kind === "page" ? (
          <p className="hint">This is the page running inside the app. Parts that load live data from other sites may stay empty here and still work on the screens.</p>
        ) : n > 1 && (
          <div className="preview-bar">
            <button className="btn sm" onClick={() => step(-1)}>Previous</button>
            <span className="mono meta">{i + 1} of {n}, {file}</span>
            <button className="btn sm" onClick={() => step(1)}>Next</button>
          </div>
        )}
      </div>
    </Modal>
  );
}

/** What an item looks like: a page running, or the first thing in its playlist. */
function Cover({ item }: { item: Item }) {
  const file = coverFile(item) ?? item.media[0];
  return item.kind === "playlist" && file ? <ItemThumb name={item.name} file={file} /> : <PagePreview name={item.name} card />;
}

/** One library item with the whole window. */
function ItemRoom({ item, hub, reload, say, onDeleted, onClose, onPreview }: { item: Item; hub: HubState; reload: () => void; say: Say; onDeleted: () => void; onClose: () => void; onPreview: () => void }) {
  const [target, setTarget] = useState("");
  const [busy, setBusy] = useState("");
  const names = (hosts: string[]) => hosts.map((h) => hub.players.find((p) => p.host === h)?.label || h).join(", ");
  const read = title(item.name, hub.content);

  async function upload(list: File[], folder: boolean, replace: boolean) {
    setBusy(replace ? "Replacing…" : "Uploading…");
    try {
      await putContent(item.name, await prepareFiles(list, folder, replace ? undefined : item.kind), replace);
      forgetPreviews(item.name);
      say(`${replace ? "Replaced" : "Updated"} ${read}. Send it to its screens to show the change.`);
      reload();
    } catch (e) {
      say(String(e), true);
    }
    setBusy("");
  }

  async function push() {
    setBusy("Sending…");
    try {
      await act("push", target, item.name);
      say(`Sent ${read} to ${names([target])}. It changes within 30 seconds.`);
      setTarget("");
    } catch (e) {
      say(String(e), true);
    }
    setBusy("");
  }

  async function pushToUsers() {
    setBusy("Sending…");
    try {
      await each(item.used_by, (h) => names([h]), (h) => act("push", h, item.name));
      say(`Sent the latest ${read} to ${names(item.used_by)}.`);
    } catch (e) {
      say(String(e), true);
    }
    setBusy("");
  }

  const on = item.used_by.length;
  return (
    <main className="room">
      <Stage name={read} kind="of-library" left={<button onClick={onClose}>All of the library</button>} right={<button onClick={onPreview}>Play it</button>}><Cover item={item} /></Stage>
      <div className="room-say">
        <p className="say">
          {on ? <>On {on > 3 ? `${count(on)} screens` : item.used_by.map((h, i) => <span key={h}>{i > 0 && (i === on - 1 ? " and " : ", ")}<b>{names([h])}</b></span>)}. Show it on </> : <>Not on any screen. Show it on </>}
          <select className="word" aria-label="Show it on" value={target} onChange={(e) => setTarget(e.target.value)}>
            <option value="" disabled>{hub.players.length ? (on ? "another" : "one") : "no screens yet"}</option>
            {hub.players.map((p) => <option key={p.host} value={p.host}>{p.label || p.host}</option>)}
          </select>{" "}
          {target && <button className="btn primary go" disabled={!!busy} onClick={push}>{busy || "Show it"}</button>}
        </p>
        <p className="aside">
          {kindLabel(item)}, {size(item.bytes)}, changed {item.modified ? ago(Date.now() / 1000 - item.modified) : "at an unknown time"}. {on > 0 && <button className="link" disabled={!!busy} onClick={pushToUsers}>Send the latest files to {on === 1 ? "its screen" : `its ${on} screens`}</button>}
        </p>
      </div>

      <section className="part" aria-label="Items">
        <div className="part-head"><h2>{item.kind === "playlist" ? "Playlist" : "Files"}</h2><p>{item.kind === "playlist" ? "Plays top to bottom. Send it to its screens after you change it." : "Send it to its screens after you change it."}</p></div>
        <div className="part-body">
        {item.kind === "playlist" ? (
          <PlaylistEditor item={item} say={say} reload={reload} />
        ) : busy ? (
          <p className="copy-sm muted">{busy}</p>
        ) : (
          <>
            <div className="pair">
              <Pickers onPick={(l, f) => upload(l, f, false)} filesLabel="Add files" folderLabel="Add folder" />
            </div>
            <div className="pair">
              <Pickers onPick={(l, f) => upload(l, f, true)} filesLabel="Replace files" folderLabel="Replace folder" />
            </div>
            <p className="hint">Adding keeps what's there and overwrites files with the same name. Replacing starts fresh.</p>
          </>
        )}
        </div>
      </section>

      <section className="part" aria-label="Delete">
        <div className="part-head"><h2>Delete</h2><p>This can't be undone.</p></div>
        <div className="part-body"><div>
        <ConfirmButton
          className="btn danger"
          label={item.used_by.length ? "Can't delete while it's on a screen" : "Delete from library"}
          confirm="Click again to delete"
          disabled={item.used_by.length > 0}
          title={item.used_by.length ? `Show something else on ${names(item.used_by)} first.` : ""}
          onConfirm={async () => {
            try {
              await deleteContent(item.name);
              forgetPreviews(item.name);
              say(`Deleted ${item.name}.`);
              onDeleted();
            } catch (e) {
              say(String(e), true);
            }
          }}
        />
        </div></div>
      </section>
    </main>
  );
}

type Shelf = { items: { item: Item; span: number }[]; height: number; rest: number };

/** Lays sheets edge to edge in rows that fill the width. A playlist is as wide as the frames in it. */
function lay(items: Item[], W: number, target: number): Shelf[] {
  const shelves: Shelf[] = [];
  let row: Shelf["items"] = [];
  const wide = () => row.reduce((n, x) => n + x.span, 0) * (16 / 9);
  const close = (last = false) => {
    const fill = W / wide();
    // The last row keeps the usual height when it's short, and the space left over is where the next sheet goes.
    const height = last && fill > target * 1.12 ? target : fill;
    shelves.push({ items: row, height, rest: last ? Math.max(0, W - wide() * height) : 0 });
    row = [];
  };
  for (const item of items) {
    row.push({ item, span: Math.min(3, Math.max(1, item.media.length)) });
    if (W / wide() <= target * 1.12) close();
  }
  if (row.length) close(true);
  else shelves.push({ items: [], height: target * 0.7, rest: W });
  return shelves;
}

/** Everything there is to show, laid edge to edge like prints on a table. */
export function Library({ hub, items, failed, lost, reload, say }: { hub: HubState; items: Item[] | null; failed: string; lost: boolean; reload: () => Promise<void>; say: Say }) {
  const [open, setOpen] = useState(demoParam("select") ?? "");
  const back = useRef({ name: "", top: 0 });
  const [adding, setAdding] = useState(demoParam("open") === "new");
  const [creating, setCreating] = useState<{ name: string; kind: "slide" | "link" } | null>(demoParam("open") === "slide" ? { name: "lobby/welcome", kind: "slide" } : null);
  const [dropped, setDropped] = useState<{ list: File[]; folder: boolean }>();
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const [previewing, setPreviewing] = useState<Item | null>(null);
  const [over, setOver] = useState("");
  const [query, setQuery] = useState("");
  const [table, width] = useWidth<HTMLDivElement>();
  const drop = useDrop((list, folder) => { setDropped({ list, folder }); setAdding(true); }, (why) => say(why, true));
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && !(e.target as HTMLElement).closest?.("input, textarea, select, dialog") && !document.querySelector("dialog[open]") && close();
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  }, []);
  useEffect(() => { reload(); }, [reload]);

  async function create(name: string, files: Upload[], message: string) {
    if (items?.some((item) => item.name === name)) throw new Error(`${name} already exists. Pick a different name.`);
    await putContent(name, files, true, true);
    say(message);
    setCreating(null);
    await reload();
    show(name);
  }

  function show(name: string) {
    if (!open) back.current = { name, top: scrollY };
    setOpen(name);
    scrollTo(0, 0);
  }
  function close() {
    setOpen("");
    requestAnimationFrame(() => {
      if (!back.current.name) return;
      scrollTo(0, back.current.top);
      document.querySelector<HTMLElement>(`[data-host="${CSS.escape(back.current.name)}"]`)?.focus({ preventScroll: true });
      back.current.name = "";
    });
  }
  const current = items?.find((i) => i.name === open);
  const screenName = (h: string) => hub.players.find((p) => p.host === h)?.label || h;
  const where = (i: Item) => (i.used_by.length > 2 ? `on ${i.used_by.length} screens` : i.used_by.length ? `on ${i.used_by.map(screenName).join(" and ")}` : "not on a screen");

  function openMenu(e: React.MouseEvent, i: Item) {
    e.preventDefault();
    const on = i.used_by.length;
    const box = e.currentTarget.getBoundingClientRect();
    const keyed = !e.clientX && !e.clientY;
    const read = title(i.name, hub.content);
    setMenu({ x: keyed ? box.left + 12 : e.clientX, y: keyed ? box.top + 24 : e.clientY, items: [
      { label: "Open", onClick: () => show(i.name) },
      { label: "Play it", onClick: () => setPreviewing(i) },
      { label: on ? `Send the latest files to ${on === 1 ? "its screen" : `its ${on} screens`}` : "Not on any screen", disabled: !on, onClick: async () => {
        try {
          await each(i.used_by, screenName, (h) => act("push", h, i.name));
          say(`Sent the latest ${read} to ${i.used_by.map(screenName).join(", ")}.`);
        } catch (err) {
          say(String(err), true);
        }
      } },
      "-",
      { label: on ? "Can't delete while it's on a screen" : "Delete from library", danger: true, disabled: !!on, confirm: "Click again to delete", onClick: async () => {
        try {
          await deleteContent(i.name);
          forgetPreviews(i.name);
          say(`Deleted ${read}.`);
          reload();
        } catch (err) {
          say(String(err), true);
        }
      } },
    ] });
  }

  const unused = items?.filter((i) => !i.used_by.length).length ?? 0;
  const q = query.trim().toLowerCase();
  const found = (items ?? []).filter((i) => !q || i.name.toLowerCase().includes(q) || title(i.name).toLowerCase().includes(q));
  const pointed = items?.find((i) => i.name === over);
  const shelves = width && items?.length ? lay(found, width, width < 620 ? 130 : Math.min(240, Math.max(150, width / 6.2))) : [];

  return (
    <>
      {current ? (
        <ItemRoom key={current.name} item={current} hub={hub} reload={reload} say={say} onDeleted={() => { setOpen(""); reload(); }} onClose={close} onPreview={() => setPreviewing(current)} />
      ) : (
        <main className={`library ${drop.over ? "drop-hover" : ""}`} {...drop.props}>
          <h1 className="unseen">Library</h1>
          <div ref={table} className="table">
            {items?.length ? shelves.map((s, n) => (
              <div key={n} className="shelf" style={{ height: s.height }}>
                {s.items.map(({ item, span }) => (
                  <button key={item.name} className="sheet" data-host={item.name} style={{ width: s.height * span * (16 / 9) }} onClick={() => show(item.name)} onContextMenu={(e) => openMenu(e, item)}
                    onPointerEnter={() => setOver(item.name)} onPointerLeave={() => setOver("")} aria-label={`${title(item.name, hub.content)}, ${kindLabel(item)}, ${where(item)}`}>
                    <span className="frames" aria-hidden="true">
                      {item.kind === "playlist" && item.media.length ? item.media.slice(0, 3).map((f) => <span key={f}><ItemThumb name={item.name} file={f} /></span>) : <span><Cover item={item} /></span>}
                    </span>
                    <span className="tab"><b>{title(item.name, hub.content)}</b></span>
                  </button>
                ))}
                {s.rest > 90 && <button className="blank" style={{ width: s.rest }} onClick={() => setAdding(true)}><span>{s.rest > 250 ? "Add something, or drop files here" : "Add"}</span></button>}
              </div>
            )) : (
              <Field className="nothing">
                <button className="nothing-sheet" data-lift onClick={() => setAdding(true)} disabled={!items} aria-label="Add something to show"><span className="face" data-rise={items ? 90 : 0} data-hot="true" /></button>
              </Field>
            )}
          </div>
          <Foot bad={!!failed && !items || lost} tools={!!items?.length && (
            <>
              <input className="find" type="search" value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Find content" aria-label="Find content" />
              <button className="tool" onClick={() => setAdding(true)}>Add content</button>
            </>
          )} say={lost ? <>The hub isn't answering. <span className="quiet">Screens keep playing what they have.</span></>
            : !items ? (failed ? <>The library didn't load. <button className="word" onClick={() => reload()}>Try again</button></> : "Opening the library")
            : pointed ? `${title(pointed.name, hub.content)} is ${where(pointed)}.`
            : !items.length ? <>Nothing to show yet. <button className="word" onClick={() => setAdding(true)}>Add something</button>, or drop files here.</>
            : q && !found.length ? <>Nothing here matches that. <button className="word" onClick={() => setQuery("")}>Show it all</button></>
            : `${count(items.length, true)} ${items.length === 1 ? "thing" : "things"} to show${unused ? `, ${count(unused)} not on a screen` : ", all of it on screens"}.`} />
        </main>
      )}
      {menu && <ContextMenu at={menu} onClose={() => setMenu(null)} />}
      {previewing && <Preview item={previewing} onClose={() => setPreviewing(null)} />}
      {adding && (
        <NewContent names={items?.map((item) => item.name) ?? []} dropped={dropped} onClose={() => { setAdding(false); setDropped(undefined); }} onDone={(n) => { reload().then(() => show(n)); }} say={say}
          onNext={(name, kind) => { setAdding(false); setCreating({ name, kind }); }} />
      )}
      {creating?.kind === "slide" && (
        <SlideEditor initial={demoParam("open") === "slide" ? { title: "Open late tonight", text: "Doors close at ten", background: "#1d3b2a", color: "#f4efe4", align: "center", clock: true } : undefined}
          onClose={() => setCreating(null)} onSave={(slide, files) => create(creating.name, [...files, jsonUpload("slide-1.slide", slide)], `Added ${creating.name} to the library.`)} />
      )}
      {creating?.kind === "link" && (
        <LinkEditor onClose={() => setCreating(null)} onSave={(url) => create(creating.name, [jsonUpload("link.link", { url })], `Added ${creating.name} to the library.`)} />
      )}
    </>
  );
}
