// Fake hub for previewing the UI in a browser during development (and for the user guide screenshots).
// Never bundled into the app: hub.ts only imports it when running outside Tauri in dev mode.
import { art } from "./demo-art";
import type { HubState, Item, Player, Settings } from "./hub";

const now = () => Date.now() / 1000;
const S = (o: Partial<Settings> = {}): Settings => ({ fit: "fit", rotate: 0, loop: true, interval: 10, resolution: "1920x1080", zoom: 100, ...o });
const rid = (c: string) => `${c.replace("/", "_")}-${Math.random().toString(16).slice(2, 14).padEnd(12, "0")}`;
const P = (p: Partial<Player> & { host: string }): Player => ({ online: true, synced: true, settings: S(), schedule: [], history: [], player: "Windows 1.1.0", pairing: "own", ...p });
const R = (c: string) => `${c.replace("/", "_")}-4f1c09ab22de`;


const ALL = ["ink/rings", "ink/cut", "ink/moon-run", "light/low-sun", "light/drift", "light/fold", "slow", "tide", "lobby/hello"];
// The artwork behind each name, and the pictures in each playlist. The rest are web pages.
const look: Record<string, string> = { "ink/rings": "rings", "ink/cut": "cut", "ink/moon-run": "moon", "light/low-sun": "sun", "light/drift": "drift", "light/fold": "fold", slow: "slow", tide: "tide" };
const media: Record<string, string[]> = {
  "ink/rings": ["01-rings.jpg"],
  "ink/moon-run": ["01-moon.jpg", "02-cut.jpg"],
  "light/low-sun": ["01-sun.jpg", "02-tide.jpg"],
  "light/drift": ["01-drift.jpg"],
  "light/fold": ["01-fold.jpg", "02-drift.jpg"],
  tide: ["01-tide.jpg"],
  "lobby/hello": ["01-hello.slide", "02-tonight.slide", "03-weather.link"],
};
const slot = (content: string, start: string, end: string, days = [0, 1, 2, 3, 4, 5, 6]) => ({ days, start, end, content, release: R(content) });
const on = (content: string, showing = content) => ({ content, release: R(content), version: R(content), showing_content: showing });

const hub: HubState = {
  now: now(),
  https: true,
  options_pin: false,
  fingerprint: "7A3F9C0E52B1D84466A0C2F19E7B3D5508C4A1E6F2B9D0377C5E8A41B6F02D93",
  content: [...ALL].sort(),
  players: [
    P({ host: "long-wall", label: "Long wall", group: "Ground floor", location: "Opposite the lifts", seen: now() - 4, ip: "10.20.4.31", uptime: 86400 * 12, ...on("light/low-sun"), history: [{ release: R("tide"), content: "tide" }], shot_at: now() - 22, schedule: [slot("tide", "07:00", "13:00"), slot("ink/moon-run", "19:20", "23:00")] }),
    P({ host: "lift-2", label: "Lift 2", group: "Ground floor", online: false, seen: now() - 19000, ip: "10.20.4.32", uptime: 3600, ...on("light/drift"), schedule: [slot("slow", "06:00", "10:00")] }),
    P({ host: "atrium", player: "Android 1.3.0", label: "Atrium", group: "Ground floor", seen: now() - 11, ip: "10.20.4.33", uptime: 86400 * 3, ...on("slow"), shot_at: now() - 95, schedule: [slot("light/drift", "06:10", "10:40"), slot("slow", "17:00", "21:00")] }),
    P({ host: "north-stair", label: "North stair", group: "Ground floor", seen: now() - 6, ip: "10.20.4.34", uptime: 86400, ...on("ink/rings"), shot_at: now() - 40, schedule: [slot("ink/cut", "16:00", "21:30")] }),
    P({ host: "workshop", player: "web", web_code: "74RMGP3A", label: "Workshop", group: "Out back", seen: now() - 12, ip: "10.20.5.21", uptime: 86400 * 5, ...on("ink/cut"), shot_at: now() - 31, settings: S({ zoom: 96 }), schedule: [slot("light/fold", "08:30", "12:15", [0, 1, 2, 3, 4])] }),
    P({ host: "roof", player: "Raspberry Pi 1.3.0", label: "Roof", group: "Out back", seen: now() - 8, ip: "10.20.5.22", uptime: 86400 * 5, ...on("tide"), shot_at: now() - 50, schedule: [slot("ink/moon-run", "21:00", "02:00")] }),
    P({ host: "gate", label: "Gate", group: "Out back", seen: now() - 3, ip: "10.20.5.23", uptime: 86400 * 2, ...on("light/fold"), override: true, shot_at: now() - 70 }),
    P({ host: "darkroom", label: "Darkroom", seen: now() - 9, ip: "10.20.6.14", uptime: 86400 * 2, ...on("ink/moon-run"), shot_at: now() - 64, schedule: [slot("ink/rings", "10:00", "15:30")] }),
    P({ host: "yard", label: "Yard", seen: now() - 5, ip: "10.20.6.15", uptime: 86400 * 12, ...on("light/drift"), settings: S({ rotate: 90 }), shot_at: now() - 18 }),
  ],
};

