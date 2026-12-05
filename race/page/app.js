// OOTRR race lobbies: host or join a lobby, ready up, start together and watch
// each other's progress. Talks to the race relay (race/relay) over a websocket.
// Nothing here needs an account: your name and a per-lobby token live in this
// browser's storage, so a reload puts you back in your place.

const CATS = [
  ["checks", "Checks"],
  ["items", "Items"],
  ["rewards", "Rewards"],
];
const CODE_ALPHABET = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";

// ---- small helpers ---------------------------------------------------------

const store = {
  get(key, fallback) {
    try {
      const v = localStorage.getItem(`ootrr-race:${key}`);
      return v == null ? fallback : JSON.parse(v);
    } catch {
      return fallback;
    }
  },
  set(key, value) {
    try {
      if (value == null) localStorage.removeItem(`ootrr-race:${key}`);
      else localStorage.setItem(`ootrr-race:${key}`, JSON.stringify(value));
    } catch {}
  },
};

const relayOverride = (() => {
  const q = new URLSearchParams(location.search).get("relay");
  if (q) sessionStorage.setItem("ootrr-race-relay", q);
  return q || sessionStorage.getItem("ootrr-race-relay") || "";
})();
const RELAY = (relayOverride || window.OOTRR_RELAY || location.origin).replace(/\/+$/, "");

async function api(path, opts = {}) {
  const r = await fetch(RELAY + path, {
    ...opts,
    headers: opts.body ? { "Content-Type": "application/json" } : undefined,
  });
  const body = r.status === 204 ? null : await r.json().catch(() => null);
  if (!r.ok) throw new Error(body?.error || `The relay answered ${r.status}.`);
  return body;
}

function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs ?? {})) {
    if (v == null || v === false) continue;
    if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (k === "class") el.className = v;
    else if (k === "value") el.value = v;
    else if (k === "checked") el.checked = !!v;
    else el.setAttribute(k, v === true ? "" : v);
  }
  for (const kid of kids.flat(Infinity)) {
    if (kid == null || kid === false) continue;
    el.append(kid instanceof Node ? kid : String(kid));
  }
  return el;
}

const $ = (sel, root = document) => root.querySelector(sel);

// Like replaceChildren, but conditional parts (false, null) are left out instead of printed.
function fill(el, ...kids) {
  el.replaceChildren(...kids.flat(Infinity).filter((k) => k != null && k !== false && k !== ""));
}

