// The landing page: draws recorded frames of the app on a canvas and plays them.
// The frames come from `make site-frames` (crates/ui/tests/site.rs).

const reduced = matchMedia("(prefers-reduced-motion: reduce)");
const small = matchMedia("(max-width: 960px)");
const root = document.documentElement;
const $ = (selector, from = document) => from.querySelector(selector);
const $$ = (selector, from = document) => [...from.querySelectorAll(selector)];
const wait = (ms) => new Promise((done) => setTimeout(done, ms));

// ----- data ----------------------------------------------------------------

const files = new Map();
/** Reads one file of `frames/`, once. */
function load(name) {
  if (!files.has(name)) {
    files.set(name, fetch(`frames/${name}.json`).then((r) => {
      if (!r.ok) throw new Error(`frames/${name}.json: ${r.status}`);
      return r.json();
    }));
  }
  return files.get(name);
}

/** The styles of a theme: colors and flags, in the order that the frames use. */
const loadTheme = async (name) => (await load(`theme-${name}`)).map((s) => ({
  fg: `#${s.slice(0, 6)}`,
  bg: `#${s.slice(6, 12)}`,
  flags: s.slice(12),
}));
let styles = [];

// ----- glyphs --------------------------------------------------------------

// The font does not join boxes and blocks between cells, and it does not have
// some symbols. These are drawn as shapes, like in docs/media/render.py.
const BOX = { "─": "LR", "│": "UD", "┃": "UDh", "└": "UR", "├": "UDR", "╭": "DRa", "╮": "DLa", "╰": "URa", "╯": "ULa" };
const BLOCK = {
  "▀": [0, 0, 1, 1 / 2], "▄": [0, 1 / 2, 1, 1 / 2], "█": [0, 0, 1, 1], "▉": [0, 0, 7 / 8, 1],
  "▍": [0, 0, 3 / 8, 1], "▎": [0, 0, 1 / 4, 1], "▐": [1 / 2, 0, 1 / 2, 1], "▕": [7 / 8, 0, 1 / 8, 1],
};
const STROKE = {
  "✓": [[0.12, 0.54], [0.4, 0.7], [0.9, 0.28]],
  "✗": [[0.16, 0.32], [0.84, 0.68], null, [0.84, 0.32], [0.16, 0.68]],
  "⏎": [[0.88, 0.3], [0.88, 0.58], [0.12, 0.58], null, [0.4, 0.44], [0.12, 0.58], [0.4, 0.72]],
};

function drawBox(ctx, spec, heavy, x, y, w, h) {
  const light = Math.max(1, Math.round(w * 0.11));
  const t = heavy || spec.includes("h") ? Math.max(light + 1, Math.round(w * 0.26)) : light;
  const left = x + Math.floor((w - t) / 2);
  const top = y + Math.floor((h - t) / 2);
  if (spec.includes("a") && !heavy) {
    const right = spec.includes("R");
    const down = spec.includes("D");
    const cx = left + t / 2;
    const cy = top + t / 2;
    ctx.lineWidth = t;
    ctx.beginPath();
    ctx.moveTo(cx, down ? y + h : y);
    ctx.arcTo(cx, cy, right ? x + w : x, cy, w / 2);
    ctx.lineTo(right ? x + w : x, cy);
    ctx.stroke();
    return;
  }
  if (spec.includes("U")) ctx.fillRect(left, y, t, top + t - y);
  if (spec.includes("D")) ctx.fillRect(left, top, t, y + h - top);
  if (spec.includes("L")) ctx.fillRect(x, top, left + t - x, t);
  if (spec.includes("R")) ctx.fillRect(left, top, x + w - left, t);
}

