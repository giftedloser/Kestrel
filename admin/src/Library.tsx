import { useCallback, useEffect, useRef, useState } from "react";
import { blankSlide, ItemThumb, LinkEditor, SlideEditor } from "./Editors";
import {
  act, deleteContent, demoParam, forgetPreviews, jsonUpload, library, putContent, readFiles, readJson, removeFile, uploadId,
  type HubState, type Item, type PlaylistPlan, type Slide, type Upload,
} from "./hub";
import { ago, ConfirmButton, ContextMenu, isVideo, Modal, PageGlyph, PagePreview, Seg, SheetClose, size, Thumb, type MenuAt, type Say } from "./ui";

const NAME = /^[A-Za-z0-9][A-Za-z0-9._-]{0,62}(\/[A-Za-z0-9][A-Za-z0-9._-]{0,62})?$/;
const ACCEPT = "image/png,image/jpeg,image/gif,image/webp,image/avif,image/svg+xml,video/mp4,video/webm,application/pdf,.pdf,.html,.htm,.css,.js,.json,.woff,.woff2,.ttf,.otf";
const kindLabel = (i: Item) => (i.kind === "page" ? `Web page, ${i.files} files` : `Playlist, ${i.media.length} ${i.media.length === 1 ? "item" : "items"}`);
const stamp = uploadId;