function normalizeCode(text) {
  const c = String(text ?? "").trim().toUpperCase().replace(/^#/, "");
  return c.length === 5 && [...c].every((ch) => CODE_ALPHABET.includes(ch)) ? c : null;
}

function clock(ms, tenths = false) {
  const neg = ms < 0;
  ms = Math.abs(ms);
  const s = Math.floor(ms / 1000);
  const hh = Math.floor(s / 3600);
  const mm = String(Math.floor((s % 3600) / 60)).padStart(2, "0");
  const ss = String(s % 60).padStart(2, "0");
  const t = tenths ? `.${Math.floor((ms % 1000) / 100)}` : "";
  return `${neg ? "-" : ""}${hh}:${mm}:${ss}${t}`;
}

function inviteLink(code) {
  const u = new URL(location.href);
  u.hash = code;
  u.search = relayOverride ? `?relay=${encodeURIComponent(relayOverride)}` : "";
  return u.href;
}

async function copy(text, button) {
  try {
    await navigator.clipboard.writeText(text);
    if (button) {
      const old = button.textContent;
      button.textContent = "Copied";
      setTimeout(() => (button.textContent = old), 1200);
    }
  } catch {
    prompt("Copy this:", text);
  }
}

function toast(text, kind = "err") {
  const box = $("#toasts") ?? document.body.appendChild(h("div", { id: "toasts" }));
  const t = h("div", { class: `toast ${kind}` }, text);
  box.append(t);
  setTimeout(() => t.remove(), 5000);
}

// ---- state -------------------------------------------------------------

const S = {
  name: store.get("name", ""),
  view: { checks: true, items: true, rewards: true, others: true, ...store.get("view", {}) },
  code: null,
  lobby: null,
  you: null,
  ws: null,
  offset: 0, // relay clock minus ours
  joined: false,
  retry: 0,
  retryTimer: null,
  homeTimer: null,
};

const now = () => Date.now() + S.offset;
const me = () => S.lobby?.players.find((p) => p.pid === S.you?.pid);
const app = () => $("#app");

// ---- home --------------------------------------------------------------

function nameField() {
  return h(
    "label",
    { class: "field" },
    h("span", null, "Your name"),
    h("input", {
      id: "name",
      maxlength: 24,
      value: S.name,
      placeholder: "What other racers see",
      autocomplete: "nickname",
      oninput: (e) => {
        S.name = e.target.value.trim();
        store.set("name", S.name);
      },
    }),
  );
}

function needName() {
  if (S.name) return false;
  toast("Pick a name first.");
  $("#name")?.focus();
  return true;
}

function renderHome() {
  clearInterval(S.homeTimer);
  document.title = "OOTRR Race Lobbies";
  const pwBox = h("input", { id: "host-password", type: "password", maxlength: 64, placeholder: "Password", disabled: true });
  const hostForm = h(
    "form",
    {
      class: "card",
      onsubmit: async (e) => {
        e.preventDefault();
        if (needName()) return;
        const f = e.target;
        const priv = f.visibility.value === "private";
        if (priv && !f.password.value) return toast("A private lobby needs a password.");
        const button = f.querySelector("button[type=submit]");
        button.disabled = true;
        try {
          const r = await api("/api/lobbies", {
            method: "POST",
            body: JSON.stringify({
              name: f.lobbyname.value,
              public: !priv,
              password: priv ? f.password.value : "",
              share: Object.fromEntries(CATS.map(([k]) => [k, f[`share-${k}`].checked])),
              countdown: Number(f.countdown.value),
              racetime: f.racetime.value,
              seed: f.seed.value,
            }),
          });
          store.set(`lobby:${r.code}`, { hostKey: r.hostKey, password: priv ? f.password.value : "" });
          location.hash = r.code;
        } catch (err) {
          toast(err.message);
          button.disabled = false;
        }
      },
    },
    h("h2", null, "Host a lobby"),
    h("label", { class: "field" }, h("span", null, "Lobby name"), h("input", { name: "lobbyname", maxlength: 40, placeholder: "Sunday race" })),
    h(
      "fieldset",
      { class: "choices" },
      h("legend", null, "Who can find it"),
      h("label", null, h("input", { type: "radio", name: "visibility", value: "public", checked: true, onchange: () => (pwBox.disabled = true) }), " Public, listed below"),
      h("label", null, h("input", { type: "radio", name: "visibility", value: "private", onchange: () => (pwBox.disabled = false, pwBox.focus()) }), " Private, code and password"),
      Object.assign(pwBox, { name: "password" }),
    ),
    h(
      "fieldset",
      { class: "choices" },
      h("legend", null, "What racers see of each other"),
      CATS.map(([k, label]) => h("label", null, h("input", { type: "checkbox", name: `share-${k}`, checked: true }), ` ${label}`)),
      h("p", { class: "hint" }, "Anything left out is never sent to anyone. Finish times are always shown."),
    ),
    h(
      "label",
      { class: "field" },
      h("span", null, "Countdown"),
      h("select", { name: "countdown" }, [5, 10, 15, 30, 60].map((s) => h("option", { value: s, selected: s === 10 }, `${s} seconds`))),
    ),
    h("label", { class: "field" }, h("span", null, "racetime.gg room (optional)"), h("input", { name: "racetime", type: "url", placeholder: "https://racetime.gg/…" })),
    h("label", { class: "field" }, h("span", null, "Seed or settings (optional)"), h("input", { name: "seed", maxlength: 300, placeholder: "A settings string, a seed link, a preset name" })),
    h("div", { class: "row" }, h("button", { type: "submit", class: "primary" }, "Host lobby")),
  );

  const joinForm = h(
    "form",
    {
      class: "card",
      onsubmit: (e) => {
        e.preventDefault();
        const code = normalizeCode(e.target.code.value);
        if (!code) return toast("A lobby code is 5 letters and numbers.");
        location.hash = code;
      },
    },
    h("h2", null, "Join by code"),
    h(
      "div",
      { class: "row" },
      h("input", {
        name: "code",
        class: "code-input",
        maxlength: 5,
        placeholder: "ABCDE",
        autocomplete: "off",
        spellcheck: "false",
        oninput: (e) => (e.target.value = e.target.value.toUpperCase()),
      }),
      h("button", { type: "submit", class: "primary" }, "Join"),
    ),
  );

  const list = h("div", { class: "lobby-list" }, h("p", { class: "muted" }, "Looking for lobbies…"));
  const refresh = async () => {
    try {
      const { lobbies } = await api("/api/lobbies");
      fill(list, 
        lobbies.length
          ? h(
              "table",
              { class: "lobbies" },
              h("thead", null, h("tr", null, h("th", null, "Lobby"), h("th", null, "Code"), h("th", null, "Racers"), h("th", null, "State"), h("th"))),
              h(
                "tbody",
                null,
                lobbies.map((l) =>
                  h(
                    "tr",
                    null,
                    h("td", null, l.name),
                    h("td", { class: "mono" }, l.code),
                    h("td", null, l.racers),
                    h("td", null, stateLabel(l.state, l.startAt)),
                    h("td", null, h("a", { class: "button", href: `#${l.code}` }, l.state === "open" ? "Join" : "Watch")),
                  ),
                ),
              ),
            )
          : h("p", { class: "muted" }, "No public lobbies right now. Host one!"),
      );
    } catch (err) {
      fill(list, h("p", { class: "banner err" }, `Could not reach the race relay at ${RELAY}. ${err.message}`));
    }
  };
  refresh();
  S.homeTimer = setInterval(refresh, 15000);

  fill(app(), 
    h("section", { class: "card intro" }, nameField(), h("p", { class: "hint" }, "No account needed. Races are timed and run on racetime.gg as usual; this page shows how everyone is doing.")),
    h("div", { class: "grid" }, h("div", null, joinForm, h("section", { class: "card" }, h("h2", null, "Public lobbies"), list)), hostForm),
  );
}

function stateLabel(state, startAt) {
  if (state === "open") return "Gathering";
  if (state === "running") return startAt && Date.now() < startAt ? "Starting" : "Racing";
  return "Finished";
}

// ---- joining a lobby -----------------------------------------------------

async function enterLobby(code) {
  clearInterval(S.homeTimer);
  disconnect();
  S.code = code;
  S.lobby = null;
  S.you = null;
  S.joined = false;
  document.title = `${code} · OOTRR Race Lobbies`;
  const saved = store.get(`lobby:${code}`, {});
  if (saved.token || (saved.hostKey && S.name)) {
    fill(app(), h("p", { class: "muted" }, `Joining ${code}…`));
    return connect({ role: "racer" });
  }
  let info;
  try {
    info = await api(`/api/lobbies/${code}`);
  } catch (err) {
    fill(app(), h("section", { class: "card" }, h("p", { class: "banner err" }, err.message), h("a", { class: "button", href: "#" }, "Back to lobbies")));
    return;
  }
  if (S.code !== code) return;
  renderJoin(info);
}

function renderJoin(info, error) {
  const pw = h("input", { type: "password", name: "password", maxlength: 64, placeholder: "Password" });
  const late = info.state !== "open";
  fill(app(), 
    h(
      "form",
      {
        class: "card narrow",
        onsubmit: (e) => {
          e.preventDefault();
          if (needName()) return;
          const password = info.password ? e.target.password.value : "";
          const prev = store.get(`lobby:${info.code}`, {});
          store.set(`lobby:${info.code}`, { ...prev, password });
          connect({ role: e.target.role.value, password, info });
        },
      },
      h("h2", null, info.name, " ", h("span", { class: "mono muted" }, info.code)),
      h("p", { class: "muted" }, `${info.racers} racer${info.racers === 1 ? "" : "s"} · ${stateLabel(info.state)}${info.password ? " · private" : ""}`),
      error && h("p", { class: "banner err" }, error),
      nameField(),
      info.password && h("label", { class: "field" }, h("span", null, "Password"), pw),
      h(
        "fieldset",
        { class: "choices" },
        h("legend", null, "Join as"),
        h("label", null, h("input", { type: "radio", name: "role", value: "racer", checked: !late, disabled: late }), " Racer"),
        h("label", null, h("input", { type: "radio", name: "role", value: "spectator", checked: late }), " Spectator"),
        late && h("p", { class: "hint" }, "The race has started, so you can watch."),
      ),
      h("div", { class: "row" }, h("button", { type: "submit", class: "primary" }, "Join lobby"), h("a", { class: "button", href: "#" }, "Back")),
    ),
  );
}

function connect(opts = {}) {
  const code = S.code;
  const ws = new WebSocket(`${RELAY.replace(/^http/, "ws")}/api/lobbies/${code}/ws`);
  S.ws = ws;
  let ping = null;
  ws.onopen = () => {
    const saved = store.get(`lobby:${code}`, {});
    ws.send(
      JSON.stringify({
        type: "join",
        name: S.name,
        token: saved.token,
        hostKey: saved.hostKey,
        password: opts.password ?? saved.password ?? "",
        role: opts.role ?? "racer",
      }),
    );
    // A bare "ping" is answered by Cloudflare without waking the lobby.
    ping = setInterval(() => ws.readyState === 1 && ws.send("ping"), 30000);
  };
  ws.onmessage = (e) => {
    if (e.data === "pong") return;
    let msg;
    try {
      msg = JSON.parse(e.data);
    } catch {
      return;
    }
    if (S.ws !== ws) return;
    if (msg.lobby?.now) S.offset = msg.lobby.now - Date.now();
    switch (msg.type) {
      case "welcome": {
        S.you = msg.you;
        S.joined = true;
        S.retry = 0;
        const prev = store.get(`lobby:${code}`, {});
        store.set(`lobby:${code}`, { ...prev, token: msg.you.token });
        S.lobby = msg.lobby;
        renderLobby(true);
        break;
      }
      case "state":
        S.lobby = msg.lobby;
        renderLobby(false);
        break;
      case "error":
        if (!S.joined) {
          S.ws = null;
          ws.close();
          if (msg.code === "join" || msg.code === "bad") store.set(`lobby:${code}`, null);
          if (opts.info) renderJoin(opts.info, msg.message);
          else {
            // A saved place that no longer works (removed, renamed elsewhere): start over.
            store.set(`lobby:${code}`, { hostKey: store.get(`lobby:${code}`, {}).hostKey });
            api(`/api/lobbies/${code}`).then((info) => S.code === code && renderJoin(info, msg.message), (err) => toast(err.message));
          }
        } else toast(msg.message);
        break;
      case "kicked":
        store.set(`lobby:${code}`, null);
        toast("The host removed you from the lobby.");
        leaveTo("");
        break;
      case "left":
        store.set(`lobby:${code}`, null);
        leaveTo("");
        break;
    }
  };
  ws.onclose = () => {
    clearInterval(ping);
    if (S.ws !== ws) return;
    S.ws = null;
    if (!S.joined) {
      fill(app(), 
        h("section", { class: "card" }, h("p", { class: "banner err" }, `Could not connect to lobby ${code}.`), h("a", { class: "button", href: "#" }, "Back to lobbies")),
      );
      return;
    }
    $("#conn")?.replaceChildren(h("span", { class: "badge warn" }, "Reconnecting…"));
    const wait = [500, 1000, 2000, 5000, 10000][Math.min(S.retry++, 4)];
    S.retryTimer = setTimeout(() => S.code === code && connect(), wait);
  };
}

function disconnect() {
  clearTimeout(S.retryTimer);
  const ws = S.ws;
  S.ws = null;
  if (ws) ws.close();
}

function leaveTo(hash) {
  disconnect();
  S.code = null;
  if (location.hash.slice(1) === hash) route();
  else location.hash = hash;
}

function send(msg) {
  if (S.ws?.readyState === 1) S.ws.send(JSON.stringify(msg));
  else toast("Not connected right now.");
}

// ---- the lobby ------------------------------------------------------------

function renderLobby(fresh) {
  const L = S.lobby;
  const mine = me();
  if (!L || !mine) return;
  if (fresh || !$("#lobby")) {
    fill(app(), 
      h(
        "div",
        { id: "lobby" },
        h("section", { class: "card head", id: "head" }),
        h("section", { class: "card clock-card" }, h("div", { id: "clock", class: "clock" }), h("div", { id: "clock-sub", class: "muted" })),
        h("div", { class: "grid wide" }, h("div", null, h("section", { class: "card", id: "standings" })), h("div", { id: "side" })),
      ),
    );
    $("#side").append(h("section", { class: "card", id: "controls" }), h("section", { class: "card", id: "host" }), h("section", { class: "card", id: "mine" }), h("section", { class: "card", id: "view" }));
  }
  renderHead();
  renderControls();
  renderStandings();
  renderMine();
  renderView();
  renderHost();
  tick();
}

function renderHead() {
  const L = S.lobby;
  const link = inviteLink(L.code);
  fill($("#head"), 
    h(
      "div",
      { class: "head-row" },
      h("div", null, h("h1", null, L.name), h("p", { class: "muted" }, L.password ? "Private lobby" : L.public ? "Public lobby" : "Unlisted lobby", " · ", h("span", { id: "conn" }, h("span", { class: "badge ok" }, "Connected")))),
      h(
        "div",
        { class: "code-box" },
        h("span", { class: "muted" }, "Code"),
        h("span", { class: "code" }, L.code),
        h("button", { type: "button", onclick: (e) => copy(link, e.target) }, "Copy invite link"),
      ),
    ),
    (L.settings.racetime || L.settings.seed) &&
      h(
        "div",
        { class: "row info-row" },
        L.settings.racetime && h("a", { class: "button", href: L.settings.racetime, target: "_blank", rel: "noopener" }, "racetime.gg room"),
        L.settings.seed &&
          h("div", { class: "seed" }, h("span", { class: "muted" }, "Seed: "), h("code", null, L.settings.seed), h("button", { type: "button", onclick: (e) => copy(L.settings.seed, e.target) }, "Copy")),
      ),
  );
}

function tick() {
  const L = S.lobby;
  const c = $("#clock");
  const sub = $("#clock-sub");
  if (!L || !c) return;
  const t = now();
  const racers = L.players.filter((p) => p.role === "racer" && !p.left);
  if (L.state === "open") {
    const ready = racers.filter((p) => p.ready).length;
    c.textContent = "0:00:00";
    c.className = "clock idle";
    sub.textContent = racers.length ? `${ready} of ${racers.length} racer${racers.length === 1 ? "" : "s"} ready · waiting for the host to start` : "Waiting for racers";
  } else if (L.state === "running" && t < L.startAt) {
    c.textContent = `Starting in ${Math.ceil((L.startAt - t) / 1000)}`;
    c.className = "clock countdown";
    sub.textContent = "Get ready!";
  } else if (L.state === "running") {
    c.textContent = clock(t - L.startAt);
    c.className = "clock running";
    const done = racers.filter((p) => p.finishedAt != null).length;
    sub.textContent = `${done} of ${racers.length} finished`;
  } else {
    c.textContent = L.endedAt && L.startAt ? clock(L.endedAt - L.startAt) : "Finished";
    c.className = "clock finished";
    const done = racers.filter((p) => p.finishedAt != null).length;
    sub.textContent = `Race over · ${done} of ${racers.length} finished`;
  }
}
setInterval(tick, 100);

function renderControls() {
  const L = S.lobby;
  const m = me();
  const t = now();
  const box = $("#controls");
  const racer = m.role === "racer";
  const finished = m.finishedAt != null || m.forfeit;
  const buttons = [];
  if (L.state === "open") {
    if (racer) buttons.push(h("button", { type: "button", class: m.ready ? "" : "primary", onclick: () => send({ type: "ready", ready: !m.ready }) }, m.ready ? "Not ready" : "Ready"));
    buttons.push(h("button", { type: "button", onclick: () => send({ type: "role", role: racer ? "spectator" : "racer" }) }, racer ? "Just watch" : "Race instead"));
  } else if (L.state === "running" && racer && !finished) {
    const started = t >= L.startAt;
    buttons.push(
      h("button", { type: "button", class: "primary big", disabled: !started, onclick: () => confirm("Mark yourself as finished?") && send({ type: "done" }) }, "Done!"),
      h("button", { type: "button", class: "danger", disabled: !started, onclick: () => confirm("Forfeit this race?") && send({ type: "forfeit" }) }, "Forfeit"),
    );
  } else if (racer && finished) {
    buttons.push(h("button", { type: "button", onclick: () => send({ type: "undo" }) }, m.forfeit ? "Undo forfeit" : "Undo finish"));
  }
  buttons.push(h("button", { type: "button", onclick: () => confirm("Leave this lobby?") && send({ type: "leave" }) }, "Leave lobby"));
  fill(box, 
    h("h2", null, "You"),
    h("p", null, h("strong", null, m.name), " · ", racer ? "racer" : "spectator", m.host ? " · host" : ""),
    racer && m.finishedAt != null && h("p", { class: "banner ok" }, `You finished in ${clock(m.finishedAt, true)}.`),
    racer && m.forfeit && h("p", { class: "banner warn" }, "You forfeited."),
    h("div", { class: "row" }, buttons),
  );
}

function visibleCats() {
  const share = S.lobby.settings.share;
  return CATS.filter(([k]) => share[k] && S.view[k]);
}

function progressCell(p) {
  if (!p) return h("td", { class: "muted" }, "–");
  const pct = p.total ? Math.round((100 * p.done) / p.total) : null;
  return h(
    "td",
    { class: "prog" },
    h("span", null, p.total ? `${p.done} / ${p.total}` : p.done),
    pct != null && h("span", { class: "bar" }, h("span", { style: `width:${pct}%` })),
  );
}

function standingsOrder(a, b, showOthers) {
  const rank = (p) => (p.left ? 4 : p.finishedAt != null ? 0 : p.forfeit ? 3 : 1);
  const ra = rank(a);
  const rb = rank(b);
  if (ra !== rb) return ra - rb;
  if (ra === 0) return a.finishedAt - b.finishedAt;
  if (showOthers) {
    for (const [k] of visibleCats()) {
      const d = (b.progress[k]?.done ?? 0) - (a.progress[k]?.done ?? 0);
      if (d) return d;
    }
  }
  return a.name.localeCompare(b.name);
}

function renderStandings() {
  const L = S.lobby;
  const m = me();
  const cats = visibleCats();
  const showOthers = S.view.others;
  const racers = L.players.filter((p) => p.role === "racer").sort((a, b) => standingsOrder(a, b, showOthers));
  const watchers = L.players.filter((p) => p.role === "spectator");

  // Everyone should be on the same seed: point out a hash that differs from most.
  const hashes = racers.map((p) => p.progress.hash).filter(Boolean);
  const counts = new Map();
  for (const x of hashes) counts.set(x, (counts.get(x) ?? 0) + 1);
  const common = [...counts].sort((a, b) => b[1] - a[1])[0]?.[0];

  let place = 0;
  const rows = racers.map((p) => {
    const self = p.pid === m.pid;
    const showProgress = self || showOthers;
    let status;
    if (L.state === "open") status = p.ready ? h("span", { class: "badge ok" }, "Ready") : h("span", { class: "badge" }, "Not ready");
    else if (p.left) status = h("span", { class: "badge" }, "Left");
    else if (p.finishedAt != null) status = h("span", { class: "badge ok" }, clock(p.finishedAt, true));
    else if (p.forfeit) status = h("span", { class: "badge err" }, "Forfeit");
    else if (L.state === "finished") status = h("span", { class: "badge" }, "Did not finish");
    else status = h("span", { class: "badge info" }, "Racing");
    const placeText = p.finishedAt != null ? ++place : "";
    return h(
      "tr",
      { class: self ? "self" : "" },
      h("td", { class: "place" }, placeText),
      h(
        "td",
        { class: "who" },
        h("span", { class: `dot ${p.online ? "on" : "off"}`, title: p.online ? "Connected" : "Not connected" }),
        p.name,
        p.host && h("span", { class: "tag", title: "Host" }, "host"),
        p.tracker && h("span", { class: "tag", title: "Progress comes from a tracker" }, "tracker"),
        p.progress.hash && common && p.progress.hash !== common && h("span", { class: "tag err", title: `Seed hash ${p.progress.hash} differs from most racers` }, "different seed"),
      ),
      h("td", null, status),
      cats.map(([k]) => (showProgress ? progressCell(p.progress[k]) : h("td", { class: "muted" }, "hidden"))),
      m.host &&
        h(
          "td",
          { class: "actions" },
          !self && h("button", { type: "button", class: "small", title: `Make ${p.name} the host`, "aria-label": `Make ${p.name} the host`, onclick: () => confirm(`Make ${p.name} the host?`) && send({ type: "promote", pid: p.pid }) }, "★"),
          !self && h("button", { type: "button", class: "small danger", title: `Remove ${p.name}`, "aria-label": `Remove ${p.name}`, onclick: () => confirm(`Remove ${p.name} from the lobby?`) && send({ type: "kick", pid: p.pid }) }, "✕"),
        ),
    );
  });

  fill($("#standings"), 
    h("h2", null, "Racers"),
    racers.length
      ? h(
          "div",
          { class: "table-wrap" },
          h(
            "table",
            { class: "standings" },
            h("thead", null, h("tr", null, h("th"), h("th", null, "Name"), h("th", null, "Status"), cats.map(([, label]) => h("th", null, label)), m.host && h("th"))),
            h("tbody", null, rows),
          ),
        )
      : h("p", { class: "muted" }, "No racers yet."),
    watchers.length > 0 &&
      h(
        "p",
        { class: "watchers muted" },
        "Watching: ",
        watchers.map((p, i) => [
          i ? ", " : "",
          p.name,
          p.host ? " (host)" : "",
          m.host && p.pid !== m.pid ? h("button", { type: "button", class: "link", onclick: () => confirm(`Remove ${p.name}?`) && send({ type: "kick", pid: p.pid }) }, "remove") : "",
        ]),
      ),
  );
}

// Your own progress: a tracker key to paste into a tracker, or counters by hand.
let manualTimer = null;
function renderMine() {
  const box = $("#mine");
  const m = me();
  if (m.role !== "racer") {
    box.hidden = true;
    fill(box);
    return;
  }
  box.hidden = false;
  if (!$("#manual", box)) {
    // The report address with the key after "#": a tracker posts to the address and
    // sends the key as a bearer token, so it works with any relay, self-hosted ones too.
    const key = `${RELAY}/api/lobbies/${S.code}/progress#${S.you.feedKey}`;
    const keyEl = h("code", { class: "key blurred", title: "Click to show", onclick: (e) => e.target.classList.toggle("blurred") }, key);
    fill(box, 
      h("h2", null, "Your progress"),
      h("p", { id: "tracker-state" }),
      h(
        "details",
        null,
        h("summary", null, "Tracker link"),
        h("p", { class: "hint" }, "Paste this into a tracker that supports race lobbies so it reports your progress for you. Keep it to yourself: anyone with it can report progress as you."),
        h("div", { class: "row" }, keyEl, h("button", { type: "button", onclick: (e) => copy(key, e.target) }, "Copy")),
      ),
      h("p", { class: "hint" }, "No tracker? Count by hand:"),
      h(
        "div",
        { id: "manual", class: "manual" },
        CATS.map(([k, label]) =>
          h(
            "div",
            { class: "counter", "data-cat": k },
            h("span", { class: "label" }, label),
            h("button", { type: "button", class: "small", onclick: () => bump(k, -1) }, "−"),
            h("input", { type: "number", min: 0, max: 9999, class: "done", "aria-label": `${label} done`, oninput: () => manualChanged() }),
            h("button", { type: "button", class: "small", onclick: () => bump(k, 1) }, "+"),
            h("span", { class: "muted" }, "of"),
            h("input", { type: "number", min: 0, max: 9999, class: "total", placeholder: "?", "aria-label": `${label} total`, oninput: () => manualChanged() }),
          ),
        ),
      ),
    );
  }
  fill($("#tracker-state", box), 
    m.tracker ? h("span", { class: "badge ok" }, "Your tracker is reporting") : h("span", { class: "badge" }, "No tracker reporting"),
    S.lobby.state === "open" ? h("span", { class: "muted" }, " · progress counts once the race starts") : "",
  );
  for (const [k] of CATS) {
    const row = box.querySelector(`[data-cat=${k}]`);
    const p = m.progress[k];
    for (const [cls, v] of [
      ["done", p?.done ?? 0],
      ["total", p?.total ?? ""],
    ]) {
      const input = row.querySelector(`.${cls}`);
      if (document.activeElement !== input && !manualTimer) input.value = v;
    }
  }
}

function bump(k, d) {
  const input = $(`#manual [data-cat=${k}] .done`);
  input.value = Math.max(0, (Number(input.value) || 0) + d);
  manualChanged();
}

function manualChanged() {
  clearTimeout(manualTimer);
  manualTimer = setTimeout(() => {
    manualTimer = null;
    const progress = {};
    for (const [k] of CATS) {
      const row = $(`#manual [data-cat=${k}]`);
      const done = Number(row.querySelector(".done").value) || 0;
      const total = Number(row.querySelector(".total").value) || 0;
      progress[k] = total ? { done, total } : { done };
    }
    send({ type: "progress", progress });
  }, 350);
}

function renderView() {
  const share = S.lobby.settings.share;
  const shared = CATS.filter(([k]) => share[k]);
  const set = (k, v) => {
    S.view[k] = v;
    store.set("view", S.view);
    renderStandings();
  };
  fill($("#view"), 
    h("h2", null, "What I see"),
    shared.length
      ? [
          h("label", { class: "check" }, h("input", { type: "checkbox", checked: S.view.others, onchange: (e) => set("others", e.target.checked) }), " Other racers' progress"),
          h(
            "div",
            { class: "row indent" },
            shared.map(([k, label]) => h("label", { class: "check" }, h("input", { type: "checkbox", checked: S.view[k], disabled: !S.view.others, onchange: (e) => set(k, e.target.checked) }), ` ${label}`)),
          ),
          h("p", { class: "hint" }, "Only changes this screen. Finish times always show."),
        ]
      : h("p", { class: "muted" }, "The host shares finish times only."),
  );
}

// The host's settings form is built once, so typing in it is not undone by updates.
let hostDirty = false;
function renderHost() {
  const box = $("#host");
  const L = S.lobby;
  const m = me();
  if (!m.host) {
    box.hidden = true;
    fill(box);
    hostDirty = false;
    return;
  }
  box.hidden = false;
  const racers = L.players.filter((p) => p.role === "racer" && !p.left);
  const ready = racers.filter((p) => p.ready).length;
  const actions = [];
  if (L.state === "open")
    actions.push(
      h(
        "button",
        {
          type: "button",
          class: "primary big",
          disabled: !racers.length,
          onclick: () => (ready === racers.length || confirm(`Only ${ready} of ${racers.length} racers are ready. Start anyway?`)) && send({ type: "start" }),
        },
        `Start race (${ready}/${racers.length} ready)`,
      ),
    );
  if (L.state === "running") actions.push(h("button", { type: "button", onclick: () => confirm("End the race for everyone?") && send({ type: "end" }) }, "End race"));
  if (L.state !== "open")
    actions.push(h("button", { type: "button", class: "danger", onclick: () => confirm("Clear all results and progress and go back to gathering?") && send({ type: "reset" }) }, "New race in this lobby"));

  if (!$("#host-actions", box)) {
    const form = h(
      "form",
      {
        id: "host-form",
        oninput: () => (hostDirty = true),
        onsubmit: (e) => {
          e.preventDefault();
          const f = e.target;
          const settings = {
            name: f.lobbyname.value,
            share: Object.fromEntries(CATS.map(([k]) => [k, f[`share-${k}`].checked])),
            countdown: Number(f.countdown.value),
            racetime: f.racetime.value,
            seed: f.seed.value,
          };
          if (f.visibility.value === "public") {
            settings.password = "";
            settings.public = true;
          } else if (f.visibility.value === "unlisted") {
            settings.password = "";
            settings.public = false;
          } else if (f.password.value) settings.password = f.password.value;
          else if (!S.lobby.password) return toast("A private lobby needs a password.");
          send({ type: "settings", settings });
          hostDirty = false;
          f.password.value = "";
        },
      },
      h("label", { class: "field" }, h("span", null, "Lobby name"), h("input", { name: "lobbyname", maxlength: 40 })),
      h(
        "fieldset",
        { class: "choices" },
        h("legend", null, "Who can find it"),
        h("label", null, h("input", { type: "radio", name: "visibility", value: "public" }), " Public"),
        h("label", null, h("input", { type: "radio", name: "visibility", value: "unlisted" }), " Unlisted, code only"),
        h("label", null, h("input", { type: "radio", name: "visibility", value: "private" }), " Private, with password"),
        h("input", { type: "password", name: "password", maxlength: 64, placeholder: "New password (blank keeps it)" }),
      ),
      h(
        "fieldset",
        { class: "choices" },
        h("legend", null, "Racers share"),
        CATS.map(([k, label]) => h("label", null, h("input", { type: "checkbox", name: `share-${k}` }), ` ${label}`)),
      ),
      h("label", { class: "field" }, h("span", null, "Countdown"), h("select", { name: "countdown" }, [5, 10, 15, 30, 60].map((s) => h("option", { value: s }, `${s} seconds`)))),
      h("label", { class: "field" }, h("span", null, "racetime.gg room"), h("input", { name: "racetime", type: "url", placeholder: "https://racetime.gg/…" })),
      h("label", { class: "field" }, h("span", null, "Seed or settings"), h("input", { name: "seed", maxlength: 300 })),
      h("div", { class: "row" }, h("button", { type: "submit" }, "Save settings")),
    );
    fill(box, h("h2", null, "Host"), h("div", { id: "host-actions", class: "row" }), h("details", null, h("summary", null, "Lobby settings"), form));
  }
  fill($("#host-actions", box), ...actions);

  if (!hostDirty) {
    const f = $("#host-form", box);
    f.lobbyname.value = L.name;
    f.visibility.value = L.password ? "private" : L.public ? "public" : "unlisted";
    for (const [k] of CATS) f[`share-${k}`].checked = !!L.settings.share[k];
    f.countdown.value = String(L.settings.countdown);
    f.racetime.value = L.settings.racetime;
    f.seed.value = L.settings.seed;
  }
}

// ---- routing -------------------------------------------------------------

function route() {
  const code = normalizeCode(location.hash.slice(1));
  if (code) {
    if (code !== S.code || !S.ws) enterLobby(code);
  } else {
    disconnect();
    S.code = null;
    S.lobby = null;
    renderHome();
  }
}

window.addEventListener("hashchange", route);
route();