function drawGlyph(ctx, ch, heavy, x, y, w, h, base) {
  if (BOX[ch] && !(heavy && ch === "┃")) return drawBox(ctx, BOX[ch], heavy, x, y, w, h);
  const block = BLOCK[heavy && ch === "┃" ? "█" : ch];
  if (block) {
    const [bx, by, bw, bh] = block;
    const x0 = Math.round(bx * w);
    const y0 = Math.round(by * h);
    return ctx.fillRect(x + x0, y + y0, Math.round((bx + bw) * w) - x0, Math.round((by + bh) * h) - y0);
  }
  const stroke = STROKE[ch];
  if (stroke) {
    ctx.lineWidth = Math.max(1, w * 0.15);
    ctx.beginPath();
    let pen = false;
    for (const p of stroke) {
      if (p) ctx[pen ? "lineTo" : "moveTo"](x + p[0] * w, y + p[1] * h);
      pen = p !== null;
    }
    return ctx.stroke();
  }
  const code = ch.codePointAt(0);
  if (ch === "▰" || ch === "▱") {
    ctx.lineWidth = Math.max(1, w * 0.1);
    ctx.beginPath();
    for (const [px, py] of [[0.3, 0.36], [0.94, 0.36], [0.7, 0.64], [0.06, 0.64]]) ctx.lineTo(x + px * w, y + py * h);
    ctx.closePath();
    return ch === "▰" ? ctx.fill() : ctx.stroke();
  }
  if (code >= 0x2800 && code <= 0x28ff) {
    const dots = [[0, 0], [0, 1], [0, 2], [1, 0], [1, 1], [1, 2], [0, 3], [1, 3]];
    const r = Math.max(1, w / 8);
    dots.forEach(([dx, dy], i) => {
      if (!((code - 0x2800) & (1 << i))) return;
      ctx.beginPath();
      ctx.arc(x + w * (0.3 + 0.4 * dx), y + h * (0.14 + 0.24 * dy), r, 0, 7);
      ctx.fill();
    });
    return undefined;
  }
  return ctx.fillText(ch, x, base);
}

/** Draws one state of a scene. A cell is `w` device pixels wide and `2w` high. */
function draw(canvas, scene, state, w) {
  const [cols, rows] = scene.size;
  const h = 2 * w;
  canvas.width = cols * w;
  canvas.height = rows * h;
  const ctx = canvas.getContext("2d");
  // The advance of JetBrains Mono is 0.6 em, so a glyph fills its cell.
  const size = w / 0.6;
  const base = h / 2 + size * 0.36;
  state.rows.forEach((index, y) => {
    const [text, runs] = scene.rows[index];
    const chars = [...text];
    let x = 0;
    for (let i = 0; i < runs.length; i += 2) {
      const end = x + runs[i];
      const style = styles[runs[i + 1]];
      const has = (flag) => style.flags.includes(flag);
      const [fg, bg] = has("r") ? [style.bg, style.fg] : [style.fg, style.bg];
      ctx.fillStyle = bg;
      ctx.fillRect(x * w, y * h, runs[i] * w, h);
      ctx.fillStyle = ctx.strokeStyle = fg;
      ctx.globalAlpha = has("d") ? 0.55 : 1;
      ctx.font = `${has("i") ? "italic " : ""}${has("b") ? 700 : 400} ${size}px "JetBrains Mono"`;
      const line = Math.max(1, Math.round(w * 0.1));
      if (has("u")) ctx.fillRect(x * w, y * h + Math.round(h * 0.9), runs[i] * w, line);
      if (has("x")) ctx.fillRect(x * w, y * h + Math.round(h * 0.54), runs[i] * w, line);
      for (; x < end; x++) {
        if (chars[x] !== " ") drawGlyph(ctx, chars[x], has("H"), x * w, y * h, w, h, y * h + base);
      }
      ctx.globalAlpha = 1;
    }
  });
  if (state.cursor) {
    const [cx, cy] = state.cursor;
    ctx.fillStyle = getComputedStyle(root).getPropertyValue("--accent");
    ctx.fillRect(cx * w, cy * h, Math.max(2, Math.round(w * 0.2)), h);
  }
}