export const demoPage = async (name: string) => {
  const url = await new Promise<string>(async (done) => { const r = new FileReader(); r.onload = () => done(String(r.result)); r.readAsDataURL(await art(look[name] ?? "slow")); });
  return "data:text/html," + encodeURIComponent(`<body style="margin:0;height:100vh;background:url('${url}') center/cover">`);
};

const texts: Record<string, unknown> = {
  "lobby/hello/01-hello.slide": { title: "Hello", text: "Come on in", background: "#ff5a36", color: "#1a0d08", align: "left", clock: true },
  "lobby/hello/02-tonight.slide": { title: "Open late tonight", text: "Doors close at ten", background: "#123c2f", color: "#d9ffe9", align: "left", clock: false },
  "lobby/hello/03-weather.link": { url: "https://forecast.weather.gov/" },
  "lobby/hello/playlist.json": { items: [{ file: "01-hello.slide", seconds: 8 }, { file: "02-tonight.slide", seconds: 12 }, { file: "03-weather.link", seconds: 30 }] },
};

function items(): Item[] {
  return hub.content.map((name) => ({
    name,
    kind: media[name] ? "playlist" : "page",
    files: media[name]?.length ?? 6,
    bytes: (media[name]?.length ?? 6) * 420_000,
    modified: now() - 86400 * 2,
    media: media[name] ?? [],
    used_by: hub.players.filter((p) => p.content === name).map((p) => p.host),
  }));
}

const q = new URLSearchParams(location.search);
if (q.has("empty")) { hub.players = []; hub.content = []; }
// Busy states for checking the layout: one of each, or a lot of screens.
if (q.has("mixed")) {
  Object.assign(hub.players[2], { synced: false });
  Object.assign(hub.players[6], { content: undefined, release: undefined, version: undefined, showing_content: undefined, shot_at: undefined });
}
if (q.has("many")) hub.players = Array.from({ length: 40 }, (_, i) => ({ ...hub.players[i % 9], host: `s${i}`, label: `${hub.players[i % 9].label}${i > 8 ? ` ${Math.floor(i / 9) + 1}` : ""}` }));

let token = "3f9c0a7be21d4c6e8a5f0b1d2e3c4a5b6c7d";

export async function demo<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  await new Promise((r) => setTimeout(r, 150));
  hub.now = now();
  const path = String(args.path ?? "");
  const body = (args.body ?? {}) as Record<string, any>;
  if (cmd === "connect") {
    if (args.password !== "demo") throw "Wrong password. The demo password is demo.";
    return structuredClone(hub) as T;
  }
  if (cmd === "setup_hub") return { url: "https://signage-hub:8443", ca: "", fingerprint: hub.fingerprint } as T;
  if (cmd === "api_bytes") {
    if (path.startsWith("/api/shot")) {
      const p = hub.players.find((x) => x.host === new URLSearchParams(path.split("?")[1]).get("host"));
      const tall = p && p.settings.rotate % 180 === 90;
      return (await (await art(look[p?.showing_content ?? p?.content ?? ""] ?? "drift", tall ? 720 : 1280, tall ? 1280 : 720)).arrayBuffer()) as T;
    }
    const q = new URLSearchParams(path.split("?")[1]);
    const text = texts[`${q.get("name")}/${q.get("path")}`];
    if (text) return new TextEncoder().encode(JSON.stringify(text)).buffer as T;
    if (/[.](slide|link|json)$/.test(q.get("path") ?? "")) throw "not found";
    const file = q.get("path") ?? "";
    return (await (await art(file.replace(/^\d+-|\..*$/g, ""))).arrayBuffer()) as T;
  }
  if (path === "/api/library") return { items: items() } as T;
  if (path === "/api/token") {
    if (args.body) token = Array.from(crypto.getRandomValues(new Uint8Array(18)), (b) => b.toString(16).padStart(2, "0")).join("");
    return { token } as T;
  }
  if (path === "/api/alert") hub.alert = { id: String(Date.now()), title: body.title, text: body.text, level: body.level, group: body.group, at: now() };
  if (path === "/api/alert/clear") hub.alert = null;
  if (path === "/api/add") {
    if (hub.players.some((p) => p.host === body.host)) throw `${body.host} is already on the list`;
    hub.players.push(P({ host: body.host, label: body.label, location: body.location, group: body.group || undefined, online: false }));
  }
  if (path === "/api/content/put") {
    if (!hub.content.includes(body.name)) hub.content.push(body.name);
    hub.content.sort();
    return { ok: true, name: body.name } as T;
  }
  if (path === "/api/content/delete") hub.content = hub.content.filter((c) => c !== body.name);
  if (path === "/api/content/remove-file") media[body.name] = (media[body.name] ?? []).filter((f) => f !== body.path);
  const targets = body.host === "*" ? hub.players : hub.players.filter((p) => p.host === body.host);
  for (const p of targets) {
    if (path === "/api/push" && (body.content || p.content)) {
      p.content = body.content || p.content;
      p.release = rid(p.content!);
      p.synced = false;
      setTimeout(() => (p.synced = true), 4000);
    }
    if (path === "/api/screenshot") p.shot_at = now();
    if (path === "/api/edit") Object.assign(p, Object.fromEntries(Object.entries(body).filter(([k]) => k !== "host")));
    if (path === "/api/forget") hub.players = hub.players.filter((x) => x !== p);
  }
  return structuredClone(hub) as T;
}