/** Page folders retain their paths and PDFs; playlist PDFs become images. */
async function prepareFiles(list: File[], folder: boolean, kind?: "playlist" | "page"): Promise<Upload[]> {
  if (kind === "page" && !list.some((f) => /\.html?$/i.test(f.name))) return readFiles(list, folder);
  if (kind !== "playlist" && list.some((f) => /\.html?$/i.test(f.name))) {
    const out = await readFiles(list, folder);
    const pages = out.filter((u) => /\.html?$/i.test(u.path));
    const entries = pages.filter((u) => /^index\.html?$/i.test(u.path));
    const entry = entries.length === 1 ? entries[0] : pages.length === 1 && !pages[0].path.includes("/") ? pages[0] : null;
    if (!entry) throw new Error("Choose a page folder with one index.html at its root, or a single HTML entry at its root. Nested-only and ambiguous HTML entries are unsupported.");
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
function useDrop(onFiles: (list: File[]) => void) {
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
        if (e.dataTransfer.files.length) onFiles([...e.dataTransfer.files]);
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

function NewContent({ onClose, onNext, onDone, say, dropped, names }: { onClose: () => void; onNext: (name: string, kind: "slide" | "link") => void; onDone: (name: string) => void; say: Say; dropped?: File[]; names: string[] }) {
  const [name, setName] = useState("");
  const [kind, setKind] = useState<Kind>("files");
  const [picked, setPicked] = useState<{ list: File[]; folder: boolean } | null>(dropped ? { list: dropped, folder: false } : null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    const n = name.trim().replace(/^\/+|\/+$/g, "");
    if (!NAME.test(n)) return setError("Name it like venue/item, for example harbor-grill/lunch. Letters, numbers, dots, dashes, and underscores only.");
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
          <input value={name} onChange={(e) => { setName(e.target.value); setError(""); }} placeholder="harbor-grill/lunch" autoFocus spellCheck={false} />
        </label>
        {kind === "files" && (
          <div className="field">
            <span>Files</span>
            <div className="row-actions start">
              <Pickers onPick={(list, folder) => { setPicked({ list, folder }); setError(""); }} />
            </div>
            <p className="hint">{picked ? `${picked.list.length} ${picked.list.length === 1 ? "file" : "files"} selected${picked.folder ? " from a folder" : ""}.` : "You can also drag files onto the library. Reorder the playlist and set timing after you add it."}</p>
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

  async function save(extra: Upload[] = [], order = rows, message = "Playlist order and timing saved. Push it to screens to show the change.") {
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

  const drop = useDrop((l) => addFiles(l));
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
          <button className="btn primary" disabled={saved === null || !dirty || badSeconds} onClick={() => save().catch((e) => say(String(e), true))}>Save order and timing</button>
        </>
      )}
      {editing && (
        <SlideEditor initial={editing.slide} name={item.name} onClose={() => setEditing(null)} onSave={async (slide, files) => {
          await putContent(item.name, [...files, jsonUpload(editing.file, slide)], false);
          forgetPreviews(item.name);
          setEditing(null);
          say("Slide saved. Push it to screens to show the change.");
          reload();
        }} />
      )}
      {adding === "slide" && (
        <SlideEditor name={item.name} onClose={() => setAdding(null)} onSave={async (slide, files) => {
          const file = `slide-${stamp()}.slide`;
          await save([...files, jsonUpload(file, slide)], [...rows, { file }], "Slide added. Push it to screens to show it.");
          setAdding(null);
        }} />
      )}
      {adding === "link" && (
        <LinkEditor onClose={() => setAdding(null)} onSave={async (url) => {
          const file = `link-${stamp()}.link`;
          await save([jsonUpload(file, { url })], [...rows, { file, seconds: 30 }], "Link added. Push it to screens to show it.");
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
            <span className="mono meta">{i + 1} of {n} · {file}</span>
            <button className="btn sm" onClick={() => step(1)}>Next</button>
          </div>
        )}
      </div>
    </Modal>
  );
}

function ItemDetail({ item, hub, reload, say, onDeleted, open, onClose, onPreview }: { item: Item; hub: HubState; reload: () => void; say: Say; onDeleted: () => void; open: boolean; onClose: () => void; onPreview: () => void }) {
  const [target, setTarget] = useState("");
  const [busy, setBusy] = useState("");
  const names = (hosts: string[]) => hosts.map((h) => hub.players.find((p) => p.host === h)?.label || h).join(", ");

  async function upload(list: File[], folder: boolean, replace: boolean) {
    setBusy(replace ? "Replacing…" : "Uploading…");
    try {
      await putContent(item.name, await prepareFiles(list, folder, replace ? undefined : item.kind), replace);
      forgetPreviews(item.name);
      say(`${replace ? "Replaced" : "Updated"} ${item.name}. Push it to screens to show the change.`);
      reload();
    } catch (e) {
      say(String(e), true);
    }
    setBusy("");
  }

  async function push() {
    try {
      await act("push", target, item.name);
      say(`Pushed ${item.name} to ${names([target])}.`);
      setTarget("");
    } catch (e) {
      say(String(e), true);
    }
  }

  async function pushToUsers() {
    try {
      for (const h of item.used_by) await act("push", h, item.name);
      say(`Pushed the latest ${item.name} to ${names(item.used_by)}.`);
    } catch (e) {
      say(String(e), true);
    }
  }

  return (
    <aside className={`detail ${open ? "open" : ""}`} aria-label={`${item.name} details`}>
      <SheetClose onClose={onClose} />
      <div className="detail-head">
        <div className="detail-title">
          <h2>{item.name}</h2>
          <button className="link" onClick={onPreview}>Preview</button>
        </div>
        <p className="copy-sm muted">{kindLabel(item)}, {size(item.bytes)}</p>
      </div>
      <dl className="facts">
        <dt>Updated</dt>
        <dd>{item.modified ? ago(Date.now() / 1000 - item.modified) : "Unknown"}</dd>
        <dt>On screens</dt>
        <dd>{item.used_by.length ? names(item.used_by) : "None"}</dd>
      </dl>

      <section className="group" aria-label="Push">
        <label className="field">
          <span>Push to a screen</span>
          <select value={target} onChange={(e) => setTarget(e.target.value)}>
            <option value="" disabled>Choose a screen</option>
            {hub.players.map((p) => (
              <option key={p.host} value={p.host}>{p.label || p.host}{p.content === item.name ? " (showing this)" : ""}</option>
            ))}
          </select>
        </label>
        <button className="btn primary" disabled={!target} onClick={push}>Push to screen</button>
        {item.used_by.length > 0 && <button className="btn" onClick={pushToUsers}>Push latest to its {item.used_by.length === 1 ? "screen" : `${item.used_by.length} screens`}</button>}
      </section>

      <section className="group" aria-label="Items">
        <h3>{item.kind === "playlist" ? "Playlist" : "Files"}</h3>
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
      </section>

      <div className="group quiet">
        <ConfirmButton
          className="btn ghost danger"
          label={item.used_by.length ? "Can't delete while it's on a screen" : "Delete from library"}
          confirm="Click again to delete"
          disabled={item.used_by.length > 0}
          title={item.used_by.length ? `Push other content to ${names(item.used_by)} first.` : ""}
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
      </div>
    </aside>
  );
}

export function Library({ hub, refresh, say }: { hub: HubState; refresh: () => void; say: Say }) {
  const [items, setItems] = useState<Item[] | null>(null);
  const [selected, setSelected] = useState(demoParam("select") ?? "");
  const [adding, setAdding] = useState(demoParam("open") === "new");
  const [creating, setCreating] = useState<{ name: string; kind: "slide" | "link" } | null>(demoParam("open") === "slide" ? { name: "lobby/welcome", kind: "slide" } : null);
  const [dropped, setDropped] = useState<File[]>();
  const [sheet, setSheet] = useState(false);
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const [previewing, setPreviewing] = useState<Item | null>(null);
  const drop = useDrop((l) => { setDropped(l); setAdding(true); });
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setSheet(false);
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  }, []);

  const reload = useCallback(async () => {
    try {
      const list = await library();
      setItems(list);
      setSelected((s) => s || list[0]?.name || "");
    } catch (e) {
      say(`Can't load the library. ${e}`, true);
    }
    refresh();
  }, [refresh, say]);

  useEffect(() => {
    reload();
  }, [reload]);

  // Keep screen counts current when other admins or screens change things.
  useEffect(() => {
    const t = setInterval(() => library().then(setItems).catch(() => {}), 10000);
    return () => clearInterval(t);
  }, []);

  async function create(name: string, files: Upload[], message: string) {
    if (items?.some((item) => item.name === name)) throw new Error(`${name} already exists. Pick a different name.`);
    await putContent(name, files, true, true);
    say(message);
    setCreating(null);
    setSelected(name);
    reload();
  }

  const current = items?.find((i) => i.name === selected);
  const screenName = (h: string) => hub.players.find((p) => p.host === h)?.label || h;

  function openMenu(e: React.MouseEvent, i: Item) {
    e.preventDefault();
    setSelected(i.name);
    const on = i.used_by.length;
    setMenu({ x: e.clientX, y: e.clientY, items: [
      { label: "Preview", onClick: () => setPreviewing(i) },
      { label: "Open details", onClick: () => setSheet(true) },
      { label: on ? `Push latest to its ${on === 1 ? "screen" : `${on} screens`}` : "Not on any screen", disabled: !on, onClick: async () => {
        try {
          for (const h of i.used_by) await act("push", h, i.name);
          say(`Pushed the latest ${i.name} to ${i.used_by.map(screenName).join(", ")}.`);
        } catch (err) {
          say(String(err), true);
        }
      } },
      "-",
      { label: on ? "Can't delete while it's on a screen" : "Delete from library", danger: true, disabled: !!on, confirm: "Click again to delete", onClick: async () => {
        try {
          await deleteContent(i.name);
          forgetPreviews(i.name);
          say(`Deleted ${i.name}.`);
          setSelected("");
          reload();
        } catch (err) {
          say(String(err), true);
        }
      } },
    ] });
  }
  const cover = (i: Item) => i.media.find((f) => !isVideo(f) && !/\.link$/i.test(f)) ?? i.media[0];

  return (
    <>
      <div className="toolbar page-head">
        <div>
          <h1 className="page-title">Library</h1>
          <p className="copy-sm muted">{items ? `${items.length} ${items.length === 1 ? "item" : "items"} · ${size(items.reduce((n, i) => n + i.bytes, 0))}` : "Loading the library"}</p>
        </div>
        <div className="bar-actions">
          <button className="btn primary" onClick={() => setAdding(true)}>New content</button>
        </div>
      </div>
      <div className="layout">
        <section aria-label="Library" className={drop.over ? "drop-hover" : ""} {...drop.props}>
          {items && items.length === 0 ? (
            <div className="empty">
              <h2>The library is empty</h2>
              <p className="copy-sm muted">Add images, videos, or PDFs, a message slide, a web link, or a web page folder. You can drag files here too.</p>
              <div><button className="btn primary" onClick={() => setAdding(true)}>New content</button></div>
            </div>
          ) : (
            <div className="wall">
              {items?.map((i) => (
                <button key={i.name} className="screen" aria-pressed={i.name === selected} onClick={() => { setSelected(i.name); setSheet(true); }} onContextMenu={(e) => openMenu(e, i)}>
                  <div className="glass-frame">
                    <div className="glass cover" aria-hidden="true">
                      {i.kind === "playlist" && i.media[0] ? (
                        <ItemThumb name={i.name} file={cover(i)} />
                      ) : (
                        <>
                          <span className="glass-empty page"><PageGlyph />Web page</span>
                          <PagePreview name={i.name} card />
                        </>
                      )}
                      {i.kind === "playlist" && i.media.length > 1 && <span className="count">{i.media.length}</span>}
                    </div>
                  </div>
                  <div className="card-body">
                    <div className="caption">
                      <span className="host">{i.name.split("/").pop()}</span>
                      <span className="mono meta">{size(i.bytes)}</span>
                    </div>
                    <span className="caption-sub">{[i.name.includes("/") && i.name.split("/")[0], i.used_by.length ? `on ${i.used_by.length} ${i.used_by.length === 1 ? "screen" : "screens"}` : "not on any screen"].filter(Boolean).join(" · ")}</span>
                  </div>
                </button>
              ))}
            </div>
          )}
        </section>
        {current ? (
          <ItemDetail key={current.name} item={current} hub={hub} reload={reload} say={say} onDeleted={() => { setSelected(""); setSheet(false); reload(); }} open={sheet} onClose={() => setSheet(false)} onPreview={() => setPreviewing(current)} />
        ) : (
          <aside className="detail placeholder">
            <p className="copy-sm muted">Select an item to push it, edit it, or delete it.</p>
          </aside>
        )}
      </div>
      {sheet && <div className="sheet-backdrop" onClick={() => setSheet(false)} aria-hidden="true" />}
      {menu && <ContextMenu at={menu} onClose={() => setMenu(null)} />}
      {previewing && <Preview item={previewing} onClose={() => setPreviewing(null)} />}
      {adding && (
        <NewContent names={items?.map((item) => item.name) ?? []} dropped={dropped} onClose={() => { setAdding(false); setDropped(undefined); }} onDone={(n) => { setSelected(n); reload(); }} say={say}
          onNext={(name, kind) => { setAdding(false); setCreating({ name, kind }); }} />
      )}
      {creating?.kind === "slide" && (
        <SlideEditor initial={demoParam("open") === "slide" ? { title: "Happy hour 3 to 6", text: "Half-price appetizers at the bar every weekday", background: "#1d3b2a", color: "#f4efe4", align: "center", clock: true } : undefined}
          onClose={() => setCreating(null)} onSave={(slide, files) => create(creating.name, [...files, jsonUpload("slide-1.slide", slide)], `Added ${creating.name} to the library.`)} />
      )}
      {creating?.kind === "link" && (
        <LinkEditor onClose={() => setCreating(null)} onSave={(url) => create(creating.name, [jsonUpload("link.link", { url })], `Added ${creating.name} to the library.`)} />
      )}
    </>
  );
}
