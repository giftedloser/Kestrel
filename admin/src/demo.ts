// Fake hub for previewing the UI in a browser during development (and for the user guide screenshots).
// Never bundled into the app: hub.ts only imports it when running outside Tauri in dev mode.
import staffBoard from "./demo-assets/staff-board.png?url";
import type { HubState, Item, Player, Settings } from "./hub";

const now = () => Date.now() / 1000;
const S = (o: Partial<Settings> = {}): Settings => ({ fit: "fit", rotate: 0, loop: true, interval: 10, resolution: "1920x1080", zoom: 100, ...o });
const rid = (c: string) => `${c.replace("/", "_")}-${Math.random().toString(16).slice(2, 14).padEnd(12, "0")}`;
const P = (p: Partial<Player> & { host: string }): Player => ({ online: true, synced: true, settings: S(), schedule: [], history: [], player: "Windows 1.1.0", pairing: "own", ...p });
const R = (c: string) => `${c.replace("/", "_")}-4f1c09ab22de`;

const hub: HubState = {
  now: now(),
  https: true,
  options_pin: false,
  fingerprint: "7A3F9C0E52B1D84466A0C2F19E7B3D5508C4A1E6F2B9D0377C5E8A41B6F02D93",
  content: ["staff-board", "blue-spruce/specials", "lobby/welcome", "sunrise-cafe/breakfast", "sunrise-cafe/dinner", "harbor-grill/drinks", "harbor-grill/lunch"],
  players: [
    P({ host: "staff-room", label: "Staff room", group: "Back of house", location: "Kitchen break room", seen: now() - 4, ip: "10.20.4.31", uptime: 86400 * 3, content: "staff-board", release: R("staff-board"), version: R("staff-board"), showing_content: "staff-board", shot_at: now() - 50 }),
    P({ host: "office-hall", label: "Office hallway", group: "Back of house", location: "Outside the office", seen: now() - 11, ip: "10.20.4.32", uptime: 86400 * 3, content: "staff-board", release: R("staff-board"), version: R("staff-board"), showing_content: "staff-board", shot_at: now() - 95 }),
    P({ host: "bar-1", player: "Android 1.1.0", label: "Bar specials", group: "Blue Spruce Bar", seen: now() - 6, ip: "10.20.7.40", uptime: 86400, content: "blue-spruce/specials", release: R("blue-spruce/specials"), version: R("blue-spruce/specials"), settings: S({ rotate: 90 }) }),
    P({
      host: "cafe-1", player: "Raspberry Pi 1.1.0", label: "Sunrise Cafe host stand", group: "Sunrise Cafe", location: "Entrance", seen: now() - 8, ip: "10.20.6.12", uptime: 86400 * 5,
      content: "sunrise-cafe/dinner", release: R("sunrise-cafe/dinner"), version: R("sunrise-cafe/dinner"), showing_content: "sunrise-cafe/breakfast",
      schedule: [{ days: [0, 1, 2, 3, 4], start: "06:00", end: "11:00", content: "sunrise-cafe/breakfast", release: R("sunrise-cafe/breakfast") }, { days: [5, 6], start: "07:00", end: "13:00", content: "sunrise-cafe/breakfast", release: R("sunrise-cafe/breakfast") }],
    }),
    P({ host: "cafe-2", player: "Raspberry Pi 1.1.0", label: "Sunrise Cafe counter", group: "Sunrise Cafe", online: false, seen: now() - 7300, ip: "10.20.6.13", uptime: 3600, content: "sunrise-cafe/dinner", release: R("sunrise-cafe/dinner"), version: R("sunrise-cafe/dinner") }),
    P({ host: "grill-menu-1", player: "web", web_code: "74RMGP3A", label: "Harbor Grill lunch", group: "Harbor Grill", location: "Above the host stand", seen: now() - 12, ip: "10.20.5.21", uptime: 86400 * 12, content: "harbor-grill/lunch", release: R("harbor-grill/lunch"), version: R("harbor-grill/lunch"), history: [{ release: "harbor-grill_lunch-11aa22bb33cc", content: "harbor-grill/lunch" }], settings: S({ zoom: 96 }) }),
    P({ host: "grill-menu-2", player: "Android 1.1.0", label: "Harbor Grill drinks", group: "Harbor Grill", location: "Bar back wall", synced: false, seen: now() - 3, ip: "10.20.5.22", uptime: 86400 * 12, content: "harbor-grill/drinks", release: R("harbor-grill/drinks"), version: "harbor-grill_drinks-000000000000", override: true }),
    P({ host: "grill-menu-3", seen: now() - 2, ip: "10.20.5.23", uptime: 600, player: "" }),
  ],
};

const swatch = (hue: number, text: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 90"><rect width="160" height="90" fill="hsl(${hue} 40% 34%)"/><text x="12" y="76" font-family="sans-serif" font-size="17" fill="#fff">${text}</text></svg>`;
const media: Record<string, string[]> = {
  "blue-spruce/specials": ["01-soup.svg", "02-pie.svg", "03-cake.svg"],
  "sunrise-cafe/breakfast": ["01-pancakes.svg", "02-omelet.svg"],
  "lobby/welcome": ["01-welcome.slide", "02-happy-hour.slide", "03-weather.link"],
};
const texts: Record<string, unknown> = {
  "lobby/welcome/01-welcome.slide": { title: "Welcome in", text: "Glad you're here", background: "#12324a", color: "#ffffff", align: "center", clock: true },
  "lobby/welcome/02-happy-hour.slide": { title: "Happy hour 3 to 6", text: "Half-price appetizers at the bar\nevery weekday", background: "#1d3b2a", color: "#f4efe4", align: "left", clock: false },
  "lobby/welcome/03-weather.link": { url: "https://forecast.weather.gov/" },
  "lobby/welcome/playlist.json": { items: [{ file: "01-welcome.slide", seconds: 8 }, { file: "02-happy-hour.slide", seconds: 12 }, { file: "03-weather.link", seconds: 30 }] },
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
    if (path.startsWith("/api/shot")) return (await (await fetch(staffBoard)).arrayBuffer()) as T;
    const q = new URLSearchParams(path.split("?")[1]);
    const text = texts[`${q.get("name")}/${q.get("path")}`];
    if (text) return new TextEncoder().encode(JSON.stringify(text)).buffer as T;
    if (/[.](slide|link|json)$/.test(q.get("path") ?? "")) throw "not found";
    const file = decodeURIComponent(path.split("path=")[1] ?? "");
    return new TextEncoder().encode(swatch(file.length * 37, file.replace(/^\d+-|\.svg$/g, ""))).buffer as T;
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
    hub.players.push(P({ host: body.host, label: body.label, location: body.location, online: false }));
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
