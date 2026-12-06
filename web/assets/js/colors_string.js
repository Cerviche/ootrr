// The colors string: every part color, lock and re-roll choice of the Colors page in one line
// that can be shared and loaded again, like the settings string.
import { h, fill, notice, copy } from "./dom.js";
import { state, restore_colors } from "./store.js";

const TAG = "OOTRRC1-";

function b64url(bytes) {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function unb64url(t) {
  const s = atob(t.replace(/-/g, "+").replace(/_/g, "/"));
  return Uint8Array.from(s, (c) => c.charCodeAt(0));
}

async function through(bytes, stream) {
  return new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(stream)).arrayBuffer());
}

/// The colors string of the colors `cos` holds.
export async function encode(cos) {
  const o = {
    parts: { ...(cos.parts || {}) },
    locks: Object.keys(cos.locks || {}).filter((k) => cos.locks[k]),
    reroll: !!cos.reroll,
    style: cos.style === "shared" ? "shared" : "random",
  };
  const raw = new TextEncoder().encode(JSON.stringify(o));
  return TAG + b64url(await through(raw, new CompressionStream("deflate-raw")));
}

/// Replaces every color in `cos` with the ones in the colors string `text`. Returns how many parts
/// the string named that this version does not know.
export async function load(cos, text) {
  const t = text.trim().replace(/\s+/g, "");
  if (!t.startsWith(TAG)) throw new Error("That is not a colors string. A colors string starts with OOTRRC1-.");
  let o;
  try {
    const raw = await through(unb64url(t.slice(TAG.length)), new DecompressionStream("deflate-raw"));
    o = JSON.parse(new TextDecoder().decode(raw));
  } catch {
    throw new Error("That colors string is damaged. Copy it again, all of it.");
  }
  if (!o || typeof o !== "object" || typeof o.parts !== "object" || !Array.isArray(o.locks)) throw new Error("That colors string is damaged. Copy it again, all of it.");
  const locks = {};
  for (const k of o.locks.slice(0, 64)) if (typeof k === "string") locks[k] = true;
  cos.parts = {};
  cos.locks = {};
  restore_colors({ parts: o.parts, locks, reroll: o.reroll === true, style: o.style });
  const known = new Set(((state.info && state.info.color_parts) || []).map((p) => p.id));
  return [...new Set([...Object.keys(o.parts), ...Object.keys(locks)])].filter((k) => !known.has(k)).length;
}

/// The colors string bar: the current string with a Copy button, and a box to load one.
/// `loaded` runs after a string is loaded. Call `update` after any color changes.
export function colors_bar(loaded) {
  const cos = state.cosmetic;
  const out = h("input", { type: "text", readonly: true, "aria-label": "Colors string", class: "mono", spellcheck: "false" });
  const copy_btn = h("button", { type: "button", class: "btn", onclick: () => out.value && copy(out.value) }, "Copy");
  const imp = h("textarea", { "aria-label": "Colors string to import", placeholder: "Paste a colors string here", spellcheck: "false", rows: "2" });
  const imp_out = h("div", { "aria-live": "polite" });
  let ticket = 0;

  async function update() {
    const mine = ++ticket;
    const s = await encode(cos);
    if (mine !== ticket) return;
    out.value = s;
    copy_btn.disabled = !s;
  }

  async function take() {
    const t = imp.value.trim();
    if (!t) return fill(imp_out, notice("warn", "Paste a colors string first."));
    try {
      const unknown = await load(cos, t);
      imp.value = "";
      loaded();
      fill(imp_out, notice("ok", "Colors loaded."), unknown ? notice("warn", `${unknown} part${unknown === 1 ? "" : "s"} in that string are not in this version of OOTRR, so they were skipped.`) : null);
    } catch (e) {
      fill(imp_out, notice("error", e.message));
    }
  }

  const el = h(
    "section",
    { class: "stringbar" },
    h("label", { class: "lbl" }, "Colors string"),
    h("div", { class: "stringbox" }, out, copy_btn),
    h(
      "details",
      null,
      h("summary", null, "Import a colors string"),
      h("div", { class: "stack" }, imp, h("div", { class: "row" }, h("button", { type: "button", class: "btn", onclick: take }, "Load colors")), imp_out),
    ),
  );
  update();
  return { el, update };
}