// ----- terminal ------------------------------------------------------------

const terminals = new Set();

class Terminal {
  constructor(host, { spots = false } = {}) {
    this.host = host;
    this.canvas = document.createElement("canvas");
    this.screen = document.createElement("div");
    this.screen.className = "screen";
    this.screen.append(this.canvas);
    host.append(this.screen);
    this.spots = spots;
    this.run = 0;
    terminals.add(this);
    new ResizeObserver(() => this.paint()).observe(host);
  }

  /** Loads a scene in the size of the page. A newer call wins. */
  async open(name) {
    const run = ++this.run;
    this.name = name;
    const scene = await load(`${name}-${small.matches ? "narrow" : "wide"}`);
    if (run !== this.run) return false;
    this.scene = scene;
    return true;
  }

  show(state) {
    this.state = state;
    this.paint();
  }

  paint() {
    const state = this.scene?.states[this.state];
    const width = this.host.clientWidth;
    if (!state || !width || !styles.length) return;
    const [cols, rows] = this.scene.size;
    // The frame of the screen takes 5 pixels on each side.
    const room = Math.min(width - 10, cols * 11);
    const cell = Math.max(1, Math.floor((room * devicePixelRatio) / cols));
    draw(this.canvas, this.scene, state, cell);
    this.canvas.style.width = `${(cols * cell) / devicePixelRatio}px`;
    this.canvas.style.height = `${(rows * 2 * cell) / devicePixelRatio}px`;
    if (this.spots) this.placeSpots(state.spots ?? [], cols, rows);
  }

  /** Mouse targets over the canvas. The keyboard uses the buttons of the page. */
  placeSpots(spots, cols, rows) {
    $$("button", this.screen).forEach((b) => b.remove());
    for (const [x, y, w, h, target] of spots) {
      const spot = document.createElement("button");
      spot.type = "button";
      spot.tabIndex = -1;
      spot.ariaHidden = "true";
      spot.dataset.target = target;
      const at = { left: x / cols, top: y / rows, width: w / cols, height: h / rows };
      for (const [side, part] of Object.entries(at)) spot.style[side] = `${part * 100}%`;
      this.screen.append(spot);
    }
  }

  /** Plays the recorded steps. Returns false when another action stops it. */
  async play() {
    const run = ++this.run;
    const steps = this.scene.play;
    for (const [state, ms] of reduced.matches ? steps.slice(-1) : steps) {
      this.show(state);
      await wait(ms);
      if (run !== this.run) return false;
    }
    return true;
  }
}

// ----- hero ----------------------------------------------------------------

const hero = new Terminal($("#hero-term"), { spots: true });
const status = $(".status");
const bigSend = $(".big-send");
const pickers = $$(".protocols button");
const RESULT = {
  http: "201 Created. The order is in, and both assertions passed.",
  grpc: "OK. One stream, sent and received at the same time.",
  ws: "The server closed the socket with code 1000. Every message stays in the list.",
  sse: "The stream ended. Each event keeps its time of arrival.",
  mqtt: "Three readings on one topic filter, each with its time and its payload.",
  mcp: "The tool answered. You called it like any other request.",
};
/** The end of the headline "Send it to …". */
const TO = { http: "an API", grpc: "a service", ws: "a socket", sse: "a stream", mqtt: "a broker", mcp: "a tool" };
const waiting = () => (hero.name === "http" ? "ready-2" : "ready");

/** A block that flies from the pressed button to the Send button of the app. */
async function fly(from) {
  const target = $('[data-target="send"]', hero.screen);
  if (reduced.matches || !target) return;
  const a = from.getBoundingClientRect();
  const b = target.getBoundingClientRect();
  const packet = document.createElement("span");
  packet.className = "packet";
  packet.style.left = `${a.left + a.width / 2 + scrollX}px`;
  packet.style.top = `${a.bottom + scrollY}px`;
  document.body.append(packet);
  const move = `translate(${b.left + b.width / 2 - a.left - a.width / 2}px, ${b.top - a.bottom}px)`;
  await packet.animate([{ transform: "none" }, { transform: move }], { duration: 320, easing: "steps(9)" }).finished;
  packet.remove();
}

let sent = false;
async function send(from) {
  if (!hero.scene) return;
  sent = true;
  hero.show(waiting());
  if (from) await fly(from);
  status.textContent = "Sending…";
  if (await hero.play()) status.textContent = RESULT[hero.name];
}

async function pick(name, { play = true } = {}) {
  pickers.forEach((b) => b.setAttribute("aria-pressed", b.dataset.scene === name));
  $(".to").textContent = TO[name];
  if (!(await hero.open(name))) return;
  hero.screen.ariaLabel = `Sendito, recorded. ${$(`[data-scene="${name}"]`).textContent.trim()} request.`;
  if (play) await send();
  else hero.show(waiting());
}

pickers.forEach((b) => b.addEventListener("click", () => pick(b.dataset.scene)));
bigSend.addEventListener("click", () => {
  hero.host.scrollIntoView({ block: "nearest", behavior: reduced.matches ? "auto" : "smooth" });
  send(bigSend);
});

hero.screen.tabIndex = 0;
hero.screen.setAttribute("role", "application");
hero.screen.setAttribute("aria-description", "Press 1 to 6 to choose a protocol, and Enter to send.");
hero.screen.addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.key === "Enter") send();
  else if (pickers[e.key - 1]) pick(pickers[e.key - 1].dataset.scene);
  else return;
  e.preventDefault();
});
hero.screen.addEventListener("click", (e) => {
  const target = e.target.dataset?.target;
  if (!target) status.textContent = "That part is only a recording. Install Sendito to use all of it.";
  else if (target === "send") send();
  else if (target.startsWith("scene:")) pick(target.slice(6));
  else hero.show(target);
});

// ----- feature scenes ------------------------------------------------------

const LABEL = {
  jq: "A jq filter in the response pane, and its result at each key",
  secrets: "The environment editor, with two masked secrets",
  timing: "The timing tab, with one bar for each phase of the request",
  import: "The import report of a Postman collection",
};
async function feature(terminal, name) {
  terminal.screen.setAttribute("role", "img");
  terminal.screen.ariaLabel = LABEL[name];
  if (await terminal.open(name)) await terminal.play();
}

/** Runs `enter` when an element comes to the middle of the window. */
function onMiddle(elements, enter, margin = "-45% 0px -45% 0px") {
  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) if (entry.isIntersecting) enter(entry.target);
  }, { rootMargin: margin });
  elements.forEach((el) => observer.observe(el));
}

const stage = new Terminal($("#stage-term"));
const steps = $$(".steps li");
function activate(step) {
  if (step.classList.contains("on")) return;
  steps.forEach((s) => s.classList.toggle("on", s === step));
  if (!small.matches) feature(stage, step.dataset.scene);
}
const inline = new Map($$(".steps .term").map((el) => [el, new Terminal(el)]));
// A hidden terminal has no box, so each layout starts only its own ones.
onMiddle(steps, activate);
onMiddle([...inline.keys()], (el) => {
  if (inline.get(el).name !== el.dataset.scene) feature(inline.get(el), el.dataset.scene);
}, "0px 0px -30% 0px");

small.addEventListener("change", () => {
  pick(hero.name, { play: false });
  const step = $(".steps li.on");
  if (step && !small.matches) feature(stage, step.dataset.scene);
});

// ----- name ----------------------------------------------------------------

const say = $(".say");
let saying;
function sayFast() {
  clearTimeout(saying);
  say.classList.remove("fast");
  saying = setTimeout(() => say.classList.add("fast"), 900);
}
say.addEventListener("click", sayFast);
onMiddle([say], () => say.classList.contains("fast") || sayFast(), "0px 0px -25% 0px");

// ----- wire ----------------------------------------------------------------

const wire = $(".pair");
wire.addEventListener("pointerover", (e) => {
  const keys = e.target.closest("[data-w]")?.dataset.w.split(" ") ?? [];
  $$("[data-w]", wire).forEach((el) => el.classList.toggle("on", el.dataset.w.split(" ").some((k) => keys.includes(k))));
});
wire.addEventListener("pointerleave", () => $$(".on", wire).forEach((el) => el.classList.remove("on")));

// ----- themes --------------------------------------------------------------

// The style sheet that the recorder writes is the only list of the themes.
const sheet = [...document.styleSheets].find((s) => s.href?.endsWith("themes.css"));
const themes = [...sheet.cssRules].map((r) => r.selectorText?.match(/data-theme="(.+)"/)?.[1]).filter(Boolean);
const menu = $(".theme-menu select");
const swatches = $(".swatches");

async function wear(name, from) {
  const next = await loadTheme(name);
  const change = () => {
    styles = next;
    root.dataset.theme = name;
    menu.value = name;
    $$("button", swatches).forEach((b) => b.setAttribute("aria-pressed", b.dataset.theme === name));
    terminals.forEach((t) => t.paint());
  };
  if (!from || reduced.matches || !document.startViewTransition) return change();
  const box = from.getBoundingClientRect();
  const x = box.left + box.width / 2;
  const y = box.top + box.height / 2;
  const radius = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  await document.startViewTransition(change).ready;
  return root.animate(
    { clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${radius}px at ${x}px ${y}px)`] },
    { duration: 550, easing: "cubic-bezier(.3, 0, .2, 1)", pseudoElement: "::view-transition-new(root)" },
  );
}
function choose(name, from) {
  try { localStorage.setItem("sendito-theme", name); } catch {}
  wear(name, from);
}

for (const name of themes) {
  menu.add(new Option(name, name));
  const b = document.createElement("button");
  b.type = "button";
  b.dataset.theme = name;
  b.innerHTML = `<b>${name}</b><span aria-hidden="true"><i class="get">GET</i> <i class="post">POST</i> <i class="del">DEL</i></span><span aria-hidden="true" class="line"><i class="key">"id"</i>: <i class="num">1042</i></span>`;
  b.addEventListener("click", () => choose(name, b));
  swatches.append(b);
}
menu.addEventListener("change", () => choose(menu.value, menu));

// ----- the rest ------------------------------------------------------------

$$(".copy").forEach((b) => b.addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText($("code", b.parentElement).textContent);
    b.textContent = "Copied";
  } catch {
    b.textContent = "Not copied";
  }
  setTimeout(() => { b.textContent = "Copy"; }, 1600);
}));

const FIRST_FRAME_MS = 3.1;
new PerformanceObserver((list) => {
  const paint = list.getEntriesByName("first-contentful-paint")[0];
  if (!paint) return;
  const race = $(".race");
  race.hidden = false;
  $("[data-page-ms]").textContent = `${Math.round(paint.startTime)} ms`;
  race.style.setProperty("--share", Math.min(1, FIRST_FRAME_MS / paint.startTime));
}).observe({ type: "paint", buffered: true });

const known = themes.includes(root.dataset.theme) ? root.dataset.theme : "turbo";
await Promise.all([
  wear(known),
  document.fonts.load('400 16px "JetBrains Mono"'),
  document.fonts.load('700 16px "JetBrains Mono"'),
]);
await pick("http", { play: false });

// A visitor who scrolls past the big button still sees one request go out.
new IntersectionObserver((entries, observer) => {
  if (!entries.some((e) => e.isIntersecting)) return;
  observer.disconnect();
  if (!sent) send();
}, { threshold: 0.9 }).observe(hero.screen);
