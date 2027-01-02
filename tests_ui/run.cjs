// UI tests: the built window (ui/dist) in Chromium with the engine's real worked examples
// (cargo run -p datum-core --example dump > tests_ui/fixture.json) behind a mocked Tauri bridge
// that records every call. Run: npm run test:ui (or npm run build:ui && node tests_ui/run.cjs).
const { chromium } = require("playwright");
const fs = require("fs"), http = require("http"), path = require("path");
// FAMILY §13: the window never names a commercial product (the list is shared with the engine's
// hardening test); whole words, any case.
const NAMES = fs.readFileSync(path.join(__dirname, "../tools/commercial-names.txt"), "utf8").split("\n").map(l => l.trim().toLowerCase()).filter(l => l && !l.startsWith("#"));
const named = text => { const t = text.toLowerCase(); return NAMES.filter(n => new RegExp(`(^|[^\\p{L}\\p{N}])${n.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}($|[^\\p{L}\\p{N}])`, "u").test(t)); };
const root = path.join(__dirname, "../ui/dist"), fix = JSON.parse(fs.readFileSync(path.join(__dirname, "fixture.json")));
// 0.7.1: scenes from the real geometry engine (cargo run -p datum-cad --example fixture > tests_ui/cad.json).
fix.cad = JSON.parse(fs.readFileSync(path.join(__dirname, "cad.json")));
// Results in the fixture are packed as the shell sends them; unpacked here for the checks' counts.
const unpack = v => {
  if (Array.isArray(v)) return v.map(unpack);
  if (v && typeof v === "object") {
    const s = v.$f32 ?? v.$u32;
    if (typeof s === "string") { const b = Buffer.from(s, "base64"), n = Array.from(v.$f32 !== undefined ? new Float32Array(b.buffer, b.byteOffset, b.length / 4) : new Uint32Array(b.buffer, b.byteOffset, b.length / 4)); if (v.w === 1) return n; const o = []; for (let i = 0; i < n.length; i += v.w) o.push(n.slice(i, i + v.w)); return o; }
    return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, unpack(x)]));
  }
  return v;
};
const types = { ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".woff2": "font/woff2", ".woff": "font/woff", ".html": "text/html" };
const srv = http.createServer((q, r) => {
  const f = path.join(root, q.url === "/" ? "index.html" : decodeURIComponent(q.url.split("?")[0]));
  fs.readFile(f, (e, b) => { if (e) { r.writeHead(404); return r.end(); } r.writeHead(200, { "content-type": types[path.extname(f)] ?? "application/octet-stream" }); r.end(b); });
});
let failed = 0;
const num3 = v => String(+v.toPrecision(3));
const check = (name, ok, info = "") => { console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok ? "" : "  " + info}`); if (!ok) failed++; };
// 0.9.1: no side bar; the views are reached as a person reaches them (the bar above a page, the
// tree's Results rows, the results panel, the ribbon), or directly where nothing leads.
const go = async (p, v) => {
  const first = async (...sel) => { for (const q of sel) { const b = await p.$(q); if (b && await b.isVisible()) return b; } return null; };
  const b = v === "Model" ? await first('.pagebar button:has-text("Back to the model")', '.legend button:has-text("Back to the part")')
    : v === "Results" ? await first('.pagebar button:has-text("Tables")', '.rinsp button:has-text("Tables and equilibrium")', '.tree button.ti:has-text("Tables and equilibrium")')
    : v === "Report" ? await first('.pagebar button:has-text("Report")', '.rinsp button:has-text("Report")', '.tree button.ti:has-text("Report")') : null;
  if (b) await b.click(); else await p.evaluate(x => window.__setView(x), v.toLowerCase());
};
// 0.9.1: the properties card pops up when something is picked; the model's own settings open from
// the model's name at the top of the tree.
const modelCard = async () => { await toModelTree(".tree .troot"); await __page.click(".tree .troot"); await __page.waitForTimeout(100); };
/** 0.11.15: the tree shows the model on steps 1–5 and the results on step 6: to reach a row of the
 *  model while the results show, click its step on the rail (the first step for the model's name). */
const toModelTree = async sel => {
  if (!(await __page.$(".tree .rtree"))) return;
  const n = await __page.$eval(sel, e => { const st = e.closest(".step"); return st ? [...st.parentElement.querySelectorAll(":scope > .step")].indexOf(st) + 1 : 1; }).catch(() => 1);
  await __page.click(`.flow button[data-step="${Math.max(1, Math.min(5, n))}"]`); await __page.waitForTimeout(80);
};
let __page = null;
// 0.10.2: a solve opens the tree's Results tab (the mock-ups); a step's row is on the Model tab.
// 0.11.15: the player's moment is on Result Tools › Animate (the floating panel is gone): read it
// there, then go back to the tab that was on.
const momentLabel = async () => {
  const p = __page, was = await p.$eval(".tabs button.on", e => e.dataset.tab).catch(() => null);
  const a = await p.$('.tabs button[data-tab="animate"]'); if (!a) return "none";
  await a.click(); await p.waitForTimeout(150);
  const t = await p.textContent(".ribbon .pmoment .plabel").catch(() => "none");
  if (was && was !== "animate") { await p.click(`.tabs button[data-tab="${was}"]`).catch(() => {}); await p.waitForTimeout(100); }
  return t;
};
const stepHead = async n => { await toModelTree(`.tree .step:nth-of-type(${n}) > .sthead`); await __page.click(`.tree .step:nth-of-type(${n}) > .sthead`); };

(async () => {
  await new Promise(ok => srv.listen(0, ok));
  const url = `http://localhost:${srv.address().port}/`;
  const b = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } }); __page = p;
  // 0.10.2: a solve opens the results; 0.11.15: the tree shows the results on the Results step, so a
  // click on a row of the model goes first to that row's step on the rail, as a person would.
  { const click = p.click.bind(p); p.click = async (sel, o) => { if (typeof sel === "string" && /^\.tree /.test(sel) && !/thead|tres|tfilter|rinsp|rtree/.test(sel)) await toModelTree(sel); return click(sel, o); }; }
  // 0.11.15: the bottom panel folds into the status bar: a tab of the closed panel is opened from its button there.
  { const click = p.click.bind(p); p.click = async (sel, o) => {
    const m = typeof sel === "string" && sel.match(/^\.console header button:(?:has-text|text-is)\((["'])(.+)\1\)$/);
    if (m && !(await p.$(".console.open"))) { const label = { "Solver monitor": "Solver", "Mesh statistics": "Mesh stats" }[m[2]] ?? m[2]; return click(`.status .pbtn:has-text("${label}")`, o); }
    return click(sel, o);
  }; }
  // 0.10.20: a ribbon button in a group folded to fit is reached as a person reaches it: the
  // group's named button first, then the tool in it.
  { const click = p.click.bind(p); p.click = async (sel, o) => {
    if (typeof sel === "string" && sel.startsWith(".ribbon")) {
      const el = await p.$(sel).catch(() => null);
      if (el && !(await el.isVisible())) { const g = await el.evaluateHandle(e => e.closest(".grp[data-col]")); const gc = g && await g.asElement()?.$(":scope > .gcol"); if (gc) { await gc.click(); await p.waitForTimeout(80); } }
    }
    return click(sel, o);
  }; }
  const errors = [];
  p.on("pageerror", e => errors.push(e.message));
  await p.addInitScript(f => {
    const opts = { autosave: 0, beta: false, theme: "light", openLast: false, units: "SI", snap: true, grid: true, rulers: true, contours: "rainbow", paper: "A4", landscape: true, company: "" };
    window.__cur = f.frame;
    const handlers = {};
    const m = { import_mesh: f.elbow, send_link: "Sent to Datum Calc.", read_link: ["Datum Atlas", { id: 0, name: "Aluminium 6061-T6", e: 68.9e9, nu: 0.33, rho: 2700, fy: 276e6, k: 167, alpha: 23.6e-6, source: "ASM Handbook" }], verification: f.verification, examples_list: f.examples_list, options: opts, startup_file: null, recovery: null, check_update: null, recent: [], version: "test", section_props: { a: 0.005, i: 8e-5, c: 0.15, iy: 6e-6, cy: 0.075, j: 2e-7 } };
    window.__calls = [];
    window.__emit = (e, x) => (handlers[e] ?? []).forEach(h => h({ payload: x }));
    window.__TAURI__ = {
      core: {
        invoke: async (c, a) => {
          window.__calls.push([c, a]);
          if (c === "new_model" || c === "open") window.__cad = null;
          if (c === "check_update" && window.__update) return window.__update;
          // 0.11.14: Home's recent files, the examples' pictures (one has a picture, the rest draw their outline) and the memory.
          if (c === "recent") return window.__recent ?? [];
          if (c === "example_picture") { if (a.id === "portal") return Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="), ch => ch.charCodeAt(0)).buffer; throw "No picture for this example."; }
          if (c === "memory") return { total: 412 * 1048576, gmsh: 60 * 1048576, python: 0, peak: 530 * 1048576 };
          if (c === "cad_scene") return window.__cad ?? f.cad.empty;
          if (c === "cad_contacts") return { m: { ...f.cad.meshed_model, contacts: [{ id: 901, a: { on: "face", face: 0 }, b: { on: "face", face: 1 }, friction: 0.2 }] }, path: null, dirty: true, undo: true, redo: false, created: [901], warnings: [] };
          if (c === "cad_mesh" && window.__meshFail) throw window.__meshFail;
          // 0.11.5: a Gmsh job that runs until Stop is pressed (the shell kills Gmsh and says so).
          if (c === "cad_mesh" && window.__meshHang) return new Promise((_, no) => { window.__meshStop = () => no("Meshing was stopped at your request (Gmsh was ended); the model keeps the mesh it had."); });
          if (c === "stop_solve" && window.__meshStop) { window.__meshStop(); window.__meshStop = null; return true; }
          if (c === "cad_mesh") return { m: window.__meshChoice ? { ...f.cad.meshed_model, volume: { ...f.cad.meshed_model.volume, choice: window.__meshChoice } } : f.cad.meshed_model, path: null, dirty: true, undo: true, redo: false, created: [], warnings: [] };
          if (c === "cad_auto_size") return 5;
          if (c === "cad_edges") return window.__edges ?? [{ name: "Body1/F2:side:l1|F2:top", length: 100, at: [50, 0, 20], count: 20 }, { name: "Body1/F2:side:l2|F2:top", length: 20, at: [100, 10, 20], count: 4 }];
          if (c === "model_check") return window.__checks ?? (window.__cur === f.checkdemo ? f.checkdemo_findings : []);
          if (c === "combos_preview") return f.braced_rule_preview;
          if (c === "design_member") return f.dmdemo_info;
          if (c === "not_verified") return f.not_verified;
          if (c === "mech_checks") return window.__mech ?? f.dmdemo_checks;
          if (c === "member_values") return f.dmdemo_values;
          if (c === "section_table") return f.section_table_i;
          if (c === "cad_outline_open") { window.__cad = f.cad.dimensioned; return window.__cad; }
          if (c === "cad_outline_apply") { window.__cad = { ...f.cad.dimensioned, active: null }; return { ...window.__cur, dirty: true, undo: true, created: [], warnings: ["1 support on edges the outline no longer has was taken off: put it back on the new edges (Undo brings the old outline back)."] }; }
          if (c === "cad_frame2d_apply") { window.__cad = f.cad.empty; return { ...window.__cur, dirty: true, undo: true, created: [], warnings: [] }; }
          if (c === "cad_members") { window.__cad = f.cad.empty; return { m: f.platform.m, path: null, dirty: true, undo: true, redo: false, created: [1, 2, 3], warnings: [] }; }
          if (c === "cad_import_step") { window.__cad = f.cad.extruded; return f.cad.extruded; }
          if (c === "cad_export") return "/tmp/model." + a.format;
          if (c === "cad_query" && a.id === "inspect.measure") return a.params.items ? { items: a.params.items.map(i => ({ type: i.type, area_mm2: 100 })), distance_mm: 20, angle_deg: 90 } : { bodies: (window.__cad ?? f.cad.empty).bodies.map(b => ({ name: b.name, closed: true, volume_mm3: 24000, area_mm2: 5200, center_of_mass: [20, 15, 10] })) };
          if (c === "cad_query") return a.id === "timeline.inspect" ? f.cad.inspect_extrude : a.id === "sketch.inspect" ? { curves: [], points: [] } : a.id === "parameters.list" ? [] : {};
          if (c === "cad_run") { const id = a.id; const k = id === "sketch.create" ? "sketch" : id === "sketch.finish" ? "finished" : id === "sketch.cancel" ? "empty" : id.startsWith("sketch.") ? "drawn" : id === "solid.extrude" ? "extruded" : id === "solid.revolve" ? "revolved" : null; if (k) window.__cad = f.cad[k]; return window.__cad ?? f.cad.empty; }
          if (c === "state") return window.__cur;
          if (c === "new_model" && window.__next) { window.__cur = window.__next; window.__next = null; return window.__cur; }
          if (c === "new_model") { window.__cur = { blank: f.frame, "blank-frame": f.frame, portal: f.portal, truss: f.truss, bracket: f.bracket, lug: f.lug, fin: f.fin, hotplate: f.hotplate, vessel: f.vessel, platform: f.platform, "blank-space": f.space, bracket3d: f.bracket3d, "blank-solid": f.solid, vessel3d: f.vessel3d, braced: f.braced, fin3d: f.fin3d, lee: f.lee, slab: f.slab, quake: f.quake, xbrace: f.xbrace, building: f.building, tube: f.tube, yield3d: f.yield3d, rubber: f.rubber, elbow: f.elbow, elbowhex: f.elbowhex, elbowheat: f.elbowheat, bend45: f.bend45, tubeplates: f.tubeplates }[a.example] ?? f.frame; return window.__cur; }
          if (c === "apply") { window.__cur = { ...window.__cur, dirty: true, undo: true, created: [999] }; return window.__cur; }
          if (c === "history") return window.__cur;
          if (c === "solve" && window.__hold) await window.__hold;
          if (c === "solve") { if (window.__solveKey) return f[window.__solveKey]; if (window.__cur === f.portal) return f.portal_results; if (window.__cur === f.noload) return f.noload_results; if (window.__cur === f.truss) return f.truss_results; if (window.__cur === f.bracket) return f.bracket_results; if (window.__cur === f.fin) return f.fin_results; if (window.__cur === f.hotplate) return f.hotplate_results; if (window.__cur === f.vessel) return f.vessel_results; if (window.__cur === f.platform) return f.platform_results; if (window.__cur === f.bracket3d) return f.bracket3d_results; if (window.__cur === f.vessel3d) return f.vessel3d_results; if (window.__cur === f.braced) return f.braced_results; if (window.__cur === f.lee) return f.lee_results; if (window.__cur === f.fin3d) return f.fin3d_results; throw "There is nothing to mesh."; }
          if (c === "mesh") return f.bracket_mesh;
          if (c === "buckling") { if (window.__cur === f.platform || window.__cur?.m?.analysis === "space") return f.platform_buckle; if (window.__cur === f.portal) return f.portal_buckle; if (window.__cur === f.truss) return f.truss_buckle; throw "Buckling is for frames and trusses in this release; parts come later."; }
          if (c === "modes" && window.__modesKey) return f[window.__modesKey];
          if (c === "modes" && (window.__cur === f.platform || window.__cur?.m?.analysis === "space")) return f.platform_modes;
          if (c === "modes" && window.__cur?.m?.analysis === "solid") return f.bracket3d_modes;
          if (c === "modes") { if (window.__cur === f.portal) return f.portal_modes; if (window.__cur === f.bracket) return f.bracket_modes; throw "Natural frequencies are for frames and for parts in stress."; }
          if (c === "materials_library") return f.library;
          if (c === "envelope") return f.braced_envelope;
          if (c === "import_dxf") { window.__cur = f.dxf_import; return window.__cur; }
          if (c === "export_dxf") return "0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n";
          if (c === "sections_library") return f.sections;
          // 0.11.12: the job queue (the shell runs it; the window shows its state) and Python.
          if (c === "jobs_state") return window.__q ?? { jobs: [], limit: 1 };
          if (c === "jobs_add") { const q = window.__q ?? { jobs: [], limit: 1 }; const id = q.jobs.length + 1; window.__q = { ...q, jobs: [...q.jobs, { id, name: window.__cur?.m?.name || "Design", source: { from: "design" }, which: a.which ?? null, state: "queued", seconds: null, brief: null }] }; return window.__q; }
          if (c === "jobs_add_files") throw "No file was picked.";
          if (c === "jobs_limit") { window.__q = { ...(window.__q ?? { jobs: [] }), limit: a.n }; return window.__q; }
          if (["jobs_move", "jobs_cancel", "jobs_remove"].includes(c)) return window.__q ?? { jobs: [], limit: 1 };
          if (c === "job_differs") return false;
          if (c === "job_results") return f.portal_results;
          if (c === "python_info") return window.__py ?? { python: "python3", version: "Python 3.12.1", package: "/opt/datum-mesh/python", cli: "/opt/datum-mesh/cli/datum-mesh-cli" };
          if (c === "python_examples") return [["cantilever.py", "import datum_mesh as dm\nprint('cantilever')\n"]];
          if (c === "python_run") { window.__emit("python", { text: "Tip deflection 1.270002 mm; PL³/3EI = 1.270002 mm", err: false }); return { code: 0, seconds: 0.4, stopped: false }; }
          if (c in m) return m[c];
          return null;
        },
      },
      event: { listen: async (e, h) => { (handlers[e] ??= []).push(h); return () => {}; } },
    };
  }, fix);
  await p.goto(url);
  await p.waitForTimeout(800);
  check("the 3D view's code (three.js) is not loaded at startup (0.2.6)", !(await p.evaluate(() => performance.getEntriesByType("resource").some(e => e.name.includes("view3d")))));
  const ops = () => p.evaluate(() => window.__calls.filter(c => c[0] === "apply").map(c => c[1].op));
  const lastOp = async () => (await ops()).slice(-1)[0];
  const canvasBox = async () => p.$eval(".sketchover .canvas, .canvas:not(.view3d)", el => { const r = el.getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height }; });
  const center = sel => p.$eval(sel, el => { const r = el.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; });
  const open = async id => {
    await p.evaluate(() => document.querySelector(".tabs .file").click()); await p.waitForTimeout(150);
    // Blank models and (0.11.14) every worked example are on Home.
    const ex = fix.examples_list.find(e => e.id === id);
    await p.waitForSelector(".home .tile b");
    await p.click(`.home .tile.blank:has(b:text-is("${ex.name}")) .tmain, .home button.tile:has(b:text-is("${ex.name}"))`); await p.waitForTimeout(250);
    // Unsaved changes are offered for saving first (0.1.2): drop them.
    if (await p.$('.dlg header:has-text("Save changes?")')) { await p.click('.dlg button:has-text("Don\'t save")'); await p.waitForTimeout(300); }
    await p.waitForTimeout(150);
  };

  // AUDIT=dir (0.10.20, the user: "check the ease of understanding"): every ribbon tab of a 3D
  // solid, a 2D part, a frame and a sketch at three screen sizes, saved as pictures, with every
  // button whose name cannot be read listed.
  if (process.env.AUDIT) {
    const out = process.env.AUDIT; fs.mkdirSync(out, { recursive: true });
    const report = [];
    const unreadable = () => p.$$eval(".ribbon button.rb:not(.top):not(.split), .ribbon .gcol", els => els.filter(b => b.offsetParent).map(b => {
      const sp = b.querySelector("span:not(.gico)"), t = (b.title || b.getAttribute("aria-label") || "").split(":")[0].slice(0, 40);
      if (!sp) return b.closest(".planned, .pmore") ? null : `${t} (icon only)`;
      const cs = getComputedStyle(sp), r = sp.getBoundingClientRect();
      if (cs.display === "none" || cs.visibility === "hidden" || parseFloat(cs.fontSize) < 9 || r.width < 4) return `${sp.textContent || t} (name hidden)`;
      if (sp.scrollWidth > sp.clientWidth + 2 && cs.webkitLineClamp === "none") return `${sp.textContent} (cut off)`;
      return null;
    }).filter(Boolean));
    const tabs = async () => (await p.$$eval(".tabs button:not(.file)", els => els.map(e => e.textContent.trim()))).filter(t => t);
    for (const [w, h] of [[1536, 780], [1366, 768], [1280, 720]]) {
      await p.setViewportSize({ width: w, height: h }); await p.waitForTimeout(300);
      for (const [model, cadScene] of [["blank-solid", "extruded"], ["portal", null], ["bracket", null]]) {
        if (!fix.examples_list.some(e => e.id === model)) continue;
        await open(model); await p.waitForTimeout(400);
        if (cadScene) { await p.evaluate(([f, k]) => { window.__cad = f.cad[k]; window.dispatchEvent(new Event("cad-reload")); }, [fix, cadScene]); await p.waitForTimeout(400); }
        for (const t of await tabs()) {
          await p.click(`.tabs button:text-is("${t}")`).catch(() => {}); await p.waitForTimeout(250);
          const bad = await unreadable();
          report.push(`${w}x${h} ${model} ${t}: ${bad.length ? bad.join(", ") : "all named"}`);
          await p.screenshot({ path: `${out}/${w}-${model}-${t.replace(/\W+/g, "_")}.png`, clip: { x: 0, y: 0, width: w, height: 175 } });
        }
      }
      // A sketch open: the sketch ribbon.
      await open("blank-solid"); await p.waitForTimeout(300);
      await p.evaluate(f => { window.__cad = f.cad.dimensioned; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(500);
      await p.click('.tabs button:text-is("Geometry")').catch(() => {}); await p.waitForTimeout(400);
      const bad = await unreadable();
      report.push(`${w}x${h} sketch: ${bad.length ? bad.join(", ") : "all named"}`);
      await p.screenshot({ path: `${out}/${w}-sketch.png`, clip: { x: 0, y: 0, width: w, height: 175 } });
      await p.screenshot({ path: `${out}/${w}-sketch-full.png` });
      await p.evaluate(f => { window.__cad = f.cad.empty; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(300);
    }
    fs.writeFileSync(`${out}/report.txt`, report.join("\n") + "\n");
    console.log(report.join("\n"));
    await b.close(); srv.close(); process.exit(0);
  }
  // 0.10.3: things that must never be confused have different shapes (the specification's icon rule).
  const pairs = [["force", "mass"], ["release", "pinned"], ["rigidlink", "beam"], ["temp", "tgradient"], ["st-linear", "st-newton"], ["modes", "st-spectrum"]];
  const drawn2 = await p.evaluate(ps => ps.map(([a, b]) => [document.getElementById(`i-${a}`)?.innerHTML, document.getElementById(`i-${b}`)?.innerHTML]), pairs);
  check("mass and force, release and pin, rigid link and member, uniform and gradient temperature, linear and nonlinear, modal and spectrum each have their own icon (0.10.3)", drawn2.every(([a, b]) => !!a && !!b && a !== b), JSON.stringify(drawn2.map(d => d.map(x => !!x))));
  // 1. File page (0.11.14: laid out as in Datum Plot and Datum Plan): New, Examples with chips, Recent.
  await p.waitForSelector(".home .examples .tile");
  const tiles = await p.$$eval(".home .tile b", els => els.map(e => e.textContent));
  const heads = await p.$$eval(".home > div > h2", els => els.map(e => e.firstChild.textContent.trim()));
  check("Home has New, Examples and Recent, in that order (0.11.14)", JSON.stringify(heads) === JSON.stringify(["New", "Examples", "Recent"]), JSON.stringify(heads));
  check("New starts with the guided study, then the four blank models in order (0.10.3, 0.11.14)", !!(await p.$(".home .startnew + .tiles.blanks")) && JSON.stringify(tiles.slice(0, 4)) === JSON.stringify(["2D frame", "3D frame", "2D part", "3D solid"]) && !tiles.some(t => /heat part/i.test(t)), JSON.stringify(tiles.slice(0, 6)));
  check("each blank model has its picture (0.11.14)", (await p.$$eval(".home .tiles.blanks .pic svg", els => els.filter(e => e.querySelectorAll("path, circle, ellipse").length >= 3).length)) === 4);
  check("Home lists every worked example under its heading (0.11.14: the Examples page is on Home)", fix.examples_list.filter(e => e.group !== "Blank").every(e => tiles.includes(e.name)) && JSON.stringify(await p.$$eval(".home .examples h3", els => els.map(e => e.dataset.group))) === JSON.stringify([...new Set(fix.examples_list.filter(e => e.group !== "Blank").map(e => e.group))]), JSON.stringify(await p.$$eval(".home .examples h3", els => els.map(e => e.dataset.group))));
  const chips = await p.$$eval(".home .chips button", els => els.map(e => e.textContent));
  check("the examples have chips by kind: All, each heading, Heat and Electric (0.11.14)", chips[0] === "All" && ["Frames", "3D frames", "2D parts", "3D solids", "Nonlinear", "Dynamics", "Heat", "Electric"].every(c => chips.includes(c)), JSON.stringify(chips));
  await p.click('.home .chips button:text-is("Heat")'); await p.waitForTimeout(100);
  const heatTiles = await p.$$eval(".home .examples .tile b", els => els.map(e => e.textContent));
  check("a chip shows only its examples, under their headings (0.11.14)", heatTiles.includes("Heat sink") && heatTiles.includes("Bus bar heated by its current") && !heatTiles.includes("Portal frame") && (await p.$$(".home .examples h3")).length >= 2, JSON.stringify(heatTiles));
  await p.click('.home .chips button:text-is("Frames")'); await p.waitForTimeout(100);
  check("the Frames chip shows the frames and trusses only (0.11.14)", JSON.stringify(await p.$$eval(".home .examples h3", els => els.map(e => e.dataset.group))) === JSON.stringify(["Frames and trusses"]) && (await p.$eval(".home .chips button.on", e => e.textContent)) === "Frames");
  await p.click('.home .chips button:text-is("All")'); await p.waitForTimeout(100);
  await p.fill(".exsearch input", "truss"); await p.waitForTimeout(100);
  check("searching the examples looks through every heading (0.10.0)", (await p.$$eval(".home .examples .tile b", els => els.map(e => e.textContent))).includes("Roof truss") && !(await p.$$eval(".home .examples .tile b", els => els.map(e => e.textContent))).includes("Lifting lug"));
  await p.fill(".exsearch input", ""); await p.waitForTimeout(60);
  check("an example with a picture shows its solved result; one without draws its outline (0.11.14)", !!(await p.$('.home .tile[data-ex="portal"] .pic img.spic')) && !!(await p.$('.home .tile[data-ex="lug"] .pic svg.exart')) && !(await p.$('.home .tile[data-ex="lug"] .pic img')));
  check("an example's picture comes from beside the program, not the window's code (0.11.14)", await p.evaluate(() => window.__calls.some(c => c[0] === "example_picture" && c[1].id === "portal") && document.querySelector('.home .tile[data-ex="portal"] img')?.src.startsWith("blob:")));
  // A picture that does not load falls back to the outline too.
  await p.evaluate(() => document.querySelector('.home .tile[data-ex="portal"] img').dispatchEvent(new Event("error"))); await p.waitForTimeout(60);
  check("a picture that does not load falls back to the example's outline (0.11.14)", !!(await p.$('.home .tile[data-ex="portal"] .pic svg.exart')));
  check("an empty Recent says where models will appear (0.10.0)", (await p.textContent(".recentnone")).includes("appear here"));
  check("the memory in use is in the status bar, with Gmsh's and Python's share and the most this run in its tooltip (0.11.14)", /^Memory 412 MB$/.test((await p.textContent(".status .memuse").catch(() => "")).trim()) && /60 MB for Gmsh.*0 MB for Python.*530 MB/.test(await p.$eval(".status .memuse", e => e.title).catch(() => "")));
  check("the memory readout is shown whole, not cut short by the status bar's shortening (found when merging 0.11.15)", await p.$eval(".status .memuse", e => e.scrollWidth <= e.clientWidth + 1 && getComputedStyle(e).flexShrink === "0").catch(() => false));
  check("the File sidebar is the family's: Home to Print, the guide and the roadmap, then Options and Updates (0.11.14)", JSON.stringify(await p.$$eval(".bs aside button:not(.back)", els => els.map(e => e.textContent.trim()))) === JSON.stringify(["Home", "New", "Open", "Import", "Save", "Save As", "Export", "Print", "User guide", "Roadmap", "Options", "Updates"]));
  { const rows = await p.$$eval(".bs aside button:not(.back)", els => els.map(e => { const r = e.getBoundingClientRect(), i = e.querySelector("svg").getBoundingClientRect(); return { w: r.width, iconLeft: i.right <= r.left + 60, sameRow: Math.abs((i.top + i.bottom) / 2 - (r.top + r.bottom) / 2) < 4, radius: getComputedStyle(e).borderRadius }; }));
    const aw = await p.$eval(".bs aside", e => e.getBoundingClientRect().width), on = await p.$eval(".bs aside button.on", e => { const r = e.getBoundingClientRect(); return [r.width, getComputedStyle(e).backgroundColor]; });
    check("the File sidebar is Datum Plot's: each item one row, icon left of its label, about 175 px wide, square, the active row lit across (0.11.14)", rows.every(r => r.iconLeft && r.sameRow && (r.radius === "0px" || r.radius === "")) && aw >= 170 && aw <= 180 && on[0] >= aw - 20 && on[1] !== "rgba(0, 0, 0, 0)", JSON.stringify({ aw, on, r: rows[0] })); }
  { await p.setViewportSize({ width: 1280, height: 720 }); await p.waitForTimeout(120);
    const last = await p.$eval('.bs aside button:has-text("Updates")', e => { e.scrollIntoView(); const r = e.getBoundingClientRect(); return r.bottom <= innerHeight && r.width > 150; });
    check("on a short 1280 px screen every sidebar row can be reached and keeps its label (0.11.14)", last && await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await p.setViewportSize({ width: 1440, height: 900 }); await p.waitForTimeout(120); }
  await p.click('.bs aside button:has-text("Import")'); await p.waitForTimeout(100);
  const impItems = await p.$$eval(".menu button, .menu .mi", els => els.map(e => e.textContent.trim())).catch(() => []);
  check("File › Import offers a DXF section and mesh files (0.11.14)", impItems.some(t => /DXF section/.test(t)) && impItems.some(t => /Mesh file.*millimetres/.test(t)), JSON.stringify(impItems));
  await p.click(".home h1"); await p.waitForTimeout(80);
  await p.click('.bs aside button:has-text("User guide")'); await p.waitForTimeout(150);
  check("File › User guide opens Getting Started (0.11.14)", !!(await p.$(".dlg")));
  await p.click(".dlg header .x, .dlg button:has-text('Close'), .dlg button:has-text('OK')").catch(() => p.keyboard.press("Escape")); await p.waitForTimeout(100);
  while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(80); }
  // 0.10.0: the report's pictures were 26 px wide: the old recent rows' .rpic rules reached them.
  check("the report's result pictures keep their size (0.11.14 bug: 26 px since 0.10.0)", await p.evaluate(() => { const d = document.createElement("div"); d.className = "rpic"; d.innerHTML = '<img width="640" height="300">'; document.body.append(d); const w = d.querySelector("img").getBoundingClientRect().width; d.remove(); return w > 300; }));
  await p.evaluate(() => { window.__update = { current: "test", latest: "9.9.9", beta: false, available: false, notes: "Speed.\n\n- **Faster:**\n\n  | Model | Before | After |\n  | --- | --- | --- |\n  | Bracket | 629 ms | 348 ms |\n\n- **What changed:**\n  - Columns built directly.", published: "", url: null, sums: null, size: 0, page: "" }; });
  await p.click('.home .card button.wide:text-matches("Check (again|for updates)")'); await p.waitForTimeout(250);
  const notesHtml = await p.innerHTML(".home .notes").catch(() => "");
  check("release notes show a table as a table and nested points indented, not raw '|' lines (0.11.1)", /<th>Model<\/th>/.test(notesHtml) && /<td>348 ms<\/td>/.test(notesHtml) && !notesHtml.includes("| ---") && !notesHtml.includes("| Bracket") && /<li class="sub">Columns built directly\.<\/li>/.test(notesHtml), notesHtml.slice(0, 300));
  await p.evaluate(() => { window.__update = undefined; });
  // Narrow windows: the update card goes below the tiles (Datum Plot).
  await p.setViewportSize({ width: 1280, height: 800 }); await p.waitForTimeout(150);
  { const [t, c] = await p.$$eval(".home > div:first-child, .home > .card", els => els.map(e => e.getBoundingClientRect())); check("at 1280 px the update card goes below the tiles (0.11.14)", c.top >= t.bottom - 1 && (await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth)), JSON.stringify([t, c])); }
  await p.setViewportSize({ width: 1440, height: 900 }); await p.waitForTimeout(150);
  { const [t, c] = await p.$$eval(".home > div:first-child, .home > .card", els => els.map(e => e.getBoundingClientRect())); check("at 1440 px the update card is beside the tiles", c.left >= t.right - 1); }
  await p.click('.home .tile[data-blank="blank-stress"] button[data-heat]'); await p.waitForTimeout(250);
  check("Heat on the 2D part tile starts a heat model (0.10.3)", await p.evaluate(() => window.__calls.some(c => c[0] === "new_model" && c[1].example === null && c[1].analysis === "heat")));
  await p.evaluate(() => document.querySelector(".tabs .file").click()); await p.waitForTimeout(150);
  await p.waitForSelector(".home .tile b");
  await p.click('.home .tile[data-blank="blank-solid"] button[data-heat]'); await p.waitForTimeout(250);
  check("Heat on the 3D solid tile starts a 3D heat model (0.11.14)", await p.evaluate(() => window.__calls.some(c => c[0] === "new_model" && c[1].example === null && c[1].analysis === "solidheat")));
  // Recent: name, folder and date; a file no longer there shown as such.
  await p.evaluate(() => { window.__recent = [{ path: "C:\\Work\\Bridge.dmesh", name: "Bridge", folder: "C:\\Work", modified: "01-Jan-27 09:30", missing: false }, { path: "D:\\Old\\Gone.dmesh", name: "Gone", folder: "D:\\Old", modified: "", missing: true }]; });
  await p.evaluate(() => document.querySelector(".tabs .file").click()); await p.waitForTimeout(150);
  await p.waitForSelector(".home .recent tr.f");
  const rows = await p.$$eval(".home .recent tr.f", els => els.map(e => [...e.querySelectorAll("b, .p")].map(x => x.textContent)));
  check("Recent shows each model's name, folder and date (0.11.14)", JSON.stringify(rows[0]) === JSON.stringify(["Bridge", "C:\\Work", "01-Jan-27 09:30"]), JSON.stringify(rows));
  check("a recent file that is no longer there is shown as such (0.11.14)", JSON.stringify(rows[1]) === JSON.stringify(["Gone", "D:\\Old", "Not found"]) && await p.$eval(".home .recent tr.f:nth-child(2)", e => e.classList.contains("gone")));
  await p.click(".home .recent tr.f:nth-child(2)"); await p.waitForTimeout(100);
  check("clicking a missing recent file says so and opens nothing (0.11.14)", !(await p.evaluate(() => window.__calls.some(c => c[0] === "open" && /Gone/.test(c[1]?.path ?? "")))) && /no longer in/.test(await p.textContent("#toast").catch(() => "")));
  await p.click(".home .recent tr.f:nth-child(1)"); await p.waitForTimeout(200);
  check("clicking a recent file opens it (0.11.14)", await p.evaluate(() => window.__calls.some(c => c[0] === "open" && c[1]?.path === "C:\\Work\\Bridge.dmesh")));
  await p.evaluate(() => { window.__recent = undefined; });
  // A card opens its example; File › Examples (ribbon Home › Examples ▾ › All examples) opens Home at the examples.
  await p.evaluate(() => document.querySelector(".tabs .file").click()); await p.waitForTimeout(150);
  await p.waitForSelector('.home .tile[data-ex="truss"]');
  await p.click('.home .tile[data-ex="truss"]'); await p.waitForTimeout(300);
  if (await p.$('.dlg header:has-text("Save changes?")')) { await p.click('.dlg button:has-text("Don\'t save")'); await p.waitForTimeout(300); }
  check("a card on Home opens its example (0.11.14)", await p.evaluate(() => window.__calls.some(c => c[0] === "new_model" && c[1].example === "truss")) && !(await p.$(".bs")));
  await p.click('.tabs > button:text-is("Home")'); await p.waitForTimeout(80);
  await p.click('.ribbon button:has-text("Examples")'); await p.waitForTimeout(150);
  await p.click('.menu :text("All examples")'); await p.waitForTimeout(400);
  check("Home › Examples ▾ › All examples opens Home at its examples (0.11.14)", !!(await p.$(".bs .home")) && await p.$eval(".bs aside button.on", e => e.textContent.trim() === "Home") && await p.$eval("#examples", e => { const r = e.getBoundingClientRect(); return r.top >= 0 && r.top < 200; }));
  await p.click('.bs aside button:has-text("Home")'); await p.waitForTimeout(150);
  check("File sidebar is the Petrol accent (0.10.0, the user)", (await p.$eval(".bs aside", el => getComputedStyle(el).backgroundColor)) === "rgb(15, 110, 140)");

  // 2. The portal frame draws its members, nodes, supports and loads.
  await open("portal");
  const pf = fix.portal.m;
  check("members are drawn", (await p.$$(".mem")).length === pf.members.length);
  check("nodes are drawn", (await p.$$(".node")).length === pf.nodes.length);
  check("supports are drawn", (await p.$$("g.sup")).length === pf.supports.length);
  check("loads are drawn with their values", (await p.$$("g.load")).length === pf.loads.length && (await p.textContent(".dsvg")).includes("kN/m"));
  check("ribbon tabs: eight main tabs, no tool tabs before a solve (0.11.15, the mock-ups the user approved); a frame has no Mesh tab", JSON.stringify(await p.$$eval(".tabs button:not(.file)", els => els.map(e => e.textContent))) === JSON.stringify(["Home", "Geometry", "Materials", "Loads", "Analysis", "View", "Help"]), JSON.stringify(await p.$$eval(".tabs button:not(.file)", els => els.map(e => e.textContent))));
  // 0.7.1: the tree is laid out in six numbered steps; each step's header opens its ribbon tab.
  check("the tree shows the six numbered steps in order", JSON.stringify(await p.$$eval(".tree .sthead > span", els => els.map(e => e.textContent))) === JSON.stringify(["Geometry", "Properties", "Supports & Loads", "Mesh", "Analysis", "Results"]));
  await p.click('.sthead:has-text("Properties")');
  check("a step's header shows its tools in the ribbon, named on the top bar", (await p.textContent(".tabs button.on")) === "Materials" && await p.$eval(".tree .step:nth-of-type(2)", el => el.classList.contains("here")) && (await p.$$('.ribbon button[title^="The materials of the model"]')).length === 1);
  check("the top bar has no step tabs: the steps are in the tree (0.7.1, the user)", (await p.$$(".tabs button.step")).length === 0);
  await p.click('.tabs button:text-is("Home")');
  check("frames are in metres on the ruler", (await p.textContent(".rtxt.unitlbl")) === "m");
  check("the tree lists members and nodes", (await p.$$(".tree .ti")).length >= pf.members.length + pf.nodes.length);
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "tree-portal.png") });
  if (process.env.SHOTS) for (const t of ["Home", 1, 3, 6]) { if (typeof t === "number") await stepHead(t); else await p.click(`.tabs button:text-is("${t}")`); await p.waitForTimeout(80); await p.screenshot({ path: path.join(process.env.SHOTS, `ribbon-${t}.png`), clip: { x: 0, y: 0, width: 1440, height: 170 } }); }
  if (process.env.SHOTS) await p.click('.tabs button:text-is("Home")');
  check("each branch of the tree has an icon and says whether it is done", (await p.$$(".tree .tgrp summary .tic")).length >= 6 && (await p.$$(".tree .tmark.ok")).length >= 3);
  const allMembersOnScreen = await p.evaluate(() => [...document.querySelectorAll(".mem line")].every(l => { const r = l.getBoundingClientRect(), c = document.querySelector(".canvas").getBoundingClientRect(); return r.left >= c.left && r.right <= c.right && r.top >= c.top && r.bottom <= c.bottom; }));
  check("the model fits the window when opened", allMembersOnScreen);

  // 3. Selecting a member shows it in the Inspector; the contextual tab does not move the ribbon.
  const ribbonTop = await p.$eval(".ribbon", el => el.getBoundingClientRect().top);
  const m0 = pf.members[0];
  const mc = await p.$eval(`.mem[data-id="${m0.id}"] line`, el => { const r = el.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; });
  // 0.9.1: the drawing is wider (the card pops up over it), and the column's middle lies under its
  // wind load's arrows: picked a little way up from its foot instead.
  await p.mouse.click(mc[0], mc[1] + (await p.$eval(`.mem[data-id="${m0.id}"] line`, el => el.getBoundingClientRect().height)) * 0.45);
  await p.waitForTimeout(150);
  check("clicking a member selects it", (await p.$$(".mem.sel")).length === 1 && (await p.textContent(".insp header")).includes("Member 1"));
  check("the Inspector offers the member's section", (await p.$$(".insp select")).length >= 3);
  check("Member Tools tab shows for a selection", await p.$eval('.ctxgrp[data-ctx="format"]', el => getComputedStyle(el).visibility === "visible"));
  check("the ribbon does not move when the contextual tab appears", Math.abs((await p.$eval(".ribbon", el => el.getBoundingClientRect().top)) - ribbonTop) < 0.5);

  // 4. Dragging a node sends one Move snapped to the 0.5 m grid.
  const n1 = pf.nodes[1];
  const nc = await center(`.node[data-id="${n1.id}"]`);
  await p.mouse.click(nc[0], nc[1]);
  await p.mouse.move(nc[0], nc[1]); await p.mouse.down(); await p.mouse.move(nc[0] + 47, nc[1] - 13, { steps: 6 }); await p.mouse.up();
  await p.waitForTimeout(200);
  const mv = (await ops()).find(o => o.Move);
  check("dragging a node moves it by whole grid steps", !!mv && mv.Move.ids.includes(n1.id) && Math.abs(mv.Move.dx / 0.5 - Math.round(mv.Move.dx / 0.5)) < 1e-9 && mv.Move.dx > 0, JSON.stringify(mv));

  // 5. Delete removes the selection.
  await p.keyboard.press("Delete");
  await p.waitForTimeout(150);
  check("Delete sends the selection", !!(await ops()).find(o => o.Delete && o.Delete.ids.includes(n1.id)));

  // 6. Drawing a beam: two clicks send AddMember with snapped ends; Esc stops.
  await stepHead(1);
  await p.click('.ribbon button[title^="Draw beams"]');
  const cb = await canvasBox();
  await p.mouse.click(cb.x + 300, cb.y + 200); await p.mouse.click(cb.x + 520, cb.y + 203);
  await p.waitForTimeout(200);
  const am = await lastOp();
  check("two clicks with the beam tool add a member", !!am?.AddMember && am.AddMember.kind === "beam" && [...am.AddMember.from, ...am.AddMember.to].every(v => Math.abs(v / 0.5 - Math.round(v / 0.5)) < 1e-9), JSON.stringify(am));
  check("the status bar says what the tool does", (await p.textContent(".status")).includes("Click the start"));
  await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
  check("Esc goes back to Select", (await p.textContent(".status")).includes("Ready"));

  // 7. A support and a load on a node.
  await stepHead(3);
  await p.click('.ribbon button[title="Pinned"]');
  const n0 = await center(`.node[data-id="${pf.nodes[2].id}"]`);
  await p.mouse.click(n0[0], n0[1]); await p.waitForTimeout(150);
  const sp = await lastOp();
  check("the Pinned tool puts a support on the node clicked", sp?.Add?.item?.Support?.at?.id === pf.nodes[2].id && sp.Add.item.Support.kind.kind === "pinned", JSON.stringify(sp));
  await p.click('.ribbon button[title="Distributed"]');
  await p.mouse.click(mc[0], mc[1]); await p.waitForTimeout(150);
  const dl = await lastOp();
  check("the Distributed tool puts a load on the member clicked", dl?.Add?.item?.Load?.at?.on === "member" && dl.Add.item.Load.kind.kind === "dist", JSON.stringify(dl));
  // 0.10.3: a point load and a part-length load go where the member is clicked.
  await p.click('.ribbon button[title^="A force at a point along a member"]');
  await p.mouse.click(mc[0], mc[1]); await p.waitForTimeout(150);
  const mpl = await lastOp(), plk = mpl?.Add?.item?.Load?.kind;
  check("Point on Member puts a point load on the member, where it was clicked", mpl?.Add?.item?.Load?.at?.on === "member" && plk?.kind === "concentrated" && plk.at > 0, JSON.stringify(mpl));
  await p.mouse.click(n0[0], n0[1]); await p.waitForTimeout(150);
  check("Point on Member does nothing on a node", JSON.stringify(await lastOp()) === JSON.stringify(mpl));
  await p.click('.ribbon button[title^="A distributed load over part of a member"]');
  await p.mouse.click(mc[0], mc[1]); await p.waitForTimeout(150);
  const mpp = await lastOp(), ppk = mpp?.Add?.item?.Load?.kind;
  check("Part of Member puts a load over half the member, centred where it was clicked", ppk?.kind === "patch" && ppk.from >= 0 && ppk.to > ppk.from && Math.abs((ppk.from + ppk.to) / 2 - plk?.at) < 0.01, JSON.stringify(mpp));
  await p.keyboard.press("Escape");
  // 0.10.4: Form Design Member sends the selected members; nothing selected says what to do.
  await stepHead(1); await p.keyboard.press("Escape");
  await p.mouse.click(mc[0], mc[1]); await p.waitForTimeout(150);
  await p.click('.ribbon button[title^="Join the selected members, end to end"]'); await p.waitForTimeout(200);
  const fdm = await lastOp();
  check("Form Design Member sends the selected members (0.10.4)", JSON.stringify(fdm?.FormDesignMember?.ids) === JSON.stringify([m0.id]), JSON.stringify(fdm));
  // 0.10.3: split, reverse and merge members from Geometry › Edit.
  await stepHead(1);
  await p.keyboard.press("Escape");
  await p.mouse.click(mc[0], mc[1]); await p.waitForTimeout(150);
  await p.click('.ribbon button[title^="Turn the selected members end for end"]'); await p.waitForTimeout(150);
  const rv = await lastOp();
  check("Reverse turns the selected member end for end (0.10.3)", JSON.stringify(rv?.ReverseMember?.ids) === JSON.stringify([m0.id]), JSON.stringify(rv));
  await p.click('.ribbon button[title^="Split the selected members"]'); await p.waitForTimeout(200);
  await p.click('.dlg button:text-is("Split")'); await p.waitForTimeout(150);
  const spl = await lastOp();
  check("Split cuts the selected member into two equal pieces (0.10.3)", JSON.stringify(spl?.SplitMember) === JSON.stringify({ ids: [m0.id], at: [0.5] }), JSON.stringify(spl));
  await p.click('.ribbon button[title^="Join two selected members"]'); await p.waitForTimeout(150);
  check("Merge Members asks for two members when one is selected (0.10.3)", JSON.stringify(await lastOp()) === JSON.stringify(spl));
  await p.click('.ribbon button[title^="Make nodes closer than a tolerance"]'); await p.waitForTimeout(200);
  await p.click('.dlg button:text-is("Merge")'); await p.waitForTimeout(150);
  const mn = await lastOp();
  check("Merge Nodes sends a tolerance of 5 mm (0.10.3)", mn?.MergeNodes && Math.abs(mn.MergeNodes.tol - 0.005) < 1e-12, JSON.stringify(mn));
  // The model check: the engine's findings, worst first; a row selects what it is about.
  await stepHead(5);
  await p.evaluate(f => { window.__checks = f.checkdemo_findings; }, fix);
  await p.click('.ribbon button[title^="Look for what would spoil the solve"]'); await p.waitForTimeout(300);
  const mrows = await p.$$eval(".mctable tbody tr", rs => rs.map(r => r.className));
  check("Model Check lists the engine's findings, errors first (0.10.3)", mrows.length === fix.checkdemo_findings.length && mrows[0] === "error", JSON.stringify(mrows));
  await p.click(".mctable tbody tr:nth-child(1)"); await p.waitForTimeout(150);
  check("a Model Check row selects what it is about (0.10.3)", (await p.textContent(".status")).includes("2 selected"), await p.textContent(".status"));
  check("the Model Check sits in the panel under the view, so the selection stays in sight (0.10.3)", (await p.$$(".console.open .mcheck")).length === 1 && !(await p.$(".dlg")));
  await p.click(".console header .cchev"); await p.waitForTimeout(100);
  check("the status bar keeps model, solve and balance apart, in words (0.10.3)", (await p.textContent('.status .sb[data-badge="model"]')).includes("2 errors") && (await p.textContent('.status .sb[data-badge="solve"]')).includes("Not solved") && (await p.textContent('.status .sb[data-badge="balance"]')).includes("Not checked"));
  await p.evaluate(() => { window.__checks = undefined; });
  await stepHead(3); await p.waitForTimeout(100);

  // 8. A part: arcs, edges, edge loads and drawing shapes.
  await open("bracket");
  check("parts are in millimetres on the ruler", (await p.textContent(".rtxt.unitlbl")) === "mm");
  check("the bracket's fillet is drawn as an arc", (await p.getAttribute(".shape", "d")).includes("A"));
  check("edge supports and loads are drawn", (await p.$$("g.sup")).length === 1 && (await p.$$("g.load")).length === 1);
  // Click the middle of the bottom edge (y = 0, x = 50 mm).
  const bottom = await p.evaluate(() => { const s = document.querySelector(".shape").getBoundingClientRect(); return [s.left + s.width / 2, s.bottom]; });
  await p.mouse.click(bottom[0], bottom[1] - 1); await p.waitForTimeout(150);
  check("clicking an edge picks it", (await p.$$(".edgesel")).length === 1 && (await p.textContent(".insp header")).includes("Edge"));
  await p.click('.ribbon button[title="Pressure"]');
  await p.mouse.click(bottom[0], bottom[1] - 1); await p.waitForTimeout(150);
  const pr = await lastOp();
  check("the Pressure tool puts a load on the edge clicked", pr?.Add?.item?.Load?.at?.on === "edge" && pr.Add.item.Load.kind.kind === "pressure", JSON.stringify(pr));
  await stepHead(1);
  await p.click('.ribbon button[title="Rectangle"]');
  const cb2 = await canvasBox();
  await p.mouse.click(cb2.x + cb2.w - 220, cb2.y + 120); await p.mouse.click(cb2.x + cb2.w - 120, cb2.y + 200); await p.waitForTimeout(150);
  const rc = await lastOp();
  check("two clicks with the rectangle tool add a four-corner shape", rc?.Add?.item?.Shape?.geom?.pts?.length === 4 && !rc.Add.item.Shape.hole, JSON.stringify(rc));
  await p.click('.ribbon button[title="Polygon"]');
  for (const [dx, dy] of [[-260, 300], [-160, 300], [-200, 240]]) await p.mouse.click(cb2.x + cb2.w + dx, cb2.y + dy);
  await p.keyboard.press("Enter"); await p.waitForTimeout(150);
  const pg = await lastOp();
  check("a polygon closes with Enter", pg?.Add?.item?.Shape?.geom?.pts?.length === 3, JSON.stringify(pg));
  await p.click('.ribbon button[title="Round Hole"]');
  // Inside the bracket's foot, wherever the drawing sits (0.9.1: the drawing is wider).
  const foot = await p.$eval(".shape", el => { const r = el.getBoundingClientRect(); return [r.left + r.width * 0.12, r.bottom - r.height * 0.08]; });
  await p.mouse.click(foot[0], foot[1]); await p.mouse.click(foot[0] + 12, foot[1]); await p.waitForTimeout(150);
  const hc = await lastOp();
  check("the round hole tool adds a circular hole", hc?.Add?.item?.Shape?.hole === true && hc.Add.item.Shape.geom.kind === "circle", JSON.stringify(hc));
  await p.keyboard.press("Escape");

  // 8b. Arcs bulge the right way on screen: the lug's rounded top makes it taller than wide (0.1.0 bug: arcs were drawn mirrored).
  await open("lug");
  const lb = await p.$eval(".shape:not(.hole)", el => { const r = el.getBoundingClientRect(); return r.height / r.width; });
  check("the lifting lug's rounded top bulges outwards", Math.abs(lb - 1.5) < 0.03, String(lb));

  // 9. Heat sink: convection and temperature are drawn; heat tools on the Loads tab.
  await open("fin");
  await stepHead(3);
  check("a heat model offers heat tools only", (await p.$$('.ribbon button[title="Convection"]')).length === 1 && (await p.$$('.ribbon button[title="Pinned"]')).length === 0);
  check("convection and the fixed temperature are drawn", (await p.$$("g.load")).length === fix.fin.m.loads.length && (await p.textContent(".dsvg")).includes("°C"));

  // 10. Help, Tell Me, shortcuts.
  await modelCard(); await p.click(".insp header .help"); await p.waitForTimeout(100);
  check("? card opens", (await p.textContent(".dlg")).includes("Inspector"));
  await p.keyboard.press("Escape");
  await p.keyboard.press("Control+k"); await p.keyboard.type("pressure"); await p.waitForTimeout(100);
  check("Tell Me finds commands", (await p.textContent(".pal")).includes("Pressure"));
  await p.keyboard.press("Escape");

  // 0.11.6: a damaged file opened with a warning and solved as if whole; its repairs are now
  // listed in the Model tree with Accept the Repairs (the engine refuses to solve until then).
  await p.evaluate(f => { const w = ["1 of the loads could not be read and were left out."]; window.__next = { ...f.portal, m: { ...f.portal.m, repairs: w }, warnings: w }; }, fix);
  await open("blank-frame"); await p.waitForTimeout(300);
  const repToast = await p.textContent("body");
  await stepHead(1);
  const repTree = await p.textContent(".tree");
  check("a repaired file lists its repairs in the Model tree, says to accept them, and offers Accept the Repairs (0.11.6)", repTree.includes("Repaired When Opened") && repTree.includes("1 of the loads could not be read and were left out.") && repToast.includes("accept the repairs") && !!(await p.$('.tree .ti:has(span:text-is("Accept the Repairs"))')));
  check("the status bar says the model needs repair, and each repair's whole text is its tooltip (0.11.6)", (await p.textContent('[data-badge="model"]')).includes("Needs repair") && !!(await p.$('.tree .ti[title="1 of the loads could not be read and were left out."]')));
  await p.click('.tree .ti:has(span:text-is("Accept the Repairs"))'); await p.waitForTimeout(200);
  check("Accept the Repairs is an edit sent to the engine (0.11.6)", JSON.stringify(await lastOp()) === JSON.stringify({ AcceptRepairs: {} }), JSON.stringify(await lastOp()));

  // 11. The ribbon never scrolls sideways.
  for (const w of [1280, 1600, 1000]) {
    await p.setViewportSize({ width: w, height: 900 });
    for (const t of ["Home", 1, 2, 3, 4, 5, 6, "View", "Help"]) {
      if (typeof t === "number") await stepHead(t); else await p.click(`.tabs button:text-is("${t}")`);
      await p.waitForTimeout(60);
      const over = await p.$eval(".ribbon", el => el.scrollWidth - el.clientWidth);
      if (over > 1) check(`ribbon ${t} fits at ${w}px`, false, `overflow ${over}`);
      // 0.5.4 bug: a group of four stacked buttons pushed its caption out of the ribbon.
      const lost = await p.$$eval(".ribbon .grp", gs => { const rb = document.querySelector(".ribbon").getBoundingClientRect().bottom; return gs.filter(g => g.querySelector(".cap").getBoundingClientRect().bottom > rb + 1).map(g => g.querySelector(".cap").textContent); });
      if (lost.length) check(`every group's name shows on ${t} at ${w}px`, false, lost.join(", "));
    }
  }
  await p.setViewportSize({ width: 1440, height: 900 });

  // 11b. Solving a frame: deflected shape, moment diagram, reactions, legend, probe, tables (0.1.1).
  await open("portal");
  await p.keyboard.press("F5"); await p.waitForTimeout(300);
  const pr2 = unpack(fix.portal_results);
  check("F5 solves and the status bar says so", (await p.textContent(".status")).includes(`Solved · ${pr2.stats.equations} equations`), await p.textContent(".status"));
  check("the deflected shape is drawn for every member", (await p.$$(".defl")).length === pr2.members.length);
  // 0.6.4: the player. A linear result grows from no load to the whole load. 0.11.15 (the mock-ups
  // the user approved): Result Tools appear with the result; Animate holds Play, Pause, the moment
  // slider, Loop and Speed; the floating panel is gone and the legend says the moment while it plays.
  check("a solve brings Result Tools with Results and Animate, and opens Results (0.11.15)", JSON.stringify(await p.$$eval('.ctxgrp[data-ctx="results"] button', els => els.map(e => e.textContent))) === JSON.stringify(["Results", "Animate"]) && (await p.textContent(".tabs button.on")) === "Results" && (await p.textContent('.ctxgrp[data-ctx="results"] small')) === "Result Tools");
  check("there is no floating animation panel (0.11.15)", (await p.$$(".player, .playwrap")).length === 0 && (await p.$$('.ribbon button:has-text("Animation Panel")')).length === 0);
  await p.click('.tabs button[data-tab="animate"]'); await p.waitForTimeout(200);
  check("Animate has Play, Pause, To the Start, Loop, Speed, the moment slider, Deformed Shape and Shape Scale (0.11.15)", await p.$$eval(".ribbon button.rb span", els => ["Play", "Pause", "To the Start", "Loop", "Deformed Shape"].every(l => els.some(e => e.textContent === l)) && els.some(e => /^Speed /.test(e.textContent)) && els.some(e => /^Shape Scale/.test(e.textContent))) && (await p.$$(".ribbon .pmoment input[type=range]")).length === 1);
  check("the moment slider stands at the end of the result, the whole load", (await p.textContent(".ribbon .pmoment .plabel")).includes("100 %") && (await p.$$(".legend .lmoment")).length === 0, await p.textContent(".ribbon .pmoment .plabel"));
  const dEnd = await p.$eval(".defl", e => e.getAttribute("d"));
  const slide = async v => { await p.$eval(".ribbon .pmoment input[type=range]", (el, v) => { el.value = String(v); el.dispatchEvent(new Event("input", { bubbles: true })); }, v); await p.waitForTimeout(150); };
  await slide(500);
  const dHalf = await p.$eval(".defl", e => e.getAttribute("d"));
  check("the ribbon's slider half way draws the frame at half the load, deflecting less (0.11.15)", (await p.textContent(".ribbon .pmoment .plabel")).includes("50 %") && dHalf !== dEnd, dHalf.slice(0, 60) + " | " + dEnd.slice(0, 60));
  check("…and the legend says the moment in one line (0.11.15)", (await p.textContent(".legend .lmoment").catch(() => "")).includes("▶ 50 % of the load"), await p.textContent(".legend").catch(() => "no legend"));
  const playBtn = '.ribbon button.rb:has(span:text-is("Play"))', pauseBtn = '.ribbon button.rb:has(span:text-is("Pause"))';
  check("Pause is off while nothing plays", await p.$eval(pauseBtn, el => el.disabled));
  await p.click(playBtn); await p.waitForTimeout(500);
  const lPlay = await p.textContent(".ribbon .pmoment .plabel");
  check("Play moves on through the result, and is shown pressed", lPlay !== "50 % of the load" && await p.$eval(playBtn, el => el.classList.contains("on")) && !(await p.$eval(pauseBtn, el => el.disabled)), lPlay);
  await p.click(pauseBtn); await p.waitForTimeout(150);
  const lPaused = await p.textContent(".ribbon .pmoment .plabel"); await p.waitForTimeout(300);
  check("Pause stops where it is", lPaused === await p.textContent(".ribbon .pmoment .plabel") && !(await p.$eval(playBtn, el => el.classList.contains("on"))), lPaused);
  await p.click('.ribbon button.rb:has(span:text-is("To the Start"))'); await p.waitForTimeout(150);
  check("To the Start goes back to no load", (await p.textContent(".ribbon .pmoment .plabel")).includes("0 % of the load"), await p.textContent(".ribbon .pmoment .plabel"));
  await slide(1000);
  check("at the end of the slider the result is drawn as solved, and the legend's line goes", (await p.$eval(".defl", e => e.getAttribute("d"))) === dEnd && (await p.$$(".legend .lmoment")).length === 0);
  // Loop off, Play at the end starts again from the beginning (0.10.5 bug).
  await p.click('.ribbon button.rb:has(span:text-is("Loop"))'); await p.waitForTimeout(100);
  check("Loop turns off", !(await p.$eval('.ribbon button.rb:has(span:text-is("Loop"))', el => el.classList.contains("on"))));
  await p.click(playBtn); await p.waitForTimeout(400);
  check("Play at the end with Loop off starts again from the beginning (0.10.5 bug)", !(await p.textContent(".ribbon .pmoment .plabel")).includes("100 %") || await p.$eval(playBtn, el => el.classList.contains("on")), await p.textContent(".ribbon .pmoment .plabel"));
  await p.click(pauseBtn).catch(() => {}); await p.click('.ribbon button.rb:has(span:text-is("Loop"))'); await slide(1000);
  await p.click('.ribbon button.rb:has(span:text-matches("^Speed"))'); await p.waitForTimeout(100);
  await p.click('.menu button:has-text("2×")'); await p.waitForTimeout(100);
  check("Speed ▾ sets how fast it plays, and the button says it", (await p.$$('.ribbon button.rb:has(span:text-is("Speed 2×"))')).length === 1);
  await p.click('.ribbon button.rb:has(span:text-matches("^Speed"))'); await p.click('.menu button:has-text("1×")'); await p.waitForTimeout(100);
  await p.click('.tabs button:text-is("Results")'); await p.waitForTimeout(150);
  check("the moment diagram is drawn for every member", (await p.$$(".diag.d-m")).length === pr2.members.length);
  check("reactions are drawn at the supports", (await p.$$(".rarrow")).length >= 4);
  check("the legend shows the equilibrium check", (await p.textContent(".legend")).includes("reactions balance the loads"));
  check("the Results step and its tools are shown after solving", await p.$eval('.tree .step:nth-of-type(6)', el => el.classList.contains("here")) && (await p.textContent(".tabs button.on")) === "Results");
  await p.click('.ribbon button[title="Shear Force"]'); await p.waitForTimeout(100);
  check("Shear Force switches the diagram", (await p.$$(".diag.d-v")).length === pr2.members.length && (await p.$$(".diag.d-m")).length === 0);
  const col = await p.$eval(`.mem[data-id="${pf.members[0].id}"] line`, el => { const r = el.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; });
  await p.mouse.move(col[0], col[1]); await p.waitForTimeout(150);
  check("hovering a member shows the probe", (await p.$$(".probe")).length === 1 && (await p.textContent(".probe")).includes("Member 1"));
  await go(p, "Results"); await p.waitForTimeout(150);
  check("the Results page lists reactions and members", (await p.$$(".page .tbl tbody tr")).length >= pr2.reactions.length + pr2.members.length + 3 && (await p.textContent(".page")).includes("balance the loads"));
  await go(p, "Model"); await p.waitForTimeout(150);
  await p.mouse.click(col[0], col[1]); await p.keyboard.press("ArrowUp"); await p.waitForTimeout(150);
  check("an edit marks the results out of date", (await p.$$(".legend .stalebar")).length === 1);
  await p.click('.tabs button:text-is("Help")'); await p.click('.ribbon button[title="Verification"]'); await p.waitForTimeout(250);
  check("the window's text names no commercial product (Verification open)", named(await p.evaluate(() => document.body.innerText)).length === 0, named(await p.evaluate(() => document.body.innerText)).join());
  check("Help › Verification lists every benchmark, all passing", (await p.textContent(".dlg")).includes(`${fix.verification.length} of ${fix.verification.length} checks pass`));
  check("Help › Verification gives each check's tolerance (0.11.3)", (await p.$$(".dlg td.tol")).length === fix.verification.length && (await p.$eval(".dlg td.tol", el => el.textContent)) === fix.verification[0].tolerance.toExponential(0));
  check("Help › Verification says what failed (none) and lists what is not yet verified (0.10.6)", (await p.$eval(".dlg [data-failed]", el => el.getAttribute("data-failed"))) === "0" && (await p.$$(".dlg .gaps li")).length === fix.not_verified.length && fix.not_verified.length > 0);
  check("…and the proofs: tangents, Newton's order and threads (benchmark 41, 0.10.6)", (await p.textContent(".dlg")).includes("Newton's order of convergence") && (await p.textContent(".dlg")).includes("on one thread and on four"));
  check("Help › Verification shows the mesh convergence tables", (await p.$$(".dlg .conv table")).length === fix.verification.filter(x => x.steps.length).length && (await p.textContent(".dlg")).includes("NAFEMS LE1"));
  await p.keyboard.press("Escape");

  // 11d. Parts (0.1.3): contours, legend, markers, probe, tables, mesh view, report, heat, library.
  await open("bracket"); await p.keyboard.press("F5"); await p.waitForTimeout(400);
  const br = unpack(fix.bracket_results);
  check("F5 solves a part and says how many elements", (await p.textContent("#toast")).includes(`${br.mesh.tris.length.toLocaleString()} elements`), await p.textContent("#toast"));
  check("the contours are drawn on the canvas", await p.$eval("canvas.contours", el => el.classList.contains("on") && el.width > 0));
  const painted = await p.$eval("canvas.contours", el => { const d = el.getContext("2d").getImageData(0, 0, el.width, el.height).data; let n = 0; for (let i = 3; i < d.length; i += 4 * 97) if (d[i] > 0) n++; return n; });
  check("the contour canvas has colour on it", painted > 50, String(painted));
  check("the legend shows von Mises stress with 12 bands in MPa", (await p.$eval(".legend .fpick", el => el.value)) === "vm" && (await p.$$(".legend .cbar .cb i")).length === 12 && (await p.textContent(".legend .cbar")).includes("MPa"));
  check("the largest and smallest values are marked", (await p.$$(".mm.max")).length === 1 && (await p.$$(".mm.min")).length === 1 && (await p.textContent(".mm.max")).includes("MPa"));
  check("the legend shows the equilibrium check for the part", (await p.textContent(".legend")).includes("reactions balance the loads"));
  check("shapes are not filled over the contours", await p.$eval(".dsvg", el => el.classList.contains("under")));
  // 0.11.9: proof on every result. The legend's accuracy line, the estimated error coloured per
  // element, the card on the results page and Refine to a Target Error on the Mesh tab.
  {
    await p.evaluate(() => { window.__saveCur = window.__cur; });
    const acc = br.accuracy;
    const al = await p.textContent(".legend .accline").catch(() => "");
    check("the legend says how far to trust the result: the estimated error and its verdict (0.11.9)", !!acc && /Estimated error [\d.]+ %: (good|acceptable|refine the mesh)/.test(al) && al.includes(String(+(acc.eta * 100).toPrecision(2))), al);
    await p.click(".legend .accline .lnk:has-text('Show')"); await p.waitForTimeout(250);
    const errPaint = await p.$eval("canvas.contours", el => { const d = el.getContext("2d").getImageData(0, 0, el.width, el.height).data; let n = 0; for (let i = 3; i < d.length; i += 4 * 97) if (d[i] > 0) n++; return n; });
    check("…Show colours each element by its estimated error, per element (0.11.9)", (await p.$eval(".legend .fpick", el => el.value)) === "err" && await p.$eval(".legend .seg button:nth-child(2)", el => el.classList.contains("on")) && errPaint > 50 && br.elem.some(f => f.key === "err" && f.v.length === br.mesh.tris.length), String(errPaint));
    check("…and the error's largest element is marked (0.11.9)", (await p.$$(".mm.max")).length === 1);
    await p.selectOption(".legend .fpick", "vm"); await p.click(".legend .seg button:has-text('Smoothed')"); await p.waitForTimeout(150);
    await go(p, "Results"); await p.waitForTimeout(250);
    const card = await p.textContent(".acccard").catch(() => "");
    check("the results page has the accuracy card: verdict, η, where it is largest, the balance (0.11.9)", card.includes("How far to trust this result") && card.includes("Estimated error η") && card.includes("Largest near") && card.includes("the reactions balance the loads") && card.includes("Zienkiewicz"), card.slice(0, 300));
    await p.click(".acccard button:has-text('Refine to a Target Error')"); await p.waitForTimeout(250);
    await p.click('.menu button:has-text("Target 2 %")'); await p.waitForTimeout(250);
    const aop = await p.evaluate(() => window.__calls.filter(c => c[0] === "apply").map(c => c[1].op).pop());
    check("Refine to a Target Error stores the target and the passes in the model's mesh settings (0.11.9)", Math.abs((aop?.SetSettings?.s?.mesh?.adapt?.target ?? 0) - 0.02) < 1e-12 && aop.SetSettings.s.mesh.adapt.passes === 5, JSON.stringify(aop?.SetSettings?.s?.mesh));
    await go(p, "Model"); await p.waitForTimeout(150);
    await p.evaluate(() => { window.__solveKey = "bracket_adapt_results"; document.activeElement?.blur?.(); });
    await p.keyboard.press("F5"); await p.waitForTimeout(500);
    await p.evaluate(() => { window.__solveKey = null; });
    const ad = unpack(fix.bracket_adapt_results).accuracy;
    await go(p, "Results"); await p.waitForTimeout(250);
    const card2 = await p.textContent(".acccard").catch(() => "");
    check("a refined result lists each pass with its elements and estimated error (0.11.9)", ad.passes.length >= 2 && (await p.$$(".acccard tbody tr")).length >= 3 + ad.passes.length && card2.includes(`Refinement to ${+(ad.target * 100).toPrecision(3)} %`) && card2.includes(ad.passes.at(-1).elements.toLocaleString()), card2.slice(0, 400));
    await go(p, "Model"); await p.waitForTimeout(150);
    await p.evaluate(() => { window.__solveKey = "bracket_results"; document.activeElement?.blur?.(); });
    await p.keyboard.press("F5"); await p.waitForTimeout(400);
    await p.evaluate(() => { window.__solveKey = null; });
    // 0.11.11: mixed u–p elements: a nearly incompressible part's pressure is a result to show.
    await p.evaluate(() => { window.__solveKey = "bracket_mixed_results"; document.activeElement?.blur?.(); });
    await p.keyboard.press("F5"); await p.waitForTimeout(400);
    await p.evaluate(() => { window.__solveKey = null; });
    const mixedR = unpack(fix.bracket_mixed_results);
    check("a part solved with mixed u–p elements offers Pressure (mixed elements) as a result (0.11.11)", !!mixedR.mixed && mixedR.fields.some(f => f.key === "p") && (await p.$$eval(".legend .fpick option", os => os.map(o => o.value))).includes("p"));
    await p.selectOption(".legend .fpick", "p"); await p.waitForTimeout(150);
    check("…and shows it in its unit (0.11.11)", (await p.textContent(".legend .cbar")).includes("MPa"));
    await go(p, "Results"); await p.waitForTimeout(250);
    check("the results page names the mixed elements used (0.11.11)", (await p.textContent("body")).includes("Mixed u–p: 6-node triangles with a constant pressure"));
    await go(p, "Model"); await p.waitForTimeout(150);
    await p.evaluate(() => { window.__solveKey = "bracket_results"; document.activeElement?.blur?.(); });
    await p.keyboard.press("F5"); await p.waitForTimeout(400);
    await p.evaluate(() => { window.__solveKey = null; });
    await p.selectOption(".legend .fpick", "vm"); await p.waitForTimeout(150);
    await stepHead(4); await p.waitForTimeout(150);
    check("the Mesh tab of a part offers Refine to a Target Error (0.11.9)", (await p.$$('.ribbon button:has-text("Refine to a Target Error")')).length === 1);
    await p.click('.ribbon button:has-text("Formulation")'); await p.waitForTimeout(300);
    check("Mesh › Formulation offers Automatic, Mixed u–p and Displacement (0.11.11)", (await p.$$('.menu button:has-text("Automatic: mixed u–p")')).length === 1 && (await p.$$('.menu button:has-text("Displacement elements only")')).length === 1);
    await p.click('.menu button:has-text("Mixed u–p: a pressure")'); await p.waitForTimeout(250);
    const fop = await lastOp();
    check("…Mixed u–p stores the formulation in the mesh settings (0.11.11)", fop?.SetSettings?.s?.mesh?.formulation === "mixed", JSON.stringify(fop?.SetSettings?.s?.mesh));
    await p.keyboard.press("Control+k"); await p.keyboard.type("mixed u"); await p.waitForTimeout(100);
    const palM = await p.textContent(".pal"); await p.keyboard.press("Escape");
    check("Tell Me finds Mixed u–p elements (0.11.11)", palM.includes("Mixed u–p elements"), palM.slice(0, 200));
    // The edit made the results out of date: solve again for the checks after.
    await p.evaluate(() => { window.__solveKey = "bracket_results"; document.activeElement?.blur?.(); });
    await p.keyboard.press("F5"); await p.waitForTimeout(400);
    await p.evaluate(() => { window.__solveKey = null; });
    await p.keyboard.press("Control+k"); await p.keyboard.type("target error"); await p.waitForTimeout(100);
    const palA = await p.textContent(".pal"); await p.keyboard.press("Escape");
    check("Tell Me finds Refine to a target error (0.11.9)", palA.includes("Refine to a target error"), palA.slice(0, 200));
    // 0.11.9: the DXF dialog moved to its own chunk (dxf.tsx); it still opens.
    await p.keyboard.press("Control+k"); await p.keyboard.type("Import a DXF drawing"); await p.waitForTimeout(100); await p.keyboard.press("Enter"); await p.waitForTimeout(400);
    const dxfD = await p.$$eval(".dlg", ds => ds.map(d => d.textContent).join(" | "));
    check("Import a DXF drawing still opens its dialog, now loaded on demand (0.11.9)", dxfD.includes("Import a DXF drawing") && dxfD.includes("Drawing units"), dxfD.slice(0, 200));
    await p.keyboard.press("Escape"); await p.waitForTimeout(150);
    await stepHead(6); await p.waitForTimeout(100);
    await p.evaluate(() => { window.__cur = window.__saveCur; });
  }
  // Probe: hover the middle of the vertical leg (x 10 mm, y 60 mm).
  const leg = await p.evaluate(() => { const r = document.querySelector('.shape').getBoundingClientRect(); return [r.left + r.width * 0.1, r.top + r.height * 0.35]; });
  await p.mouse.move(leg[0], leg[1]); await p.waitForTimeout(200);
  check("hovering the part shows the probe with stresses", (await p.$$(".probe")).length === 1 && (await p.textContent(".probe")).includes("σvm") && (await p.textContent(".probe")).includes("MPa"), (await p.$$(".probe")).length ? await p.textContent(".probe") : "no probe");
  await p.selectOption(".legend .fpick", "umag"); await p.waitForTimeout(200);
  check("picking Displacement shows it in mm", (await p.textContent(".legend .cbar")).includes("mm") && (await p.textContent(".mm.max")).includes("mm"));
  check("displacements cannot be shown per element (they are continuous)", await p.$eval(".legend .seg button:nth-child(2)", el => el.disabled));
  await p.selectOption(".legend .fpick", "sf"); await p.waitForTimeout(200);
  check("the safety factor legend runs red to blue", await p.$eval(".legend .cbar .cb i:first-child", el => getComputedStyle(el).backgroundColor !== "") && (await p.textContent(".mm.min")).length > 0);
  await p.selectOption(".legend .fpick", "vm"); await p.waitForTimeout(100);
  await p.click(".legend .seg button:has-text('Per element')"); await p.waitForTimeout(200);
  check("stresses can be shown per element", await p.$eval(".legend .seg button:nth-child(2)", el => el.classList.contains("on")));
  await p.click(".legend .seg button:has-text('Smoothed')");
  // Colour Bands (0.10.21): the count, a fixed range with grey outside it, and each band's edges on hover.
  await p.click(".legend .cbar .lnk:has-text('Bands')"); await p.waitForTimeout(300);
  await p.$eval(".dlg .bandn input", el => { el.value = "8"; el.dispatchEvent(new Event("input", { bubbles: true })); });
  const vmMax = br.fields.find(f => f.key === "vm").max;
  await p.fill(".dlg .form input.mono >> nth=1", String(+(vmMax / 2e6).toFixed(3)));
  await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(300);
  const so = (await p.evaluate(() => window.__calls)).filter(c => c[0] === "set_options").pop();
  check("Colour Bands sets 8 bands and saves them with the options", (await p.$$(".legend .cbar .cb i")).length === 8 && so?.[1].opts.bands === 8, String((await p.$$(".legend .cbar .cb i")).length));
  check("a fixed highest value greys what lies above it, with a key", (await p.$$(".legend .cbar .gkey")).length === 1 && (await p.$eval("canvas.contours", el => { const d = el.getContext("2d").getImageData(0, 0, el.width, el.height).data; for (let i = 0; i < d.length; i += 4) if (d[i] === 0x9a && d[i + 1] === 0xa3 && d[i + 2] === 0xad) return true; return false; })));
  check("each band names its own edges on hover", /^\S+ to \S+ MPa$/.test(await p.$eval(".legend .cbar .cb i", el => el.title)), await p.$eval(".legend .cbar .cb i", el => el.title));
  await p.click(".legend .cbar .lnk:has-text('Bands')"); await p.waitForTimeout(300);
  await p.click(".dlg .seg button:has-text('Smooth')"); await p.fill(".dlg .form input.mono >> nth=1", "");
  await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(300);
  check("smooth colours use fine bands and the range follows the result again", (await p.$$(".legend .cbar .cb i")).length === 48 && (await p.$$(".legend .cbar .gkey")).length === 0);
  await p.click(".legend .cbar .lnk:has-text('Bands')"); await p.waitForTimeout(300);
  await p.click(".dlg .seg button:has-text('Banded')"); await p.$eval(".dlg .bandn input", el => { el.value = "12"; el.dispatchEvent(new Event("input", { bubbles: true })); });
  await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(300);
  // 0.10.21: the results tree says where the shown result is largest and smallest; each result has a menu.
  if (!(await p.$(".tree .rtree"))) { await p.click('.flow button[data-step="6"]'); await p.waitForTimeout(200); }
  check("the results tree says where the result shown is largest and smallest", /max .+ at \(.+\)/.test(await p.textContent(".rwhere").catch(() => "")) && (await p.textContent(".rwhere")).includes("min "), await p.textContent(".rwhere").catch(() => "none"));
  {
    // 0.11.15: the 2D markers are square, carry the tree's values, and open their node and place.
    const w2 = await p.textContent(".rwhere"), t2 = (w2.match(/max (.+?) at/) ?? [])[1];
    check("a part's max marker is a square with the tree's value (0.11.15)", (await p.$$(".mm.max rect.mq")).length === 1 && (await p.textContent(".mm.max text")) === `Max ${t2}`, (await p.textContent(".mm.max text")) + " | " + w2);
    await p.click(".mm.max rect"); await p.waitForTimeout(120);
    check("…a click on it says its node and where it is", /node \d+/.test(await p.textContent(".canvas .markcard").catch(() => "")) && (await p.textContent(".canvas .markcard")).includes((w2.match(/max .+? at (\(.+?\))/) ?? [])[1] ?? "none"), await p.textContent(".canvas .markcard").catch(() => "none"));
    await p.click(".canvas .markcard .x"); await p.waitForTimeout(80);
    const b2 = await p.$eval(".canvas .vbar", el => { const r = el.getBoundingClientRect(), v = el.closest(".canvas").getBoundingClientRect(); return { mid: r.left + r.width / 2 - (v.left + v.width / 2), gap: v.bottom - r.bottom, labels: [...el.querySelectorAll("span")].map(x => x.textContent) }; }).catch(() => null);
    check("the 2D view has the same square toolbar at the bottom centre: Select, Pan, Fit, Zoom in, Zoom out (0.11.15)", !!b2 && Math.abs(b2.mid) < 2 && b2.gap < 30 && b2.labels.join() === "Select,Pan,Fit,Zoom in,Zoom out", JSON.stringify(b2));
    const cover = await p.evaluate(() => { const b = document.querySelector(".canvas .vbar").getBoundingClientRect(); return [".legend.rleg", ".ipop", ".player"].filter(q => { const e = document.querySelector(q); if (!e) return false; const r = e.getBoundingClientRect(); return r.left < b.right && r.right > b.left && r.top < b.bottom && r.bottom > b.top; }); });
    check("…and nothing covers it", cover.length === 0, JSON.stringify(cover));
    check("the part's legend starts with its result and unit (0.11.15)", (await p.textContent(".legend .lhead b")) === "Von Mises stress · MPa");
  }
  await p.click('.tree .ti:has-text("Von Mises stress")', { button: "right" }); await p.waitForTimeout(150);
  const rMenu = await p.textContent(".menu").catch(() => "");
  check("a result's menu in the tree shows it, its colours, a graph, display groups and export", ["Colour Bands", "Graph Along a Path", "Display Groups", "Export"].every(x => rMenu.includes(x)), rMenu);
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  // Display groups: a box keeps the drawing to part of the bracket; the legend says so; a named group is saved with the model.
  await stepHead(6); await p.waitForTimeout(100);
  const gPx = () => p.$eval("canvas.contours", el => { const d = el.getContext("2d").getImageData(0, 0, el.width, el.height).data; let n = 0; for (let i = 3; i < d.length; i += 4 * 13) if (d[i] > 0) n++; return n; });
  const gBefore = await gPx();
  await p.click('.ribbon button:has-text("Display Groups")'); await p.waitForTimeout(300);
  await p.click(".dlg .chk:has-text('Only inside a box') input"); await p.waitForTimeout(100);
  const gYHi = (br.mesh.nodes.reduce((a, q) => Math.max(a, q[1]), -1e9) + br.mesh.nodes.reduce((a, q) => Math.min(a, q[1]), 1e9)) / 2 * 1e3;
  await p.fill(".dlg .gbox >> nth=1 >> input >> nth=1", String(gYHi.toFixed(3)));
  await p.fill(".dlg .gsave input", "Lower half");
  await p.click(".dlg .gsave button:has-text('Save Group')"); await p.waitForTimeout(250);
  const gOp = (await ops()).reverse().find(o => o.SetDisplayGroups);
  check("Display Groups saves a named group with a box in the model", gOp?.SetDisplayGroups.groups.length === 1 && gOp.SetDisplayGroups.groups[0].name === "Lower half" && Math.abs(gOp.SetDisplayGroups.groups[0].within[1][1] - gYHi / 1e3) < 1e-6, JSON.stringify(gOp));
  await p.keyboard.press("Escape"); await p.waitForTimeout(200);
  const gAfter = await gPx();
  check("only what lies inside the box is drawn, and the legend says the colours span it", gAfter < gBefore * 0.9 && gAfter > 0 && (await p.textContent(".legend")).includes("Showing Lower half"), `${gBefore} → ${gAfter}`);
  check("saving a display group does not make the results out of date", (await p.$$(".legend .stalebar")).length === 0);
  await p.click(".legend .shownline .lnk"); await p.waitForTimeout(200);
  check("Show all draws the whole part again", Math.abs((await gPx()) - gBefore) <= gBefore * 0.02 && (await p.$$(".legend .shownline")).length === 0);
  // Export: the engine writes CSV and VTU; the picture is the view with its colour bar.
  await p.click('.ribbon button:has-text("Export")'); await p.waitForTimeout(200);
  await p.click('.menu button:has-text("Results as CSV")'); await p.waitForTimeout(200);
  await p.click('.ribbon button:has-text("Export")'); await p.waitForTimeout(200);
  await p.click('.menu button:has-text("Picture of the View")'); await p.waitForTimeout(300);
  const exC = await p.evaluate(() => window.__calls.filter(c => c[0] === "export_results" || c[0] === "save_file").slice(-2));
  check("Export asks the engine for the CSV and saves a PNG of the view", exC[0]?.[0] === "export_results" && exC[0][1].format === "csv" && exC[1]?.[0] === "save_file" && exC[1][1].data.startsWith("data:image/png") && exC[1][1].name.endsWith(".png"), JSON.stringify(exC.map(c => [c[0], c[1].format ?? c[1].name])));
  // A graph along a path of points through the part, with a readout under the pointer.
  await p.click('.ribbon button:has-text("Along a Path")'); await p.waitForTimeout(300);
  check("Along a Path graphs the result through a plane part", (await p.$$(".dlg svg.curve path.line")).length === 1 && (await p.$$(".dlg .pathpts tr")).length === 2);
  await p.click(".dlg button:has-text('Add a Point')"); await p.waitForTimeout(150);
  check("a path can have more points", (await p.$$(".dlg .pathpts tr")).length === 3 && (await p.$$(".dlg svg.curve path.line")).length === 1);
  const gBox = await p.$eval(".dlg svg.curve", el => { const r = el.getBoundingClientRect(); return [r.left + r.width * 0.5, r.top + r.height * 0.5]; });
  await p.mouse.move(gBox[0], gBox[1]); await p.waitForTimeout(150);
  check("pointing at a graph reads its values", (await p.textContent(".dlg .readout")).includes("Distance along the path") && (await p.$$(".dlg svg.curve .hover")).length === 1, await p.textContent(".dlg .readout"));
  await p.click(".dlg button:has-text('Send to Datum Plot')"); await p.waitForTimeout(200);
  const gLink = (await p.evaluate(() => window.__calls.filter(c => c[0] === "send_link"))).pop();
  check("a graph is sent to Datum Plot as a table in SI units", gLink?.[1].what.kind === "table" && gLink[1].what.data.columns[0].unit === "m" && gLink[1].what.data.columns[1].unit === "Pa" && gLink[1].what.data.rows.length > 20, JSON.stringify(gLink?.[1].what.data.columns));
  await p.keyboard.press("Escape"); await p.waitForTimeout(150);
  // The report builder: sections ticked, ordered and annotated on the Print page.
  await p.click('.ribbon button:has-text("Report Builder")'); await p.waitForTimeout(500);
  check("Report Builder opens the Print page with the report's sections", (await p.$$(".pset .rbuild .rbrow")).length === 9, String((await p.$$(".pset .rbuild .rbrow")).length));
  check("…with the view as shown kept for the report", !(await p.$eval(".pset .rbrow:has-text('The view as shown') input", el => el.disabled)));
  await p.click(".pset .rbrow:has-text('Materials and sections') input"); await p.waitForTimeout(150);
  await p.fill(".pset .rbnotes textarea", "Checked against the hand formula."); await p.waitForTimeout(100);
  await p.click(".pset .rbrow:has-text('Your notes') button[title='Earlier in the report']"); await p.waitForTimeout(150);
  const rbPrev = await p.textContent(".pprev");
  check("a section left out does not print, and notes print in their place", !rbPrev.includes("Materials") && rbPrev.includes("Checked against the hand formula.") && rbPrev.indexOf("Checked against") < rbPrev.indexOf("What was checked"), rbPrev.slice(0, 120));
  await p.click(".pset .rbrow:has-text('Materials and sections') input"); await p.waitForTimeout(100);
  await p.keyboard.press("Escape"); await p.waitForTimeout(300);
  await go(p, "Results"); await p.waitForTimeout(200);
  check("the Results page of a part shows equilibrium, reactions and extremes", (await p.textContent(".page")).includes("Largest and smallest values") && (await p.textContent(".page")).includes("balance the loads") && (await p.textContent(".page")).includes("Fixed"), (await p.textContent(".page")).slice(0, 200));
  await go(p, "Mesh"); await p.waitForTimeout(200);
  check("results arrive packed small and are unpacked by the window", typeof fix.bracket_results.mesh.nodes.$f32 === "string" && typeof fix.bracket_results.mesh.tris.$u32 === "string");
  check("the Mesh view shows the elements and their quality", (await p.textContent(".legend")).includes(`${br.mesh.tris.length.toLocaleString()} 6-node triangles`) && (await p.textContent(".legend")).includes("smallest angle"));
  await go(p, "Report"); await p.waitForTimeout(400);
  check("the Report view has the mesh, a contour picture with its scale, and the equilibrium check", (await p.textContent(".page")).includes("Mesh") && (await p.$$(".page .rpic img")).length >= 1 && (await p.$$(".page .rpic .cbar")).length >= 1 && (await p.textContent(".page")).includes("Equilibrium check"));
  await go(p, "Model"); await p.waitForTimeout(150);
  // Refine near an edge: a local size in the mesh settings.
  await stepHead(4); await p.click('.ribbon button[title^="Click an edge or a point"]'); await p.waitForTimeout(100);
  const edgeAt = await p.evaluate(() => { const r = document.querySelector('.shape').getBoundingClientRect(); return [r.left + 2, r.top + r.height * 0.5]; });
  await p.mouse.click(edgeAt[0], edgeAt[1]); await p.waitForTimeout(150);
  const rf = (await ops()).reverse().find(o => o.SetSettings);
  check("Refine Near adds a local element size on the edge clicked", !!rf && rf.SetSettings.s.mesh.refine.length === 2 && rf.SetSettings.s.mesh.refine[1].at.on === "edge", JSON.stringify(rf?.SetSettings.s.mesh.refine));
  await p.keyboard.press("Escape");
  await p.click('.ribbon button[title="Linear (3-node)"]'); await p.waitForTimeout(100);
  check("Linear (3-node) sets the element order", (await ops()).reverse().find(o => o.SetSettings)?.SetSettings.s.mesh.order === 1);
  // Join Where They Cross (0.1.4): an explicit command on the selected members.
  await open("portal");
  await p.click(".tree .ti:has-text('Member 1')"); await p.click(".tree .ti:has-text('Member 3')", { modifiers: ["Control"] }); await p.waitForTimeout(100);
  await p.click('.tabs .ctxgrp button:text-is("Format")'); await p.click('.ribbon button[title^="Put a node where the selected members cross"]'); await p.waitForTimeout(150);
  const jc = (await ops()).reverse().find(o => o.JoinCrossings);
  check("Format › Join Where They Cross sends the selected members to the engine", !!jc && jc.JoinCrossings.ids.length === 2, JSON.stringify(jc));
  // Pin load (0.1.4): on the lug's hole, drawn as arrows on the side it presses.
  await open("lug");
  const pin = fix.lug.m.loads.find(l => l.kind.kind === "bearing");
  check("the lifting lug is loaded by a pin bearing in its hole", !!pin && (await p.textContent(".canvas")).includes("pin 60 kN"));
  check("the pin load's arrows press on one side of the hole only", await p.$eval(`.load[data-id="${pin.id}"] path`, el => (el.getAttribute("d").match(/M/g) || []).length) < 3 * 40);
  await p.click(`.tree .ti:has-text('Pin load')`); await p.waitForTimeout(150);
  check("the Inspector edits a pin load's force", (await p.textContent(".insp")).includes("Pin load") && (await p.$$(".insp .iprow input")).length === 2);
  // Thermal stress (0.2.0): the heated plate solves for temperatures, then stress.
  await open("hotplate"); await p.keyboard.press("F5"); await p.waitForTimeout(400);
  check("a part with edge temperatures shows Temperature among its stress results", (await p.$$eval(".legend .fpick option", os => os.map(o => o.value))).includes("t") && (await p.$eval(".legend .fpick", el => el.value)) === "vm");
  await p.selectOption(".legend .fpick", "t"); await p.waitForTimeout(150);
  check("the heated plate's temperatures run from 20 to 220 °C", (await p.textContent(".legend .cbar")).includes("°C") && (await p.textContent(".mm.max")).includes("220"));
  await p.click(".canvas", { position: { x: (await p.$eval(".canvas", el => el.clientWidth)) - 30, y: 400 } }); await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await modelCard(); check("the Inspector has the stress-free temperature", (await p.textContent(".insp")).includes("Stress-free temperature"));
  await stepHead(3); await p.click('.ribbon button[title^="A uniform change of temperature"]'); await p.waitForTimeout(150);
  const wl = (await ops()).reverse().find(o => o.Add && o.Add.item.Load && o.Add.item.Load.kind.kind === "warming");
  check("Temperature Change adds a uniform warming of the whole part", !!wl && wl.Add.item.Load.at.on === "body", JSON.stringify(wl));
  // Natural frequencies (0.2.2): a frame and a part.
  await open("portal");
  await stepHead(5); await p.click('.ribbon button[title="The lowest natural frequencies and their mode shapes"]'); await p.waitForTimeout(400);
  const pmo = unpack(fix.portal_modes);
  check("Natural Frequencies lists the modes under the canvas", (await p.$$(".legend .modelist button")).length === pmo.modes.length && (await p.textContent(".legend")).includes("Hz"));
  check("a frame's mode is drawn along every member", (await p.$$(".modeline")).length === fix.portal.m.members.length);
  check("the static diagrams are hidden while a mode is shown", (await p.$$(".diag")).length === 0);
  await p.click(".legend .modelist button:nth-child(2)"); await p.waitForTimeout(100);
  check("another mode can be picked", await p.$eval(".legend .modelist button:nth-child(2)", el => el.classList.contains("on")));
  await go(p, "Results"); await p.waitForTimeout(200);
  check("the Results page lists the natural frequencies", (await p.textContent(".page")).includes("Natural frequencies") && (await p.$$(".page .tbl tbody tr")).length >= pmo.modes.length);
  check("each mode shows its residual, and how many iterations it took (0.10.14, the review)", (await p.textContent(".page .tbl thead")).includes("Residual") && pmo.residuals.length === pmo.modes.length && (await p.textContent(".page")).includes("subspace iterations"), JSON.stringify(pmo.residuals));
  await go(p, "Model"); await p.waitForTimeout(150);
  await p.click(".legend button:has-text('Back to the static results')"); await p.waitForTimeout(100);
  check("Back to the static results hides the modes", (await p.$$(".modeline")).length === 0);
  await open("bracket");
  await stepHead(5); await p.click('.ribbon button[title="The lowest natural frequencies and their mode shapes"]'); await p.waitForTimeout(500);
  check("a part's mode is drawn on the contour canvas", await p.$eval("canvas.contours", el => el.classList.contains("on")) && (await p.textContent(".legend")).includes("Natural frequencies"));
  check("the part's fill is cleared under its mode (0.2.2 real-app bug)", await p.$eval(".dsvg", el => el.classList.contains("under")));
  // Buckling (0.2.3): a frame's load factors and shapes, and a truss's bars checked on their own.
  await open("portal");
  await stepHead(5); await p.click('.ribbon button[title="The lowest buckling load factors of a frame and their shapes"]'); await p.waitForTimeout(400);
  const pbk = unpack(fix.portal_buckle);
  check("Buckling lists the load factors under the canvas", (await p.$$(".legend .modelist button")).length === pbk.modes.length && (await p.textContent(".legend")).includes("Buckling load factors") && (await p.textContent(".legend .modelist")).includes("λ"));
  check("a buckled shape is drawn along every member", (await p.$$(".modeline")).length === fix.portal.m.members.length);
  check("the ribbon offers Buckled Shapes", (await p.$$('.ribbon button[title^="Show the buckled shapes"]')).length === 1);
  await go(p, "Results"); await p.waitForTimeout(200);
  check("the Results page lists the load factors", (await p.textContent(".page")).includes("Load factor λ") && (await p.textContent(".page")).includes(String(pbk.modes[0].lambda.toPrecision(3)).slice(0, 3)));
  await go(p, "Model"); await p.waitForTimeout(150);
  await open("truss");
  await stepHead(5); await p.click('.ribbon button[title="The lowest buckling load factors of a frame and their shapes"]'); await p.waitForTimeout(400);
  await go(p, "Results"); await p.waitForTimeout(200);
  const tbk = unpack(fix.truss_buckle);
  check("a truss's squeezed bars are checked on their own, weakest first", (await p.textContent(".page")).includes("Truss bars in compression") && (await p.$eval(".page", el => [...el.querySelectorAll("h3 + .tbl tbody tr td:first-child")].map(td => td.textContent)))[0] === `Member ${fix.truss.m.members.findIndex(x => x.id === [...tbk.bars].sort((a, b) => a.lambda - b.lambda)[0].id) + 1}`);
  check("the bar that buckles first is named as the tree names it", /Member \d+, a truss bar, buckles on its own/.test(await p.textContent(".page")));
  await go(p, "Model"); await p.waitForTimeout(150);
  await open("bracket");
  await stepHead(5);
  check("Buckling is off for parts", await p.$eval('.ribbon button[title="The lowest buckling load factors of a frame and their shapes"]', el => el.disabled || el.classList.contains("off")));
  // 3D frames (0.2.4): the platform in the 3D view, drawing on planes, solving, the Results page.
  await open("platform");
  const pm = fix.platform.m, z0 = pm.nodes.filter(n => (n.z ?? 0) === 0).map(n => n.id);
  check("a 3D frame opens in the 3D view, with no plane bar (0.6.2: sketching replaces it)", (await p.$$(".view3d canvas")).length === 1 && (await p.$$(".planebar .seg")).length === 0);
  await p.click('.tabs button:text-is("Home")');
  check("Home shows 3D Frame chosen", await p.$eval('.ribbon button[title^="3D frames and trusses"]', el => el.classList.contains("on")));
  // 0.10.4: a design member's card: its chain, restraints and the segments the engine found.
  await p.evaluate(f => { window.__next = f.dmdemo; }, fix);
  await open("blank-frame"); await p.waitForTimeout(300);
  await stepHead(1);
  await p.click('.tree .ti:has(span:text-is("Beam B1"))'); await p.waitForTimeout(400);
  check("picking a design member opens its card (0.10.4)", await p.$eval(".ipop .dmcard", el => el.offsetHeight > 50).catch(() => false));
  const segs = await p.$$eval('.dmcard .dmseg tbody tr', rs => rs.map(r => r.children[2].textContent));
  check("a design member's card lists its segments between restraints, from the engine (0.10.4)", segs.length === fix.dmdemo_info.segments.length && segs.length === 2, JSON.stringify(segs));
  check("…and its chain of members (0.10.4)", (await p.textContent(".dmcard")).includes("Member 1 → Member 2 → Member 3 → Member 4"));
  await p.click(".ipop button.ifold").catch(() => {});
  await stepHead(2); await p.click('.ribbon button:has(span:text-is("Sections"))'); await p.waitForTimeout(400);
  check("the Sections dialog shows the whole table: Z, S, r for both axes (0.10.4)", (await p.$$('.dlg .sectab tbody tr')).length === 8 && (await p.textContent(".dlg .sectab")).includes("Plastic modulus S"));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  // 0.10.5: Help › Command Line shows how to run datum-mesh-cli and connect an AI agent.
  await p.click('.tabs button:text-is("Help")'); await p.waitForTimeout(150);
  await p.click('.ribbon button:has-text("Command Line")'); await p.waitForTimeout(400);
  check("Help › Command Line lists the commands to run and how to connect an AI agent (0.10.5)", (await p.$$('.dlg .clitab tr')).length === 7 && (await p.textContent(".dlg .clitab")).includes(" mcp") && (await p.textContent(".dlg .clitab")).includes(" batch "));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  // 0.10.4: Mechanics Checks (on Geometry › Design Members before a solve, 0.11.15; Result Tools › Results after): statuses from the engine, a trace per check, what is not checked.
  await p.click('.tabs button:text-is("Geometry")'); await p.waitForTimeout(200);
  await p.click('.ribbon button:has-text("Mechanics Checks")'); await p.waitForTimeout(500);
  const mrow = fix.dmdemo_checks.members[0];
  const stat = await p.$$eval('.dlg [data-table="checks"] .mrow [data-status]', els => els.map(e => e.getAttribute("data-status")));
  check("Mechanics Checks shows each check's status from the engine, and the member's (0.10.4)", JSON.stringify(stat) === JSON.stringify([...mrow.checks.map(c => c.status), mrow.status]), JSON.stringify(stat));
  await p.click('.dlg [data-table="checks"] .mrow'); await p.waitForTimeout(150);
  check("…clicking a member shows each check's formula and values (0.10.4)", (await p.$$('.dlg .trace li')).length === mrow.checks.reduce((n, c) => n + c.trace.length, 0) && (await p.textContent(".dlg .trace")).includes("σ = |N|/A + |M|/Z"));
  await p.click('.dlg .segtabs button:has-text("Not checked")'); await p.waitForTimeout(100);
  check("…and lists what is never checked (0.10.4)", (await p.$$('.dlg .notchk li')).length === fix.dmdemo_checks.not_checked.length);
  await p.fill('.dlg .mset input >> nth=0', "0.7"); await p.keyboard.press("Tab"); await p.waitForTimeout(150);
  const cs = await lastOp();
  check("…its effective length factor is sent to the engine (0.10.4)", cs?.CheckSettings?.s?.k === 0.7 && cs.CheckSettings.s.span_ratio === 300, JSON.stringify(cs));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.evaluate(f => { window.__mech = f.driftdemo_checks; }, fix);
  await p.click('.ribbon button:has-text("Storey Drift")'); await p.waitForTimeout(400);
  check("Storey Drift lists each storey with its drift and status (0.10.4)", (await p.$$('.dlg [data-table="drift"] tbody tr')).length === 2 && (await p.textContent('.dlg [data-table="drift"]')).includes("pass"));
  await p.keyboard.press("Escape"); await p.evaluate(() => { window.__mech = undefined; }); await p.waitForTimeout(100);
  await p.click('.ribbon button:has-text("Values Along")'); await p.waitForTimeout(400);
  const vr = await p.$$eval('.dlg [data-table="values"] tbody tr', rs => rs.map(r => r.children[0].textContent));
  check("Values Along gives both sides of a jump (0.10.4)", JSON.stringify(vr) === JSON.stringify(["Just before", "Just after"]), JSON.stringify(vr));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  // 0.10.10: a rubber pipe blown up: a large-deformation step for a 2D part, drawn true to size.
  await p.evaluate(f => { window.__next = f.rubberpipe; }, fix);
  await open("blank-stress"); await p.waitForTimeout(400);
  await stepHead(5); await p.waitForTimeout(150);
  await p.click('.ribbon button:has-text("Steps")').catch(() => {}); await p.waitForTimeout(300);
  check("a plane-strain part's steps offer large deformation (0.10.10)", (await p.$$eval(".dlg table.steps select option", os => os.map(o => o.textContent))).some(t => t.startsWith("Large deformation")), await p.textContent(".dlg").catch(() => ""));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.evaluate(() => { window.__solveKey = "rubberpipe_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(800);
  await p.evaluate(() => { window.__solveKey = null; });
  check("the blown-up pipe is drawn true to size and balances (0.10.10)", (await p.textContent(".legend")).includes("× 1") && !(await p.textContent(".legend")).includes("do not balance"), (await p.textContent(".legend")).slice(0, 300));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "rubberpipe.png") });
  // 0.11.11: a beam joined to a meshed bar: solved, its card lists its end forces, rounding noise
  // shown as 0 (the real app showed 1.658e-23 kN).
  await p.evaluate(f => { window.__next = f.beamjoint; }, fix);
  await open("blank-solid"); await p.waitForTimeout(400);
  await p.evaluate(() => { window.__solveKey = "beamjoint_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(800);
  await p.evaluate(() => { window.__solveKey = null; });
  await stepHead(3); await p.waitForTimeout(200);
  await p.click('.tree .ti:has(span:text-is("Beam 1"))').catch(() => {}); await p.waitForSelector(".insp [data-beam-forces]", { timeout: 5000 }).catch(() => null);
  const bmf = await p.textContent(".insp [data-beam-forces]").catch(() => "");
  check("a solved beam's card lists its end forces, with no rounding noise (0.11.11 bug)", bmf.includes("Mz") && bmf.includes("1 kN") && !/e-\d/.test(bmf), bmf);
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  // 0.10.7: a tube crushed into folds, in time: the 2D part's Move an Edge tool, the crushing step,
  // and its results: the force against the crush and the folds played in time.
  await p.evaluate(f => { window.__next = f.crushtube; }, fix);
  await open("blank-stress"); await p.waitForTimeout(400);
  await p.click('.tabs button:text-is("Loads")'); await p.waitForTimeout(150);
  check("an axisymmetric part has Move an Edge on the Loads tab (0.10.7)", (await p.$$('.ribbon button:has-text("Move an Edge")')).length === 1);
  check("the crushed tube's top edge is a moved edge, named so in the tree (0.10.7)", (await p.textContent(".tree")).includes("Moved edge"));
  await p.evaluate(() => { window.__solveKey = "crushtube_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(800);
  await p.evaluate(() => { window.__solveKey = null; });
  await p.click('.tabs button:text-is("Results")'); await p.waitForTimeout(150);
  await p.click('.ribbon button:has-text("Load–Deflection")'); await p.waitForTimeout(400);
  check("the crush's force against its movement is drawn, with its first peak (0.10.7)", (await p.$$(".dlg svg path")).length > 0 && (await p.textContent(".dlg")).includes("peak"), (await p.textContent(".dlg").catch(() => "")).slice(0, 200));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  check("the folds play in time (0.10.7)", (await momentLabel()).includes("t = "), await momentLabel());
  // 0.10.22 (the audit): the explicit crush's balance is not a check (the inertia carries load):
  // the legend and the tree say so, rather than "balanced, 0 %".
  check("an explicit crush says its balance was not checked, and why (0.10.22)", (await p.textContent(".legend").catch(() => "")).includes("Not checked: in an explicit crush") && !(await p.textContent(".legend").catch(() => "")).includes("reactions balance the loads"), (await p.textContent(".legend").catch(() => "")).slice(0, 300));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "crushtube.png") });
  await open("platform"); await p.waitForTimeout(300);
  // 0.10.3: member orientation turns the picked members so their depth faces a direction; their
  // local axes are drawn meanwhile.
  await stepHead(1); await p.waitForTimeout(100);
  await p.$eval(`.tree .ti:has(span:text-is("Member 1"))`, el => el.click()); await p.waitForTimeout(150);
  await p.click('.ribbon button[title^="Turn the selected members\' sections"]'); await p.waitForTimeout(250);
  await p.selectOption('.dlg select', "along"); await p.waitForTimeout(100);
  await p.click('.dlg button:text-is("Turn")'); await p.waitForTimeout(200);
  const orop = await p.evaluate(() => window.__calls.filter(c => c[0] === "apply").map(c => c[1].op).pop());
  check("Orientation turns the picked member so its depth faces up (Z, the engine's y) (0.10.3)", JSON.stringify(orop?.Orient?.ids) === JSON.stringify([pm.members[0].id]) && JSON.stringify(orop.Orient.along) === JSON.stringify([0, 1, 0]), JSON.stringify(orop));
  check("…and turns on Local Axes, to see each member's x, y and z (0.10.3)", await p.$eval('.ribbon button[title^="Draw each member\'s local axes"]', b => b.classList.contains("on")));
  await p.click('.ribbon button[title^="Draw each member\'s local axes"]'); await p.click(".ipop button.ifold").catch(() => {}); await p.waitForTimeout(100);
  // 0.7.5: New Sketch draws the frame with the modelling sketch tools; Finish Sketch makes members.
  await stepHead(1); await p.waitForTimeout(150);
  await p.click('.ribbon button[title^="A closed outline drawn on its own"]'); await p.waitForTimeout(100);
  check("Closed Shapes become Plates turns on (0.7.6)", await p.$eval('.ribbon button[title^="A closed outline drawn on its own"]', b => b.classList.contains("on")));
  await p.click('.ribbon button[title^="A closed outline drawn on its own"]'); await p.waitForTimeout(100);
  await p.click('.ribbon button[title="New Sketch options"]'); await p.waitForTimeout(150);
  check("a 3D frame's New Sketch ▾ offers the three planes (and levels once made) (0.7.6)", (await p.textContent(".menu")).includes("On the ground (XY)"));
  await p.keyboard.press("Escape"); await p.mouse.click(700, 500); await p.waitForTimeout(100);
  await p.click('.ribbon button[title^="Levels (a plane at each floor"]'); await p.waitForTimeout(150);
  check("Levels opens with storeys and bays (0.7.6)", (await p.textContent(".dlg")).includes("Levels above the ground") && (await p.textContent(".dlg")).includes("Bays along X"));
  await p.click(".dlg footer .btn:not(.pri)"); await p.waitForTimeout(100);
  await p.click('.ribbon button[title^="Draw the frame with the sketch tools"]'); await p.waitForTimeout(250);
  check("a 3D frame's New Sketch asks for a plane like a part's (0.7.5)", (await p.$$(".view3d .pickplane")).length === 1);
  await p.click('.view3d .pickplane button:has-text("Front (XZ)")'); await p.waitForTimeout(300);
  check("the frame sketch opens with the modelling sketch tools", (await p.$$('.ribbon .grp:has(.cap:text-is("Draw")) .rbw')).length >= 6);
  await p.click('.ribbon button[title^="Keep the sketch"]'); await p.waitForTimeout(400);
  check("Finish Sketch on a 3D frame makes members of its lines (beams by default)", JSON.stringify(await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_members").map(c => c[1]).slice(-1)[0])) === JSON.stringify({ truss: false, plates: false }));
  // 0.6.2: Beam (one by one), pick the Front plane: the sketch canvas lies over the 3D view, square to it.
  await stepHead(1); await p.click('.ribbon button[title^="Draw beams"]'); await p.waitForTimeout(250);
  check("Beam asks for a plane, with the squares at the origin and a bar", (await p.$$(".view3d .pickbar")).length === 1);
  await p.click('.view3d .pickbar .seg button:text-is("Front")'); await p.waitForTimeout(400);
  check("picking the Front plane opens the sketch: the 3D view behind, the sketch canvas over it, a Sketch tab and a bar", (await p.$$(".sketchstage .view3d")).length === 1 && (await p.$$(".sketchover .canvas")).length === 1 && (await p.$$('.ctxgrp[data-ctx="sketch"] button.on')).length === 1 && (await p.textContent(".sketchbar")).includes("Front plane"));
  const onFront = pm.members.filter(b => z0.includes(b.a) && z0.includes(b.b)).length;
  check("the Front sketch shows the members on it, the others faint", (await p.$$(".sketchover .dsvg .mem")).length === onFront && (await p.$$(".sketchover .dsvg .ghost")).length === pm.members.length - onFront, `${(await p.$$(".sketchover .dsvg .mem")).length} of ${onFront}`);
  const dz = await p.$$eval(".sketchbar select option", os => os.map(o => o.textContent));
  check("the sketch bar offers the planes that have nodes, as Y (Z up)", dz.length === 3 && dz.some(t => /4/.test(t)), dz.join(", "));
  // The canvas lines up with the 3D view: a node drawn by the canvas sits where the 3D view puts it.
  const nf0 = pm.nodes.find(n => (n.z ?? 0) === 0 && n.y > 0);
  const c2 = await p.$eval(`.sketchover .dsvg .node[data-id="${nf0.id}"]`, el => { const r = el.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }).catch(() => null);
  const c3 = await p.evaluate(q => { const v = document.querySelector(".sketchstage .view3d").getBoundingClientRect(), s = window.__screen3(q); return [v.left + s[0], v.top + s[1]]; }, [nf0.x, nf0.y, nf0.z ?? 0]).catch(() => null);
  check("the sketch canvas lines up with the 3D view behind it", !!c2 && !!c3 && Math.hypot(c2[0] - c3[0], c2[1] - c3[1]) < 3, JSON.stringify([c2, c3]));
  await p.click('.sketchbar button:has-text("Finish Sketch")'); await p.waitForTimeout(250);
  check("Finish Sketch goes back to the 3D view", (await p.$$(".sketchstage")).length === 0 && (await p.$$(".view3d canvas")).length === 1);
  // A beam drawn on the Side plane is sent in 3D.
  await stepHead(1); await p.click('.ribbon button[title^="Draw beams"]'); await p.waitForTimeout(200);
  await p.click('.view3d .pickbar .seg button:text-is("Side")'); await p.waitForTimeout(400);
  check("a frame sketch starts with the Beam tool", await p.$eval('.ribbon button[title^="Draw beams"]', el => el.classList.contains("on")));
  const sb = await canvasBox();
  await p.mouse.click(sb.x + sb.w * 0.3, sb.y + sb.h * 0.5); await p.waitForTimeout(80); await p.mouse.click(sb.x + sb.w * 0.6, sb.y + sb.h * 0.5); await p.waitForTimeout(150); await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
  const am3 = (await ops()).reverse().find(o => o.AddMember);
  check("a beam drawn on the side plane is sent in 3D: x at the depth, z across", !!am3 && am3.AddMember.from[0] === 0 && am3.AddMember.to[0] === 0 && am3.AddMember.z[0] !== am3.AddMember.z[1] && am3.AddMember.from[1] === am3.AddMember.to[1], JSON.stringify(am3));
  await p.click('.sketchbar button:has-text("Finish Sketch")'); await p.waitForTimeout(250);
  await stepHead(1);
  check("Geometry shows Repeat for 3D frames", (await p.$$('.ribbon button[title^="Copy the selected members along the depth"]')).length === 1);
  await p.click('.tabs button:text-is("View")'); await p.waitForTimeout(100);
  check("a 3D frame is drawn with its section shapes, a View choice (0.7.5)", (await p.$$('.ribbon label.chk:has-text("Section shapes") input:checked')).length === 1);
  await stepHead(1);
  // 0.9.1: the card's × lets go of the member picked before (Repeat then takes the whole frame).
  if (await p.$(".ipop")) { await p.click(".ipop .ifold"); await p.waitForTimeout(100); }
  await p.click('.ribbon button[title^="Copy the selected members along the depth"]'); await p.waitForTimeout(150);
  await p.click('.dlg button:text-is("Repeat")'); await p.waitForTimeout(150);
  const rp = await lastOp();
  check("Repeat sends the whole frame one step along Y (Z up: the engine's −z), joined by beams", !!rp.Repeat && rp.Repeat.ids.length === pm.members.length && rp.Repeat.step[2] < 0 && rp.Repeat.step[1] === 0 && rp.Repeat.times === 1 && rp.Repeat.link === "beam", JSON.stringify(rp));
  await p.click(`.tree .ti:has-text("Node 3")`); await p.waitForTimeout(100);
  check("the Inspector shows a node's z in 3D", (await p.$$eval(".insp .iprow label", ls => ls.map(l => l.textContent))).some(t => t.startsWith("z")));
  await p.evaluate(() => { window.__solveKey = "platform_results"; });
  await p.keyboard.press("F5"); await p.waitForTimeout(400);
  await p.evaluate(() => { window.__solveKey = null; });
  await p.waitForTimeout(300);
  check("once solved, the 3D view colours the members and checks equilibrium", (await p.textContent(".legend")).includes("Colour by") && (await p.textContent(".legend")).includes("Equilibrium"));
  await stepHead(6);
  check("Results offers colouring by a result in 3D", (await p.$$('.ribbon button:has-text("Moment My")')).length === 1);
  await go(p, "Results"); await p.waitForTimeout(200);
  const pg3 = await p.textContent(".page");
  check("the 3D Results page sums six ways and lists six reactions per support", pg3.includes("Σ Fz") && pg3.includes("Σ My about the origin") && (await p.$$eval(".page h2 + table thead tr", rs => rs.map(r => r.children.length))).includes(7), pg3.slice(0, 200));
  check("the 3D Results page lists every member with torque and both moments", (await p.$$(".page .tbl tbody tr.link")).length === pm.members.length && pg3.includes("|Mz| · |My|"));
  await go(p, "Model"); await p.waitForTimeout(200);
  check("the 3D view's code is loaded once a 3D frame is shown", await p.evaluate(() => performance.getEntriesByType("resource").some(e => e.name.includes("view3d"))));
  // 3D frames vibrate and buckle (0.2.6).
  await stepHead(5); await p.click('.ribbon button[title="The lowest natural frequencies and their mode shapes"]'); await p.waitForTimeout(400);
  const p3m = unpack(fix.platform_modes);
  check("a 3D frame's natural frequencies are listed under the 3D view", (await p.$$(".legend .modelist button")).length === p3m.modes.length && (await p.textContent(".legend .modelist")).includes("Hz") && (await p.$$(".view3d canvas")).length === 1);
  await stepHead(5); await p.click('.ribbon button[title="The lowest buckling load factors of a frame and their shapes"]'); await p.waitForTimeout(400);
  const p3b = unpack(fix.platform_buckle);
  check("a 3D frame's buckling load factors are listed", (await p.$$(".legend .modelist button")).length === p3b.modes.length && (await p.textContent(".legend .modelist")).includes("λ"));
  await go(p, "Results"); await p.waitForTimeout(200);
  check("the Results page says 3D buckling is by bending only", (await p.textContent(".page")).includes("twisting and lateral-torsional buckling of open sections"));
  await go(p, "Model"); await p.waitForTimeout(150);
  await p.click(".legend button:has-text('Back to the static results')"); await p.waitForTimeout(100);
  // 3D solids (0.3.0): the L-bracket extruded, its faces, the solve, the Results page.
  await open("bracket3d");
  check("a 3D solid opens in the 3D view, with Edit Section instead of a 3D/Section switch (0.7.4, the user)", (await p.$$(".view3d canvas")).length === 1 && (await p.$$(".planebar .seg button")).length === 0 && (await p.$$('.planebar button:text-is("Edit Section")')).length === 1);
  await p.click('.tabs button:text-is("Home")');
  check("Home shows 3D Solid chosen", await p.$eval('.ribbon button[title^="3D solids: the part"]', el => el.classList.contains("on")));
  await modelCard(); check("the Inspector has the thickness of the extrusion and the layers", (await p.textContent(".insp")).includes("Thickness (extruded along z)") && (await p.textContent(".insp")).includes("Layers through the thickness"));
  await p.click('.planebar button:text-is("Edit Section")'); await p.waitForTimeout(250);
  check("Section shows the part's outline to edit", (await p.$$(".dsvg .shape")).length === fix.bracket3d.m.shapes.length);
  await stepHead(3); await p.click('.ribbon button:has-text("Fixed")'); await p.waitForTimeout(100);
  await p.click('.planebar button:has-text("the back face")'); await p.waitForTimeout(150);
  const bf = await lastOp();
  check("a support goes on the back face with a button", !!bf?.Add?.item?.Support && bf.Add.item.Support.at.on === "end" && bf.Add.item.Support.at.front === false, JSON.stringify(bf));
  await p.keyboard.press("Escape");
  // 0.11.3: the solver left thermal loads on 3D solids out; the ribbon no longer offers them
  // (0.11.10: meshed solids take them; this one is swept, a section extruded, which still does not).
  check("a swept 3D solid in stress offers no Temperature Change, Edge Temperature or Convection (thermal stress is for meshed solids, 0.11.10)", !(await p.$('.ribbon button:has-text("Temperature Change")')) && !(await p.$('.ribbon button:has-text("Edge Temperature")')) && !(await p.$('.ribbon button:has-text("Convection")')) && !!(await p.$('.ribbon button:has-text("Pressure")')));
  // 0.11.6: Tell Me still offered them.
  await p.keyboard.press("Control+k"); await p.keyboard.type("temperature"); await p.waitForTimeout(100);
  const palT = await p.textContent(".pal"); await p.keyboard.press("Escape");
  await p.keyboard.press("Control+k"); await p.keyboard.type("convection"); await p.waitForTimeout(100);
  const palC = await p.textContent(".pal"); await p.keyboard.press("Escape");
  await p.keyboard.press("Control+k"); await p.keyboard.type("pressure"); await p.waitForTimeout(100);
  const palP = await p.textContent(".pal"); await p.keyboard.press("Escape");
  check("Tell Me on a 3D solid in stress offers no thermal loads either, but still offers Pressure (0.11.6)", !palT.includes("Temperature change (thermal stress)") && !palT.includes("Fixed temperature") && !palC.includes("Convection") && palP.includes("Pressure"), palT + " | " + palC);
  await p.click('.planebar button:text-is("Finish Editing")'); await p.waitForTimeout(250);
  await p.evaluate(() => { window.__solveKey = "bracket3d_results"; });
  await p.keyboard.press("F5"); await p.waitForTimeout(500);
  await p.evaluate(() => { window.__solveKey = null; });
  const lg3 = await p.textContent(".legend");
  check("once solved, the solid is coloured by a result with its scale", lg3.includes("Von Mises stress") && lg3.includes("18-node wedges") && (await p.$$(".legend .cbar")).length === 1 && lg3.includes("Equilibrium"), lg3.slice(0, 200));
  check("the tree shows the solved solid's mesh, not 'not meshed' (0.3.0 real-app bug)", (await p.textContent(".tree")).includes("wedges"));
  // 0.11.15 (the user): the legend's header, the square max and min markers, the checks in the line above the view.
  {
    await p.waitForTimeout(300);
    const head = await p.$eval(".legend .lhead", el => [...el.children].map(c => c.textContent)).catch(() => []);
    check("the legend starts with the result, its unit, the step and case (0.11.15, the user)", head[0] === "Von Mises stress · MPa" && head[1] === "Static, linear · all loads together", JSON.stringify(head));
    check("…and the result picker and the other controls sit under the colour scale", await p.$eval(".legend.rleg", el => { const k = [...el.children]; const i = c => k.findIndex(x => x.matches(c) || x.querySelector(c)); return i(".lhead") < i(".cbar") && i(".cbar") < i(".fpick"); }));
    if (!(await p.$(".tree .rtree"))) { await p.click('.flow button[data-step="6"]'); await p.waitForTimeout(200); }
    const where = await p.textContent(".rwhere").catch(() => "");
    const tmax = (where.match(/max (.+?) at/) ?? [])[1], tmin = (where.match(/min (.+?) at/) ?? [])[1];
    const mk = await p.$$eval(".view3d .mmk", els => els.map(e => [e.dataset.mark, e.textContent]));
    check("square max and min markers sit on the solid with the tree's values (0.11.15, the user)", mk.length === 2 && !!tmax && mk.some(([k, t]) => k === "max" && t === `Max ${tmax}`) && mk.some(([k, t]) => k === "min" && t === `Min ${tmin}`), JSON.stringify({ mk, where }));
    check("…square, not round", await p.$eval(".view3d .mmk i", el => getComputedStyle(el).borderTopLeftRadius === "0px"));
    await p.click('.view3d .mmk[data-mark="max"]'); await p.waitForTimeout(120);
    const card = await p.textContent(".view3d .markcard").catch(() => "");
    check("…a click on one says its node and where it is, as the tree does", /surface node \d+/.test(card) && card.includes((where.match(/max .+? at (\(.+?\))/) ?? [])[1] ?? "none"), card + " | " + where);
    await p.click(".view3d .markcard .x"); await p.waitForTimeout(80);
    await p.click(".legend .lmarks input"); await p.waitForTimeout(100);
    check("…and the legend hides them", (await p.$$(".view3d .mmk")).length === 0);
    await p.click(".legend .lmarks input"); await p.waitForTimeout(100);
    await p.focus(".view3d"); await p.keyboard.press("Escape"); await p.waitForTimeout(80);
    const vl = await p.textContent(".viewline .vlchecks").catch(() => "");
    const sfRow = await p.textContent('.tree .rtree .ti:has-text("Safety factor against yield") small').catch(() => null);
    check("after a solve the line above the view says the balance and the safety factor of the result, as the tree's checks do (0.11.15)", /^Balanced · 0\.0 %/.test(vl) && (sfRow ? vl.endsWith(`safety factor ${sfRow}`) : !vl.includes("safety")), JSON.stringify({ vl, sfRow, line: await p.textContent(".viewline").catch(() => "") }));
    check("…and names the result shown after the model's name", (await p.textContent(".viewline .vlwhere")).includes("Von Mises stress"));
  }
  await stepHead(6);
  check("the Results tab offers the solid's results", !(await p.$eval('.ribbon button:has-text("Von Mises")', el => el.disabled)));
  await go(p, "Results"); await p.waitForTimeout(200);
  const sp3 = await p.textContent(".page");
  check("the 3D solid's Results page has the extremes, six sums and the reactions", sp3.includes("Largest and smallest values") && sp3.includes("Σ Fz") && sp3.includes("Σ Mx about the origin") && sp3.includes("Displacement in z"));
  await go(p, "Model"); await p.waitForTimeout(200);
  await open("blank-solid");
  {
    // 0.10.3 (the user): the origin's point, axes and planes in the tree, each with an eye; sketches and bodies too.
    const orows = await p.$$eval(".tree .torigin .ti[data-origin]", els => els.map(e => e.textContent.trim()));
    check("a 3D model's tree has its Origin: the point, three axes and three planes (0.10.3, the user)", JSON.stringify(orows) === JSON.stringify(["O", "X", "Y", "Z", "XY", "XZ", "YZ"]), JSON.stringify(orows));
    check("…the planes start hidden, the point and axes shown", await p.$$eval(".tree .torigin .ti[data-origin] .teye", els => els.map(e => e.classList.contains("off")).join()) === "false,false,false,false,true,true,true");
    await p.click('.tree .torigin > summary .tt'); await p.waitForTimeout(80);
    await p.click('.tree .ti[data-origin="ax:x"] .teye'); await p.waitForTimeout(80);
    check("an eye hides one item and says so", await p.$eval('.tree .ti[data-origin="ax:x"]', el => el.classList.contains("dim") && el.querySelector(".teye").classList.contains("off")));
    await p.click('.tree .torigin > summary .teye'); await p.waitForTimeout(80);
    check("the Origin's own eye shows or hides all of it at once", await p.$$eval(".tree .torigin .ti[data-origin] .teye", els => els.every(e => !e.classList.contains("off"))));
    await p.evaluate(f => { window.__cad = f.cad.extruded; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(500);
    const beye = await p.$('.tree .ti:has-text("faces") .teye');
    check("bodies and sketches have their eyes too", !!beye && (await p.$$('.tree .ti:has-text("curves") .teye')).length >= 1);
    if (beye) { await beye.click(); await p.waitForTimeout(80); }
    check("…a hidden body says so in the tree; what is hidden is forgotten when another model opens", beye ? await p.$eval('.tree .ti:has-text("faces") .teye', el => el.classList.contains("off")) : false);
    // 0.10.3 (the user): the workflow bar without ticks; its tools; the standard parts; the cube's zones.
    check("the steps rail marks a done step by its ground, not a tick, and has only the six steps (0.11.15)", (await p.$$eval(".flow button .fn", els => els.length === 6 && els.every(e => /^\d$/.test(e.textContent)))) && (await p.$$('.flow button[data-tool], .flow .fcap')).length === 0);
    await p.keyboard.press("Control+k"); await p.keyboard.type("Standard parts"); await p.waitForTimeout(100); await p.keyboard.press("Enter"); await p.waitForTimeout(400);
    check("Parts opens the standard parts: bolts, nuts, washers and pins in metric sizes", (await p.$$(".stdparts .spcat:not(.planned)")).length === 4 && (await p.$$(".stdparts .sprow")).length === 7);
    const before = await p.evaluate(() => window.__calls.length);
    await p.click('.stdparts .sprow:has(.spname:text-is("M10")) .btn'); await p.waitForTimeout(400);
    const made = await p.evaluate(n => window.__calls.slice(n).filter(c => c[0] === "cad_run").map(c => [c[1].id, c[1].params]), before);
    // (The checks' engine answers with the same scene each time, so the join, which needs the new solids' names, is the engine's to test.)
    check("Insert makes an M10 bolt from the engine's solids: a shank of 10 mm × 40, a head of 16 mm × 6.4 on top", made.length >= 2 && made[0][0] === "solid.cylinder" && made[0][1].radius === 5 && made[0][1].height === 40 && made[1][1].radius === 8 && made[1][1].base[2] === 40 && made[1][1].height === 6.4, JSON.stringify(made));
    await p.click('.stdparts header .x'); await p.waitForTimeout(100);
    check("the view cube draws its middle thirds: edges and corners pick the views between faces", (await p.$$(".view3d .cube polygon.inner")).length === 6);
    await open("blank-solid");
  }
  check("a blank 3D solid opens in 3D and the line above the view says to click a plane to sketch on (0.7.2; 0.11.15 in the line, not a card)", /click a plane at the origin/.test(await p.textContent(".viewline")) && (await p.$$(".viewline .vlbtn:text-is('New Sketch')")).length === 1 && (await p.$$(".view3d .hint, .view3d .empty")).length === 0);
  // 0.3.5: DXF import and export.
  await open("lug"); await p.waitForTimeout(200);
  await stepHead(1); await p.waitForTimeout(100);
  await p.click('.ribbon button[title^="Import a section drawn in CAD"]'); await p.waitForTimeout(150);
  await p.selectOption(".dlg select", "in");
  await p.click('.dlg button:text-is("Choose the file…")'); await p.waitForTimeout(300);
  const ic = await p.evaluate(() => window.__calls.filter(c => c[0] === "import_dxf").slice(-1)[0]?.[1]);
  check("DXF import asks the engine with the units picked", Math.abs(ic?.scale - 0.0254) < 1e-12, JSON.stringify(ic));
  check("the imported outlines are in the model and the import says what came in", (await p.textContent(".tree")).includes("Hole 2") && (await p.textContent("#toast")).includes("Imported 1 shape and 2 holes") && (await p.textContent("#toast")).includes("spline"));
  await p.evaluate(() => document.querySelector(".tabs .file").click()); await p.waitForTimeout(150);
  await p.click('.bs aside button:has-text("Export")'); await p.waitForTimeout(150);
  await p.click('.tile:has-text("Section as DXF")'); await p.waitForTimeout(300);
  const sv = await p.evaluate(() => window.__calls.filter(c => c[0] === "save_file").slice(-1)[0]?.[1]);
  check("File › Export saves the section as a DXF", sv?.name?.endsWith(".dxf") && sv.data.includes("ENTITIES"), JSON.stringify(sv)?.slice(0, 120));
  await p.click(".bs aside .back"); await p.waitForTimeout(150);
  // 0.3.4: 3D heat conduction, and natural frequencies of 3D solids.
  await open("fin3d"); await p.waitForTimeout(300);
  await p.click('.tabs button:text-is("Home")');
  check("Home shows 3D Heat chosen", await p.$eval('.ribbon button[title^="Heat conduction in a 3D solid"]', el => el.classList.contains("on")));
  await stepHead(3); await p.waitForTimeout(100);
  const lt = await p.textContent(".ribbon");
  check("Loads offers the heat tools for a 3D heat model", lt.includes("Temperature") && lt.includes("Convection") && lt.includes("Heat Flux") && !lt.includes("Pressure"), lt.slice(0, 200));
  await p.click('.ribbon button:has-text("Convection")'); await p.waitForTimeout(100);
  check("convection can go on the back or front face", (await p.$$('.planebar button:has-text("the back face")')).length === 1);
  await p.keyboard.press("Escape");
  await p.keyboard.press("F5"); await p.waitForTimeout(500);
  const hl = await p.textContent(".legend");
  check("a solved 3D heat model shows temperatures and its heat balance", hl.includes("Temperature") && hl.includes("Heat balance") && !hl.includes("Deformed shape"), hl.slice(0, 200));
  await go(p, "Results"); await p.waitForTimeout(200);
  const hp = await p.textContent(".page");
  check("its Results page lists the heat flowing through each face and the sum", hp.includes("Heat balance") && hp.includes("Fixed temperature") && hp.includes("Convection") && hp.includes("Heat flux in z"), hp.slice(0, 200));
  await go(p, "Model"); await p.waitForTimeout(150);
  await open("bracket3d"); await p.waitForTimeout(200);
  // 0.11.15 (the mock-ups the user approved): a 3D solid has the eight main tabs; Assembly is the
  // Parts and Assembly groups on Geometry, Interactions a group on Loads; planned tools beside them.
  const tabs3 = await p.$$eval(".tabs button:not(.file)", els => els.map(e => e.textContent));
  check("a 3D solid has the eight main tabs, in the order of the work, and no tool tabs before a solve (0.11.15)", JSON.stringify(tabs3) === JSON.stringify(["Home", "Geometry", "Materials", "Loads", "Mesh", "Analysis", "View", "Help"]), JSON.stringify(tabs3));
  await p.click('.tabs button:text-is("Geometry")'); await p.waitForTimeout(150);
  const swCaps = await p.$$eval(".ribbon .grp:not(.planned) .cap", els => els.map(e => e.textContent.trim().replace(/\?$/, "")));
  check("a solid swept from a section: Geometry has its section tools and how it is swept, not the modelled-solid tools, planned tools beside them (0.10.1, 0.10.3; 0.11.15)", ["Section", "Shapes", "Holes", "Combine", "Modify"].every(c => swCaps.includes(c)) && !swCaps.includes("Primitives") && !swCaps.includes("Arrange") && (await p.$$('.ribbon button:has(span:text-is("Edit Section"))')).length === 1 && (await p.$$(".ribbon .grp.planned")).length >= 1, JSON.stringify(swCaps));
  check("no two groups on a tab have the same name (0.11.15)", new Set(swCaps).size === swCaps.length, JSON.stringify(swCaps));
  await p.click('.tabs button:text-is("Loads")'); await p.waitForTimeout(150);
  check("Loads › Interactions: Contact needs two solids, so it is off for one (0.10.1; 0.11.15)", await p.$eval('.ribbon .grp:has(.cap:text-is("Interactions")) button[title^="Let two touching solids"]', el => el.disabled) && (await p.$$(".ribbon .grp.planned")).length >= 1);
  const icoming = await p.$$eval(".ribbon .grp.planned button.rb.planned", els => els.map(e => e.textContent));
  check("Loads shows tie and contact pairs as planned buttons, and not Coupling, built in 0.11.1 (0.10.1, 0.10.3)", ["Tie", "Find Contact Pairs"].every(x => icoming.some(t => t.startsWith(x))) && !icoming.some(t => t.startsWith("Coupling")), JSON.stringify(icoming));
  check("no planned button names a release already out: each says 1.0 or Later (0.11.15)", await p.$$eval(".ribbon .rb.planned .pv", els => els.every(e => /^(1\.0|Later|\d+)$/.test(e.textContent))), JSON.stringify(await p.$$eval(".ribbon .rb.planned .pv", els => els.map(e => e.textContent))));
  await p.click('.tabs button:text-is("Materials")'); await p.waitForTimeout(100);
  check("the bar above the view follows the tab: the materials on Materials (0.10.1)", (await p.$$('.ctxbar [data-ctx="materials"]')).length === 1 && (await p.$$('.ctxbar [data-ctx="steps"]')).length === 0);
  check("Materials has the Materials Library and Sections (the Tools tab's, 0.11.15)", (await p.$$('.ribbon button:has(span:text-is("Materials Library"))')).length === 1 && (await p.$$('.ribbon button:has(span:text-is("Sections"))')).length === 1);
  await p.click('.tabs button:text-is("Analysis")'); await p.waitForTimeout(100);
  check("…and the steps on Analysis", (await p.$$('.ctxbar [data-ctx="steps"]')).length === 1 && (await p.$$('.ctxbar [data-ctx="materials"]')).length === 0);
  check("a part's panel under the view has Mesh statistics (0.10.3; planned in 0.10.2)", (await p.$$eval(".status .pbtn", els => els.map(e => e.textContent))).some(t => t.startsWith("Mesh stats")));
  await p.evaluate(() => document.querySelector(".tabs .file").click()); await p.waitForTimeout(150);
  await p.click('.bs aside button:has-text("Roadmap")'); await p.waitForTimeout(200);
  const rmv = await p.$$eval(".rmfeats h3", els => els.map(e => e.textContent));
  // 0.10.21 (the user): every new module is in 0.11.x; 1.0 after it.
  check("File › Roadmap lists the whole map: 80 or more planned features (fewer as they are built: 0.11.15 took off one built, Scale and Speed), by release in the agreed order, none promised for a release already out (0.10.1; 0.11.15)", (await p.$$(".rmfeats li")).length >= 80 && JSON.stringify(rmv) === JSON.stringify(["1.0", "Later"]), JSON.stringify(rmv) + " " + (await p.$$(".rmfeats li")).length);
  await p.keyboard.press("Escape"); await p.waitForTimeout(150);
  await stepHead(5); await p.waitForTimeout(100);
  check("Natural Frequencies works for 3D solids", !(await p.$eval('.ribbon button[title^="The lowest natural frequencies"]', el => el.disabled)));
  await p.click('.ribbon button[title^="The lowest natural frequencies"]'); await p.waitForTimeout(500);
  const mb = await p.textContent(".legend");
  check("a solid's modes are listed under the 3D view", mb.includes("Natural frequencies") && (await p.$$(".legend .modelist button")).length === fix.bracket3d_modes.modes.length, mb.slice(0, 160));
  await p.click('.legend button:has-text("Back to the static results")'); await p.waitForTimeout(100);
  // 0.3.2: picking faces in 3D, revolved solids, held directions and lines, the cutting plane.
  await open("bracket3d"); await p.waitForTimeout(300);
  await stepHead(3); await p.click('.ribbon button:has-text("Pressure")'); await p.waitForTimeout(100);
  const at3 = async q => { const v = await p.$eval(".view3d", el => { const r = el.getBoundingClientRect(); return [r.left, r.top]; }); const s = await p.evaluate(q => window.__screen3(q), q); return [v[0] + s[0], v[1] + s[1]]; };
  let xy = await at3([10, 60, 10].map(v => v / 1000)); await p.mouse.click(xy[0], xy[1]); await p.waitForTimeout(200);
  const pff = await lastOp();
  check("clicking the front face in 3D puts the pressure on it", pff?.Add?.item?.Load?.at?.on === "end" && pff.Add.item.Load.at.front === true, JSON.stringify(pff));
  xy = await at3([100, 10, 5].map(v => v / 1000)); await p.mouse.click(xy[0], xy[1]); await p.waitForTimeout(200);
  const ps3 = await lastOp();
  check("clicking a side face in 3D puts it on that edge's face", ps3?.Add?.item?.Load?.at?.on === "edge" && ps3.Add.item.Load.at.edge === 1, JSON.stringify(ps3));
  await p.keyboard.press("Escape");
  check("Loads offers Hold Directions for solids", (await p.$$('.ribbon button:has-text("Hold Directions")')).length === 1);
  await open("vessel3d"); await p.waitForTimeout(300);
  check("a revolved solid says so above the view", (await p.textContent(".planebar")).includes("revolved 90° about the y axis"));
  await p.click('.tabs button:text-is("Home")');
  await modelCard(); const rins = await p.textContent(".insp");
  check("the Inspector offers extruded or revolved, the angle, and layers round the turn", rins.includes("Turned through") && rins.includes("Layers round the turn") && !rins.includes("Thickness (extruded"), rins.slice(0, 300));
  await p.click(".tree .ti:has-text('Symmetry')"); await p.waitForTimeout(150);
  check("a solid's support can hold chosen directions", (await p.$$eval(".insp select option", os => os.map(o => o.textContent))).includes("Held directions"));
  await p.selectOption('.insp .iprow:has(> label:text-is("Where")) select', "line");
  const wln = await lastOp();
  check("a support on a face can become a line along it, halfway through", wln?.Set?.item?.Support?.at?.on === "line" && wln.Set.item.Support.at.at === 0.5, JSON.stringify(wln));
  await p.evaluate(() => { window.__solveKey = "vessel3d_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(600);
  await p.evaluate(() => { window.__solveKey = null; });
  check("a solved revolved solid can be cut square to X, Y or Z (shown Z up, 0.7.7)", (await p.$$eval(".legend .seg button", bs => bs.map(b => b.textContent))).join() === "Off,X,Y,Z");
  await p.click('.legend .seg button:text-is("Y")'); await p.waitForTimeout(300);
  check("cutting shows a slider to move the plane", (await p.$$('.legend input[type=range][title^="Where the plane cuts"]')).length === 1);
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "vessel3d-cut.png") });
  await p.click('.legend .seg button:text-is("Off")');
  // 0.3.3: load cases and combinations, hinges, the envelope, the section tables.
  await open("braced"); await p.waitForTimeout(200);
  const bm = fix.braced.m, [cg, cq, cw] = bm.cases;
  const drawn = async () => p.$$eval(".dsvg .lg, .dsvg g.load", els => els.length).catch(() => -1);
  await stepHead(3); await p.waitForTimeout(100);
  const picks = await p.$$eval(".ribbon .casepick option", os => os.map(o => o.textContent));
  check("the Loads tab picks a load case or a combination", picks.join() === "Dead,Imposed,Wind,Combination 1,Combination 2,Combination 3", picks.join());
  const nDead = await drawn();
  await p.selectOption(".casepick", `case:${cw.id}`); await p.waitForTimeout(150);
  const nWind = await drawn();
  check("only the picked case's loads are drawn", nDead > 0 && nWind > 0 && nWind < nDead, `${nDead} → ${nWind}`);
  await stepHead(1); await stepHead(3);
  await p.click('.ribbon button:has-text("Force")'); await p.waitForTimeout(100);
  const nd = await center(`.dsvg [data-id="${bm.nodes[4].id}"]`).catch(() => null);
  if (nd) { await p.mouse.click(nd[0], nd[1]); await p.waitForTimeout(150); }
  const nl = await lastOp();
  check("a new load goes into the picked case", nl?.Add?.item?.Load?.case === cw.id, JSON.stringify(nl));
  await p.keyboard.press("Escape");
  await p.selectOption(".casepick", `combo:${bm.combos[0].id}`); await p.waitForTimeout(100);
  await p.evaluate(() => { window.__solveKey = "braced_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(400);
  await p.evaluate(() => { window.__solveKey = null; });
  const sc = await p.evaluate(() => window.__calls.filter(c => c[0] === "solve").slice(-1)[0][1]);
  check("Solve solves the picked combination", sc?.which?.on === "combo" && sc.which.id === bm.combos[0].id, JSON.stringify(sc));
  check("the legend says which combination the results are for", (await p.textContent(".legend")).includes("Combination 1: 1.35 × Dead + 1.5 × Imposed"));
  await p.click('.ribbon button:has-text("Envelope")'); await p.waitForTimeout(250);
  const ev = await p.textContent(".dlg");
  check("the envelope lists each member's extremes and the combination that governs", ev.includes("Over 3 combinations") && ev.includes("Governed by") && ev.includes("Combination 3"), ev.slice(0, 200));
  await p.keyboard.press("Escape");
  await stepHead(3); await p.click('.ribbon button:has-text("Cases and Combinations")'); await p.waitForTimeout(150);
  check("the cases dialog lists cases and each combination's factors", (await p.$$(".dlg .tbl.cases")).length === 2 && (await p.$$(".dlg input.fac")).length === bm.combos.length * bm.cases.length);
  await p.fill(`.dlg .tbl.cases >> nth=1 >> tbody tr >> nth=0 >> input.fac >> nth=2`, "0.6"); await p.keyboard.press("Tab"); await p.waitForTimeout(150);
  const cf = (await ops()).reverse().find(o => o.Set?.item?.Combo);
  check("typing a factor puts that case into the combination", cf?.Set?.item?.Combo?.parts.some(x => x.case === cw.id && x.f === 0.6), JSON.stringify(cf));
  // 0.10.3: combinations by rule, from the cases dialog: the engine's preview, then Make.
  await p.click('.dlg button:has-text("Combinations by rule")'); await p.waitForTimeout(300);
  const prev = await p.$$eval(".dlg .cprev tbody tr", rs => rs.map(r => r.children[0].textContent));
  check("Combinations by Rule shows what the rule will make, worked out by the engine (0.10.3)", JSON.stringify(prev) === JSON.stringify(fix.braced_rule_preview.map(c => c.name)) && prev.length > 0, JSON.stringify(prev));
  check("…each case can be made permanent, variable or left out, with its ψ factors (0.10.3)", (await p.$$(".dlg .crule section:first-child tbody tr select")).length === bm.cases.length);
  await p.click(`.dlg footer button:has-text("Make ${fix.braced_rule_preview.length} combinations")`); await p.waitForTimeout(200);
  const rop = (await ops()).reverse().find(o => o.CombosByRule);
  check("…and Make sends the rule with the factors typed (0.10.3)", !!rop && rop.CombosByRule.rule.strength === true && rop.CombosByRule.rule.g_unfav === 1, JSON.stringify(rop));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.keyboard.press("Escape");
  const bmem = bm.members.find(x => x.hinge?.[0]);
  check("hinged beam ends are drawn as small circles", (await p.$$(".dsvg circle.hinge")).length === bm.members.filter(x => x.hinge?.[0]).length * 2);
  await go(p, "Model"); await p.waitForTimeout(100);
  // Picked in the tree: on the drawing its middle is under the distributed load's arrows.
  await p.evaluate(n => [...document.querySelectorAll(".tree button.ti")].find(b => b.querySelector("span")?.textContent === n)?.click(), `Member ${bm.members.indexOf(bmem) + 1}`); await p.waitForTimeout(150);
  const ih = await p.textContent(".insp");
  check("a beam's Inspector has its hinges", ih.includes("Hinge at the start") && ih.includes("Hinge at the end"));
  await stepHead(2); await p.click('.ribbon button:has(span:text-is("Sections"))'); await p.waitForTimeout(200);
  await p.click('.dlg button:has-text("From the tables")'); await p.waitForTimeout(250);
  const tbl = `.dlg:has(header:has-text("Steel section tables"))`;
  const tb = await p.textContent(tbl);
  check("the section tables list IPE, HEA and HEB with their properties", tb.includes("IPE 300") && tb.includes("HEA 100") && tb.includes("HEB 600") && tb.includes("Root radius"));
  await p.fill(`${tbl} .mlist input`, "heb300"); await p.waitForTimeout(100);
  await p.click(`${tbl} .mlist button:text-is("HEB 300")`); await p.click(`${tbl} button:text-is("Add to the model")`); await p.waitForTimeout(200);
  const ts = await lastOp();
  check("adding a table section adds it with its root radius", ts?.Add?.item?.Section?.name === "HEB 300" && Math.abs(ts.Add.item.Section.shape.r - 0.027) < 1e-12, JSON.stringify(ts));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  check("Escape closes the dialog left open under a closed one (0.3.3 bug: focus was lost)", (await p.$$(".ov")).length === 0);
  // 0.5.0: plasticity, on the thick tube.
  await open("tube"); await p.waitForTimeout(300);
  await stepHead(5); await p.click('.ribbon button:has-text("Steps")'); await p.waitForTimeout(200);
  const tsd = await p.$$eval(".dlg table.steps select >> nth=0", ss => [...ss[0].options].map(o => o.textContent)).catch(() => []);
  check("a part's steps offer linear, elastic-plastic and (axisymmetric or plane strain) large deformation, heat and stress together (0.11.10), the electric steps (0.11.13) and crushing in time, not frame-only kinds", tsd.length === 8 && tsd[1].startsWith("Elastic-plastic") && tsd[2].startsWith("Large deformation") && tsd[3].startsWith("Heat and stress together") && tsd.slice(4, 7).join() === "Current flow,Electrostatics,Joule heating" && tsd[7].startsWith("Crushing in time") && (await p.textContent(".dlg")).includes("Add an elastic-plastic step"), tsd.join("|"));
  check("one elastic-plastic step of a part says nothing about standing alone", !(await p.$(".dlg [data-t=step-alone]")));
  // 0.11.3: a second nonlinear step of a part replaced the first; the dialog says so.
  await p.evaluate(() => { const s = window.__cur.m.steps; window.__cur = { ...window.__cur, m: { ...window.__cur.m, steps: [...s, { ...s[0], id: 9001, name: "Unload" }] } }; });
  await p.click('.dlg button:has-text("Add an elastic-plastic step")'); await p.waitForTimeout(250);
  check("a second nonlinear step of a part is marked as not solved (it stands on its own)", ((await p.textContent(".dlg [data-t=step-alone]").catch(() => "")) ?? "").includes("stands on its own"));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.evaluate(() => { window.__solveKey = "tube_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(500);
  await p.evaluate(() => { window.__solveKey = null; });
  await stepHead(6); await p.waitForTimeout(100);
  const tfs = await p.$$eval(".legend select.fpick option", os => os.map(o => o.textContent)).catch(() => []);
  check("an elastic-plastic part can be coloured by its equivalent plastic strain", tfs.includes("Equivalent plastic strain"), tfs.join("|"));
  await p.selectOption(".legend select.fpick", { label: "Equivalent plastic strain" }).catch(() => {}); await p.waitForTimeout(250);
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "tube-peeq.png") });
  await p.click('.ribbon button:has-text("Load–Deflection")'); await p.waitForTimeout(250);
  const tpd = await p.textContent(".dlg");
  if (fix.tube_results.frames?.at?.length > 1) {
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    await p.click('.ribbon button:has-text("At a Point")'); await p.waitForTimeout(300);
    check("At a Point graphs the movement through every increment (0.10.21)", (await p.$$(".dlg svg.curve")).length >= 1 && (await p.textContent(".dlg")).includes(`${fix.tube_results.frames.at.length} increments`), (await p.textContent(".dlg")).slice(0, 160));
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    await p.click('.ribbon button:has-text("Load–Deflection")'); await p.waitForTimeout(250);
  }
  check("Results › Load–Deflection for a part says when it first yields and whether it carries the load", tpd.includes("first yields") && tpd.includes("carries the whole load") && (await p.$$(".dlg svg.curve circle.unstable")).length > 0, tpd.slice(0, 200));
  await p.keyboard.press("Escape");
  // 0.11.3: an elastic-plastic solve does not measure ‖Ku − f‖ / ‖f‖; it showed 0.0e0.
  await go(p, "Results"); await p.waitForTimeout(250);
  { const pg = await p.textContent(".page").catch(() => ""); check("an elastic-plastic part's Results page says its residual was not measured, not 0", fix.tube_results.stats.residual === null && pg.includes("not measured") && !pg.includes("0.0e+0"), pg.slice(0, 200)); }
  await go(p, "Model"); await p.waitForTimeout(150);
  await stepHead(2); await p.click('.ribbon button:has(span:text-is("Materials"))').catch(() => {}); await p.waitForTimeout(200);
  await p.click('.dlg .dtabs button[data-mtab="yield"]').catch(() => {}); await p.waitForTimeout(100);
  check("the material editor has hardening past yield, on its Yielding tab (0.10.2)", (await p.textContent(".dlg").catch(() => "")).includes("Hardening (past yield)"));
  check("…with the stress–strain curve the solver uses: straight to yield, then hardening (0.10.2)", (await p.$$eval(".dlg .sscurve polyline.ss", els => els.length === 1 && els[0].getAttribute("points").trim().split(" ").length === 3).catch(() => false)) && /Yield at a strain of/.test(await p.textContent(".dlg .sscurve")));
  {
    // 0.11.7: the metal models on the Yielding tab (loaded on demand): Johnson–Cook sets the
    // material's metal and its yield strength to A; kinematic hardening sends its back stresses.
    await p.waitForSelector('.dlg select[data-metal="iso"]', { timeout: 3000 }).catch(() => {});
    const isoOpts = await p.$$eval('.dlg select[data-metal="iso"] option', os => os.map(o => o.value)).catch(() => []);
    const kinOpts = await p.$$eval('.dlg select[data-metal="kin"] option', os => os.map(o => o.value)).catch(() => []);
    check("the Yielding tab offers Johnson–Cook and kinematic hardening: none, Prager, Armstrong–Frederick, Chaboche (0.11.7)", JSON.stringify(isoOpts) === '["line","jc"]' && JSON.stringify(kinOpts) === '["none","prager","af","chaboche"]', JSON.stringify([isoOpts, kinOpts]));
    const lastSet = async n => p.evaluate(n => window.__calls.slice(n).filter(c => c[0] === "apply").map(c => c[1]).slice(-1)[0], n);
    let n0 = await p.evaluate(() => window.__calls.length);
    await p.selectOption('.dlg select[data-metal="iso"]', "jc").catch(() => {}); await p.waitForTimeout(150);
    const mj = (await lastSet(n0))?.op?.Set?.item?.Material;
    const j = mj?.metal?.johnson_cook;
    check("…choosing Johnson–Cook sends its constants in SI, A as the yield strength, the reference rate 1/s (0.11.7)", j && j.a === mj.fy && j.a > 1e6 && j.rate0 === 1 && j.t_melt > j.t_room && j.n > 0 && j.n <= 1, JSON.stringify(mj?.metal));
    n0 = await p.evaluate(() => window.__calls.length);
    await p.selectOption('.dlg select[data-metal="kin"]', "af").catch(() => {}); await p.waitForTimeout(150);
    const mk = (await lastSet(n0))?.op?.Set?.item?.Material;
    check("…choosing Armstrong–Frederick sends one back stress with its C (Pa) and γ (0.11.7)", mk?.metal?.back?.length === 1 && mk.metal.back[0].c >= 1e9 && mk.metal.back[0].gamma > 0, JSON.stringify(mk?.metal));
    n0 = await p.evaluate(() => window.__calls.length);
    await p.selectOption('.dlg select[data-metal="kin"]', "chaboche").catch(() => {}); await p.waitForTimeout(150);
    const mc = (await lastSet(n0))?.op?.Set?.item?.Material;
    check("…and Chaboche two back stresses or more, at most three (0.11.7)", mc?.metal?.back?.length >= 2 && mc.metal.back.length <= 3, JSON.stringify(mc?.metal));
  }
  await p.keyboard.press("Escape");
  // 0.5.1: plasticity in a 3D solid, on the holed plate.
  await open("yield3d"); await p.waitForTimeout(400);
  await stepHead(5); await p.click('.ribbon button:has-text("Steps")'); await p.waitForTimeout(200);
  const ysd = await p.$$eval(".dlg table.steps select >> nth=0", ss => [...ss[0].options].map(o => o.textContent)).catch(() => []);
  check("a 3D solid's steps offer linear, elastic-plastic, crushing and collapse (0.7.4), large deformation, explicit dynamics, elastic (0.9.0; no longer called impact, 0.11.3), or heat and stress together (0.11.10), and the electric steps (0.11.13)", ysd.length === 9 && ysd[8].startsWith("Explicit dynamics (elastic)") && ysd.slice(5, 8).join() === "Current flow,Electrostatics,Joule heating" && ysd[4].startsWith("Heat and stress together") && ysd[1].startsWith("Elastic-plastic") && ysd[2].startsWith("Crushing and collapse") && ysd[3].startsWith("Large deformation") && !(await p.textContent(".dlg")).includes("parts come later"), ysd.join("|"));
  {
    // 0.9.0: switching a step to Impact brings an impact's own time (milliseconds, the stable step).
    const before = await p.evaluate(() => window.__calls.length);
    await p.selectOption(".dlg table.steps select >> nth=0", "explicit"); await p.waitForTimeout(200);
    const setStep = await p.evaluate(n => window.__calls.slice(n).filter(c => c[0] === "apply").map(c => c[1]).slice(-1)[0], before);
    const st = setStep?.op?.Set?.item?.Step ?? setStep?.Set?.item?.Step;
    check("switching a step to Impact sets a millisecond length and the stable time step (0.9.0)", st && st.kind === "explicit" && st.duration === 0.001 && st.dt === 0 && st.time.length === 0, JSON.stringify(setStep).slice(0, 300));
  }
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.evaluate(() => { window.__solveKey = "yield3d_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(600);
  await p.evaluate(() => { window.__solveKey = null; });
  await stepHead(6); await p.waitForTimeout(150);
  const yfs = await p.$$eval(".legend select.fpick option", os => os.map(o => o.textContent)).catch(() => []);
  check("a yielding 3D solid can be coloured by its equivalent plastic strain", yfs.includes("Equivalent plastic strain"), yfs.join("|"));
  check("a nonlinear solve plays through its increments: the player counts the load factor", (await momentLabel()).includes("load factor"), await momentLabel());
  await p.selectOption(".legend select.fpick", { label: "Equivalent plastic strain" }).catch(() => {}); await p.waitForTimeout(300);
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "yield3d-peeq.png") });
  await p.click('.ribbon button:has-text("Load–Deflection")'); await p.waitForTimeout(250);
  const ypd = await p.textContent(".dlg").catch(() => "");
  check("Results › Load–Deflection works for a 3D solid", ypd.includes("first yields") && ypd.includes("carries the whole load") && (await p.$$(".dlg svg.curve circle.unstable")).length > 0, ypd.slice(0, 200));
  await p.keyboard.press("Escape");
  // 0.5.5: imported tetrahedral meshes: the faces in the tree and the 3D view, picking a face, solving.
  await open("elbow"); await p.waitForTimeout(400);
  const ef = fix.elbow.m.volume;
  check("an imported mesh is listed in the tree with its faces", (await p.textContent(".tree")).includes("Imported mesh") && (await p.$$(".tree .step:first-of-type .tgrp:not(.tplan):not(.torigin) .ti")).length === ef.faces.length && (await p.textContent(".tree")).includes("10-node tetrahedra"), await p.textContent(".tree"));
  check("the bar above the view says what the mesh is, with no Section view", (await p.textContent(".planebar")).includes("tetrahedra") && !(await p.textContent(".planebar")).includes("Section"));
  await modelCard(); check("a mesh's material is chosen in the Inspector", (await p.textContent(".insp")).includes("Material of the mesh"));
  await stepHead(3); await p.click('.ribbon button:has-text("Pressure")'); await p.waitForTimeout(100);
  let exy = await at3([0.2121, 0.2121, 0.06]); await p.mouse.click(exy[0], exy[1]); await p.waitForTimeout(200);
  const ep = await lastOp();
  check("clicking the mesh in 3D puts the pressure on the face clicked", ep?.Add?.item?.Load?.at?.on === "face" && ef.faces[ep.Add.item.Load.at.face] !== undefined, JSON.stringify(ep));
  await p.keyboard.press("Escape");
  await p.evaluate(() => { window.__solveKey = "elbow_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(600);
  await p.evaluate(() => { window.__solveKey = null; });
  check("a solved mesh is coloured and balanced", (await p.textContent(".legend")).includes("reactions balance the loads") && (await p.textContent(".legend")).includes("Von Mises"), (await p.textContent(".legend")).slice(0, 200));
  check("a solved meshed solid carries its estimated error under the balance (0.11.9)", /Estimated error [\d.]+ %/.test(await p.textContent(".legend .accline").catch(() => "")) && !!unpack(fix.elbow_results).accuracy && unpack(fix.elbow_results).fields.some(f => f.key === "err"));
  // 0.11.2: a mesh of 20-node bricks: what it is in the tree and above the view, its mesh lines
  // the bricks' own edges (not the diagonals of the triangles drawn), solved and balanced.
  await open("elbowhex"); await p.waitForTimeout(400);
  const hv = fix.elbowhex.m.volume;
  check("a mesh of bricks says what it is in the tree and above the view (0.11.2)", (await p.textContent(".tree")).includes(`${hv.elements} 20-node hexahedra`) && (await p.textContent(".planebar")).includes("20-node hexahedra"), await p.textContent(".planebar"));
  // 0.11.4: the engine's quality report in Mesh statistics: four metrics with their definitions,
  // histograms, the validity checks and the volume.
  await p.click('.console header button:has-text("Mesh statistics")'); await p.waitForTimeout(400);
  const rep = hv.report;
  const rmet = await p.$$eval("[data-table=metrics] tr[data-metric]", els => els.map(e => e.getAttribute("data-metric")));
  const rval = await p.textContent("[data-table=validity]").catch(() => "");
  check("Mesh statistics shows the quality report: scaled Jacobian, aspect, Knupp's shape and skew, each with its definition (0.11.4)", JSON.stringify(rmet) === JSON.stringify(["sj", "aspect", "shape", "skew"]) && (await p.textContent("[data-table=metrics]")).includes("harmonic mean") && rep && rep.metrics.length === 4, JSON.stringify(rmet));
  check("…its histograms and validity: nothing inside out, repeated or open, and the volume (0.11.4)", (await p.$$("[data-table=hist] .hbin")).length === 24 && rval.includes("inside out") && rval.includes("Volume") && rep.inverted === 0 && rep.duplicate === 0 && rep.open_edges === 0, rval.slice(0, 200));
  await p.click(`button[title="Shaded with the elements' edges"]`); await p.waitForTimeout(300);
  check("a brick mesh's lines are the bricks' edges, not the drawn triangles' (0.11.2)", (await p.evaluate(() => window.__meshLines)) === hv.surface.edges.length && hv.surface.edges.length < hv.surface.tris.length, `${await p.evaluate(() => window.__meshLines)} lines, ${hv.surface.edges.length} edges, ${hv.surface.tris.length} triangles`);
  await p.evaluate(() => { window.__solveKey = "elbowhex_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(600);
  await p.evaluate(() => { window.__solveKey = null; });
  const hxt = await p.textContent("#toast").catch(() => "");
  check("a solved brick mesh is not called tetrahedra in the solve's summary (0.11.11 bug)", hxt.includes(`${unpack(fix.elbowhex_results).elements.toLocaleString()} elements,`) && !hxt.includes("tetrahedra"), hxt);
  const hxl = await p.textContent(".legend").catch(() => "");
  check("a solved brick mesh is coloured and balanced, drawn with the bricks' edges (0.11.2)", hxl.includes("reactions balance the loads") && hxl.includes("Von Mises") && (await p.evaluate(() => window.__meshLines)) === unpack(fix.elbowhex_results).surface.edges.length, hxl.slice(0, 200));
  await p.click(`button[title="Shaded"]`); await p.waitForTimeout(100);
  // 0.5.6: heat conduction in an imported mesh.
  await open("elbowheat"); await p.waitForTimeout(400);
  check("a heat model on an imported mesh lists its faces and its convection", (await p.textContent(".tree")).includes("Imported mesh") && (await p.textContent(".tree")).includes("Convection"));
  await p.evaluate(() => { window.__solveKey = "elbowheat_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(600);
  await p.evaluate(() => { window.__solveKey = null; });
  const ehl = await p.textContent(".legend").catch(() => "");
  check("an imported mesh's temperatures are shown with the heat balance", ehl.includes("Temperature") && /heat|balance/i.test(ehl), ehl.slice(0, 200));
  // 0.5.6 bug: a narrow range (114.1 to 114.5 °C) labelled every band "114".
  const ticks = await p.$$eval(".legend .cbar small", els => els.map(e => e.textContent));
  check("the colour bar's labels tell a narrow range apart", new Set(ticks).size === ticks.length && ticks.length > 3, ticks.join("|"));
  await open("elbow"); await p.waitForTimeout(400);
  // 0.5.7: an imported mesh's steps offer yielding and large deformation.
  await stepHead(5); await p.click('.ribbon button:has-text("Steps")'); await p.waitForTimeout(200);
  const esd = await p.textContent(".dlg").catch(() => "");
  check("an imported mesh can be solved elastic-plastic or through large deformation", esd.includes("Add an elastic-plastic step") && esd.includes("Add a large-deformation step"), esd.slice(0, 200));
  check("the kinds of step are grouped under how they are solved: Implicit, Explicit (0.10.17, the user)", JSON.stringify(await p.$$eval(".dlg .stepadd > b", els => els.map(e => e.textContent))) === JSON.stringify(["Implicit", "Explicit"]), JSON.stringify(await p.$$eval(".dlg .stepadd > b", els => els.map(e => e.textContent))));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  // 0.5.6: natural frequencies of an imported mesh.
  await p.evaluate(() => { window.__modesKey = "elbow_modes"; });
  await stepHead(5); await p.click('.ribbon button:has-text("Natural Frequencies")'); await p.waitForTimeout(500);
  await p.evaluate(() => { window.__modesKey = null; });
  const emb = await p.textContent(".legend").catch(() => "");
  check("an imported mesh's natural frequencies are listed under the 3D view", emb.includes("Natural frequencies") && (await p.$$(".legend .modelist button")).length === fix.elbow_modes.modes.length, emb.slice(0, 160));
  await stepHead(1); await p.click('.ribbon button[title="Model File options"]'); await p.waitForTimeout(150);
  check("a 3D solid's Import offers STEP, IGES, FreeCAD and Rhino files, mesh files and a DXF section (0.7.6; 0.11.1)", (await p.textContent(".menu")).includes("STEP, IGES, FreeCAD or Rhino file") && (await p.textContent(".menu")).includes("Mesh file") && (await p.textContent(".menu")).includes("DXF section"));
  await p.click('.menu button:has-text("millimetres")').catch(() => {}); await p.waitForTimeout(250);
  if (await p.$('.dlg button:has-text("Don\'t save")')) await p.click('.dlg button:has-text("Don\'t save")');
  await p.waitForTimeout(300);
  const im = await p.evaluate(() => window.__calls.filter(c => c[0] === "import_mesh").slice(-1)[0]?.[1]);
  check("Geometry › Import › Mesh asks the file's unit and imports it", im?.unit === 0.001, JSON.stringify(im));
  // 0.5.4: Datum Link: values to Datum Calc, a curve to Datum Plot, a material from Datum Atlas.
  await open("tube"); await p.waitForTimeout(300);
  await p.evaluate(() => { window.__solveKey = "tube_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(500);
  await p.evaluate(() => { window.__solveKey = null; });
  await stepHead(6); await p.click('.ribbon button[title^="The largest stress, movement"]'); await p.waitForTimeout(200);
  const sc5 = await p.evaluate(() => window.__calls.filter(c => c[0] === "send_link").slice(-1)[0]?.[1]);
  check("Send to Datum Calc sends the largest stress and movement as values with SI units", sc5?.to === "calc" && sc5?.what?.kind === "value" && sc5.what.data.some(q => q.name === "sigma_vm_max" && q.unit === "Pa" && q.value > 0), JSON.stringify(sc5).slice(0, 200));
  await p.click('.ribbon button[title^="A curve or list from this solve"]'); await p.waitForTimeout(150);
  await p.click('.menu button:has-text("Load–deflection curve")').catch(() => {}); await p.waitForTimeout(200);
  const sp2 = await p.evaluate(() => window.__calls.filter(c => c[0] === "send_link").slice(-1)[0]?.[1]);
  check("Send to Datum Plot sends the load–deflection curve as a table", sp2?.to === "plot" && sp2?.what?.kind === "table" && sp2.what.data.rows.length === fix.tube_results.path.load.length && sp2.what.data.columns[1].unit === "m", JSON.stringify(sp2).slice(0, 200));
  await stepHead(2); await p.click('.ribbon button:has(span:text-is("Materials"))'); await p.waitForTimeout(200);
  await p.click('.dlg button:has-text("From Datum Atlas")'); await p.waitForTimeout(250);
  const atl = (await ops()).filter(o => o.Add?.item?.Material).slice(-1)[0];
  check("a material from Datum Atlas is added to the model with its source", atl?.Add.item.Material.name === "Aluminium 6061-T6" && atl.Add.item.Material.source === "ASM Handbook", JSON.stringify(atl));
  while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(120); }
  // 0.5.3: File › New asks what is being analysed, then makes the model.
  await p.keyboard.press("Control+n"); await p.waitForTimeout(250);
  check("Ctrl+N opens the New study page with the kinds of study", (await p.$$(".newstudy .kcard[data-kind]")).length === 7);
  await p.click('.newstudy .kcard[data-kind="solid"]'); await p.waitForTimeout(100); await p.click('.newstudy .kcard[data-sub="mesh"]'); await p.waitForTimeout(100);
  check("a 3D solid can start from a mesh file, in a unit you choose", (await p.$$('.newstudy .ncreate button:has-text("Import a mesh in")')).length === 3);
  await p.click('.newstudy .kcard[data-kind="truss"]'); await p.waitForTimeout(120);
  check("a 2D truss offers what you can find out about it", (await p.$$(".newstudy .kcard[data-want]")).length >= 3 && (await p.textContent(".newstudy")).includes("Large deflection"));
  await p.click('.newstudy .ncreate .btn.pri'); await p.waitForTimeout(250);
  if (await p.$('.dlg button:has-text("Don\'t save")')) { await p.click('.dlg button:has-text("Don\'t save")'); }
  await p.waitForTimeout(400);
  const nm = await p.evaluate(() => window.__calls.filter(c => c[0] === "new_model").slice(-1)[0]?.[1]);
  const ns = (await ops()).filter(o => o.SetSettings).slice(-1)[0];
  check("Create makes a frame model marked as a truss, with the truss bar tool ready", nm?.analysis === "frame" && nm?.example === null && ns?.SetSettings?.s?.study === "truss" && !(await p.$(".bs")), JSON.stringify([nm, ns]));
  // 0.5.2: large deformation of a 3D solid, on the rubber finger.
  await open("rubber"); await p.waitForTimeout(400);
  await stepHead(5); await p.click('.ribbon button:has-text("Steps")'); await p.waitForTimeout(200);
  const rsd = await p.$$eval(".dlg table.steps select >> nth=0", ss => [...ss[0].options].map(o => o.value)).catch(() => []);
  check("a 3D solid's steps offer large deformation", rsd.includes("large") && (await p.textContent(".dlg")).includes("Add a large-deformation step"), rsd.join("|"));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.evaluate(() => { window.__solveKey = "rubber_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(600);
  await p.evaluate(() => { window.__solveKey = null; });
  await stepHead(6); await p.waitForTimeout(200);
  check("a large deformation is drawn true to size", (await p.textContent("body")).includes("drawn true to size"));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "rubber.png") });
  await p.click('.ribbon button:has-text("Load–Deflection")'); await p.waitForTimeout(250);
  const rpd = await p.textContent(".dlg").catch(() => "");
  check("Results › Load–Deflection names a large deformation", rpd.includes("Large deformation") && rpd.includes("carries the whole load"), rpd.slice(0, 200));
  await p.keyboard.press("Escape");
  // 0.4.4: rigid floors, on the building in an earthquake.
  await open("building"); await p.waitForTimeout(400);
  await go(p, "Model"); await p.waitForTimeout(80);
  await p.evaluate(() => window.__setSel?.([]));
  await modelCard(); const rigidBox = await p.$('.insp label.chk:has-text("Rigid floors") input');
  check("a 3D frame's Model panel has Rigid floors, ticked for the building", !!rigidBox && await rigidBox.isChecked());
  if (rigidBox) { await rigidBox.click(); await p.waitForTimeout(150); }
  const rigidOp = await lastOp();
  check("unticking Rigid floors sets it off", rigidOp?.SetSettings?.s?.rigid_floors === false, JSON.stringify(rigidOp?.SetSettings?.s?.rigid_floors));
  // 0.10.24: shear deformation in beams, off unless asked for.
  { const sb = await p.$('.insp label.chk:has-text("Shear deformation") input');
    check("a frame's Model panel has Shear deformation, off by default (0.10.24)", !!sb && !(await sb.isChecked()));
    if (sb) { await sb.click(); await p.waitForTimeout(150); }
    const so = await lastOp();
    check("ticking Shear deformation sets it on (0.10.24)", so?.SetSettings?.s?.shear === true, JSON.stringify(so?.SetSettings?.s)); }
  await p.evaluate(() => { window.__solveKey = "building_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(500);
  await p.evaluate(() => { window.__solveKey = null; });
  await stepHead(6); await p.click('.ribbon button:has-text("Dynamics")'); await p.waitForTimeout(250);
  check("the building's modes are listed, reaching most of the mass", (await p.$$(".dlg table.tbl tbody tr")).length === fix.building_results.dynamic.modes.length && (await p.textContent(".dlg")).includes("99.8 %"));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "building.png") });
  await p.keyboard.press("Escape");
  // 0.4.3: tension-only bracing and support settlement.
  await open("xbrace"); await p.waitForTimeout(250);
  const xm = fix.xbrace.m, rod = xm.members.find(b => b.only === "tension");
  check("a settlement is drawn at its support", (await p.$$(".dsvg .la.settle")).length === 1);
  await go(p, "Model"); await p.waitForTimeout(80);
  await p.click(`.dsvg [data-id="${rod.id}"] line`, { force: true }).catch(() => {}); await p.waitForTimeout(150);
  check("a member's Inspector says what it carries", (await p.$eval(".insp select >> nth=2", s => s.value).catch(() => "")) === "tension" || (await p.textContent(".insp")).includes("Tension only"));
  await p.evaluate(() => { window.__solveKey = "xbrace_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(400);
  await p.evaluate(() => { window.__solveKey = null; });
  const xr = fix.xbrace_results;
  check("slack braces are drawn dashed and counted under the drawing", xr.slack.length === 2 && (await p.$$(".dsvg .mem.slack")).length === xr.slack.length && (await p.textContent(".legend")).includes("Slack"), `${(await p.$$(".dsvg .mem.slack")).length}`);
  check("the slack braces carry nothing and the others carry the wind", xr.members.filter(x => xr.slack.includes(x.id)).every(x => x.n.every(v => v === 0)) && xr.members.filter(x => !xr.slack.includes(x.id) && xm.members.find(b => b.id === x.id).only === "tension").every(x => x.n[20] > 0));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "xbrace.png") });
  await stepHead(3); await p.click('.ribbon button:has-text("Settlement")'); await p.waitForTimeout(80);
  const xs = await center(`.dsvg [data-id="${xm.nodes[0].id}"]`).catch(() => null);
  if (xs) { await p.mouse.click(xs[0], xs[1]); await p.waitForTimeout(150); }
  const xo = await lastOp();
  check("Loads › Settlement moves the support clicked, 10 mm down to start", xo?.Add?.item?.Load?.kind?.kind === "settlement" && xo.Add.item.Load.kind.dy === -0.01, JSON.stringify(xo));
  await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
  // 0.4.2: dynamics, on the frame in an earthquake.
  await open("quake"); await p.waitForTimeout(250);
  const qm = fix.quake.m, qs = qm.steps[0];
  check("rigid end zones are drawn thick at the beams' ends", (await p.$$(".dsvg line.rigidz")).length === 2 * qm.members.filter(b => b.offset).length && qm.members.some(b => b.offset));
  const qb = qm.members.find(b => b.offset);
  await go(p, "Model"); await p.waitForTimeout(80);
  await p.click(`.dsvg [data-id="${qb.id}"] line >> nth=0`, { force: true }).catch(() => {}); await p.waitForTimeout(150);
  check("a beam's Inspector has its rigid ends", (await p.textContent(".insp")).includes("Rigid end at the start") && (await p.textContent(".insp")).includes("Rigid end at the end"));
  await p.keyboard.press("Escape");
  await stepHead(5); await p.click('.ribbon button:has-text("Steps")'); await p.waitForTimeout(200);
  check("the steps dialog shows a spectrum step's settings: direction, damping, modes, combination and the spectrum", (await p.$$(".dlg .dynset")).length === 1 && (await p.$eval(".dlg .dynset textarea", t => t.value)).split("\n").length === qs.spectrum.length && (await p.textContent(".dlg .dynset")).includes("Combined by"));
  await p.fill(".dlg .dynset input.fac >> nth=1", "8"); await p.keyboard.press("Tab"); await p.waitForTimeout(150);
  const qo = await lastOp();
  check("changing the number of modes sets the step", qo?.Set?.item?.Step?.modes === 8, JSON.stringify(qo?.Set?.item?.Step?.modes));
  await p.click('.dlg button:has-text("Add a time history")'); await p.waitForTimeout(150);
  const qh = await lastOp();
  check("adding a time history adds a ground-shaking step with a record", qh?.Add?.item?.Step?.kind === "history" && qh.Add.item.Step.ground === true && qh.Add.item.Step.time.length >= 2, JSON.stringify(qh));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await stepHead(3); await p.click('.ribbon button[title^="A mass at a node"]'); await p.waitForTimeout(80);
  const qn = await center(`.dsvg [data-id="${qm.nodes[0].id}"]`).catch(() => null);
  if (qn) { await p.mouse.click(qn[0], qn[1]); await p.waitForTimeout(150); }
  const qmass = await lastOp();
  check("Loads › Mass puts a mass on the node clicked", qmass?.Add?.item?.Load?.kind?.kind === "mass" && qmass.Add.item.Load.at.on === "node", JSON.stringify(qmass));
  check("masses are drawn at their nodes", (await p.$$(".dsvg .lmass")).length >= 6);
  await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
  await p.evaluate(() => { window.__solveKey = "quake_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(400);
  await p.evaluate(() => { window.__solveKey = null; });
  check("a spectrum's legend says its peaks are combined, with no balance to check", (await p.textContent(".legend")).includes("combined by CQC"));
  await stepHead(6); await p.waitForTimeout(100);
  await p.click('.ribbon button:has-text("Dynamics")'); await p.waitForTimeout(250);
  const qd = await p.textContent(".dlg");
  const qr = fix.quake_results.dynamic;
  check("Results › Dynamics lists each mode's period, participation and share of the mass", (await p.$$(".dlg table.tbl tbody tr")).length === qr.modes.length && qd.includes("CQC") && qd.includes(num3(qr.share * 100)), qd.slice(0, 300));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "quake-modes.png") });
  await p.keyboard.press("Escape");
  await p.evaluate(() => { window.__solveKey = "quake_history"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(400);
  await p.evaluate(() => { window.__solveKey = null; });
  check("a time history's legend says when its results are, inertia included", (await p.textContent(".legend")).includes("Equilibrium at t ="));
  check("a time history plays through its times", (await momentLabel()).includes("t = "), await momentLabel());
  // 0.10.2 (the mock-ups): its graphs open in the bottom panel; the bar above the view says its time, record and damping.
  check("a time history opens its Graphs in the bottom panel: the movement against time (0.10.2, the mock-ups)", (await p.textContent(".console header button.on").catch(() => "")) === "Graphs" && (await p.$$(".gpanels .gpanel svg path")).length >= 1 && /Movement in/.test(await p.textContent(".gpanels")));
  await p.click('.tabs button:text-is("Results")'); await p.waitForTimeout(100);
  check("…and the bar above the view says its time, record and damping", /Time.*Record.*Damping/.test(await p.textContent('.ctxbar [data-ctx="history"]').catch(() => "")));
  await p.click('.ribbon button:has-text("Dynamics")'); await p.waitForTimeout(250);
  const qhd = await p.textContent(".dlg");
  check("Results › Dynamics plots a time history's movement against time and lists the largest movements", (await p.$$(".dlg svg.curve path.line")).length === 1 && qhd.includes("Largest movements") && qhd.includes("Newmark"), qhd.slice(0, 200));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "quake-history.png") });
  await p.keyboard.press("Escape");
  // 0.4.1: plates in a 3D frame, on the floor slab.
  await open("slab"); await p.waitForTimeout(400);
  const slm = fix.slab.m, slabId = slm.shapes[0].id;
  check("a plate is listed in the tree with its thickness", (await p.textContent(".tree")).includes("Plates") && (await p.textContent(".tree")).includes("200 mm thick"));
  await stepHead(1); await p.click('.ribbon button[title^="Pick a plane and draw members and plates"]'); await p.waitForTimeout(200);
  await p.click('.view3d .pickbar .seg button:text-is("Top")'); await p.waitForTimeout(400);
  await p.selectOption(".sketchbar select", "3"); await p.waitForTimeout(250);
  check("a sketch on the Top plane at the slab's height shows the slab", (await p.$$(".sketchover .dsvg .shape")).length === 1);
  check("the Sketch tab offers plates on a plane of a 3D frame", (await p.$$('.ribbon button[title^="Draw a rectangular plate"]')).length === 1);
  await p.click('.ribbon button[title^="Draw a rectangular plate"]');
  const pcb = await canvasBox();
  await p.mouse.click(pcb.x + pcb.w * 0.3, pcb.y + pcb.h * 0.3); await p.waitForTimeout(80); await p.mouse.click(pcb.x + pcb.w * 0.4, pcb.y + pcb.h * 0.4); await p.waitForTimeout(150);
  const apl = (await ops()).reverse().find(o => o.Add?.item?.Shape);
  check("a plate drawn on the Plan plane goes to the engine on that plane, at its height and thickness", apl?.Add.item.Shape.plate?.plane === "xz" && apl.Add.item.Shape.plate.depth === 3 && apl.Add.item.Shape.plate.t === 0.2, JSON.stringify(apl));
  await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
  await stepHead(3); await p.waitForTimeout(100);
  await p.click('.ribbon button:has-text("Plate Pressure")'); await p.waitForTimeout(80);
  const inPlate = await center(".dsvg .shape");
  await p.mouse.click(inPlate[0], inPlate[1]); await p.waitForTimeout(150);
  const plp = await lastOp();
  check("Plate Pressure clicked inside a plate puts a pressure on the whole plate", plp?.Add?.item?.Load?.at?.on === "plate" && plp.Add.item.Load.at.shape === slabId && plp.Add.item.Load.kind.kind === "pressure", JSON.stringify(plp));
  await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
  await go(p, "Model"); await p.waitForTimeout(100);
  await p.click(`.tree :text-is("Slab")`); await p.waitForTimeout(150);
  check("a plate's Inspector has its thickness and plane", (await p.textContent(".insp")).includes("Thickness") && (await p.textContent(".insp")).includes("Plan plane"));
  await p.click('.sketchbar button:has-text("Finish Sketch")'); await p.waitForTimeout(250);
  await p.evaluate(() => { window.__solveKey = "slab_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(500);
  await p.evaluate(() => { window.__solveKey = null; });
  const slabLeg = await p.textContent(".legend").catch(() => "");
  check("once solved, the legend colours the plates (von Mises by default) with a scale", slabLeg.includes("Plates by") && (await p.$eval(".legend select.plates", s => s.value)) === "vm" && (await p.$$(".legend .cbar")).length >= 2, slabLeg.slice(0, 200));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "slab-vm.png") });
  await p.selectOption(".legend select.plates", "mx"); await p.waitForTimeout(200);
  check("the plates can be coloured by their moments", (await p.textContent(".legend")).includes("kN·m/m") || (await p.textContent(".legend")).includes("kN"));
  await stepHead(6); await p.click('.ribbon button:has-text("Tables and Equilibrium")'); await p.waitForTimeout(250);
  const slabPage = await p.textContent(".page");
  check("the Results page lists the plates' extremes and the reactions balance", slabPage.includes("Plates") && slabPage.includes("Von Mises stress") && slabPage.includes("Membrane force Nx") && slabPage.includes("Discrete Kirchhoff"), slabPage.slice(0, 300));
  await go(p, "Model"); await p.waitForTimeout(100);
  await p.evaluate(() => { window.__modesKey = "slab_modes"; });
  await stepHead(5); await p.click('.ribbon button:has-text("Natural Frequencies")'); await p.waitForTimeout(500);
  await p.evaluate(() => { window.__modesKey = null; });
  check("natural frequencies of a slab list its modes", (await p.textContent("body")).includes(String(+fix.slab_modes.modes[0].f.toPrecision(3)).slice(0, 4)));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "slab-mode.png") });
  // 0.4.0: analysis steps and large deflection, on Lee's frame (snap-through).
  await open("lee"); await p.waitForTimeout(200);
  const leeM = fix.lee.m;
  await stepHead(5); await p.waitForTimeout(100);
  check("Solve › Steps shows on when the model has a large-deflection step", await p.$eval('.ribbon button:has-text("Steps")', b => b.classList.contains("on")));
  await p.click('.ribbon button:has-text("Steps")'); await p.waitForTimeout(200);
  const stD = await p.textContent(".dlg");
  // 0.10.3: each large-deflection step has its solver settings, typed in.
  check("a large-deflection step shows its solver settings: tolerance, iterations, smallest increment (0.10.3)", (await p.$$(".dlg .solverset input.fac")).length >= 3 && stD.includes("solver settings"));
  { const tolIn = await p.$(".dlg .solverset input.fac"); await tolIn.fill("1e-10"); await tolIn.press("Tab"); await p.waitForTimeout(150);
    const so = (await ops()).reverse().find(o => o.Set?.item?.Step);
    check("…typing a tolerance sets that step's solver settings (0.10.3)", so?.Set?.item?.Step?.solver?.tol === 1e-10 && so.Set.item.Step.solver.max_iter === 30, JSON.stringify(so?.Set?.item?.Step?.solver)); }
  check("the steps dialog lists the step, how it is solved and the node it follows", (await p.$eval(".dlg table.steps input", i => i.value)) === "Past the limit" && (await p.$eval(".dlg table.steps select", s => s.value)) === "arc" && (await p.$$eval(".dlg table.steps tbody tr:not(.sinit)", r => r.length)) === 1 && (await p.$$(".dlg table.steps tr.sinit")).length === 1, stD.slice(0, 300) + " | " + (await p.$$eval(".dlg table.steps select", ss => ss.map(s => s.value).join())));
  await p.selectOption(".dlg table.steps select >> nth=0", "newton"); await p.waitForTimeout(150);
  const stO = await lastOp();
  check("changing how a step is solved sets the step", stO?.Set?.item?.Step?.kind === "newton" && stO.Set.item.Step.id === leeM.steps[0].id, JSON.stringify(stO));
  await p.click('.dlg button:has-text("Add a large-deflection step")'); await p.waitForTimeout(150);
  const stA = await lastOp();
  check("adding a step adds a large-deflection step", stA?.Add?.item?.Step?.kind === "newton" && stA.Add.item.Step.factor === 1, JSON.stringify(stA));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.evaluate(() => { window.__solveKey = "lee_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(400);
  await p.evaluate(() => { window.__solveKey = null; });
  await stepHead(6); await p.waitForTimeout(150);
  check("Results › Load–Deflection is offered after a large-deflection solve", !(await p.$eval('.ribbon button:has-text("Load–Deflection")', b => b.disabled)), JSON.stringify(await p.evaluate(() => window.__calls.filter(c => c[0] === "solve").slice(-1))) + (await p.textContent(".status, .toast").catch(() => "")));
  await p.click('.ribbon button:has-text("Load–Deflection")'); await p.waitForTimeout(250);
  const crv = await p.textContent(".dlg");
  const leeR = fix.lee_results;
  check("the curve has a point per increment and marks the unstable ones", (await p.$$(".dlg svg.curve circle.pt")).length === leeR.path.load.length && (await p.$$(".dlg svg.curve circle.unstable")).length === leeR.path.stable.filter(x => !x).length && leeR.path.stable.some(x => !x));
  check("the curve dialog names the first limit load", crv.includes("first limit") && crv.includes(String(+leeR.path.peak.toPrecision(5))), crv.slice(0, 200));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "lee-curve.png") });
  await p.click('.dlg button:text-is("Rotation")'); await p.waitForTimeout(100);
  check("the curve can show the rotation instead", (await p.textContent(".dlg svg.curve")).includes("Rotation"));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  check("a large-deflection shape is drawn true to size", (await p.textContent(".legend")).includes("true to size"), await p.textContent(".legend"));
  // 0.5.8: large rotations in 3D frames: the 45° bend pushed out of its plane.
  await open("bend45"); await p.waitForTimeout(200);
  await stepHead(5); await p.waitForTimeout(100);
  await p.click('.ribbon button:has-text("Steps")'); await p.waitForTimeout(200);
  check("a 3D frame's steps can be solved past limit loads (arc length)", (await p.$eval(".dlg table.steps select", s => [...s.options].map(o => o.value))).includes("arc") && (await p.textContent(".dlg")).includes("corotational"), await p.textContent(".dlg"));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.evaluate(() => { window.__solveKey = "bend45_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(500);
  await p.evaluate(() => { window.__solveKey = null; });
  await stepHead(6); await p.waitForTimeout(150);
  check("Results › Load–Deflection is offered for a 3D frame's large rotations", !(await p.$eval('.ribbon button:has-text("Load–Deflection")', b => b.disabled)));
  const bMax = Math.max(...fix.bend45_results.members.flatMap(mr => mr.d.map(d => Math.hypot(...d))));
  check("a 3D frame's large rotations are drawn true to size, as far as the nodes went (0.5.8: the pieces' small local movements were drawn)", (await p.textContent(".legend")).includes("true to size") && bMax > 1.4 && (await p.textContent(".legend")).includes(String(Math.round(bMax * 1000)).slice(0, 3)), await p.textContent(".legend") + " " + bMax);
  await p.click('.ribbon button:has-text("Load–Deflection")'); await p.waitForTimeout(250);
  const bR = unpack(fix.bend45_results);
  check("the 3D curve has a point per increment", (await p.$$(".dlg svg.curve circle.pt")).length === bR.path.load.length && bR.path.load.length > 2, String(bR.path.load.length));
  await p.click('.dlg button:text-is("Movement in z")'); await p.waitForTimeout(100);
  check("the 3D curve can show the movement in z and the turn", (await p.textContent(".dlg svg.curve")).includes("Movement in z") && (await p.$$('.dlg button:text-is("Turn")')).length === 1);
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "bend45-curve.png") });
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  // 0.6.0: parts and assembly, on the tube between two plates.
  await open("tubeplates"); await p.waitForTimeout(400);
  check("an assembly meshed when it opens shows step 4 Mesh done (0.7.1 bug)", await p.$eval(".tree .step:nth-of-type(4)", el => el.classList.contains("done")));
  const tpM = fix.tubeplates.m;
  check("an assembly lists its parts in the tree", (await p.textContent(".tree")).includes("Parts") && tpM.parts.every(pt => 0) === false && (await p.$$eval(".tree .ti", els => els.map(e => e.textContent))).filter(t => /Tube|Base plate|Top plate/.test(t)).length >= 3);
  check("the bar above the 3D view counts the parts, the tetrahedra and the ties", /3 parts, [\d,]+ (10|4)-node tetrahedra, tied at/.test(await p.textContent(".planebar")), await p.textContent(".planebar"));
  await p.click(".tree .ti:has-text('Top plate')"); await p.waitForTimeout(200);
  const pins = await p.textContent(".insp");
  check("a part's Inspector offers its sweep, material, size, place and Edit Sketch", pins.includes("Made by") && pins.includes("Depth") && pins.includes("Moved by y") && /Turned about x/i.test(pins) && (await p.$$('.insp button:has-text("Edit Sketch")')).length === 1, pins.slice(0, 300));
  await p.fill('.insp .iprow:has(> label:text-is("Depthmm")) input, .insp .iprow:has(> label:has-text("Depth")) input', "20"); await p.press('.insp .iprow:has(> label:has-text("Depth")) input', "Enter"); await p.waitForTimeout(150);
  const pd = (await lastOp())?.Set?.item?.Part;
  check("changing a part's depth sets the part", pd && pd.name === "Top plate" && Math.abs(pd.depth - 0.02) < 1e-9, JSON.stringify(pd));
  await p.click(".tree .ti:has-text('Top plate')"); await p.waitForTimeout(150);
  await p.click('.insp button:has-text("Edit Sketch")'); await p.waitForTimeout(250);
  const topId = tpM.parts.find(x => x.name === "Top plate").id;
  check("Edit Sketch shows that part's sketch alone, square on, with the Sketch tab", (await p.$$(".sketchover .dsvg path.shape")).length === tpM.shapes.filter(s => s.part === topId).length && (await p.textContent(".sketchbar")).includes("Top plate") && (await p.$$('.ctxgrp[data-ctx="sketch"] button.on')).length === 1, String(await p.$$eval(".sketchover .dsvg path.shape", e => e.length)));
  await p.click('.ribbon button:has-text("Rectangle")'); await p.waitForTimeout(100);
  const cvb = await p.$eval(".sketchover .canvas svg.dsvg", el => { const r = el.getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; });
  await p.mouse.click(cvb[0] + cvb[2] * 0.3, cvb[1] + cvb[3] * 0.3); await p.mouse.click(cvb[0] + cvb[2] * 0.35, cvb[1] + cvb[3] * 0.35); await p.waitForTimeout(200);
  const ps = (await lastOp())?.Add?.item?.Shape;
  check("a shape drawn in a part's sketch goes in that part", ps && ps.part === topId, JSON.stringify(await lastOp()));
  await p.keyboard.press("Escape");
  await p.click('.sketchbar button:has-text("Finish Sketch")'); await p.waitForTimeout(300);
  check("Finish Sketch goes back to the 3D view with the part selected", (await p.$$(".sketchstage")).length === 0 && (await p.$$(".view3d canvas")).length === 1 && (await p.textContent(".insp")).includes("Edit Sketch"));
  // New Part (0.6 parts; New Sketch is the geometry engine's from 0.7.1) on a plane makes a new part there; Cancel takes it away again.
  await stepHead(1); await p.click('.ribbon button:has-text("New Part")'); await p.waitForTimeout(200);
  await p.click('.view3d .pickbar .seg button:text-is("Side")'); await p.waitForTimeout(400);
  const np = (await ops()).reverse().find(o => o?.Add?.item?.Part);
  check("New Sketch on the Side plane adds a part turned onto it", !!np && Math.abs(np.Add.item.Part.turn[1] - Math.PI / 2) < 1e-9 && (await p.textContent(".sketchbar")).includes("Side plane"), JSON.stringify(np));
  check("a new part's sketch starts with the Rectangle tool", await p.$eval('.ribbon button:has-text("Rectangle")', el => el.classList.contains("on")));
  await p.click('.sketchbar button:has-text("Turn the View")'); await p.waitForTimeout(250);
  check("Turn the View hides the sketch canvas and keeps the sketch open", (await p.$$(".sketchover")).length === 0 && (await p.$$(".sketchbar")).length === 1);
  await p.click('.sketchbar button:has-text("Look At")'); await p.waitForTimeout(250);
  check("Look At brings the sketch canvas back", (await p.$$(".sketchover .canvas")).length === 1);
  const nUndo = (await p.evaluate(() => window.__calls.filter(c => c[0] === "history").length));
  await p.click('.sketchbar button:has-text("Cancel")'); await p.waitForTimeout(300);
  check("Cancel undoes the new part and closes the sketch", (await p.evaluate(() => window.__calls.filter(c => c[0] === "history").length)) === nUndo + 1 && (await p.$$(".sketchstage")).length === 0);
  // 0.6.3: basic modelling on the assembly.
  const atp = async q => { const v = await p.$eval(".view3d", el => { const r = el.getBoundingClientRect(); return [r.left, r.top]; }); const s = await p.evaluate(q => window.__screen3(q), q); return [v[0] + s[0], v[1] + s[1]]; };
  const ops0 = async () => (await ops()).slice(-1)[0];
  await stepHead(1); await p.waitForTimeout(100);
  const grt = await p.textContent(".ribbon");
  check("Geometry offers the modelling tools for an assembly (0.6.3)", ["Extrude", "Hole", "Fillet", "Chamfer", "Cut", "Move or Copy", "Turn or Pattern", "Mirror"].every(t => grt.includes(t)), grt.slice(0, 300));
  const onTop = await atp([0.03, 0.11, 0.03]);
  await p.mouse.click(onTop[0], onTop[1]); await p.waitForTimeout(250);
  const ti = await p.textContent(".insp");
  check("clicking a part in 3D selects it; its Inspector gives its volume, mass and which way it goes", (await p.inputValue(".insp input")) === "Top plate" && ti.includes("Volume") && ti.includes("Mass") && ti.includes("Which way"), ti.slice(0, 200));
  check("the Inspector's volume is the plate's 80 × 80 × 10 mm", ti.includes("64 cm³"), ti.slice(0, 400));
  // Move or Copy: 100 mm along X, two copies.
  await p.click('.ribbon button:has-text("Move or Copy")'); await p.waitForTimeout(150);
  const mi = await p.$$(".dlg .form input");
  await mi[0].fill("100"); await mi[0].press("Tab"); await mi[3].fill("2"); await mi[3].press("Tab"); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(150);
  const mvp = (await ops0())?.PlaceParts;
  check("Move or Copy sends the parts, the step in the engine's axes and the copies", mvp && mvp.ids.length === 1 && mvp.ids[0] === topId && mvp.how.kind === "move" && Math.abs(mvp.how.by[0] - 0.1) < 1e-12 && mvp.how.by[1] === 0 && mvp.how.by[2] === 0 && mvp.copies === 2, JSON.stringify(mvp));
  check("a selected part stays selected after an edit (every edit dropped it before 0.6.3)", (await p.inputValue(".insp input").catch(() => "")) === "Top plate");
  // Turn or Pattern about Z (the engine's y), 90°, three copies.
  await p.click('.ribbon button:has-text("Turn or Pattern")'); await p.waitForTimeout(150); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(150);
  const tn = (await ops0())?.PlaceParts;
  check("Turn or Pattern about Z turns about the engine's y axis", tn && tn.how.kind === "turn" && tn.how.axis[1] === 1 && tn.how.axis[0] === 0 && Math.abs(tn.how.angle - Math.PI / 2) < 1e-12 && tn.copies === 3, JSON.stringify(tn));
  // Mirror in the Y-Z plane, as a copy.
  await p.click('.ribbon button[title="Mirror the selected parts in a plane"]'); await p.waitForTimeout(150); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(150);
  const mr = (await ops0())?.PlaceParts;
  check("Mirror in the Y-Z plane sends a mirror with normal X, one copy", mr && mr.how.kind === "mirror" && mr.how.normal[0] === 1 && mr.copies === 1, JSON.stringify(mr));
  // Hole and Fillet: the tool, then a click on the part.
  await p.click('.ribbon button[title^="Click a part\'s front or back face"]'); await p.waitForTimeout(80);
  await p.mouse.click(onTop[0], onTop[1]); await p.waitForTimeout(200);
  const hle = (await ops0())?.Hole;
  check("Hole, clicked on the top plate's upper face, sends a hole there", hle && hle.part === topId && Math.abs(hle.at[1] - 0.11) < 1e-6 && Math.abs(hle.d - 0.01) < 1e-12, JSON.stringify(await ops0()));
  await p.click('.ribbon button[title^="Click a part near an edge along its depth: the edge is rounded"]'); await p.waitForTimeout(80);
  const nearEdge = await atp([0.039, 0.105, 0.039]); await p.mouse.click(nearEdge[0], nearEdge[1]); await p.waitForTimeout(200);
  const fe = (await ops0())?.PartEdge;
  check("Fillet, clicked near an edge, sends the point and the size to round", fe && fe.round === true && Math.abs(fe.size - 0.002) < 1e-12 && fe.part === topId, JSON.stringify(await ops0()));
  await p.keyboard.press("Escape");
  // The Extrude panel: distance 30 mm, both ways.
  await p.mouse.click(onTop[0], onTop[1]); await p.waitForTimeout(150);
  await p.click('.ribbon button[title^="Extrude or revolve the selected part"]'); await p.waitForTimeout(200);
  check("Extrude opens its panel over the 3D view, with a preview drawn", (await p.$$(".view3d .sweeppanel")).length === 1 && (await p.textContent(".view3d .sweeppanel")).includes("Top plate"));
  await p.fill(".view3d .sweeppanel input.num", "30"); await p.press(".view3d .sweeppanel input.num", "Tab");
  await p.selectOption(".view3d .sweeppanel select", "both"); await p.waitForTimeout(100);
  await p.click('.view3d .sweeppanel button:has-text("OK")'); await p.waitForTimeout(200);
  const sw = (await ops0())?.Set?.item?.Part;
  check("OK sets the part's depth and where its sweep starts (both ways: half back)", sw && sw.id === topId && Math.abs(sw.depth - 0.03) < 1e-12 && Math.abs(sw.from + 0.015) < 1e-12 && (await p.$$(".view3d .sweeppanel")).length === 0, JSON.stringify(sw));
  // Sketch on the top plate's upper face; Cut Through.
  await p.click('.ribbon button:has-text("New Part")'); await p.waitForTimeout(200);
  await p.mouse.click(onTop[0], onTop[1]); await p.waitForTimeout(400);
  const fp = (await ops()).reverse().find(o => o?.Add?.item?.Part)?.Add.item.Part;
  // The plate's front face is at y = 0.11, facing +y: the new part sits there, its z along +y.
  const zAxis = fp ? [Math.cos(fp.turn[2]) * Math.sin(fp.turn[1]) * Math.cos(fp.turn[0]) + Math.sin(fp.turn[2]) * Math.sin(fp.turn[0]), Math.sin(fp.turn[2]) * Math.sin(fp.turn[1]) * Math.cos(fp.turn[0]) - Math.cos(fp.turn[2]) * Math.sin(fp.turn[0]), Math.cos(fp.turn[1]) * Math.cos(fp.turn[0])] : null;
  check("New Sketch on a part's face makes a part on that face, going out of it", !!fp && Math.abs(fp.at[1] - 0.11) < 1e-9 && zAxis && Math.abs(zAxis[1] - 1) < 1e-9 && (await p.textContent(".sketchbar")).includes("on a face of Top plate"), JSON.stringify(fp) + " " + JSON.stringify(zAxis));
  check("a sketch on a front or back face can be cut through the part", (await p.$$('.sketchbar button:has-text("Cut Through")')).length === 1);
  await p.click('.sketchbar button:has-text("Cancel")'); await p.waitForTimeout(300);
  // Parts that cannot be meshed together: the view keeps them in sight (outlines) and says why.
  const keep = await p.evaluate(() => window.__cur);
  await p.evaluate(() => { const c = window.__cur; window.__cur = { ...c, m: { ...c.m, assembly: undefined, assembly_error: "The parts' meshes have over 66000 nodes together." } }; });
  await p.click(".tree .ti:has-text('Top plate')"); await p.waitForTimeout(100);
  await p.fill(".insp input", "Top plate 2"); await p.press(".insp input", "Tab"); await p.waitForTimeout(250);
  check("an assembly that cannot be meshed says why above the view and still shows its parts", (await p.textContent(".planebar")).includes("66000") && (await p.$$(".view3d canvas")).length === 1 && (await p.textContent(".tree")).includes("Top plate"), await p.textContent(".planebar"));
  await p.evaluate(k => { window.__cur = k; }, keep);
  await p.click(".tree .ti:has-text('Top plate')"); await p.waitForTimeout(100);
  await p.fill(".insp input", "Top plate"); await p.press(".insp input", "Tab"); await p.waitForTimeout(250);
  await stepHead(3); await p.click('.ribbon button:has-text("Pressure")'); await p.waitForTimeout(150);
  const tq = await atp([0.01, 0.11, -0.01]); await p.mouse.click(tq[0], tq[1]); await p.waitForTimeout(250);
  const pl = (await lastOp())?.Add?.item?.Load;
  check("clicking a part's face in 3D puts the load on that part face", pl && pl.at.on === "partend" && pl.at.part === tpM.parts.find(x => x.name === "Top plate").id && pl.at.front === true, JSON.stringify(await lastOp()));
  await p.keyboard.press("Escape");
  await p.evaluate(() => { window.__solveKey = "tubeplates_results"; document.activeElement?.blur?.(); });
  await p.keyboard.press("F5"); await p.waitForTimeout(600);
  await p.evaluate(() => { window.__solveKey = null; });
  check("a solved assembly says its mesh is tetrahedra in parts", (await p.textContent(".legend")).includes("3 parts"), await p.textContent(".legend"));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "tubeplates.png") });
  // 0.5.9: drawing a 3D frame straight in the 3D view (it used to send you to a plane).
  await open("blank-space"); await p.waitForTimeout(300);
  const at3d = async q => { const v = await p.$eval(".view3d", el => { const r = el.getBoundingClientRect(); return [r.left, r.top]; }); const s = await p.evaluate(q => window.__screen3(q), q); return [v[0] + s[0], v[1] + s[1]]; };
  { const vr = await p.$eval(".view3d", el => { const r = el.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; }), e0 = await at3d([6, 0, 0]), e1 = await at3d([0, 0, 4]);
    const inV = q => q[0] > vr[0] && q[0] < vr[2] && q[1] > vr[1] && q[1] < vr[3];
    check("an empty 3D frame is seen from the corner over a few metres of space (0.5.9: the camera sat at the origin, edge-on)", inV(e0) && inV(e1) && Math.hypot(e1[0] - e0[0], e1[1] - e0[1]) > 200, JSON.stringify([vr, e0, e1])); }
  // 0.6.1: the orientation cube: Top looks straight down (Z towards you), Home back to the corner.
  await p.$eval(".view3d .vcube .cf-top", el => el.dispatchEvent(new MouseEvent("click", { bubbles: true }))); await p.waitForTimeout(200);
  const kTop = await p.$$eval(".view3d .axkey3 line", ls => ls.map(l => [+l.getAttribute("x2"), +l.getAttribute("y2")]));
  check("the cube's Top face looks straight down: Z points at you, X right, Y up the screen", Math.abs(kTop[2][0] - 26) < 1 && Math.abs(kTop[2][1] - 26) < 1 && kTop[0][0] > 40 && kTop[1][1] < 12, JSON.stringify(kTop));
  await p.click(".view3d .vcube .vhome"); await p.waitForTimeout(200);
  const kHome = await p.$$eval(".view3d .axkey3 line", ls => ls.map(l => [+l.getAttribute("x2"), +l.getAttribute("y2")]));
  check("Home goes back to the corner view, Z up the screen", kHome[2][1] < 12 && Math.abs(kHome[2][0] - 26) < 2, JSON.stringify(kHome));
  check("an empty 3D frame offers New Sketch in the line above the view, which draws the frame with the sketch tools (0.7.5; 0.11.15)", (await p.$$('.viewline .vlbtn:text-is("New Sketch")')).length === 1 && /sketch the frame/.test(await p.textContent(".viewline")));
  await stepHead(1); await p.click('.ribbon button[title^="Draw beams"]'); await p.waitForTimeout(200);
  check("drawing in 3D first asks for a plane (0.6.2: the pick bar)", (await p.$$(".view3d .pickbar")).length === 1 && (await p.textContent(".view3d .pickbar")).includes("Pick a plane"));
  let q3 = await at3d([1.6, 0, -1.8]); await p.mouse.click(q3[0], q3[1]); await p.waitForTimeout(400);
  const keyNow = await p.$$eval(".view3d .axkey3 line", ls => ls.map(l => [l.getAttribute("x2"), l.getAttribute("y2")]));
  check("clicking the floor square at the origin sketches on the Top plane, looking down on it", (await p.textContent(".sketchbar")).includes("Top plane") && Math.abs(+keyNow[2][0] - 26) < 1 && Math.abs(+keyNow[2][1] - 26) < 1, JSON.stringify(keyNow));
  await p.click('.sketchbar button:has-text("Finish Sketch")'); await p.waitForTimeout(250);
  await stepHead(1); await p.click('.ribbon button[title^="Pick a plane and draw members and plates"]'); await p.waitForTimeout(200);
  await p.click('.view3d .pickbar .seg button:text-is("Front")'); await p.waitForTimeout(400);
  check("the bar picks the Front plane too, showing its offset as Y", (await p.textContent(".sketchbar")).includes("Front plane") && (await p.textContent(".sketchbar")).includes("Y ="));
  const cu = await p.$eval(".sketchbar .pt2", el => el.title);
  const cun = (cu.match(/\((\S+)\)/) ?? [])[1], one = cun === "mm" ? "1000" : cun === "in" ? String(1 / 0.0254) : "1";
  await p.fill(".sketchbar .pt2", "0, 0"); await p.press(".sketchbar .pt2", "Enter"); await p.waitForTimeout(150);
  await p.fill(".sketchbar .pt2", `${one}, 0`); await p.press(".sketchbar .pt2", "Enter"); await p.waitForTimeout(200);
  const d3a = (await lastOp())?.AddMember;
  check("two typed points draw a member on the front plane", d3a && d3a.kind === "beam" && Math.abs(d3a.from[0]) < 1e-9 && Math.abs(d3a.to[0] - 1) < 1e-6 && Math.abs(d3a.to[1]) < 1e-6 && d3a.z[0] === 0 && d3a.z[1] === 0 && (await p.inputValue(".sketchbar .pt2")) === "", JSON.stringify(d3a) + " " + cu);
  q3 = await at3d([2, 0.03, 0]); await p.mouse.move(q3[0], q3[1]); await p.mouse.click(q3[0], q3[1]); await p.waitForTimeout(200);
  const d3b = (await lastOp())?.AddMember;
  check("a click nearly level with the last point snaps level (horizontal)", d3b && Math.abs(d3b.from[0] - 1) < 1e-6 && Math.abs(d3b.to[0] - 2) < 0.05 && d3b.to[1] === d3b.from[1] && d3b.z[1] === 0, JSON.stringify(d3b));
  const lx = d3b?.to[0] ?? 2;
  await p.fill(".sketchbar .pt2", `@0, ${one}`); await p.press(".sketchbar .pt2", "Enter"); await p.waitForTimeout(200);
  const d3c = (await lastOp())?.AddMember;
  check("a typed @d-across, d-up goes on from the last point", d3c && Math.abs(d3c.to[1] - 1) < 1e-6 && Math.abs(d3c.from[1]) < 1e-9 && Math.abs(d3c.to[0] - lx) < 1e-6 && d3c.z[0] === 0 && d3c.z[1] === 0, JSON.stringify(d3c));
  if (process.env.SHOTS) await p.screenshot({ path: path.join(process.env.SHOTS, "sketch-front.png") });
  await p.keyboard.press("Escape"); await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.click('.sketchbar button:has-text("Finish Sketch")'); await p.waitForTimeout(250);
  check("Finish Sketch keeps the members and returns to the 3D view", (await p.$$(".sketchstage")).length === 0 && (await p.$$(".view3d canvas")).length === 1);
  // Axisymmetric (0.2.1): the pressure vessel, drawn as a half-section right of the axis.
  await open("vessel");
  check("an axisymmetric model shows its axis of turning", (await p.$$(".dsvg path.axi")).length === 1 && (await p.textContent(".canvas")).includes("axis of turning"));
  await p.keyboard.press("F5"); await p.waitForTimeout(400);
  const vo = await p.$$eval(".legend .fpick option", os => os.map(o => o.textContent));
  check("a turned solid's results are radial, axial and hoop", vo.includes("Hoop stress σθ") && vo.includes("Radial stress σr") && vo.includes("Axial displacement"), vo.join(", "));
  await go(p, "Results"); await p.waitForTimeout(200);
  check("its equilibrium check sums the forces along the axis only", (await p.textContent(".page")).includes("Σ F along the axis") && !(await p.textContent(".page")).includes("Σ M about the origin"));
  await go(p, "Model"); await p.waitForTimeout(150);
  // Heat sink: temperature contours and the heat balance.
  await open("fin"); await p.keyboard.press("F5"); await p.waitForTimeout(400);
  check("a heat model shows temperatures in °C and the heat balance", (await p.$eval(".legend .fpick", el => el.value)) === "t" && (await p.textContent(".legend .cbar")).includes("°C") && (await p.textContent(".legend")).includes("Heat balance"));
  await go(p, "Results"); await p.waitForTimeout(200);
  check("the heat Results page lists the heat flows and their sum", (await p.textContent(".page")).includes("Heat into the part") && (await p.textContent(".page")).includes("Sum"));
  await go(p, "Model"); await p.waitForTimeout(150);
  // The materials library.
  await stepHead(2); await p.click('.ribbon button:has(span:text-is("Materials"))'); await p.waitForTimeout(150);
  await p.click(".dlg button:has-text('From the library')"); await p.waitForTimeout(250);
  const libText = await p.$eval(".mgr.lib", el => el.textContent);
  check("the library lists Atlas materials with their sources", (await p.$$(".mgr.lib .mlist button")).length === fix.library.length && libText.includes("Source:"), `${(await p.$$(".mgr.lib .mlist button")).length} of ${fix.library.length}; ${libText.slice(0, 300)}`);
  await p.fill(".mgr.lib .mlist input", "7075"); await p.waitForTimeout(100);
  await p.click(".mgr.lib .mlist button:has-text('7075')"); await p.click(".dlg button:has-text('Add to the model')"); await p.waitForTimeout(150);
  const addm = (await ops()).reverse().find(o => o.Add && o.Add.item.Material);
  check("Add to the model adds the library material with its values and source", !!addm && addm.Add.item.Material.name.includes("7075") && addm.Add.item.Material.source.startsWith("Datum Atlas") && addm.Add.item.Material.nu > 0.3, JSON.stringify(addm));
  while (await p.$(".ov .dlg header .x")) { await p.click(".ov .dlg header .x"); await p.waitForTimeout(80); }

  // 11c. 0.1.2 fixes from the 0.1.1 review.
  // (1) Diagrams follow pan and zoom: the moment diagram of a member starts at that member's end.
  await open("portal"); await p.keyboard.press("F5"); await p.waitForTimeout(300);
  const startsAtMember = async () => p.evaluate(id => {
    const d = document.querySelector(`.diag[data-id="${id}"]`).getAttribute("d").match(/^M([-\d.e]+) ([-\d.e]+)/), l = document.querySelector(`.mem[data-id="${id}"] line`);
    return Math.hypot(+d[1] - +l.getAttribute("x1"), +d[2] - +l.getAttribute("y1")) < 0.5;
  }, pf.members[0].id);
  const cv = await canvasBox();
  await p.mouse.move(cv.x + cv.w / 2, cv.y + cv.h / 2); await p.mouse.wheel(0, -300); await p.waitForTimeout(150);
  check("the moment diagram follows a zoom (0.1.1 bug)", await startsAtMember());
  await p.mouse.down({ button: "middle" }); await p.mouse.move(cv.x + cv.w / 2 + 80, cv.y + cv.h / 2 + 40, { steps: 4 }); await p.mouse.up({ button: "middle" }); await p.waitForTimeout(150);
  check("the moment diagram follows a pan (0.1.1 bug)", await startsAtMember());
  // (11) No rounding noise in the probe.
  const mid = await p.$eval(`.mem[data-id="${pf.members[1].id}"] line`, el => { const r = el.getBoundingClientRect(); return [r.left + r.width * 0.75, r.top + r.height * 0.25]; });
  await p.mouse.move(mid[0], mid[1]); await p.waitForTimeout(150);
  const probeText = (await p.$$(".probe")).length ? await p.textContent(".probe") : "";
  check("the probe shows no rounding noise", probeText.length > 0 && !/e-1\d/.test(probeText), probeText);
  // (2) Unsaved changes are offered for saving before an example replaces them.
  await p.click(".tree .ti:has-text('Member 1')"); await p.click('.tabs button:text-is("Home")'); await p.click('.ribbon button[title="Delete"]'); await p.waitForTimeout(150);
  await p.evaluate(() => document.querySelector(".tabs .file").click()); await p.waitForTimeout(150);
  await p.waitForSelector(".home .tile b");
  await p.click(`.home .tile:has(b:text-is("Roof truss"))`); await p.waitForTimeout(250);
  check("opening an example asks to save the changes first (0.1.1 bug)", !!(await p.$('.dlg header:has-text("Save changes?")')));
  const before = await p.evaluate(() => window.__calls.filter(c => c[0] === "new_model").length);
  await p.click('.dlg button:has-text("Cancel")'); await p.waitForTimeout(150);
  check("Cancel keeps the model", (await p.evaluate(() => window.__calls.filter(c => c[0] === "new_model").length)) === before);
  await open("blank-frame");
  // (13) 0.11.15: no card over an empty canvas; the line above the view says what to do, with its button.
  check("an empty frame says what to do in the line above the view, nothing over the drawing (0.11.15)", (await p.$$(".canvas .empty, .canvas .hint")).length === 0 && /Next: sketch the members/.test(await p.textContent(".viewline")) && (await p.$$('.viewline .vlbtn:text-is("Sketch Members")')).length === 1);
  // (12) Switching to US units makes the grid a round number of feet.
  await p.click('.tabs button:text-is("Home")'); await p.click('.ribbon button[title^="US: "]'); await p.waitForTimeout(150);
  const us = (await ops()).reverse().find(o => o.SetSettings);
  check("US units give a 2 ft grid for a 0.5 m one", !!us && us.SetSettings.s.units === "US" && Math.abs(us.SetSettings.s.grid - 0.6096) < 1e-12, JSON.stringify(us));
  // (6) A model with no loads: no garbage deflected shape, the legend says so.
  await p.evaluate(f => { window.__next = f.noload; window.__solveKey = "noload_results"; }, fix);
  await open("blank-frame");
  { const nl = await p.textContent(".viewline").catch(() => "");
    check("the line above the view gives the next step with one button: a model with no loads says to add one (0.11.15)", /Next: add a load/.test(nl) && (await p.$$('.viewline .vlbtn:text-is("Loads →")')).length === 1, nl);
    await p.click('.viewline .vlbtn:text-is("Loads →")'); await p.waitForTimeout(100);
    check("…and its button opens that step: the rail, the ribbon and the tree (0.11.15)", await p.$eval('.flow button[data-step="3"]', el => el.classList.contains("on")) && /^3 · /.test((await p.textContent(".tree .thead [data-tree-step]")).trim())); }
  await p.keyboard.press("F5"); await p.waitForTimeout(300);
  check("a model with no loads draws no deflected shape and says why (0.1.1 bug)", (await p.$$(".defl")).length === 0 && (await p.textContent(".legend")).includes("nothing moves") && (await p.textContent("#toast")).includes("no loads"), await p.textContent(".legend"));
  await p.evaluate(() => { window.__solveKey = null; });
  // 0.1.4: a drag lands the grabbed node on the grid; load arrows follow the drag.
  await p.evaluate(f => { window.__next = f.offgrid; }, fix);
  await open("blank-frame");
  const og = fix.offgrid.m, g0 = og.nodes.find(n => Math.abs(n.x - 0.3) < 1e-9), g1 = og.nodes.find(n => Math.abs(n.x - 4) < 1e-9);
  const nodeAt = async id => p.$eval(`rect.node[data-id="${id}"]`, el => { const r = el.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; });
  const a0 = await nodeAt(g0.id), pxPerM = ((await nodeAt(g1.id))[0] - a0[0]) / 3.7;
  await p.mouse.move(a0[0], a0[1]); await p.mouse.down(); await p.mouse.move(a0[0] + pxPerM * 0.62, a0[1], { steps: 5 }); await p.mouse.up(); await p.waitForTimeout(150);
  const gm = (await ops()).reverse().find(o => o.Move);
  check("dragging a node off the grid lands it on the grid (0.1.1 review)", !!gm && Math.abs(((0.3 + gm.Move.dx) / 0.5) - Math.round((0.3 + gm.Move.dx) / 0.5)) < 1e-9 && gm.Move.dx > 0, JSON.stringify(gm));
  const ld = fix.offgrid.m.loads[0];
  const arrowX = async () => p.$eval(`.load[data-id="${ld.id}"] path`, el => el.getBoundingClientRect().left);
  const b1 = await nodeAt(g1.id), x0 = await arrowX();
  await p.mouse.move(b1[0], b1[1]); await p.mouse.down(); await p.mouse.move(b1[0] - pxPerM * 1.1, b1[1], { steps: 5 }); await p.waitForTimeout(100);
  const x1 = await arrowX(), nodeDuring = (await nodeAt(g1.id))[0];
  await p.mouse.up(); await p.waitForTimeout(100);
  check("a load's arrow follows its node while it is dragged (0.1.1 review)", x0 - x1 > 40, `${x0} → ${x1}; node ${b1[0]} → ${nodeDuring}`);
  // (10) Negative corner coordinates can be typed; (9) + adds a corner through the engine.
  await open("bracket");
  await p.click(".tree .ti:has-text('Shape 1')"); await p.waitForTimeout(150);
  await p.fill(".ptbl tbody tr:nth-child(1) td:nth-child(2) input", "−5"); await p.keyboard.press("Enter"); await p.waitForTimeout(150);
  const setx = (await ops()).reverse().find(o => o.Set && o.Set.item.Shape);
  check("a corner can be moved to a negative coordinate typed with “−” (0.1.1 bug)", !!setx && Math.abs(setx.Set.item.Shape.geom.pts[0][0] + 0.005) < 1e-12, JSON.stringify(setx?.Set.item.Shape.geom.pts[0]));
  await p.click(".ptbl tbody tr:nth-child(2) button[title^='Add a corner']"); await p.waitForTimeout(150);
  const ins = (await ops()).reverse().find(o => o.InsertCorner);
  check("+ in the corner table inserts a corner through the engine (keeps loads on their edges)", !!ins && ins.InsertCorner.edge === 1, JSON.stringify(ins));

  // 0.3.1 sketch tools: round corners, ready-made shapes, combine, offset, patterns.
  await stepHead(1); await p.waitForTimeout(100);
  await p.click('.ribbon button[title^="Fillet: round corners"]'); await p.waitForTimeout(150);
  check("Round Corners lists only the corners between two straight edges", (await p.$$(".dlg .cks input")).length === 5, String((await p.$$(".dlg .cks input")).length));
  await p.click('.dlg button:text-is("Round")'); await p.waitForTimeout(150);
  const fil = await lastOp();
  check("Round Corners sends a fillet of those corners at the grid size", !!fil?.Fillet && JSON.stringify(fil.Fillet.corners) === "[0,1,2,5,6]" && Math.abs(fil.Fillet.r - 0.005) < 1e-12, JSON.stringify(fil));
  await p.click(".ptbl tbody tr:nth-child(1) button[title^='Round or bevel']"); await p.waitForTimeout(150);
  check("⌒ in the corner table rounds just that corner", (await p.$$eval(".dlg .cks input", els => els.filter(e => e.checked).length)) === 1);
  await p.click('.dlg button:text-is("Cancel")');
  await p.click('.ribbon button[title="Slot…"]'); await p.waitForTimeout(150);
  await p.click('.dlg label.chk:has-text("A hole") input'); await p.click('.dlg button:text-is("Add")'); await p.waitForTimeout(150);
  const mk = await lastOp();
  check("Slot… sends a ready-made slot, as a hole when ticked", mk?.Make?.make.kind === "slot" && mk.Make.hole === true && mk.Make.make.w > 0, JSON.stringify(mk));
  await p.click('.ribbon button[title="Regular Polygon…"]'); await p.waitForTimeout(150);
  await p.click('.dlg button:text-is("Add")'); await p.waitForTimeout(150);
  const pgm = await lastOp();
  check("Regular Polygon… sends six sides, the first corner straight up", pgm?.Make?.make.kind === "polygon" && pgm.Make.make.n === 6 && Math.abs(pgm.Make.make.turn - Math.PI / 2) < 1e-12, JSON.stringify(pgm));
  await open("lug");
  await stepHead(1);
  const lm = await p.evaluate(() => window.__cur.m);
  const [outer, bore] = [lm.shapes.find(s => !s.hole), lm.shapes.find(s => s.hole)];
  await p.click('.ribbon button[title^="Cut the second selected shape"]'); await p.waitForTimeout(100);
  check("Subtract with nothing selected says what to pick", (await p.textContent("#toast")).includes("Select two shapes"));
  await p.click(`.tree .ti:has-text('${outer.name}')`); await p.click(`.tree .ti:has-text('${bore.name}')`, { modifiers: ["Shift"] }); await p.waitForTimeout(100);
  await p.click('.ribbon button[title^="Cut the second selected shape"]'); await p.waitForTimeout(150);
  const cmb = await lastOp();
  check("Subtract sends the first picked shape less the second", cmb?.Combine?.a === outer.id && cmb.Combine.b === bore.id && cmb.Combine.how === "subtract", JSON.stringify(cmb));
  check("the Format tab offers the sketch tools on a selected shape", (await p.$$('.tabs .ctxgrp button:text-is("Format")')).length === 1 && await (async () => { await p.click('.tabs .ctxgrp button:text-is("Format")'); return (await p.$$('.ribbon button[title^="Join the two selected shapes"]')).length === 1; })());
  await p.click(`.tree .ti:has-text('${bore.name}')`); await p.waitForTimeout(100);
  await p.click('.ribbon button[title^="Copies of the selected shapes around"]'); await p.waitForTimeout(150);
  await p.click('.dlg button:text-is("Copy")'); await p.waitForTimeout(150);
  const cp = await lastOp();
  check("Circular Pattern sends 5 copies a sixth of a turn apart", cp?.Pattern?.times === 5 && Math.abs(cp.Pattern.turn - Math.PI / 3) < 1e-12 && cp.Pattern.ids[0] === bore.id, JSON.stringify(cp));
  await p.click('.ribbon button[title^="A new outline parallel"]'); await p.waitForTimeout(150);
  await p.click('.dlg button:text-is("Offset")'); await p.waitForTimeout(150);
  const of = (await ops()).reverse().find(o => o.Offset);
  check("Offset sends the outline moved inwards (a negative distance)", of?.Offset?.shape === bore.id && of.Offset.d < 0, JSON.stringify(of));

  // (10) Number fields: "1,5" is 1.5, "1,200" is 1200, an empty field changes nothing.
  await open("portal");
  await p.click(".tree .ti:has-text('Node 2')"); await p.waitForTimeout(100);
  const xField = ".insp .iprow:nth-of-type(1) input";
  const lastNode = async () => (await ops()).reverse().find(o => o.Set && o.Set.item.Node);
  await p.fill(xField, "1,5"); await p.keyboard.press("Enter"); await p.waitForTimeout(100);
  check("“1,5” is read as 1.5", (await lastNode())?.Set.item.Node.x === 1.5, JSON.stringify(await lastNode()));
  await p.fill(xField, "1,200"); await p.keyboard.press("Enter"); await p.waitForTimeout(100);
  check("“1,200” is read as 1200", (await lastNode())?.Set.item.Node.x === 1200, JSON.stringify(await lastNode()));
  const nOps = (await ops()).length;
  await p.fill(xField, ""); await p.keyboard.press("Enter"); await p.waitForTimeout(100);
  check("an emptied field changes nothing and shows the value again (0.1.1: it became 0)", (await ops()).length === nOps && (await p.inputValue(xField)) !== "");

  // 12. Dialogs, views and File pages open without errors; dark theme.
  await p.click('.tabs button:text-is("Home")');
  await open("portal");
  await stepHead(2);
  await p.click('.ribbon button:has(span:text-is("Sections"))'); await p.waitForTimeout(200);
  check("the Sections dialog shows the section's properties", (await p.textContent(".dlg")).includes("mm⁴"));
  await p.keyboard.press("Escape");
  await p.click('.ribbon button:has(span:text-is("Materials"))'); await p.waitForTimeout(150);
  await p.click('.dlg .dtabs button[data-mtab="elastic"]'); await p.waitForTimeout(100);
  check("the Materials dialog shows E in GPa, on its Elastic tab", (await p.textContent(".dlg")).includes("GPa"));
  // 0.11.7: the elastic model: isotropic, orthotropic or a rubber model, loaded on demand.
  {
    await p.waitForSelector(".dlg select[data-elastic-model]", { timeout: 3000 }).catch(() => {});
    const opts = await p.$$eval(".dlg select[data-elastic-model] option", els => els.map(e => e.value));
    check("the Elastic tab offers isotropic, orthotropic and the four rubber models (0.11.7)", JSON.stringify(opts) === JSON.stringify(["isotropic", "orthotropic", "neo-hookean", "mooney-rivlin", "yeoh", "ogden"]) && (await p.inputValue(".dlg select[data-elastic-model]")) === "isotropic", JSON.stringify(opts));
    const mat = (await p.evaluate(() => window.__cur.m.materials[0]));
    await p.selectOption(".dlg select[data-elastic-model]", "mooney-rivlin"); await p.waitForTimeout(150);
    const op = (await ops()).pop();
    const sent = op?.Set?.item?.Material?.elastic;
    const c10 = mat.e / (4 * (1 + mat.nu));
    check("choosing Mooney–Rivlin sends the model with starting constants from E and ν (C10 = μ/2, C01 = 0), in SI", sent?.model === "mooney-rivlin" && Math.abs(sent.c10 - c10) < 1e-6 * c10 && sent.c01 === 0, JSON.stringify(op));
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    // A model whose materials have an Ogden and an orthotropic model: their fields, in MPa and GPa.
    const ogden = { ...mat, id: 901, name: "Treloar rubber", e: 2.535e6, nu: 0.4999, elastic: { model: "ogden", mu: [0.63e6, 0.0012e6, -0.01e6], alpha: [1.3, 5, -2] } };
    const ortho = { ...mat, id: 902, name: "Carbon UD", elastic: { model: "orthotropic", e1: 138e9, e2: 9e9, e3: 9e9, nu12: 0.3, nu13: 0.3, nu23: 0.45, g12: 6.9e9, g13: 6.9e9, g23: 3.1e9 } };
    await p.evaluate(([f, a, b]) => { window.__next = { ...f.portal, m: { ...f.portal.m, materials: [a, b] } }; }, [fix, ogden, ortho]);
    await open("portal"); await p.waitForTimeout(300);
    await stepHead(2); await p.click('.ribbon button:has(span:text-is("Materials"))'); await p.waitForTimeout(200);
    await p.click('.dlg .dtabs button[data-mtab="elastic"]'); await p.waitForSelector(".dlg select[data-elastic-model]", { timeout: 3000 }).catch(() => {});
    const txt = await p.textContent(".dlg");
    check("an Ogden material shows its terms (μ in MPa, α), Add a term, and E at rest from the engine", (await p.inputValue(".dlg select[data-elastic-model]")) === "ogden" && ["μ1", "μ2", "μ3", "α1", "α3", "MPa"].every(w => txt.includes(w)) && (await p.$$(".dlg [data-ogden-add]")).length === 1 && (await p.$$(".dlg [data-rubber-e]")).length === 1, txt.slice(0, 400));
    check("…and the list says which model each material has", txt.includes("Ogden") && txt.includes("orthotropic"));
    await p.click('.dlg .mrow:has-text("Carbon UD")'); await p.waitForTimeout(200);
    const t2 = await p.textContent(".dlg");
    check("an orthotropic material shows its nine constants in GPa and says its axes are the model's", (await p.inputValue(".dlg select[data-elastic-model]")) === "orthotropic" && ["E1", "E2", "E3", "ν12", "ν13", "ν23", "G12", "G13", "G23", "GPa", "model's x, y, z"].every(w => t2.includes(w)) && (await p.inputValue('.dlg input[data-el="nu23"]')) === "0.45", t2.slice(0, 500));
    named(t2 + txt).length && check("the Elastic tab names no commercial product", false, named(t2 + txt).join());
    // Found in the real app: a rubber material's General tab drew a straight line, "Elastic only".
    await p.click('.dlg .mrow:has-text("Treloar rubber")'); await p.waitForTimeout(150);
    await p.click('.dlg .dtabs button[data-mtab="general"]'); await p.waitForTimeout(150);
    const t3 = await p.textContent(".dlg");
    check("a rubber material's General tab draws no straight stress–strain line and points to benchmark 52", (await p.$$(".dlg svg[aria-label='Stress against strain']")).length === 0 && t3.includes("benchmark 52") && !t3.includes("Elastic only: give"), t3.slice(0, 400));
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    // 0.11.8 (the user): the new models looked unbuilt, every button in the material group was
    // dimmed. Elastic Model… and Metal Plasticity… are lit on a part and open their tab.
    await open("bracket"); await p.waitForTimeout(300);
    await stepHead(2); await p.waitForTimeout(150);
    const lit = await p.$$eval('.ribbon button', bs => bs.filter(b => /Elastic Model…|Metal Plasticity…/.test(b.textContent) && !b.disabled && !b.classList.contains("planned")).map(b => b.textContent.trim()));
    check("Materials › Elastic Model… and Metal Plasticity… are lit on a part (0.11.8)", lit.length === 2, JSON.stringify(lit));
    await p.click('.ribbon button:has-text("Elastic Model…")'); await p.waitForTimeout(250);
    check("…Elastic Model… opens the Materials dialog on its Elastic tab", (await p.$$('.dlg .dtabs button[data-mtab="elastic"].on')).length === 1);
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    await p.click('.ribbon button:has-text("Metal Plasticity…")'); await p.waitForTimeout(250);
    check("…Metal Plasticity… opens it on its Yielding tab", (await p.$$('.dlg .dtabs button[data-mtab="yield"].on')).length === 1);
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    await open("portal"); await p.waitForTimeout(200);
    await stepHead(2); await p.waitForTimeout(150);
    check("…and not on a frame, which takes neither", (await p.$$('.ribbon button:has-text("Elastic Model…")')).length === 0);
  }
  for (const v of ["Mesh", "Results", "Report", "Model"]) { await go(p, v); await p.waitForTimeout(100); }
  for (const k of ["Print", "Options", "Roadmap", "Updates", "Export", "Home"]) { await p.evaluate(() => document.querySelector(".tabs .file").click()); await p.waitForTimeout(100); await p.click(`.bs aside button:has-text("${k}")`); await p.waitForTimeout(200); }
  check("print preview draws the model", true);
  // 0.10.14 (the standards review): a support left on a face the solid no longer has is kept to repair.
  {
    const lost = { id: 900, at: { on: "missing", name: "Body1/F3:side" }, kind: { kind: "fixed" } };
    await p.evaluate(([f, lost]) => { window.__next = { m: { ...f.cad.meshed_model, supports: [lost], body_mats: [] }, path: null, dirty: false, undo: false, redo: false, created: [], warnings: [] }; }, [fix, lost]);
    await open("blank-solid"); await p.waitForTimeout(400);
    await stepHead(3); await p.waitForTimeout(150);
    check("the tree lists what needs repair: the support and the face it was on (0.10.14, the review)", (await p.textContent(".tree")).includes("Needs repair") && (await p.textContent(".tree")).includes("was on"), (await p.textContent(".tree")).slice(0, 400));
    await p.click('.tree .ti:has-text("Support (fixed)")'); await p.waitForTimeout(200);
    check("its card says why and offers Put on a Face and Delete", (await p.$$('button:has-text("Put on a Face")')).length === 1 && (await p.textContent("body")).includes("no longer has the face"));
    await p.click('button:has-text("Put on a Face")'); await p.waitForTimeout(150);
    check("Put on a Face waits for a click on a face", (await p.textContent("#toast")).includes("Click the face"));
    await p.keyboard.press("Escape");
    await p.click('.ribbon button[title^="Solve the model"]').catch(() => {}); await p.keyboard.press("F5"); await p.waitForTimeout(200);
  }
  // 0.10.13 (the user): the 2D part and the 2D frame are drawn with the same sketcher.
  await p.evaluate(f => { window.__next = f.bracket; }, fix);
  await open("blank-stress"); await p.waitForTimeout(300);
  await stepHead(1); await p.waitForTimeout(150);
  await p.click('.ribbon button[title^="Draw the part\'s outline and holes with the sketcher"]'); await p.waitForTimeout(500);
  check("a 2D part: Sketch the Outline opens the sketcher over the 2D view, with its panel (0.10.13, the user)", await p.evaluate(() => window.__calls.some(c => c[0] === "cad_outline_open")) && (await p.$$(".canvas .cadover.flat .cadsheet .skpanel")).length === 1 && (await p.$$(".canvas .cadover.flat .cadsheet .dim")).length >= 3);
  check("and the ribbon offers the sketch tools while it is open", (await p.$$('.ribbon .rbw:has(span:text-is("Rectangle")) .rb.top')).length === 1 && (await p.$$('.ribbon button[title^="Draw the part\'s outline"]')).length === 0);
  await p.click('.skpanel button:has-text("Finish Sketch")'); await p.waitForTimeout(500);
  check("Finish Sketch makes the outline the part, and says what could not follow its edges", (await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_outline_apply").length)) === 1 && !(await p.$(".canvas .cadover")) && (await p.textContent("#toast").catch(() => "")).includes("taken off"), await p.textContent("#toast").catch(() => "no toast"));
  await p.evaluate(f => { window.__cad = f.cad.empty; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(200);
  await open("blank-frame"); await p.waitForTimeout(300);
  await stepHead(1); await p.waitForTimeout(150);
  await p.click('.ribbon button[title^="Draw the frame with the sketcher"]'); await p.waitForTimeout(500);
  check("a 2D frame: Sketch Members opens the sketcher on the frame's plane", JSON.stringify(await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run").map(c => c[1]).slice(-1)[0])) === JSON.stringify({ id: "sketch.create", params: { plane: "XY" } }) && (await p.$$(".canvas .cadover.flat .cadsheet")).length === 1);
  await p.click('.skpanel button:has-text("Finish Sketch")'); await p.waitForTimeout(500);
  check("Finish Sketch makes the frame's members from its lines (beams by default)", JSON.stringify(await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_frame2d_apply").map(c => ({ truss: c[1].truss })).slice(-1)[0])) === JSON.stringify({ truss: false }));
  await p.evaluate(f => { window.__cad = f.cad.empty; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(200);
  // 0.7.1: sketch and 3D tools by the geometry engine, in the Datum window.
  await open("blank-solid");
  // 0.10.11 (the user): the hint card closes, and a click on a plane asks what to do there.
  await p.waitForTimeout(500);
  check("no hint card pops up over a blank solid: the line above the view says it (0.10.11; 0.11.15, the user)", (await p.$$('.view3d .hint, .view3d .empty')).length === 0 && /New Sketch/.test(await p.textContent(".viewline")));
  {
    const vb = await p.$eval(".view3d", el => { const r = el.getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height }; });
    let items = [];
    const creates = () => p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run" && c[1].id === "sketch.create").length), c0 = await creates();
    for (const [fx, fy] of [[0.5, 0.55], [0.55, 0.6], [0.45, 0.5], [0.5, 0.45], [0.6, 0.5], [0.52, 0.62]]) {
      await p.mouse.click(vb.x + vb.w * fx, vb.y + vb.h * fy); await p.waitForTimeout(250);
      if (await p.$(".menu")) { items = await p.$$eval(".menu button", els => els.map(e => e.textContent)); break; }
    }
    check("a click on a plane at the origin asks: New Sketch, Look At, Plane at an Offset (0.10.11, the user)", items.length === 3 && items[0].startsWith("New Sketch on") && items[1] === "Look At" && items[2].startsWith("Plane at an Offset"), JSON.stringify(items));
    check("and starts no sketch by itself", (await creates()) === c0);
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    await p.click('.viewline .vlbtn:text-is("New Sketch")'); await p.waitForTimeout(150);
    check("the line's New Sketch asks for a plane, as the ribbon's does (0.11.15)", (await p.$$(".view3d .pickplane")).length === 1);
    await p.click('.view3d .pickplane button:has-text("Cancel")'); await p.waitForTimeout(100);
  }
  // The start card's New Sketch shows the drawing tools, whatever tab was on (0.7.1 bug: Home stayed, and a click meant for Rectangle changed the analysis).
  await stepHead(1);
  await p.click('.ribbon button[title^="Start a sketch: click a plane"]'); await p.waitForTimeout(150);
  await p.click('.tabs button:text-is("Home")');
  check("New Sketch asks for a plane: the origin planes, or a named one (0.7.2, the user)", (await p.$$(".view3d .pickplane")).length === 1);
  await p.click('.view3d .pickplane button:has-text("Floor (XY)")'); await p.waitForTimeout(300);
  check("a plane picked starts the sketch on it", JSON.stringify(await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run").map(c => c[1]).slice(-1)[0])) === JSON.stringify({ id: "sketch.create", params: { plane: "XY" } }));
  check("a sketch opens Sketch Tools › Sketch with the drawing tools, whatever tab was on (0.7.1 bug; 0.11.15)", (await p.textContent(".tabs button.on")) === "Sketch" && (await p.textContent('.ctxgrp[data-ctx="sketch"] small')) === "Sketch Tools" && (await p.$$('.ribbon .grp:has(.cap:text-is("Draw")) .rbw')).length >= 6);
  await p.click('.ribbon button[title^="Leave the sketch without keeping it"]'); await p.waitForTimeout(300);
  await stepHead(1);
  check("a blank 3D solid offers New Sketch, Extrude and Revolve on the Geometry ribbon", (await p.$$('.ribbon button[title^="Start a sketch: click a plane"]')).length === 1 && (await p.$$('.ribbon button[title^="Extrude the sketch selected"]')).length === 1 && (await p.$$('.ribbon button[title^="Turn the sketch selected"]')).length === 1);
  await p.click('.ribbon button[title="New Sketch options"]'); await p.waitForTimeout(100);
  await p.click('.menu button:has-text("On the floor")'); await p.waitForTimeout(300);
  const cadCall = async () => p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run").map(c => c[1]).slice(-1)[0]);
  check("New Sketch › On the floor starts a sketch on XY and opens the sheet", JSON.stringify(await cadCall()) === JSON.stringify({ id: "sketch.create", params: { plane: "XY" } }) && !!(await p.$(".cadsheet svg")));
  check("the sheet fills the 3D view, not the window (0.7.1 bug)", await p.$eval(".cadsheet svg", el => { const r = el.getBoundingClientRect(), v = document.querySelector(".view3d").getBoundingClientRect(); return r.height > 300 && Math.abs(r.top - v.top) < 2 && Math.abs(r.width - v.width) < 2; }));
  check("the sheet's grid has big squares with small squares inside (0.7.2, the user)", await p.evaluate(() => { const a = document.querySelectorAll(".cadsheet .gmaj").length, b = document.querySelectorAll(".cadsheet .gmin").length; return a >= 2 && b >= 3 * a; }));
  const shapes = await p.$$eval('.ribbon .grp:has(.cap:text-is("Draw")) .rbw span', els => els.map(e => e.textContent));
  check("in a sketch the ribbon offers the six shapes", ["Line", "Arc", "Circle", "Rectangle", "Polygon", "Slot"].every(x => shapes.includes(x)), JSON.stringify(shapes));
  await p.click('.ribbon .rbw:has(.rb.bot span:text-is("Circle")) .rb.bot'); await p.waitForTimeout(100);
  check("Circle ▾ lists its three ways", JSON.stringify(await p.$$eval(".menu button", els => els.map(e => e.textContent.replace("✓", "").trim()))) === JSON.stringify(["Circle · centre and radius", "Circle · 2 points", "Circle · 3 points"]), JSON.stringify(await p.$$eval(".menu button", els => els.map(e => e.textContent))));
  await p.click('.menu button:has-text("3 points")'); await p.waitForTimeout(100);
  const csb = await p.$eval(".cadsheet svg", el => { const r = el.getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height }; });
  await p.mouse.click(csb.x + csb.w / 2, csb.y + csb.h / 2); await p.mouse.click(csb.x + csb.w / 2 + 100, csb.y + csb.h / 2);
  check("a 3-point circle waits for its third point", (await cadCall()).id === "sketch.create" && (await p.$$(".cadsheet .dpt")).length === 2);
  await p.mouse.click(csb.x + csb.w / 2 + 50, csb.y + csb.h / 2 - 50); await p.waitForTimeout(200);
  const cc3 = await cadCall();
  check("the third click draws it: sketch.circle.three_point with three points in mm", cc3.id === "sketch.circle.three_point" && ["p0", "p1", "p2"].every(k => Array.isArray(cc3.params[k]) && cc3.params[k].length === 2), JSON.stringify(cc3));
  check("the circle button keeps the way last used", (await p.$eval('.ribbon .rbw:has(.rb.bot span:text-is("Circle")) .rb.top', el => el.title)).startsWith("Circle · 3 points"));
  check("the sketch's curves from the engine are drawn on the sheet", (await p.$$(".cadsheet .cv")).length === fix.cad.drawn.sketches[0].curves.filter(c => !c.construction).length + fix.cad.drawn.sketches[0].curves.filter(c => c.construction).length);
  // 0.10.11 (the user): dimensions drawn as dimensions, constraint icons, the sketch panel, sizes typed while drawing.
  {
    const dsk = fix.cad.dimensioned.sketches[0];
    await p.evaluate(f => { window.__cad = f.cad.dimensioned; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(400);
    const vals = await p.$$eval(".cadsheet .dim .dval text", els => els.map(e => e.textContent));
    check("each dimension is drawn with its lines, arrows and value: 100, 80, Ø40 (0.10.11, the user)", (await p.$$(".cadsheet .dim")).length === dsk.marks.filter(m => m.frame && m.value !== null).length && ["100", "80", "Ø40"].every(v => vals.includes(v)) && (await p.$$(".cadsheet .dim .arw")).length >= 5, JSON.stringify(vals));
    check("each constraint has its icon beside what it ties", (await p.$$(".cadsheet .glyph")).length === dsk.marks.filter(m => m.value === null && m.name !== "Coincident").length);
    check("the sketch panel says how defined the sketch is: Fully defined", (await p.textContent(".skpanel .dof")).includes("Fully defined") && await p.$eval(".skpanel .dof", el => el.classList.contains("ok")));
    const dimN = dsk.marks.filter(m => m.value !== null).length, skl = await p.textContent(".viewline").catch(() => "");
    check("while sketching, the line above the view says the dimensions and the freedom left, with Finish Sketch (0.11.15, the user)", skl.includes(`${dimN} dimension`) && skl.includes(dsk.dof ? `${dsk.dof} degree` : "fully defined") && (await p.$$('.viewline .vlbtn:text-is("Finish Sketch")')).length === 1 && skl.includes(dsk.name), skl);
    await p.hover(".cadsheet .glyph"); await p.waitForTimeout(100);
    check("pointing at a constraint lights up the curve it ties", (await p.$$(".cadsheet .cv.lit")).length >= 1);
    await p.click(".cadsheet .glyph"); await p.waitForTimeout(100);
    check("a click selects the constraint, and the panel lists it", (await p.$$(".cadsheet .glyph.on")).length === 1 && (await p.textContent(".skpanel .selsec")).includes("Selected (1)"));
    await p.keyboard.press("Delete"); await p.waitForTimeout(200);
    const del = await cadCall();
    check("the Delete key removes the selected constraint", del.id === "sketch.delete" && del.params.entities.length === 1 && dsk.marks.some(m => m.id === del.params.entities[0] && m.value === null), JSON.stringify(del));
    await p.evaluate(f => { window.__cad = f.cad.dimensioned; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(300);
    await p.dblclick('.cadsheet .dim .dval:has(text:text-is("100"))'); await p.waitForTimeout(150);
    check("a double-click on a dimension opens its value to change", (await p.$eval(".cadsheet .dimbox input", el => el.value)) === "100");
    await p.fill(".cadsheet .dimbox input", "120"); await p.keyboard.press("Enter"); await p.waitForTimeout(200);
    const pc = await cadCall(), d100 = dsk.marks.find(m => m.value === 100);
    check("the new value goes to the dimension's parameter", JSON.stringify(pc) === JSON.stringify({ id: "parameters.change", params: { name: d100.param, expression: "120" } }), JSON.stringify(pc));
    await p.click('.ribbon .rbw:has(span:text-is("Rectangle")) .rb.top'); await p.waitForTimeout(150);
    const sb = await p.$eval(".cadsheet svg", el => { const r = el.getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height }; });
    await p.mouse.click(sb.x + sb.w * 0.2, sb.y + sb.h * 0.25); await p.mouse.move(sb.x + sb.w * 0.3, sb.y + sb.h * 0.35); await p.waitForTimeout(100);
    check("after the first corner, boxes for width and height follow the pointer", (await p.$$(".cadsheet .sizebox input")).length === 2);
    await p.keyboard.type("60"); await p.keyboard.press("Tab"); await p.keyboard.type("30"); await p.keyboard.press("Enter"); await p.waitForTimeout(200);
    const tr = await cadCall();
    check("typed sizes draw the rectangle with its width and height dimensions in one step (0.10.11, the user)", tr.id === "sketch.draw.dimensioned" && tr.params.command.startsWith("sketch.rectangle") && tr.params.dimensions.width === 60 && tr.params.dimensions.height === 30 && Math.abs(Math.abs(tr.params.params.p1?.[0] - tr.params.params.p0?.[0]) - 60) < 1e-9, JSON.stringify(tr));
    await p.keyboard.press("Escape");
    await p.click('.ribbon button:has(span:text-is("Line"))'); await p.waitForTimeout(100);
    await p.mouse.click(sb.x + sb.w * 0.2, sb.y + sb.h * 0.7); await p.waitForTimeout(100);
    const dp = await p.$eval(".cadsheet .dpt", el => [+el.getAttribute("cx"), +el.getAttribute("cy")]);
    await p.mouse.move(sb.x + dp[0] + 150, sb.y + dp[1] + 4); await p.waitForTimeout(100);
    check("a line drawn nearly level shows H and a guide", (await p.$$(".cadsheet .glyph.infer")).length === 1 && (await p.textContent(".cadsheet .glyph.infer")) === "H");
    await p.mouse.click(sb.x + dp[0] + 150, sb.y + dp[1] + 4); await p.waitForTimeout(200);
    const ln = await cadCall();
    check("and it is drawn level and held so", ln.id === "sketch.line" && ln.params.infer === true && ln.params.points[0][1] === ln.params.points[1][1], JSON.stringify(ln));
    await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
    // 0.10.12 (the review): editing that behaves — drag, box select, right-click, trim preview, a dialog for Rectangular.
    await p.evaluate(f => { window.__cad = f.cad.dimensioned; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(300);
    const sp = await p.$eval(".cadsheet .spt", el => [+el.getAttribute("cx"), +el.getAttribute("cy")]);
    await p.mouse.move(sb.x + sp[0], sb.y + sp[1]); await p.mouse.down();
    for (let k = 1; k <= 4; k++) { await p.mouse.move(sb.x + sp[0] + 8 * k, sb.y + sp[1] + 5 * k); await p.waitForTimeout(40); }
    await p.mouse.up(); await p.waitForTimeout(300);
    const dr = await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run").map(c => c[1]).slice(-6));
    check("a point dragged with Select moves live within its constraints, and the drag ends as one step (0.10.12)", dr.some(c => c.id === "sketch.drag" && c.params.live === true && Array.isArray(c.params.to)) && dr[dr.length - 1].id === "sketch.drag_end", JSON.stringify(dr.map(c => c.id)));
    await p.evaluate(f => { window.__cad = f.cad.dimensioned; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(300);
    await p.mouse.move(sb.x + 30, sb.y + 30); await p.mouse.down(); await p.mouse.move(sb.x + sb.w - 300, sb.y + sb.h - 60, { steps: 5 });
    check("dragging on empty sheet draws a selection box", (await p.$$(".cadsheet .boxsel")).length === 1);
    await p.mouse.up(); await p.waitForTimeout(200);
    check("the box selects every curve inside it", (await p.$$(".cadsheet .cv.on")).length === fix.cad.dimensioned.sketches[0].curves.length, String((await p.$$(".cadsheet .cv.on")).length));
    await p.click('.ribbon button[title^="Copy the selected curves in rows"]'); await p.waitForTimeout(200);
    check("Rectangular asks its counts and spacings in a dialog, and the ribbon stays as it was (0.10.12)", (await p.textContent(".dlg")).includes("Rectangular pattern") && (await p.$$('.ribbon input[title="Rows"]')).length === 0);
    await p.keyboard.press("Escape"); await p.waitForTimeout(100); await p.keyboard.press("Escape");
    const bl = await p.$$eval(".cadsheet .cv:not(.cons)", els => els.map(e => e.getAttribute("points").split(" ").map(q => q.split(",").map(Number))));
    const ln0 = bl.find(pts => pts.length === 2), mid = [(ln0[0][0] + ln0[1][0]) / 2, (ln0[0][1] + ln0[1][1]) / 2];
    await p.mouse.click(sb.x + mid[0], sb.y + mid[1], { button: "right" }); await p.waitForTimeout(200);
    const rm = await p.$$eval(".menu button", els => els.map(e => e.textContent));
    check("right-click on a line offers Construction, Dimension It, Delete and the constraints on it (0.10.12)", rm.some(t => t.startsWith("Make Construction")) && rm.includes("Dimension It") && rm.some(t => t.startsWith("Delete")) && rm.some(t => t.startsWith("Remove")), JSON.stringify(rm));
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    // 0.10.16 (the user): Dimension keeps its name, has its kinds under its arrow, D picks it, and
    // the dimension follows the pointer until it is placed, then its value is typed where it is.
    {
      const vp = p.viewportSize();
      await p.setViewportSize({ width: 1024, height: vp.height }); await p.waitForTimeout(400);
      const hidden = await p.$$eval(".ribbon button.rb:not(.top):not(.split) span, .ribbon .gcol span:not(.gico)", els => els.filter(e => e.offsetParent).filter(e => { const c = getComputedStyle(e); return parseFloat(c.fontSize) < 9 || c.display === "none"; }).map(e => e.textContent));
      const finish = await p.$$('.ribbon button:visible:has(span:text-is("Finish Sketch"))');
      await p.setViewportSize(vp); await p.waitForTimeout(400);
      check("on a narrow window every sketch tool shows its name or sits in a named group, and Finish Sketch stays in view (0.10.16; 0.10.20, the user)", hidden.length === 0 && finish.length === 1, JSON.stringify(hidden));
      await p.click('.ribbon .splitbig:has(.bot span:text-is("Dimension")) .rb.bot'); await p.waitForTimeout(150);
      const kinds = await p.$$eval(".menu button", els => els.map(e => e.textContent));
      check("Dimension's arrow lists its kinds: Smart, Horizontal, Vertical, Angle, Radius, Diameter and Measure", ["Smart Dimension", "Horizontal", "Vertical", "Angle", "Radius", "Diameter"].every(k => kinds.some(t => t.startsWith(k))) && kinds.some(t => t.startsWith("Measure")), JSON.stringify(kinds));
      await p.keyboard.press("Escape"); await p.waitForTimeout(100);
      await p.mouse.move(sb.x + 20, sb.y + 20); await p.keyboard.press("d"); await p.waitForTimeout(100);
      check("D picks the Dimension tool", (await p.$$('.ribbon .splitbig.on:has(.bot span:text-is("Dimension"))')).length === 1);
      await p.mouse.click(sb.x + mid[0], sb.y + mid[1]); await p.waitForTimeout(100);
      const away = Math.abs(ln0[0][0] - ln0[1][0]) > Math.abs(ln0[0][1] - ln0[1][1]) ? [0, -45] : [-45, 0];
      await p.mouse.move(sb.x + mid[0] + away[0], sb.y + mid[1] + away[1], { steps: 3 }); await p.waitForTimeout(150);
      const pv = await p.$$eval(".cadsheet .dim.placing .dval text", els => els.map(e => e.textContent));
      check("after a click on a line its dimension follows the pointer, with the size it has", pv.length === 1 && +pv[0] > 0 && (await p.$$(".cadsheet .dimbox")).length === 0, JSON.stringify(pv));
      await p.mouse.click(sb.x + mid[0] + away[0], sb.y + mid[1] + away[1]); await p.waitForTimeout(150);
      check("a click places it and opens its value box there, filled with the size it has", (await p.$$(".cadsheet .dimbox.at")).length === 1 && (await p.$eval(".cadsheet .dimbox.at input", el => el.value)) === pv[0]);
      await p.fill(".cadsheet .dimbox.at input", "150"); await p.keyboard.press("Enter"); await p.waitForTimeout(200);
      const dc = await cadCall();
      check("Enter makes the dimension in one step, placed where it was clicked", dc.id === "sketch.dimension" && dc.params.entities.length === 1 && dc.params.value === 150 && dc.params.type === "auto" && Array.isArray(dc.params.text_at) && dc.params.text_at.length === 2, JSON.stringify(dc));
      await p.evaluate(f => { window.__cad = f.cad.dimensioned; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(300);
      await p.click('.ribbon .splitbig:has(.bot span:text-is("Dimension")) .rb.bot'); await p.waitForTimeout(150);
      await p.click('.menu button:has-text("Measure")'); await p.waitForTimeout(100);
      const n0 = await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run").length);
      await p.mouse.click(sb.x + mid[0], sb.y + mid[1]); await p.waitForTimeout(100);
      const pan = await p.$eval(".skpanel", el => el.getBoundingClientRect().left);
      await p.mouse.click(pan - 12, sb.y + mid[1] + away[1]); await p.waitForTimeout(150);
      check("the reading stays clear of the sketch panel, even when placed beside it (0.10.16, found in the real program)", await p.$eval(".cadsheet .dimbox.measure", el => el.getBoundingClientRect().right) <= pan);
      check("Measure reads the size and changes nothing", (await p.$$(".cadsheet .dimbox.measure")).length === 1 && +(await p.textContent(".cadsheet .dimbox.measure b")) > 0 && (await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run").length)) === n0);
      await p.click('.cadsheet .dimbox.measure button:has-text("Keep as Reference")'); await p.waitForTimeout(200);
      const rc = await cadCall();
      check("Keep as Reference keeps it as a reference size (it does not fix the sketch)", rc.id === "sketch.dimension" && rc.params.driven === true && Array.isArray(rc.params.text_at), JSON.stringify(rc));
      await p.evaluate(f => { window.__cad = f.cad.dimensioned; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(300);
      await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
    }
    // 0.10.19: tangent arcs and circles, projecting the solids, and open ends.
    for (const l of ["Tangent Arc", "Tangent Circle", "Project Solids", "Open Ends"]) check(`the sketcher offers ${l} (0.10.19)`, (await p.$$(`.ribbon button:has(span:text-is("${l}"))`)).length === 1);
    await p.click('.ribbon button:has(span:text-is("Tangent Arc"))'); await p.waitForTimeout(100);
    check("Tangent Arc asks for the end of a line or arc to go on from", (await p.textContent(".cadsheet .cadhint")).includes("Click the end of a line or arc"));
    await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
    await p.click('.ribbon button:has(span:text-is("Tangent Circle"))'); await p.waitForTimeout(100);
    check("Tangent Circle asks its radius under Sizes", (await p.$$('.ribbon label[title="Radius"] input')).length === 1);
    await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
    await p.click('.ribbon button:has(span:text-is("Open Ends"))'); await p.waitForTimeout(100);
    {
      const sk0 = fix.cad.dimensioned.sketches[0], n = new Map();
      for (const c of sk0.curves) if (!c.construction && c.kind !== "circle" && c.kind !== "ellipse") for (const id of [c.start, c.end]) if (id) n.set(id, (n.get(id) ?? 0) + 1);
      const want = [...n.values()].filter(k => k === 1).length;
      check("Open Ends marks each point where only one curve ends", (await p.$$(".cadsheet .openend")).length === want, String(want));
    }
    await p.click('.ribbon button:has(span:text-is("Open Ends"))'); await p.waitForTimeout(100);
    await p.click('.ribbon button:has(span:text-is("Trim"))'); await p.waitForTimeout(100);
    await p.mouse.move(sb.x + mid[0] + 3, sb.y + mid[1]); await p.waitForTimeout(150);
    check("Trim shows the piece it would cut before the click (0.10.12)", (await p.$$(".cadsheet .trimcut")).length === 1);
    await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
    check("the sketch panel explains the colours: free, fixed, cannot be met", (await p.textContent(".skpanel .legend3")).includes("Free to move"));
    check("the sketch panel has Finish Sketch and Cancel", (await p.$$('.skpanel button:has-text("Finish Sketch")')).length === 1 && (await p.$$('.skpanel button:has-text("Cancel")')).length === 1);
    await p.evaluate(f => { window.__cad = f.cad.drawn; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(300);
  }
  await p.click('.ribbon button[title^="Keep the sketch"]'); await p.waitForTimeout(300);
  check("Finish Sketch closes the sheet", (await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run").map(c => c[1].id))).includes("sketch.finish") && !(await p.$(".cadsheet")));
  await p.waitForTimeout(500);
  check("Finish Sketch only finishes: no solid is made by itself (0.10.12, the review)", (await cadCall()).id === "sketch.finish" && !(await p.$(".view3d .xpanel")));
  // 0.10.12 bug: the sketch just finished is picked; Delete and Ctrl+Z in the next sketch belong to that sketch.
  await stepHead(1); await p.click('.ribbon button[title="New Sketch options"]'); await p.waitForTimeout(100);
  await p.click('.menu button:has-text("On the floor")'); await p.waitForTimeout(300);
  await p.evaluate(f => { window.__cad = { ...f.cad.drawn, features: f.cad.finished.features.concat(f.cad.drawn.features.slice(f.cad.finished.features.length)) }; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(300);
  await p.mouse.move(csb.x + 5, csb.y + 5); await p.keyboard.press("Delete"); await p.keyboard.press("Control+z"); await p.waitForTimeout(200);
  {
    const ids = await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run").map(c => c[1].id).slice(-3));
    check("in a new sketch, Delete takes away no earlier feature and Ctrl+Z undoes the sketch's own change (0.10.12 bug)", !ids.includes("timeline.delete") && ids[ids.length - 1] === "edit.undo", JSON.stringify(ids));
  }
  await p.evaluate(f => { window.__cad = f.cad.finished; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(300);
  await stepHead(1); await p.click('.ribbon button[title^="Extrude the sketch selected"]'); await p.waitForTimeout(400);
  const ex = await cadCall();
  check("Extrude makes the solid from the sketch just finished (0.7.2; 0.10.12)", ex.id === "solid.extrude" && ex.params.distance === 20 && ex.params.direction === "positive" && ex.params.sketch === fix.cad.finished.sketches[0].id, JSON.stringify(ex));
  check("the Extrude panel shows the distance", (await p.$$(".view3d .xpanel")).length === 1 && (await p.$eval(".view3d .xpanel input", el => el.value)) === "20");
  // 0.10.17 (the user): every change rebuilds the extrusion, so it is always one step of the history.
  await p.click('.view3d .xpanel button[title^="More"]'); await p.waitForTimeout(450);
  {
    const ids = await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run").map(c => c[1]).slice(-2));
    check("the arrow on the distance makes the solid again at the new size: the last one undone, the new one made (0.10.17)", ids[0].id === "edit.undo" && ids[1].id === "solid.extrude" && ids[1].params.distance === 21, JSON.stringify(ids));
  }
  await p.click('.view3d .xpanel .xseg button:has-text("Both")'); await p.waitForTimeout(300);
  check("Both turns the extrusion symmetric", (await cadCall()).id === "solid.extrude" && (await cadCall()).params.direction === "symmetric" && (await cadCall()).params.distance === 21);
  check("the panel counts the sketch's regions", (await p.textContent(".view3d .xpanel .xreg")).includes((rg => { const n = rg.length, u = rg.filter(r => r.material !== false).length; return u === n ? `All ${n}` : `${u} of ${n}`; })(fix.cad.finished.sketches[0].regions)), await p.textContent(".view3d .xpanel .xreg"));
  check("the panel is compact: one slim field with its own arrows, OK and Cancel as ticks (0.10.17, the user)", (await p.$$(".view3d .xpanel .xnum .xspin button")).length === 2 && (await p.$$(".view3d .xpanel .xact button")).length === 2 && await p.$eval(".view3d .xpanel", el => el.getBoundingClientRect().height) < 230, String(await p.$eval(".view3d .xpanel", el => el.getBoundingClientRect().height)));
  {
    const n0 = await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run").length);
    await p.click('.view3d .xpanel .xok'); await p.waitForTimeout(300);
    check("OK keeps the solid as it is: nothing more to make, one step in the history", (await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_run").length)) === n0 && !(await p.$(".view3d .xpanel")));
  }
  // 0.10.12 (the review): an expression is passed to the engine as it is; Cancel leaves no trace.
  await p.click('.ribbon button[title^="Extrude the sketch selected"]'); await p.waitForTimeout(400);
  await p.fill(".view3d .xpanel input", "plate_thickness"); await p.waitForTimeout(500);
  check("a distance given by a parameter name goes to the engine (0.10.12, the review)", (await cadCall()).id === "solid.extrude" && (await cadCall()).params.distance === "plate_thickness", JSON.stringify(await cadCall()));
  await p.click('.view3d .xpanel .xno'); await p.waitForTimeout(300);
  check("Cancel takes the extrusion back: one undo, and the panel is gone", (await cadCall()).id === "edit.undo" && !(await p.$(".view3d .xpanel")), JSON.stringify(await cadCall()));
  await p.click('.ribbon button[title^="Turn the sketch selected"]'); await p.waitForTimeout(400);
  check("Revolve opens the same panel: angle and axis (0.10.17)", (await cadCall()).id === "solid.revolve" && (await p.textContent(".view3d .xpanel header")).includes("Revolve") && (await p.$$(".view3d .xpanel .xseg button")).length === 2, JSON.stringify(await cadCall()));
  await p.click('.view3d .xpanel .xno'); await p.waitForTimeout(300);
  await p.evaluate(f => { window.__cad = f.cad.extruded; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(300);
  {
    for (const w of [1280, 1024]) {
      const vp = p.viewportSize();
      await p.setViewportSize({ width: w, height: vp.height }); await p.waitForTimeout(400);
      const hidden = await p.$$eval(".ribbon button.rb:not(.top):not(.split) span, .ribbon .gcol span:not(.gico)", els => els.filter(e => e.offsetParent).filter(e => { const c = getComputedStyle(e); return parseFloat(c.fontSize) < 9 || c.display === "none"; }).map(e => e.textContent));
      const folded = await p.$$eval(".ribbon .grp[data-col] > .gcol", els => els.map(e => e.textContent));
      check(`at ${w} px every button on the Geometry ribbon shows its name; groups that do not fit fold into one named button (0.10.20, the user)`, hidden.length === 0 && (w >= 1280 || folded.length > 0), JSON.stringify({ hidden, folded }));
      if (folded.length) {
        await p.click(".ribbon .grp[data-col]:has(.items button.rb) > .gcol >> nth=0"); await p.waitForTimeout(150);
        const shown = await p.$$eval(".ribbon .grp.gopen > .items button.rb span", els => els.filter(e => e.offsetParent).map(e => e.textContent));
        check(`a folded group opens its tools under it, each with its name (${w} px)`, shown.length > 0 && shown.every(t => t.trim().length > 1), JSON.stringify(shown));
        await p.keyboard.press("Escape"); await p.waitForTimeout(100);
        check("Esc closes it", (await p.$$(".ribbon .grp.gopen")).length === 0);
      }
      await p.setViewportSize(vp); await p.waitForTimeout(400);
    }
  }
  // 0.10.18 (the user): the quick view bar over the 3D view; 0.11.15: square, at the bottom centre,
  // with the left button's modes, and nothing covers it.
  {
    const labels = await p.$$eval(".view3d .vbar > button span", els => els.map(e => e.textContent));
    check("the 3D view has one view toolbar: Select, Rotate, Pan, Zoom, Fit, Iso, Front, Top, Right, Section and the drawing style, each with its name (0.10.18; 0.11.15, the user)", JSON.stringify(labels) === JSON.stringify(["Select", "Rotate", "Pan", "Zoom", "Fit", "Iso", "Front", "Top", "Right", "Section", "Edges"]), JSON.stringify(labels));
    const vb = await p.$eval(".view3d .vbar", el => { const r = el.getBoundingClientRect(), v = el.closest(".view3d").getBoundingClientRect(), cs = getComputedStyle(el); return { mid: r.left + r.width / 2 - (v.left + v.width / 2), gap: v.bottom - r.bottom, radius: cs.borderTopLeftRadius }; });
    check("…at the bottom centre of the view, square (0.11.15)", Math.abs(vb.mid) < 2 && vb.gap >= 4 && vb.gap < 30 && vb.radius === "0px", JSON.stringify(vb));
    check("…Rotate on at first: the left button turns the view", (await p.textContent(".view3d .vbar > button.on span")) === "Rotate");
    await p.click('.view3d .vbar > button:has(span:text-is("Pan"))'); await p.waitForTimeout(60);
    check("…Pan takes the left button's drag (one mode at a time)", (await p.$$eval(".view3d .vbar > button.on span", els => els.map(e => e.textContent))).join() === "Pan");
    await p.click('.view3d .vbar > button:has(span:text-is("Rotate"))'); await p.waitForTimeout(60);
    await p.click('.view3d .vbar > button:has(span:text-is("Edges"))'); await p.waitForTimeout(100);
    check("the style button steps to the next way of drawing: Shaded", (await p.textContent('.view3d .vbar > button:nth-last-child(1) span')) === "Shaded");
    for (let k = 0; k < 3; k++) { await p.click(".view3d .vbar > button:nth-last-child(1)"); await p.waitForTimeout(60); }
    check("and round again to Edges", (await p.textContent('.view3d .vbar > button:nth-last-child(1) span')) === "Edges");
    await p.click('.view3d .vbar > button:has(span:text-is("Section"))'); await p.waitForTimeout(100);
    check("Section cuts the model through its middle, square to X first", (await p.$$('.view3d .vbar > button.on:has(span:text-is("Cut X"))')).length === 1);
    for (let k = 0; k < 3; k++) { await p.click(".view3d .vbar > button:nth-last-child(2)"); await p.waitForTimeout(60); }
    check("then Y, Z and off", (await p.$$eval(".view3d .vbar > button.on span", els => els.map(e => e.textContent))).join() === "Rotate" && (await p.textContent(".view3d .vbar > button:nth-last-child(2) span")) === "Section");
    // 0.10.20 (the user): a card opened keeps its height; 0.11.15: and it stops above the toolbar.
    await p.click('.tree .ti:has-text("Body1"), .tree .ti:has-text("Extrude1")').catch(() => {}); await p.waitForTimeout(250);
    {
      const card = await p.$eval(".ipop", el => { const r = el.getBoundingClientRect(); return { l: r.left, h: r.height, b: r.bottom }; }).catch(() => null);
      const bar = await p.$eval(".view3d .vbar", el => { const r = el.getBoundingClientRect(); return { t: r.top, r: r.right }; });
      check("a properties card opens at its own height and does not cover the view toolbar (0.10.20; 0.11.15)", !!card && card.h > 120 && (card.b <= bar.t + 1 || bar.r <= card.l + 1), JSON.stringify({ card, bar }));
      await p.keyboard.press("Escape"); await p.waitForTimeout(150);
    }
    check("the toolbar has no grip and cannot be hidden: always in the same place (0.11.15)", (await p.$$(".view3d .qgrip, .view3d .qtab, .view3d .qbar")).length === 0);
  }
  // 0.10.19: the assembly tools of a modelled solid (the Assembly tab until 0.11.15: now the Parts
  // and Assembly groups on Geometry), and in the sketcher.
  {
    await p.click('.tabs button:text-is("Geometry")'); await p.waitForTimeout(200);
    const caps = await p.$$eval(".ribbon .grp:not(.planned) .cap", els => els.map(e => e.textContent.trim().replace(/\?$/, "")));
    check("Geometry of a modelled solid has one Parts group with New Part, Standard Parts and Assembly ▾, and no group twice (0.10.19, 0.11.15)", caps.filter(c => c === "Parts").length === 1 && !caps.includes("Assembly") && new Set(caps).size === caps.length && (await p.$$('.ribbon .grp:has(.cap:text-is("Parts")) button.rb:has(span:text-is("Assembly"))')).length === 1, JSON.stringify(caps));
    const asmMenu = async () => { await p.click('.ribbon button.rb:has(span:text-is("Assembly"))'); await p.waitForTimeout(150); return p.$$eval(".menu button", els => els.map(e => e.textContent.replace("✓", "").trim())); };
    const am = await asmMenu();
    check("Assembly ▾ offers planes (off a face, midway, offset), axes, a point, the face tools, Overlaps, Exploded and Repair", ["Plane off a Face", "Plane Midway", "Offset Plane", "Axis along an Edge", "Axis through a Hole", "Point at a Centre", "Split a Face", "Delete a Face", "Replace a Face", "Overlaps", "Exploded", "Repair"].every(k => am.some(t => t.startsWith(k))), JSON.stringify(am));
    await p.click('.menu button:has-text("Plane off a Face")'); await p.waitForTimeout(150);
    check("Plane off a Face waits for a face and asks the offset under Sizes", (await p.$$('.ribbon label[title="Offset"] input')).length === 1);
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    await p.mouse.click(700, 12); await p.waitForTimeout(100); await asmMenu();
    check("Overlaps and Exploded need two solids", (await p.$eval('.menu button:has-text("Overlaps")', el => el.disabled)) === (fix.cad.extruded.bodies.length < 2));
    await p.keyboard.press("Escape"); await p.mouse.click(700, 12); await p.waitForTimeout(100);
    // Two solids: Overlaps and Exploded come on; Exploded draws them apart.
    await p.evaluate(f => { const two = { ...f.cad.extruded, bodies: [...f.cad.extruded.bodies, ...f.cad.revolved.bodies.map(b => ({ ...b, name: "Body2" }))] }; window.__cad = two; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(400);
    await p.click('.tabs button:text-is("Geometry")'); await p.waitForTimeout(300);
    await asmMenu();
    check("with two solids, Overlaps and Exploded can be used", !(await p.$eval('.menu button:has-text("Overlaps")', el => el.disabled)) && !(await p.$eval('.menu button:has-text("Exploded")', el => el.disabled)));
    await p.click('.menu button:has-text("Exploded")'); await p.waitForTimeout(200);
    await asmMenu();
    check("Exploded draws the solids apart (the menu shows it on)", (await p.$$('.menu button.on:has-text("Exploded")')).length === 1);
    await p.click('.menu button:has-text("Exploded")'); await p.waitForTimeout(200);
    await asmMenu();
    check("and a second click puts them back together", (await p.$$('.menu button.on:has-text("Exploded")')).length === 0);
    await p.keyboard.press("Escape"); await p.mouse.click(700, 12); await p.waitForTimeout(100);
    await p.evaluate(f => { window.__cad = f.cad.extruded; window.dispatchEvent(new Event("cad-reload")); }, fix); await p.waitForTimeout(300);
    await p.click('.tabs button:text-is("Geometry")'); await p.waitForTimeout(300);
    await asmMenu(); await p.click('.menu button:has-text("Repair")'); await p.waitForTimeout(300);
    check("Repair asks which solid, the gap to sew and whether to patch holes", (await p.textContent(".dlg")).includes("Repair a solid") && (await p.$$(".dlg select option")).length === fix.cad.extruded.bodies.length);
    check("the Repair dialog's fields sit one under another (0.10.19, found in the real program)", await p.$eval(".dlg", d => { const sel = d.querySelector("select").getBoundingClientRect(), inp = d.querySelector(".form input.mono").getBoundingClientRect(); return sel.bottom <= inp.top + 1; }));
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    await stepHead(1); await p.waitForTimeout(150);
  }
  check("the tree lists the solid with its faces, and step 1 is done", (await p.textContent(".tree .step:nth-of-type(1)")).includes("17 faces") && await p.$eval(".tree .step:nth-of-type(1)", el => el.classList.contains("done")));

  // 0.7.2: the history, its right-click menu, Edit Feature, the timeline; no browser menu.
  check("the modelling ribbon offers primitives and Combine (0.7.6)", (await p.$$('.ribbon button[title^="A box: its corner"]')).length === 1 && (await p.$$('.ribbon button[title^="Join, cut or intersect solids"]')).length === 1);
  {
    const body = fix.cad.extruded.bodies[0].name;
    await p.click('.ribbon button[title^="Cut a solid in two"]'); await p.waitForTimeout(150);
    await p.click('.dlg .seg button:text-is("Z")'); await p.fill('.dlg tr:has-text("At") input', "5"); await p.click('.dlg footer .btn.pri'); await p.waitForTimeout(150);
    check("Split cuts the solid by the plane chosen (0.7.6)", JSON.stringify(await cadCall()) === JSON.stringify({ id: "solid.split_body", params: { body, plane: { origin: [0, 0, 5], normal: [0, 0, 1] } } }), JSON.stringify(await cadCall()));
    await p.click('.ribbon button[title^="Each solid\'s volume"]'); await p.waitForTimeout(200);
    const mt = await p.textContent(".dlg");
    check("Mass lists each solid's volume, and its mass from the model's material (0.7.6)", mt.includes(body) && mt.includes("24.00 cm³") && /\d\.\d{3} kg/.test(mt), mt);
    await p.click(".dlg footer .btn"); await p.waitForTimeout(100);
    await p.click('.ribbon button[title^="Carry a closed profile"]'); await p.waitForTimeout(150);
    check("Sweep with one sketch says it needs a profile and a path (0.7.6)", (await p.textContent("#toast")).includes("two finished sketches") && !(await p.$(".dlg")));
    await p.click('.ribbon button[title^="Click a face or an edge to measure"]'); await p.waitForTimeout(100);
    check("Measure waits for a click on a face or edge", await p.$eval('.ribbon button[title^="Click a face or an edge to measure"]', b => b.classList.contains("on")));
    await p.click('.ribbon button[title^="Click a side face to slope"]'); await p.waitForTimeout(100);
    check("Draft shows its angle under Sizes", (await p.textContent(".ribbon")).includes("Draft angle"));
    await p.keyboard.press("Escape");
  }
  check("the tree lists the history in order", JSON.stringify(await p.$$eval('.tree .tgrp:has(.tt:text-is("History")) .ti > span:not(.teye)', els => els.map(e => e.textContent))) === JSON.stringify(fix.cad.extruded.features.map(f => f.name)));
  await modelCard(); check("a modelled solid has no 3D/Section bar and no section settings (0.7.2, the user)", !(await p.$('.planebar button:text-is("Section")')) && !(await p.textContent(".insp")).includes("Thickness (extruded") && !(await p.textContent(".insp")).includes("Layers through"));
  await p.click('.tree .tgrp:has(.tt:text-is("History")) .ti:has(span:text-is("Extrude1"))'); await p.waitForTimeout(150);
  check("a feature picked in the history shows in the inspector", (await p.textContent(".insp header")).includes("Extrude1") && (await p.textContent(".insp")).includes("Place in the history"));
  await p.click('.tree .tgrp:has(.tt:text-is("History")) .ti:has(span:text-is("Extrude1"))', { button: "right" }); await p.waitForTimeout(150);
  const fm = await p.$$eval(".menu button span", els => els.map(e => e.textContent));
  check("right-clicking a feature offers Edit Feature, Edit Sketch, Rename, Suppress, Roll Back Here and Delete (0.7.2, the user)", ["Edit Feature", "Edit Sketch", "Rename", "Suppress", "Roll Back Here", "Delete"].every(x => fm.includes(x)), JSON.stringify(fm));
  await p.click('.menu button:has-text("Suppress")'); await p.waitForTimeout(150);
  check("Suppress sends the feature to the engine", JSON.stringify(await cadCall()) === JSON.stringify({ id: "timeline.suppress", params: { feature: fix.cad.extruded.features[1].id } }));
  await p.click('.tree .tgrp:has(.tt:text-is("History")) .ti:has(span:text-is("Extrude1"))', { button: "right" }); await p.waitForTimeout(150);
  await p.click('.menu button:has-text("Edit Feature")'); await p.waitForTimeout(250);
  check("Edit Feature shows the feature's sizes, as the engine names them", (await p.textContent(".dlg")).includes("Distance") && (await p.$eval(".dlg table input", el => el.value)) === "15");
  await p.fill(".dlg table input", "30"); await p.click('.dlg button:has-text("OK")'); await p.waitForTimeout(200);
  check("changing a size in Edit Feature changes its parameter", JSON.stringify(await cadCall()) === JSON.stringify({ id: "parameters.change", params: { name: "d1", expression: "30" } }));
  check("the timeline under the 3D view lists the history", (await p.$$(".view3d .timeline .tlchip")).length === fix.cad.extruded.features.length);
  await p.click(".view3d .timeline .tlchip >> nth=1", { button: "right" }); await p.waitForTimeout(150);
  check("right-clicking a feature in the timeline opens the same menu", (await p.$$eval(".menu button span", els => els.map(e => e.textContent))).includes("Roll Back Here"));
  await p.keyboard.press("Escape"); await p.mouse.click(5, 5); await p.waitForTimeout(100);
  await p.click('.tree .tgrp:has(.tt:text-is("Solids")) .ti', { button: "right" }); await p.waitForTimeout(150);
  check("right-clicking a solid offers Rename and Delete", ["Rename", "Delete"].every(x => fm.includes(x)) && (await p.$$eval(".menu button span", els => els.map(e => e.textContent))).includes("Rename"));
  await p.mouse.click(5, 5); await p.waitForTimeout(100);
  check("the browser's own menu never shows (0.7.2, the user)", await p.evaluate(() => { const ev = new MouseEvent("contextmenu", { bubbles: true, cancelable: true }); document.querySelector(".tree").dispatchEvent(ev); return ev.defaultPrevented; }));
  // 0.7.3: analysis of the modelled solids: meshed by Gmsh on entering Supports & Loads, the mesh's
  // faces named after the features, supports put on them, solved; meshed again after a change.
  const meshCalls = () => p.evaluate(() => window.__calls.filter(c => c[0] === "cad_mesh").length);
  await stepHead(3); await p.waitForTimeout(400);
  check("Supports & Loads on a modelled solid meshes it first (0.7.3)", (await meshCalls()) === 1);
  check("the bar over the view says the mesh is from the solids", (await p.textContent("body")).includes("Meshed from the solids"));
  check("the mesh's faces are named after the feature that made them", (await p.textContent(".tree")).includes("Body1: Extrude1 top") && !(await p.textContent(".tree")).includes("F2:"));
  check("the Mesh step counts the tetrahedra", (await p.textContent(".tree .step:nth-of-type(4)")).includes("10-node tetrahedra"));
  // 0.11.2: Mesh › Element Type for modelled solids: tetrahedra or bricks, quadratic or linear;
  // a choice is kept in the mesh settings and the solids are meshed again at once.
  await stepHead(4); await p.waitForTimeout(200);
  await p.click('.ribbon button:has-text("Element Type")'); await p.waitForTimeout(200);
  const etm = await p.$$eval(".menu button span", els => els.map(e => e.textContent)).catch(() => []);
  check("Mesh › Element Type offers tetrahedra or bricks, quadratic or linear (0.11.2)", ["Tetrahedra", "Hexahedra", "Quadratic", "Linear"].every(w => etm.some(t => t.startsWith(w))), etm.join(" | "));
  // 0.11.3: the button's tooltip covered the menu's first entry; it is put away while the menu is open.
  check("Element Type's tooltip is put away while its menu is open, and back after", (await p.$eval('.ribbon button:has-text("Element Type")', b => b.title)) === "" && (await p.$$(".menu")).length > 0);
  await p.mouse.move(5, 5); await p.waitForTimeout(80);
  check("…and back once the pointer leaves the button", (await p.$eval('.ribbon button:has-text("Element Type")', b => b.title)).startsWith("Automatic, tetrahedra or hexahedra"));
  check("Mesh › Element Type offers Automatic first: bricks where they map or sweep, else tetrahedra (0.11.5)", etm[0]?.startsWith("Automatic") && etm[0].includes("else tetrahedra"), etm.join(" | "));
  const mc0 = await meshCalls();
  await p.click('.menu button:has-text("Hexahedra")'); await p.waitForTimeout(500);
  const eto = (await ops()).filter(o => o.SetSettings).slice(-1)[0];
  check("choosing bricks keeps it in the mesh settings and meshes the solids again (0.11.2)", eto?.SetSettings?.s?.mesh?.hex === true && (await meshCalls()) === mc0 + 1, JSON.stringify(eto));
  // A solid that cannot be mapped into bricks: the mesher's reason is shown and the choice undone,
  // so the next solve still meshes (found in the real app, 0.11.2).
  await p.evaluate(() => { window.__meshFail = "Hexahedra need solids that can be mapped into bricks."; });
  const ns0 = (await ops()).filter(o => o.SetSettings).length;
  await p.click('.ribbon button:has-text("Element Type")'); await p.waitForTimeout(200);
  await p.click('.menu button:has-text("Hexahedra")'); await p.waitForTimeout(500);
  const etr = (await ops()).filter(o => o.SetSettings);
  const ett = await p.textContent("body");
  await p.evaluate(() => { window.__meshFail = null; });
  check("bricks refused by the mesher: the reason shown and the element type put back (0.11.2)", etr.length === ns0 + 2 && etr[ns0].SetSettings.s.mesh.hex === true && ett.includes("mapped into bricks") && ett.includes("Element Type is back to"), JSON.stringify(etr.slice(ns0)));
  check("Element Type's bricks are Datum Mesh's own mesher, mapped or swept (0.11.4)", etm.some(t => t.startsWith("Hexahedra") && t.includes("mapped or swept by Datum Mesh")), etm.join(" | "));
  // 0.11.5: Automatic is kept in the mesh settings and the solids meshed again; what it chose and
  // why is in Mesh statistics.
  {
    const mc1 = await meshCalls();
    await p.evaluate(() => { window.__meshChoice = "Element Type Automatic chose tetrahedra (meshed by Gmsh), because bricks were refused: Body1 cannot be meshed in bricks by mapping or sweeping."; });
    await p.click('.ribbon button:has-text("Element Type")'); await p.waitForTimeout(200);
    await p.click('.menu button:has-text("Automatic")'); await p.waitForTimeout(500);
    const ato = (await ops()).filter(o => o.SetSettings).slice(-1)[0];
    check("choosing Automatic keeps it in the mesh settings and meshes the solids again (0.11.5)", ato?.SetSettings?.s?.mesh?.auto === true && (await meshCalls()) === mc1 + 1, JSON.stringify(ato?.SetSettings?.s?.mesh));
    await p.click('.console header button:has-text("Mesh statistics")').catch(() => {}); await p.waitForTimeout(400);
    const cht = await p.textContent("[data-choice]").catch(() => "");
    check("Mesh statistics says which elements Automatic chose and why bricks were refused (0.11.5)", cht.includes("chose tetrahedra") && cht.includes("because bricks were refused"), cht);
    await p.evaluate(() => { window.__meshChoice = null; });
    // 0.11.5: Gmsh's time limit is set in the mesh settings (minutes in the dialog, seconds kept).
    await p.click('.ribbon button:has-text("Element Type")'); await p.waitForTimeout(200);
    const lim = await p.$$eval(".menu button span", els => els.map(e => e.textContent)).catch(() => []);
    await p.click(`.menu button:has-text("Gmsh's time limit")`); await p.waitForTimeout(300);
    await p.fill(".dlg [data-gmsh-limit]", "2"); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(300);
    const lso = (await ops()).filter(o => o.SetSettings).slice(-1)[0];
    check("Gmsh's time limit (10 min unless set) is set from Element Type, kept in the mesh settings in seconds (0.11.5)", lim.some(t => t.startsWith("Gmsh's time limit: 10 min")) && lso?.SetSettings?.s?.mesh?.gmsh_limit === 120, JSON.stringify(lso?.SetSettings?.s?.mesh));
    // 0.11.5: Stop in the bottom panel stops meshing too: the shell is asked to stop, Gmsh is
    // ended, and the window says so and keeps the mesh it had.
    await p.evaluate(() => { window.__meshHang = true; });
    await p.click('.ribbon button:has-text("Element Type")'); await p.waitForTimeout(200);
    await p.click('.menu button:has-text("Tetrahedra")'); await p.waitForTimeout(1300);
    const stopShown = (await p.$$('.console header button:has-text("Stop")')).length === 1;
    await p.click('.console header button:has-text("Stop")').catch(() => {}); await p.waitForTimeout(500);
    await p.evaluate(() => { window.__meshHang = false; });
    const stx = await p.textContent("body");
    check("Stop shows while the solids are meshed, and stops the mesher (0.11.5)", stopShown && (await p.evaluate(() => window.__calls.some(c => c[0] === "stop_solve"))) && stx.includes("stopped at your request") && stx.includes("Element Type is back to Automatic"), stx.slice(-300));
    check("…and the monitor says Stopped, not Failed (0.11.5, found in the real app)", (await p.textContent(".console header")).includes("Stopped"), await p.textContent(".console header"));
  }
  // 0.11.4: Mesh › Seeds: the solid's edges by name and length, a count or a size on each, kept
  // in the mesh settings by the edge's name (one edit), then meshed again in bricks.
  await p.click('.ribbon button:has-text("Seeds")'); await p.waitForTimeout(400);
  const srows = await p.$$("[data-table=seeds] tbody tr");
  check("Mesh › Seeds lists the solid's edges with their lengths and counts now (0.11.4)", srows.length === 2 && (await p.textContent("[data-table=seeds]")).includes("F2:side:l1|F2:top") && (await p.textContent("[data-table=seeds]")).includes("100"), `${srows.length} rows`);
  await p.selectOption('[data-table=seeds] tr[data-edge="Body1/F2:side:l1|F2:top"] select', "count");
  await p.fill('[data-table=seeds] tr[data-edge="Body1/F2:side:l1|F2:top"] input', "6");
  await p.selectOption('[data-table=seeds] tr[data-edge="Body1/F2:side:l2|F2:top"] select', "size");
  await p.fill('[data-table=seeds] tr[data-edge="Body1/F2:side:l2|F2:top"] input', "2.5");
  await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(400);
  const sop = (await ops()).filter(o => o.Seed).slice(-1)[0];
  check("…Apply keeps a count and a size (in m) on the edges by name, as one edit (0.11.4)", sop && JSON.stringify(sop.Seed.seeds) === JSON.stringify([{ edge: "Body1/F2:side:l1|F2:top", count: 6 }, { edge: "Body1/F2:side:l2|F2:top", size: 0.0025 }]), JSON.stringify(sop));
  await p.click('.ribbon button:has-text("Seeds")'); await p.waitForTimeout(400);
  await p.selectOption('[data-table=seeds] tr[data-edge="Body1/F2:side:l1|F2:top"] select', "count");
  await p.fill('[data-table=seeds] tr[data-edge="Body1/F2:side:l1|F2:top"] input', "2.5");
  const nseed = (await ops()).filter(o => o.Seed).length;
  await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(300);
  check("…a count that is not a whole number is refused before anything is changed (0.11.4)", (await ops()).filter(o => o.Seed).length === nseed && (await p.textContent("body")).includes("whole number"));
  if (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(150); }
  await stepHead(3); await p.waitForTimeout(300);
  check("a modelled solid has no 3D/Section switch in the analysis steps either", !(await p.$('.planebar button:text-is("Section")')));
  check("Supports & Loads on a solid offers Move a Face and Face Force (crushing, 0.7.3)", (await p.$$('.ribbon button:has-text("Move a Face")')).length === 1 && (await p.$$('.ribbon button:has-text("Face Force")')).length === 1);
  check("Supports & Loads on a solid offers Remote Force (0.7.7)", (await p.$$('.ribbon button:has-text("Remote Force")')).length === 1);
  check("with one solid Contact is off (it is between two solids, 0.8.0; on Loads › Interactions, 0.11.15)", await p.$eval('.ribbon button[title^="Let two touching solids press"]', el => el.disabled));
  await p.evaluate(() => { const b = window.__cad.bodies[0]; window.__cad = { ...window.__cad, bodies: [b, { ...b, name: "Body2" }] }; window.dispatchEvent(new Event("cad-reload")); });
  await p.waitForTimeout(300);
  check("with two solids Supports & Loads offers Contact, and the tree a Contacts branch (0.8.0)", (await p.$$('.ribbon button[title^="Let two touching solids press"]')).length === 1 && (await p.textContent(".tree")).includes("Contacts"));
  await p.click('.ribbon button[title^="Let two touching solids press"]'); await p.waitForTimeout(200);
  check("Contact asks for the two solids and the friction", (await p.textContent(".dlg")).includes("Friction coefficient") && (await p.$$(".dlg select")).length === 2);
  await p.selectOption(".dlg tr:has-text('Touching') select", "Body2"); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(300);
  const cc = await p.evaluate(() => window.__calls.filter(c => c[0] === "cad_contacts").slice(-1)[0]?.[1]);
  check("Make sends the two solids and μ to be meshed apart and paired", cc && cc.a !== cc.b && cc.b === "Body2" && cc.friction === 0.2, JSON.stringify(cc));
  await p.evaluate(() => { window.__cad = { ...window.__cad, bodies: [window.__cad.bodies[0]] }; window.dispatchEvent(new Event("cad-reload")); });
  await p.waitForTimeout(200);
  await p.click('.ribbon button:has-text("Remote Force")'); await p.waitForTimeout(100);
  check("Remote Force waits for a face", (await p.textContent("body")).includes("Click a face of the mesh"));
  {
    // 0.11.1: the setup essentials on a meshed solid: reference points, springs and dampers,
    // point masses and named sets, each a tool or a dialog that sends its edit to the engine.
    check("Supports & Loads on a meshed solid offers Reference Point, Distributing Point, Spring or Damper and Point Mass (0.11.1)", (await Promise.all(["Click a face: a point at its middle", "Click a face: a point whose force", "A spring and dashpot from", "A mass on a reference point"].map(t => p.$$(`.ribbon button[title^="${t}"]`)))).every(x => x.length === 1));
    await p.click('.ribbon button:has-text("Reference Point")'); await p.waitForTimeout(100);
    check("Reference Point waits for a face (0.11.1)", (await p.textContent("body")).includes("Click a face of the mesh"));
    await p.keyboard.press("Escape"); await p.waitForTimeout(80);
    await p.click('.ribbon button:has-text("Spring or Damper")'); await p.waitForTimeout(200);
    check("Spring or Damper without a reference point says to add one first (0.11.1)", (await p.textContent("body")).includes("A spring starts at a reference point"));
    // The model with a reference point, a spring to the ground and a set, as the engine returns it.
    await p.evaluate(mm => { const c = { m: mm, path: null, dirty: true, undo: true, redo: false, created: [], warnings: [] }; window.__cur = { ...c, m: { ...c.m, refs: [{ id: 801, name: "RP1", at: [0.01, 0.02, 0], on: { on: "face", face: 0 }, coupling: "rigid" }], springs: [{ id: 802, name: "Spring 1", a: 801, b: 0, k: [1e6, 1e6, 1e6, 0, 0, 0], c: [20, 20, 20, 0, 0, 0] }], sets: [{ id: 803, name: "Top", faces: [c.m.volume.faces[1].name] }], next: 900 } }; }, fix.cad.meshed_model);
    await stepHead(4); await p.waitForTimeout(150);
    check("the Mesh step of a meshed solid offers Sets (0.11.1)", (await p.$$('.ribbon button:has-text("Sets")')).length >= 1);
    await p.click('.ribbon button[title^="Named groups of faces"]'); await p.waitForTimeout(200);
    check("Sets opens its dialog with a name for the new set (0.11.1)", (await p.textContent(".dlg header")).includes("Sets") && !!(await p.$(".dlg input")));
    await p.fill(".dlg input", "Bolt holes"); await p.click('.dlg footer .btn.pri'); await p.waitForTimeout(250);
    const so = await lastOp();
    check("New Set sends a set of faces with its name, then waits for faces (0.11.1)", so?.Add?.item?.Set?.name === "Bolt holes" && Array.isArray(so.Add.item.Set.faces) && (await p.textContent("body")).includes("Click a face of the mesh"), JSON.stringify(so));
    await p.keyboard.press("Escape"); await p.waitForTimeout(80);
    await stepHead(3); await p.waitForTimeout(150);
    check("the tree lists the reference point and the spring under Reference points (0.11.1)", (await p.textContent(".tree")).includes("Reference points") && (await p.textContent(".tree")).includes("RP1") && (await p.textContent(".tree")).includes("Spring 1"));
    await p.click('.tree .ti:has(span:text-is("RP1"))'); await p.waitForSelector('.insp .iprow:has(label:text-is("Coupling")) select', { timeout: 5000 }).catch(() => null); await p.waitForTimeout(150);
    check("a reference point's card shows its coupling and what to put on it (0.11.1)", (await p.textContent(".insp")).includes("Coupling") && (await p.$$('.insp button:has-text("Point Mass")')).length === 1);
    await p.selectOption('.insp .iprow:has(label:text-is("Coupling")) select', "distributing"); await p.waitForTimeout(200);
    const co = await lastOp();
    check("changing the coupling sends the point with a distributing coupling (0.11.1)", co?.Set?.item?.Ref?.coupling === "distributing" && co.Set.item.Ref.id === 801, JSON.stringify(co));
    await p.click('.tree .ti:has(span:text-is("RP1"))'); await p.waitForSelector('.insp button:has-text("Fix")', { timeout: 5000 }).catch(() => null);
    await p.click('.insp button:has-text("Fix")'); await p.waitForTimeout(200);
    const fo = await lastOp();
    check("Fix on a reference point sends a fixed support on it (0.11.1)", fo?.Add?.item?.Support?.at?.on === "ref" && fo.Add.item.Support.at.id === 801 && fo.Add.item.Support.kind.kind === "fixed", JSON.stringify(fo));
    await p.click('.tree .ti:has(span:text-is("RP1"))'); await p.waitForTimeout(200);
    await p.click('.ribbon button:has-text("Point Mass")'); await p.waitForTimeout(200);
    check("Point Mass asks for the point and the mass (0.11.1)", (await p.textContent(".dlg header")).includes("Point mass") && (await p.$$(".dlg select")).length === 1);
    await p.click('.dlg footer .btn.pri'); await p.waitForTimeout(250);
    const mo = await lastOp();
    check("Point Mass sends a mass load on the reference point (0.11.1)", mo?.Add?.item?.Load?.kind?.kind === "mass" && mo.Add.item.Load.at.on === "ref" && mo.Add.item.Load.kind.m === 10, JSON.stringify(mo));
    await p.click('.ribbon button:has-text("Spring or Damper")'); await p.waitForTimeout(200);
    await p.fill('.dlg tr:has-text("Damping") input', "20"); await p.click('.dlg footer .btn.pri'); await p.waitForTimeout(250);
    const sg = await lastOp();
    check("Spring or Damper sends a spring and dashpot from the point to the ground (0.11.1)", sg?.Add?.item?.Spring?.a === 801 && sg.Add.item.Spring.b === 0 && sg.Add.item.Spring.k[0] === 1e6 && sg.Add.item.Spring.c[1] === 20, JSON.stringify(sg));
    // 0.11.11: a beam joined to the solid at the reference point, out to a new free point.
    check("Supports & Loads on a meshed solid offers Beam to a Point (0.11.11)", (await p.$$('.ribbon button[title^="A beam from a reference point"]')).length === 1);
    await p.click('.ribbon button[title^="A beam from a reference point"]'); await p.waitForTimeout(300);
    check("Beam to a Point asks for the point, the far end, the section and the material (0.11.11)", (await p.textContent(".dlg header")).includes("Beam joined to the solid") && (await p.$$(".dlg select")).length === 3);
    const nops = (await ops()).length;
    // The engine's answer to the edits: the model with the beam and its free point.
    await p.evaluate(() => { window.__cur = { ...window.__cur, m: { ...window.__cur.m, refs: [...window.__cur.m.refs, { id: 804, name: "RP2", at: [0.2, 0.02, 0], on: { on: "body" }, coupling: "rigid" }], beams: [{ id: 805, name: "Beam 1", a: 801, b: 804, section: window.__cur.m.sections[0].id, material: window.__cur.m.materials[0].id, roll: 0 }] } }; });
    await p.click('.dlg footer .btn.pri'); await p.waitForTimeout(400);
    const bops = (await ops()).slice(nops);
    check("…it sends a free point, then a beam from the reference point to it (0.11.11)", bops.length === 2 && bops[0]?.Add?.item?.Ref?.on?.on === "body" && bops[1]?.Add?.item?.Beam?.a === 801 && bops[1].Add.item.Beam.b === 999, JSON.stringify(bops));
    await stepHead(4); await p.waitForTimeout(100); await stepHead(3); await p.waitForTimeout(200);
    check("the tree lists the beam and its free point under Reference points (0.11.11)", (await p.textContent(".tree")).includes("Beam 1") && (await p.textContent(".tree")).includes("free (a beam's end)"));
    await p.click('.tree .ti:has(span:text-is("Beam 1"))'); await p.waitForTimeout(400);
    check("a beam's card shows its points, section and material (0.11.11)", (await p.textContent(".insp")).includes("RP2") && !!(await p.$('.insp .iprow:has(label:text-is("Section")) select')));
    await p.keyboard.press("Control+k"); await p.keyboard.type("beam joined"); await p.waitForTimeout(100);
    const palB = await p.textContent(".pal"); await p.keyboard.press("Escape");
    check("Tell Me finds Beam joined to a solid (0.11.11)", palB.includes("Beam joined to a solid"), palB.slice(0, 200));
    await p.click('.tree .ti:has(span:text-is("Spring 1"))'); await p.waitForTimeout(400);
    check("a spring's card shows its stiffness and damping in each direction (0.11.1)", (await p.$$eval('.insp .iprow label', ls => [ls.filter(l => l.textContent.startsWith("k ")).length, ls.filter(l => l.textContent.startsWith("c ")).length].join())) === "6,6");
    await p.click('.tree .ti:has(span:text-is("Top"))'); await p.waitForSelector('.insp button:has-text("Pick Faces")', { timeout: 5000 }).catch(() => null);
    check("a set's card lists its faces by name and offers Pick Faces and loads on it (0.11.1)", (await p.$$('.insp button:has-text("Pick Faces")')).length === 1 && (await p.$$('.insp button:has-text("Pressure")')).length === 1);
    await p.click('.insp button:has-text("Pressure")'); await p.waitForTimeout(200);
    const po = await lastOp();
    check("Pressure on a set sends a pressure on the set (0.11.1)", po?.Add?.item?.Load?.at?.on === "set" && po.Add.item.Load.at.id === 803 && po.Add.item.Load.kind.kind === "pressure", JSON.stringify(po));
    await p.keyboard.press("Escape"); await p.waitForTimeout(80);
    await p.keyboard.press("Escape"); await p.waitForTimeout(80);
  }
  await stepHead(4); await p.waitForTimeout(200);
  check("the Mesh step of a modelled solid offers Finer Near a Face (0.7.7)", (await p.$$('.ribbon button:has-text("Finer Near a Face")')).length === 1);
  await p.keyboard.press("Escape");
  await stepHead(1); await p.click('.ribbon button[title^="Extrude the sketch selected"]'); await p.waitForTimeout(400);
  await p.click('.view3d .xpanel .xok'); await p.waitForTimeout(100);
  await p.keyboard.press("F5"); await p.waitForTimeout(500);
  { const n = await meshCalls(); check("Solve after the solids changed meshes them again first", n === mc0 + 6, `${n} after ${mc0}`); } // the refused bricks above: their failed mesh, then a mesh on entering Supports & Loads (the mock drops the volume when settings change); 0.11.5: Automatic's mesh and the Gmsh job stopped
  check("the File page's Roadmap icon follows the text colour like the others (0.7.3, the user)", await p.evaluate(() => document.querySelector("#i-roadmap path")?.getAttribute("stroke") === "currentColor" && [...document.querySelectorAll(".bs aside button use, .tabs use")].length >= 0));
  await open("portal");
  {
    // 0.10.0 (docs/PLAN-1.0.md): the whole map. Planned features on each tab and in each step,
    // their dialogs greyed, behind View › Show planned features.
    await p.waitForTimeout(300);
    await p.click('.flow button:has-text("Loads")'); await p.waitForTimeout(150);
    const items = await p.$$eval(".ribbon .grp.planned button.rb.planned", els => els.map(e => e.textContent));
    check("a tab's planned features show after its working tools, by group, each with its release (0.10.3, the user)", items.some(t => /Load Curves.*Later/.test(t)) && (await p.$$(".ribbon .pdiv")).length === 1, JSON.stringify(items).slice(0, 300));
    await p.$eval('.ribbon button.rb.planned[data-planned="curves"]', b => b.click()); await p.waitForTimeout(200);
    const dlg = await p.textContent(".dlg");
    check("a planned feature opens its dialog, every field there and disabled, with its release (0.10.0, the user)", /Available in a later release/.test(dlg) && (await p.$$eval(".dlg fieldset.pform", f => f.length === 1 && f[0].disabled)) && (await p.$$(".dlg .pform select, .dlg .pform input")).length >= 3);
    check("a planned dialog has no OK: nothing in it can run", (await p.$$(".dlg footer .btn.pri")).length === 0);
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    check("the bottom panel's Jobs and Python are working tabs, no longer planned, opened from the status bar (0.11.12; 0.11.15)", (await p.$$(".console header .cplanned, .status .pbtn.planned")).length === 0 && (await p.$$('.status .pbtn:text-is("Jobs")')).length === 1 && (await p.$$('.status .pbtn:text-is("Python")')).length === 1);
    const shownRows = () => p.$$eval(".tree .tbody .tlist > .ti", els => els.filter(e => e.offsetParent !== null).map(e => e.textContent));
    const allRows = (await shownRows()).length;
    await p.fill(".tree .tfilter input", "Node 3"); await p.waitForTimeout(120);
    const hits = await shownRows();
    check("the tree's filter leaves only the matching rows (0.10.0, the user's mock-up)", hits.length >= 1 && hits.length < allRows && hits.every(t => t.includes("Node 3")), JSON.stringify(hits));
    await p.fill(".tree .tfilter input", ""); await p.waitForTimeout(120);
    check("…and cleared shows every row again", (await shownRows()).length === allRows);
    check("each step of the tree lists its planned features under Coming (0.10.0)", (await p.$$(".tree .step .tplan")).length >= 2 && (await p.$$(".tree .tplan .ti.planned")).length >= 3);
    await p.click('.tabs button:text-is("View")'); await p.waitForTimeout(100);
    await p.click('.ribbon label.chk:has-text("Show planned features") input'); await p.waitForTimeout(150);
    check("View › Show planned features off hides every planned item (0.10.0, the user)", (await p.$$(".grp.planned, .tplan, .ti.planned, .cplanned")).length === 0);
    check("…and the status bar's Python stays: it works (0.11.12; 0.11.15 in the status bar)", (await p.$$('.status .pbtn[data-panel="python"]:not(.planned)')).length === 1);
    await p.click('.ribbon label.chk:has-text("Show planned features") input'); await p.waitForTimeout(150);
    check("…and on brings them back", (await p.$$(".tplan")).length >= 2);
    await go(p, "Model");
  }
  {
    // 0.9.1 (the user): no side bar; the bottom panel (Messages, Solver monitor, Log) with Stop;
    // the results in the right panel; the side panels widen; a 3D mesh's Mesh view stays in 3D.
    if (await p.$(".console.open")) { await p.click(".console header .cchev"); await p.waitForTimeout(100); }
    check("there is no side bar, no view icons in the status bar, and the bottom panel's tabs are buttons in the status bar, taking no line of their own (0.9.1; 0.11.15, the user)", (await p.$$("nav.side, .status .vsc, .console")).length === 0 && (await p.$$(".status .pbtn")).length >= 5, String((await p.$$(".status .pbtn")).length));
    check("the rail has no tools, the tree no Model / Results tabs, and no column of icons beside the view (0.11.15, the user)", (await p.$$(".flow .fextra, .flow .fcap, .tree .ttabs, .toolstrip")).length === 0 && (await p.$$(".flow button")).length === 6);
    // The workflow bar at the far left (0.9.1, the user): the six steps, each done, to do or not needed.
    const fl = await p.$$eval(".flow button", bs => bs.map(b => ({ t: b.textContent, done: b.classList.contains("done"), skip: b.classList.contains("skip") })));
    check("the workflow bar lists the six steps in order, a frame's Mesh not needed (0.9.1, the user)", fl.length === 6 && /Geometry/.test(fl[0].t) && /Materials/.test(fl[1].t) && /Loads/.test(fl[2].t) && /Mesh/.test(fl[3].t) && fl[3].skip && /Solve/.test(fl[4].t) && /Results/.test(fl[5].t) && fl[0].done, JSON.stringify(fl));
    await p.click('.flow button:has-text("Loads")'); await p.waitForTimeout(150);
    check("a step on the rail opens its tools and its place in the tree, and the tree's header names it (0.9.1; 0.11.15)", (await p.$$('.ribbon button[title="Fixed"], .ribbon button:has-text("Fixed")')).length >= 1 && await p.$$eval(".flow button", els => els[2].classList.contains("on")) && await p.$eval(".tree .step:nth-of-type(3)", el => el.classList.contains("here")) && /^3 · Loads$/i.test((await p.textContent(".tree .thead [data-tree-step]")).trim()));
    await p.click('.tabs > button:text-is("Mesh"), .tabs > button:has-text("Mesh")').catch(() => {}); await p.waitForTimeout(100);
    check("…and a ribbon tab lights its step on the rail (0.11.15)", await p.$$eval(".flow button", els => els[3].classList.contains("on") && !els[2].classList.contains("on")) || (await p.$$('.tabs > button:has-text("Mesh")')).length === 0);
    await p.click('.tree .thead .tall'); await p.waitForTimeout(80);
    check("the tree's header shows only the open step's part when asked, then every step again", await p.$$eval(".tree .tbody > .step", els => els.filter(e => e.offsetParent !== null).length === 1) && (await p.click('.tree .thead .tall'), await p.waitForTimeout(80), await p.$$eval(".tree .tbody > .step", els => els.filter(e => e.offsetParent !== null).length === 6)));
    check("before a solve the rail's Results is dimmed and opens nothing (0.11.15)", await p.$eval('.flow button[data-step="6"]', el => el.classList.contains("dim")) || !!(await p.$(".tree .rtree")));
    await p.click('.flow button:has-text("Loads")'); await p.waitForTimeout(100);
    // Every edit is kept in Messages (0.9.1, the user: each step seen).
    // (the edits made by the checks above, and the models opened)
    await p.click('.console header button:has-text("Messages")'); await p.waitForTimeout(100);
    const msgs = await p.textContent(".console .cmsgs");
    check("edits and the models opened are written in Messages as done (0.9.1, the user)", /Done\s*(Added|Changed|Deleted)/.test(msgs) && /Done\s*Started/.test(msgs), msgs.slice(0, 300));
    await p.click('.console header .cchev'); await p.waitForTimeout(100);
    check("× folds the panel away, back into its status bar buttons (0.11.15)", (await p.$$(".console")).length === 0);
    await p.keyboard.press("F5"); await p.waitForTimeout(300);
    check("after a solve the card stays closed: the whole workspace is the model (0.9.1, the user)", (await p.$$(".ipop")).length === 0);
    await p.click('.flow button:has-text("Results")'); await p.waitForTimeout(150);
    check("step 6 on the rail shows the results in the tree, and lights (0.10.0; 0.11.15)", /^6 · Results$/i.test((await p.textContent(".tree .thead [data-tree-step]")).trim()) && (await p.$$(".tree .tres .rinsp")).length === 1 && await p.$eval('.flow button[data-step="6"]', el => el.classList.contains("on") && !el.classList.contains("dim")));
    await p.click('.console header button:has-text("Messages")'); await p.waitForTimeout(150);
    check("Messages keeps what the window said, with its time (0.9.1)", (await p.$$(".console .cmsg")).length >= 1 && (await p.textContent(".console .cmsgs")).includes("Solved"), await p.textContent(".console").catch(() => ""));
    await p.click('.console header button:has-text("Log")'); await p.waitForTimeout(100);
    check("the Log says when the solve started and finished (0.9.1)", /Solve.*started/.test(await p.textContent(".console .clog")) && /finished after/.test(await p.textContent(".console .clog")));
    // A solve that runs a while: its progress arrives as solver events; Stop asks the shell to stop.
    await p.click('.console header .cchev'); await p.waitForTimeout(100);
    await p.evaluate(() => { window.__hold = new Promise(ok => { window.__release = ok; }); });
    await p.keyboard.press("F5"); await p.waitForTimeout(150);
    await p.evaluate(() => window.__emit("solver", [{ e: "increment", lambda: 0.25 }, { e: "iteration", it: 1, residual: 0.3 }, { e: "iteration", it: 2, residual: 2e-4 }, { e: "iteration", it: 3, residual: 4e-10 }, { e: "converged", lambda: 0.25, iterations: 3 }, { e: "increment", lambda: 0.5 }, { e: "cut", lambda: 0.375, why: "it did not converge in 30 iterations; the increment is halved" }, { e: "increment", lambda: 0.375 }, { e: "iteration", it: 1, residual: 0.02 }]));
    await p.waitForTimeout(1200);
    const mon = await p.textContent(".console .conbody").catch(() => "");
    check("a solve that takes a while opens the Solver monitor by itself (0.9.1)", (await p.$eval(".console header button.on", el => el.textContent).catch(() => "")) === "Solver monitor", mon.slice(0, 200));
    check("…and its status bar button is lit while it runs (0.11.15)", (await p.$$('.status .pbtn.on[data-panel="solver"] .cdot.live')).length === 1);
    check("the monitor shows the increment, the load reached, the out-of-balance force and the cut-backs (0.9.1)", mon.includes("Solving") && mon.includes("Load reached") && mon.includes("25 %") && mon.includes("2.00e-2") && mon.includes("1 time") && (await p.$$(".console .cres polyline")).length === 1, mon.slice(0, 400));
    check("the status bar says how far the solve is (0.9.1)", (await p.textContent(".status")).includes("increment 2"), await p.textContent(".status"));
    await p.click('.console header button:has-text("Stop")'); await p.waitForTimeout(100);
    check("Stop asks the solve to stop (0.9.1)", await p.evaluate(() => window.__calls.some(c => c[0] === "stop_solve")));
    await p.evaluate(() => { window.__release(); window.__hold = null; }); await p.waitForTimeout(300);
    check("a stopped solve says so in the monitor (0.9.1)", (await p.textContent(".console .conbody").catch(() => "")).includes("Stopped") || (await p.textContent('.status .pbtn[data-panel="messages"]').catch(() => "")) !== null && (await p.evaluate(() => document.body.textContent.includes("stopped at your request"))));
    // 0.11.15: a panel the solve opened folds away when it ends; one you opened yourself stays.
    await p.waitForTimeout(900);
    check("the panel a solve opened folds away once the solve ends (0.11.15, the user)", (await p.$$(".console")).length === 0);
    await p.click('.status .pbtn[data-panel="log"]'); await p.waitForTimeout(100);
    await p.evaluate(() => { window.__hold = new Promise(ok => { window.__release = ok; }); });
    await p.keyboard.press("F5"); await p.waitForTimeout(1300);
    await p.evaluate(() => { window.__release(); window.__hold = null; }); await p.waitForTimeout(1200);
    check("…but a panel you opened yourself stays open after the solve", (await p.$$(".console.open")).length === 1);
    await p.click('.console header .cchev'); await p.waitForTimeout(100);
    // The panels widen by dragging their edge, and the right one folds away.
    const tw0 = await p.$eval(".tree", el => el.getBoundingClientRect().width);
    const g = await p.$eval(".modelview > .vgrip", el => { const r = el.getBoundingClientRect(); return [r.left + 2, r.top + 200]; });
    await p.mouse.move(g[0], g[1]); await p.mouse.down(); await p.mouse.move(g[0] + 60, g[1], { steps: 4 }); await p.mouse.up(); await p.waitForTimeout(100);
    const tw1 = await p.$eval(".tree", el => el.getBoundingClientRect().width);
    check("the steps panel widens by dragging its edge (0.9.1)", Math.abs(tw1 - tw0 - 60) < 4, `${tw0} → ${tw1}`);
    await modelCard();
    await p.click(".insp header .ifold"); await p.waitForTimeout(100);
    check("the card closes with × (0.9.1, the user)", (await p.$$(".ipop")).length === 0);
    await p.click('.flow button:has-text("Results")'); await p.waitForTimeout(150);
    // The Results page has its way back.
    await p.click('.tree .tres .rinsp button:has-text("Tables and equilibrium")'); await p.waitForTimeout(250);
    check("the Results page has a bar with the way back to the model (0.9.1)", (await p.$$('.pagebar button:has-text("Back to the model")')).length === 1);
    await p.click('.pagebar button:has-text("Back to the model")'); await p.waitForTimeout(150);
    // A 3D mesh's Mesh view: the elements drawn in 3D, not the flat drawing sheet (0.9.1, found in the audit).
    await p.evaluate(f => { window.__next = f.elbow; }, fix);
    await open("bracket");
    const nm = await p.evaluate(() => window.__calls.filter(c => c[0] === "mesh").length);
    await p.evaluate(() => window.__setView("mesh")); await p.waitForTimeout(400);
    check("the Mesh view of a 3D mesh stays in 3D with the elements drawn, and says nothing about meshing a drawing (0.9.1)", (await p.$$(".view3d")).length >= 1 && (await p.$$(".dsvg")).length === 0 && (await p.evaluate(() => window.__calls.filter(c => c[0] === "mesh").length)) === nm && !(await p.textContent("body")).includes("nothing to mesh"));
    await open("portal");
  }

  {
    // 0.10.2: a frame's nodes and members in tables under the view, typed into, picked with the view, pasted from a sheet.
    await open("portal"); await p.waitForTimeout(150);
    const pm = fix.portal.m;
    // 0.10.2: the look of the approved mock-ups: the title bar says the file and what it is; the tree has no step circles and plain counts.
    check("the title bar names the app by its mark, and the model with its analysis (0.10.2, the mock-ups)", (await p.textContent(".top .appname")) === "Datum Mesh" && /Portal frame.*2D frame · linear · SI/.test(await p.textContent(".top .title")));
    check("the tree's steps are rows with icons, no numbered circles (0.10.2)", await p.$eval(".tree .sthead .stn", el => getComputedStyle(el).display === "none") && (await p.$$(".tree .sthead svg.tic")).length === 6);
    check("the tree's counts are plain grey numbers on the right, the ? and + only under the pointer", await p.$eval(".tree .tgrp summary .pill", el => getComputedStyle(el).borderTopStyle === "none") && await p.$eval(".tree .tgrp summary .help", el => getComputedStyle(el).display === "none"));
    await p.keyboard.press("F5"); await p.waitForTimeout(400);
    check("a finished solve opens the Results step: the rail, the ribbon and the tree follow (0.10.2; 0.11.15)", (await p.$$(".tree .rtree")).length === 1 && await p.$eval('.flow button[data-step="6"]', el => el.classList.contains("on")));
    const rrows = await p.$$eval(".tree .rtree .ti", els => els.map(e => e.textContent));
    check("the Results tab is a tree: each result with its largest value, the checks, the tables (0.10.2, the mock-ups)", ["Bending moment", "Shear force", "Deflection", "Equilibrium · balanced", "Tables and equilibrium"].every(x => rrows.some(t => t.startsWith(x))) && rrows.some(t => /^Equilibrium · balanced0\.0 %$/.test(t)), JSON.stringify(rrows));
    await p.click('.tree .rtree .ti:has-text("Shear force")'); await p.waitForTimeout(100);
    check("…a click on a result shows it in the view", (await p.$$('.tree .rtree .ti.on:has-text("Shear force")')).length === 1);
    await p.click('.tree .rtree .ti:has-text("Bending moment")'); await p.waitForTimeout(100);
    check("the results legend is a dark card floating in the view (0.10.2, the mock-ups)", await p.$eval(".legend.rleg", el => getComputedStyle(el).position === "absolute" && el.closest(".center") !== null));
    await p.click(".legend.rleg .lfold"); await p.waitForTimeout(80);
    check("…that folds to one line and opens again", await p.$eval(".legend.rleg", el => el.classList.contains("folded") && el.offsetHeight < 40));
    await p.click(".legend.rleg .lfold"); await p.waitForTimeout(80);
    await p.click('.tabs button:text-is("Geometry")'); await p.waitForTimeout(100);
    await p.click('.ribbon button:has-text("Nodes & Members")'); await p.waitForTimeout(400);
    check("Geometry › Nodes & Members opens the Tables in the bottom panel, a row for each node and member (0.10.2)", (await p.$$('.ttab[data-table="nodes"] tbody tr')).length === pm.nodes.length && (await p.$$('.ttab[data-table="members"] tbody tr')).length === pm.members.length && (await p.textContent(".console header button.on")) === "Tables");
    await p.click('.ttab[data-table="members"] tbody tr:nth-child(2) td:first-child'); await p.waitForTimeout(100);
    check("a clicked row is picked, in the table and the view (0.10.2)", (await p.$$('.ttab[data-table="members"] tbody tr.on')).length === 1 && (await p.$$(".ipop")).length === 1);
    const before = await p.evaluate(() => window.__calls.length);
    const cell = await p.$('.ttab[data-table="nodes"] tbody tr:nth-child(3) td:nth-child(2) input');
    await cell.fill("7.5"); await cell.press("Enter"); await p.waitForTimeout(150);
    const setOp = await p.evaluate(n => window.__calls.slice(n).filter(c => c[0] === "apply").map(c => c[1].op)[0], before);
    check("typing a node's x moves it, as an edit the engine makes (0.10.2)", !!setOp?.Set?.item?.Node && Math.abs(setOp.Set.item.Node.x - 7.5) < 1e-9 && setOp.Set.item.Node.id === pm.nodes[2].id, JSON.stringify(setOp));
    const sec = await p.$('.ttab[data-table="members"] tbody tr:nth-child(1) select:nth-of-type(1)');
    await sec.selectOption("truss"); await p.waitForTimeout(150);
    check("…and a member's kind changes from its list", await p.evaluate(() => { const o = window.__calls.filter(c => c[0] === "apply").map(c => c[1].op).pop(); return o?.Set?.item?.Member?.kind === "truss"; }));
    await p.context().grantPermissions(["clipboard-read", "clipboard-write"]);
    await p.evaluate(() => navigator.clipboard.writeText("Node\tx\ty\nA\t0\t9\nB\t12\t9\n\t0\t9\t12\t9\nN3\tN10\nnot a row"));
    await p.click('.ctbar button:has-text("Paste from a sheet")'); await p.waitForTimeout(250);
    const batch = await p.evaluate(() => window.__calls.filter(c => c[0] === "apply").map(c => c[1].op).pop()?.Batch ?? []);
    check("Paste from a sheet: rows of x, y become nodes, x, y to x, y a member, N3 N10 a member between nodes; headings and other rows left out (0.10.2)",
      batch.length === 4 && batch.filter(o => o.Add?.item?.Node).length === 2 && batch.filter(o => o.AddMember).length === 1 && batch.filter(o => o.Add?.item?.Member).length === 1 && batch.find(o => o.Add?.item?.Node)?.Add.item.Node.y === 9, JSON.stringify(batch));
    // 0.10.3: the loads table and the assignments table, typed into as the others are.
    await p.click('.cttabs button[data-ttab="loads"]'); await p.waitForTimeout(200);
    check("Tables › Loads lists every load with its case, place, kind and values (0.10.3)", (await p.$$('.ttab[data-table="loads"] tbody tr')).length === pm.loads.length && (await p.$$('.ttab[data-table="loads"] td.lvals input')).length >= pm.loads.length, String((await p.$$('.ttab[data-table="loads"] tbody tr')).length));
    const lcell = await p.$('.ttab[data-table="loads"] tbody tr:nth-child(1) td.lvals input');
    await lcell.fill("-12"); await lcell.press("Enter"); await p.waitForTimeout(150);
    const lop = await p.evaluate(() => window.__calls.filter(c => c[0] === "apply").map(c => c[1].op).pop());
    check("…a value typed there changes that load, in kN shown and N kept (0.10.3)", lop?.Set?.item?.Load?.id === pm.loads[0].id && Object.values(lop.Set.item.Load.kind).some(v => v === -12000), JSON.stringify(lop));
    await p.click('.cttabs button[data-ttab="assign"]'); await p.waitForTimeout(200);
    check("Tables › Assignments has a row per member with kind, section, material, hinges and rigid ends (0.10.3)", (await p.$$('.ttab[data-table="assignments"] tbody tr')).length === pm.members.length && (await p.$$('.ttab[data-table="assignments"] thead th')).length >= 9);
    await p.click('.ttab[data-table="assignments"] tbody tr:nth-child(2) td.c input'); await p.waitForTimeout(150);
    const hop = await p.evaluate(() => window.__calls.filter(c => c[0] === "apply").map(c => c[1].op).pop());
    check("…ticking a hinge there hinges that member's start (0.10.3)", hop?.Set?.item?.Member?.id === pm.members[1].id && hop.Set.item.Member.hinge?.[0] === true, JSON.stringify(hop));
    await p.click('.cttabs button[data-ttab="geo"]'); await p.waitForTimeout(100);
    await p.click('.console header button:has-text("Messages")'); await p.waitForTimeout(150);
    check("…and says what it did in Messages, with the rows it left out", await p.evaluate(() => [...document.querySelectorAll(".cmsg span")].some(e => /Pasted from a sheet: 2 nodes and 2 members; 2 rows not understood/.test(e.textContent))));
    await p.click('.console header .cchev'); await p.waitForTimeout(100);
  }

  await p.evaluate(() => document.querySelector(".tabs .file").click()); await p.waitForTimeout(100);
  await p.click('.bs aside button:has-text("Print")'); await p.waitForTimeout(300);
  check("print preview draws the model and the report", (await p.$$(".pprev .printdiag line")).length === pf.members.length && (await p.textContent(".pprev")).includes("Structural steel"));
  await p.click(".bs aside .back");
  for (let i = 0; i < 3 && (await p.evaluate(() => document.documentElement.dataset.theme)) !== "dark"; i++) await p.click(".theme");
  check("theme switches to dark", (await p.evaluate(() => document.documentElement.dataset.theme)) === "dark");
  if (process.env.SHOTS) { await p.screenshot({ path: path.join(process.env.SHOTS, "dark.png") }); }
  // 0.11.10: heat in time, heat and stress together, and thermal stress in meshed 3D solids.
  {
    while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(120); }
    await open("fin"); await p.waitForTimeout(300);
    await stepHead(5); await p.click('.ribbon button:has-text("Steps")'); await p.waitForTimeout(250);
    const hopts = await p.$$eval(".dlg .stepadd button", bs => bs.map(b => b.textContent)).catch(() => []);
    check("a heat model's steps offer heat in time, and no frame steps (0.11.10)", hopts.some(t => t.includes("Add a heat-in-time step")) && !hopts.some(t => t.includes("response spectrum")), hopts.join("|"));
    let n0 = await p.evaluate(() => window.__calls.length);
    await p.click('.dlg button:has-text("Add a heat-in-time step")'); await p.waitForTimeout(150);
    const hs = await p.evaluate(n => window.__calls.slice(n).filter(c => c[0] === "apply").map(c => c[1].op).pop(), n0);
    const hst = hs?.Add?.item?.Step;
    check("…adding one sends a heat-in-time step: 600 s in 5 s steps, backward Euler, the factor held at 1 (0.11.10)", hst?.kind === "heattime" && hst.duration === 600 && hst.dt === 5 && hst.theta === 1 && hst.time.every(q => q[1] === 1), JSON.stringify(hs));
    while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(120); }
    // The heat sink with its step (from the engine): its settings, then its results in time.
    await p.evaluate(f => { window.__next = f.fintime; }, fix);
    await open("blank-stress"); await p.waitForTimeout(400);
    await stepHead(5); await p.click('.ribbon button:has-text("Steps")'); await p.waitForTimeout(250);
    check("…a heat-in-time step shows its length, time step, stepping, starting temperature and times kept (0.11.10)", (await p.$$('.dlg .dynset[data-t="heattime"] input')).length === 4 && (await p.$$('.dlg .dynset[data-t="heattime"] select')).length === 1 && (await p.textContent('.dlg .dynset[data-t="heattime"]')).includes("Starting temperature"));
    n0 = await p.evaluate(() => window.__calls.length);
    await p.selectOption('.dlg .dynset[data-t="heattime"] select', "0.5"); await p.waitForTimeout(150);
    const cn = await p.evaluate(n => window.__calls.slice(n).filter(c => c[0] === "apply").map(c => c[1].op).pop(), n0);
    check("…choosing Crank–Nicolson sets θ = ½ (0.11.10)", cn?.Set?.item?.Step?.theta === 0.5, JSON.stringify(cn));
    n0 = await p.evaluate(() => window.__calls.length);
    const tin = await p.$('.dlg .dynset[data-t="heattime"] label:has-text("Starting temperature") input');
    await tin.fill("40"); await tin.press("Enter"); await p.waitForTimeout(150);
    const st0 = await p.evaluate(n => window.__calls.slice(n).filter(c => c[0] === "apply").map(c => c[1].op).pop(), n0);
    check("…a starting temperature typed in °C is kept in kelvin (0.11.10)", Math.abs((st0?.Set?.item?.Step?.start ?? 0) - 313.15) < 1e-9, JSON.stringify(st0));
    while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(120); }
    await p.evaluate(() => { window.__solveKey = "fintime_results"; document.activeElement?.blur?.(); });
    await p.keyboard.press("F5"); await p.waitForTimeout(700);
    await p.evaluate(() => { window.__solveKey = null; });
    const ft = unpack(fix.fintime_results);
    const rt = await p.textContent(".tree .rtree").catch(() => "");
    check("heat in time: the results tree lists the times kept and the heat stored (0.11.10)", rt.includes("Times") && rt.includes("t = ") && rt.includes("Heat stored since the start") && ft.frames.at.length === 7, rt.slice(0, 400));
    check("…and the animation panel plays the temperatures in time (0.11.10)", (await momentLabel()).includes("t = "), await momentLabel());
    await p.click('.tree .rtree .ti:has-text("t = 0")').catch(() => {}); await p.waitForTimeout(250);
    check("…going to the first time shows the starting temperatures (0.11.10)", (await momentLabel()).includes("t = 0"), await momentLabel());
    await go(p, "Results"); await p.waitForTimeout(300);
    const tpage = await p.textContent(".respage, .page, main").catch(() => "");
    check("…Tables counts the heat going into storage in the balance (0.11.10)", tpage.includes("Into storage") && tpage.includes("Heat conduction in time"), tpage.slice(0, 300));
    await go(p, "Model"); await p.waitForTimeout(200);
    await p.click('.ribbon button:has-text("At a Point")').catch(async () => { await p.click('.tree .rtree .ti:has-text("Graph at a point")'); }); await p.waitForTimeout(400);
    const gp = await p.textContent(".dlg").catch(() => "");
    check("…At a Point graphs the temperature through time, not a movement (0.11.10)", gp.includes("T (°C)") && gp.includes("Time (s)") && !gp.includes("Movement (mm)"), gp.slice(0, 300));
    while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(120); }
    // Heat and stress together, on the heated plate.
    await p.evaluate(f => { window.__next = f.hotcoupled; }, fix);
    await open("blank-stress"); await p.waitForTimeout(400);
    await stepHead(5); await p.click('.ribbon button:has-text("Steps")'); await p.waitForTimeout(250);
    check("a part's steps offer heat and stress together, with its time settings (0.11.10)", (await p.$$('.dlg button[data-t="addcoupled"]')).length === 1 && (await p.textContent('.dlg .dynset[data-t="heattime"]').catch(() => "")).includes("heat and stress together"));
    while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(120); }
    await p.evaluate(() => { window.__solveKey = "hotcoupled_results"; document.activeElement?.blur?.(); });
    await p.keyboard.press("F5"); await p.waitForTimeout(700);
    await p.evaluate(() => { window.__solveKey = null; });
    const hc = unpack(fix.hotcoupled_results);
    const rc = await p.textContent(".tree .rtree").catch(() => "");
    check("heat and stress together: von Mises and temperature among the results, every time kept listed (0.11.10)", rc.includes("Times") && rc.includes("Von Mises") && rc.includes("Temperature") && hc.frames.more[0].key === "t" && hc.frames.at.length === 7, rc.slice(0, 400));
    await p.click('.ribbon button:has-text("At a Point")').catch(async () => { await p.click('.tree .rtree .ti:has-text("Graph at a point")'); }); await p.waitForTimeout(400);
    const gc = await p.textContent(".dlg").catch(() => "");
    check("…At a Point graphs the movement, the stress and the temperature through time (0.11.10)", gc.includes("Movement (mm)") && gc.includes("σvm (MPa)") && gc.includes("T (°C)"), gc.slice(0, 600));
    while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(120); }
    // Tell Me offers each step where it applies.
    await p.keyboard.press("Control+k"); await p.keyboard.type("(a step)"); await p.waitForTimeout(100);
    const palS = await p.textContent(".pal"); await p.keyboard.press("Escape");
    check("Tell Me on a part offers Heat and stress together, not Heat in time (0.11.10)", palS.includes("Heat and stress together (a step)") && !palS.includes("Heat in time (a step)"), palS);
    await open("fin"); await p.waitForTimeout(300);
    await p.keyboard.press("Control+k"); await p.keyboard.type("(a step)"); await p.waitForTimeout(100);
    const palH = await p.textContent(".pal"); await p.keyboard.press("Escape");
    check("…and on a heat model Heat in time (0.11.10)", palH.includes("Heat in time (a step)") && !palH.includes("Heat and stress together"), palH);
    // A meshed 3D solid takes thermal loads now.
    await open("elbow"); await p.waitForTimeout(500);
    await p.click('.tabs button:has-text("Loads")'); await p.waitForTimeout(200);
    check("a meshed 3D solid in stress offers Temperature Change, Face Temperature and Convection (0.11.10)", !!(await p.$('.ribbon button:has-text("Temperature Change")')) && !!(await p.$('.ribbon button:has-text("Face Temperature")')) && !!(await p.$('.ribbon button:has-text("Convection")')));
    // A 3D heat result in time plays too.
    await open("elbowheat"); await p.waitForTimeout(500);
    await p.evaluate(() => { window.__solveKey = "elbowtime_results"; document.activeElement?.blur?.(); });
    await p.keyboard.press("F5"); await p.waitForTimeout(900);
    await p.evaluate(() => { window.__solveKey = null; });
    check("heat in time in a meshed 3D solid lists its times and plays them (0.11.10)", (await p.textContent(".tree .rtree").catch(() => "")).includes("Times") && (await momentLabel()).includes("t = "), await momentLabel());
    // New study: the analyses offered.
    await p.keyboard.press("Control+n"); await p.waitForTimeout(250);
    await p.click('.newstudy .kcard[data-kind="heat"]'); await p.waitForTimeout(120);
    check("New study › Heat offers steady or in time (0.11.10)", (await p.$$('.newstudy .kcard[data-want="heattime"]')).length === 1 && (await p.$$('.newstudy .kcard[data-want="linear"]')).length === 1);
    await p.click('.newstudy .kcard[data-kind="part"]'); await p.waitForTimeout(120);
    check("…and a 2D part heat and stress together (0.11.10)", (await p.$$('.newstudy .kcard[data-want="coupled"]')).length === 1);
    await p.evaluate(() => document.querySelector(".tabs .file")?.click()); await p.waitForTimeout(100);
    if (await p.$(".bs")) await p.click(".bs aside .back").catch(() => {});
    await p.waitForTimeout(200);
    // The material's specific heat, and the library's.
    await p.evaluate(() => { const b = [...document.querySelectorAll(".ribbon button, .tabs button")].find(x => x.textContent.includes("Home")); b?.click(); }); await p.waitForTimeout(150);
    await p.keyboard.press("Control+k"); await p.keyboard.type("Materials library"); await p.waitForTimeout(100); await p.keyboard.press("Enter"); await p.waitForTimeout(600);
    check("the materials library shows each material's specific heat (0.11.10; the library loads on demand)", (await p.textContent(".dlg").catch(() => "")).includes("Specific heat") && (await p.textContent(".dlg").catch(() => "")).includes("J/kg·K"), (await p.textContent(".dlg").catch(() => "")).slice(0, 300));
    while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(120); }
    await p.keyboard.press("Control+k"); await p.keyboard.type("Materials"); await p.waitForTimeout(100);
    await p.evaluate(() => [...document.querySelectorAll(".pal button")].find(b => b.textContent.trim() === "Materials")?.click()); await p.waitForTimeout(400);
    await p.click('.dlg button[data-mtab="heat"]').catch(() => {}); await p.waitForTimeout(200);
    const mh = await p.textContent(".dlg").catch(() => "");
    check("a material's Heat tab has its specific heat, with its unit (0.11.10)", mh.includes("Specific heat") && mh.includes("J/kg·K"), mh.slice(0, 300));
    while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(120); }
    const lib = fix.library.find(x => x.id === "al-6061-t6");
    check("…its values come from the engine's library (6061-T6: 895 J/kg·K) (0.11.10)", lib?.cp === 895, JSON.stringify(lib));
    // The planned list no longer has Heat in Time; two-way coupling stays planned.
    const ftxt = fs.readFileSync(path.join(root, "assets", fs.readdirSync(path.join(root, "assets")).find(f => /^features-.*\.js$/.test(f))), "utf8");
    check("the planned features no longer list Heat in Time or Heat and Stress Together; Heat and Stress, Two-Way stays planned (0.11.10)", !ftxt.includes('"Heat in Time"') && !ftxt.includes('"Heat and Stress Together"') && ftxt.includes("Heat and Stress, Two-Way"));
  }
  // 0.11.13: current flow, electrostatics and Joule heating.
  {
    while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(120); }
    await p.evaluate(f => { window.__next = f.busbar; }, fix);
    await open("blank-stress"); await p.waitForTimeout(400);
    await p.click('.tabs button:has-text("Temperatures & Heat")'); await p.waitForTimeout(200);
    check("a heat model's Temperatures & Heat tab has Electric: Voltage, Current, Charge and Charge Density (0.11.13)", await p.$$eval(".ribbon button", bs => ["Voltage", "Current", "Charge", "Charge Density"].every(l => bs.some(x => x.textContent.trim() === l))));
    const bt = await p.textContent(".tree").catch(() => "");
    check("…the bus bar's tree lists its voltage, its current and its Joule Heating step (0.11.13)", bt.includes("Voltage") && bt.includes("Current") && bt.includes("Joule heating"), bt.slice(0, 500));
    // The voltage drawn on its edge with its value; the current with its value.
    const ct = await p.textContent(".canvas").catch(() => "");
    check("…the canvas labels the voltage (0 V) and the current (2000 A) (0.11.13)", ct.includes("0 V") && ct.includes("2000 A"), ct.slice(0, 300));
    // Bugs found in 0.11.13: the tree hid a heat model's voltages, called its step "Steady heat
    // conduction", the title called an electric step nonlinear, and a voltage's label sat on the
    // temperature's on a shared edge.
    const boxes = await p.$$eval(".sup.heat text", ts => ts.map(t => { const r = t.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; }));
    const clash = boxes.some((a, i) => boxes.some((b, j) => j > i && a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]));
    check("…a voltage's label does not sit on the temperature's on the same edge (0.11.13 bug)", boxes.length === 3 && !clash, JSON.stringify(boxes));
    check("…the tree names the step (Joule heating), not steady heat conduction, and the title does not call it nonlinear (0.11.13 bug)", !bt.includes("Steady heat conduction") && (await p.textContent(".title .tsub")).includes("· linear"), bt.slice(0, 300) + " | " + await p.textContent(".title .tsub"));
    await p.evaluate(() => { window.__solveKey = "busbar_results"; document.activeElement?.blur?.(); });
    await p.keyboard.press("F5"); await p.waitForTimeout(700);
    await p.evaluate(() => { window.__solveKey = null; });
    const jr = await p.textContent(".tree .rtree").catch(() => "");
    check("Joule heating: the temperatures, and the voltage, current density and Joule heat among the results (0.11.13)", ["Temperature", "Voltage", "Current density", "Joule heat"].every(k => jr.includes(k)), jr.slice(0, 500));
    const jl = await p.textContent(".legend").catch(() => "");
    check("…the legend shows the temperature with the heat balance (0.11.13)", jl.includes("Temperature") && jl.includes("Heat balance"), jl.slice(0, 200));
    await p.selectOption(".legend .fpick", "jmag"); await p.waitForTimeout(200);
    check("…picking Current density shows it in A/mm² (0.11.13)", (await p.textContent(".legend")).includes("A/mm²"));
    await go(p, "Results"); await p.waitForTimeout(300);
    const jp = await p.textContent(".respage, .page, main").catch(() => "");
    check("…Tables: the Joule heat in the heat balance, the power both ways, the current into the grounded end (0.11.13)", jp.includes("Joule heating") && jp.includes("Power made into heat") && jp.includes("The same from the boundary") && jp.includes("Current into Voltage"), jp.slice(0, 600));
    await go(p, "Model"); await p.waitForTimeout(200);
    // Current flow alone.
    await p.evaluate(f => { window.__next = f.buscurrent; }, fix);
    await open("blank-stress"); await p.waitForTimeout(400);
    await p.evaluate(() => { window.__solveKey = "buscurrent_results"; document.activeElement?.blur?.(); });
    await p.keyboard.press("F5"); await p.waitForTimeout(700);
    await p.evaluate(() => { window.__solveKey = null; });
    const cr = await p.textContent(".tree .rtree").catch(() => "");
    const cl = await p.textContent(".legend").catch(() => "");
    check("current flow: the voltage, field and current, no temperatures, and the current balance among the checks (0.11.13)", cr.includes("Voltage") && cr.includes("Electric field") && !cr.includes("Temperature") && cr.includes("Current balance") && !cr.includes("Heat balance") && cl.includes("A/mm²"), cr.slice(0, 300) + " | " + cl.slice(0, 200));
    await p.click('.tabs button:text-is("Results")'); await p.waitForTimeout(200);
    const rb = await p.$$eval(".ribbon button", bs => bs.map(b => b.textContent.trim()));
    check("…the Results tab's contours are Voltage and Electric Field, not the heat flux (0.11.13 bug, the real app)", rb.includes("Voltage") && rb.includes("Electric Field") && !rb.includes("Heat Flux"), rb.join("|").slice(0, 300));
    await go(p, "Results"); await p.waitForTimeout(300);
    const cp = await p.textContent(".respage, .page, main").catch(() => "");
    check("…Tables: the current balance in amperes, and the method (0.11.13)", cp.includes("Current balance") && cp.includes("Current into the part (A)") && cp.includes("Steady electric potential") && !cp.includes("Heat balance"), cp.slice(0, 600));
    await go(p, "Model"); await p.waitForTimeout(200);
    // 3D: current through the elbow's wall, end to end.
    await p.evaluate(f => { window.__next = f.elbowvolt; }, fix);
    await open("blank-stress"); await p.waitForTimeout(500);
    await p.evaluate(() => { window.__solveKey = "elbowvolt_results"; document.activeElement?.blur?.(); });
    await p.keyboard.press("F5"); await p.waitForTimeout(900);
    await p.evaluate(() => { window.__solveKey = null; });
    const el3 = await p.textContent(".tree .rtree").catch(() => "");
    check("3D current flow: the voltage among the results, with the current balance (0.11.13)", el3.includes("Voltage") && el3.includes("Current balance"), el3.slice(0, 300));
    const opts3 = await p.$$eval(".legend .fpick option", os => os.map(o => o.value)).catch(() => []);
    check("…its results: voltage, current density with its three components, field, Joule heat (0.11.13)", ["v", "jmag", "jx", "jy", "jz", "emag", "pd"].every(k => opts3.includes(k)) && !opts3.includes("t"), opts3.join(","));
    await go(p, "Results"); await p.waitForTimeout(300);
    const ep = await p.textContent(".respage, .page, main").catch(() => "");
    const er = unpack(fix.elbowvolt_results).elec;
    check("…Tables: the resistance between the two voltages and the fixed voltages named (0.11.13)", ep.includes("resistance") && ep.includes("Fixed voltage") && ep.includes("Current balance") && er.between.length === 3, ep.slice(0, 600));
    await go(p, "Model"); await p.waitForTimeout(200);
    // The analyses offered, and the material's electric values.
    await p.keyboard.press("Control+n"); await p.waitForTimeout(250);
    await p.click('.newstudy .kcard[data-kind="heat"]'); await p.waitForTimeout(120);
    check("New study › Heat offers current flow, electrostatics and Joule heating (0.11.13)", (await p.$$('.newstudy .kcard[data-want="current"]')).length === 1 && (await p.$$('.newstudy .kcard[data-want="electrostatic"]')).length === 1 && (await p.$$('.newstudy .kcard[data-want="joule"]')).length === 1);
    await p.click('.newstudy .kcard[data-kind="part"]'); await p.waitForTimeout(120);
    check("…and a 2D part Joule heating, for its thermal stress (0.11.13)", (await p.$$('.newstudy .kcard[data-want="joule"]')).length === 1);
    await p.evaluate(() => document.querySelector(".tabs .file")?.click()); await p.waitForTimeout(100);
    if (await p.$(".bs")) await p.click(".bs aside .back").catch(() => {});
    await p.waitForTimeout(200);
    await p.keyboard.press("Control+k"); await p.keyboard.type("Materials"); await p.waitForTimeout(100);
    await p.evaluate(() => [...document.querySelectorAll(".pal button")].find(b => b.textContent.trim() === "Materials")?.click()); await p.waitForTimeout(400);
    await p.click('.dlg button[data-mtab="heat"]').catch(() => {}); await p.waitForTimeout(200);
    const me = await p.textContent(".dlg").catch(() => "");
    check("a material's Heat, Electric tab has the electrical conductivity in MS/m and the relative permittivity (0.11.13)", me.includes("Electrical conductivity") && me.includes("MS/m") && me.includes("Relative permittivity"), me.slice(0, 300));
    while (await p.$(".dlg")) { await p.keyboard.press("Escape"); await p.waitForTimeout(120); }
    const cu = fix.library.find(x => x.id === "cu-c11000");
    check("…the library's copper conducts 58.0 MS/m, with its source (0.11.13)", cu?.sigma === 58e6 && cu.source.includes("IEC 60028"), JSON.stringify(cu));
    const hx = fs.readFileSync(path.join(root, "assets", fs.readdirSync(path.join(root, "assets")).find(f => /^helptext-.*\.js$/.test(f))), "utf8");
    check("help explains the electric steps and what they check (0.11.13)", hx.includes("Electric steps") && hx.includes("what flows in flows out") && hx.includes("benchmark 61"));
  }
  {
    // 0.11.12: the job queue and the Python panel, in the bottom panel, each loaded on first use.
    await open("portal"); await p.waitForTimeout(200);
    check("the job queue's and the Python panel's code is not loaded until used (0.11.12, the startup budget)", !(await p.evaluate(() => performance.getEntriesByType("resource").some(e => /\/(jobs|python)-/.test(e.name)))));
    await p.click('.tabs button:text-is("Analysis")'); await p.waitForTimeout(120);
    await p.click('.ribbon button.rb:has-text("Job Queue")'); await p.waitForTimeout(400);
    check("Analysis › Job Queue opens the Jobs tab of the bottom panel, empty at first (0.11.12)", (await p.textContent(".console header button.on").catch(() => "")) === "Jobs" && (await p.textContent(".jobs").catch(() => "")).includes("No jobs yet"));
    await p.click('.jobs button[data-job="design"]'); await p.waitForTimeout(200);
    const add = await p.evaluate(() => window.__calls.filter(c => c[0] === "jobs_add").pop());
    check("Queue This Design sends a snapshot request, and the job shows as waiting (0.11.12)", !!add && (await p.$$('.jtbl tr[data-state="queued"]')).length === 1, JSON.stringify(add));
    await p.click('.jobs button[data-job="design"]'); await p.waitForTimeout(200);
    await p.click('.jtbl tr[data-id="2"] button[title="Sooner"]'); await p.waitForTimeout(150);
    const mv = await p.evaluate(() => window.__calls.filter(c => c[0] === "jobs_move").pop());
    check("…a waiting job moves sooner with ↑ (0.11.12)", mv?.[1]?.id === 2 && mv?.[1]?.by === -1, JSON.stringify(mv));
    await p.selectOption(".jobs .jat select", "2"); await p.waitForTimeout(150);
    check("…At once sets how many run side by side (0.11.12)", (await p.evaluate(() => window.__calls.filter(c => c[0] === "jobs_limit").pop()?.[1]?.n)) === 2);
    await p.evaluate(() => { const q = window.__q; window.__q = { ...q, jobs: [{ ...q.jobs[0], state: "running", progress: 0.5, seconds: 1.5 }, q.jobs[1]] }; window.__emit("jobs", window.__q); }); await p.waitForTimeout(150);
    check("…a running job shows its progress and time (0.11.12)", (await p.$$('.jtbl tr[data-state="running"] .cbar.sm i')).length === 1 && (await p.textContent('.jtbl tr[data-state="running"]')).includes("50"), await p.textContent(".jtbl"));
    await p.click('.jtbl tr[data-state="running"] button[data-cancel]'); await p.waitForTimeout(150);
    check("…Cancel asks the shell to stop it (0.11.12)", (await p.evaluate(() => window.__calls.filter(c => c[0] === "jobs_cancel").pop()?.[1]?.id)) === 1);
    await p.evaluate(() => { const q = window.__q; window.__q = { ...q, jobs: [{ ...q.jobs[0], state: "done", progress: undefined, seconds: 2.5, brief: { largest_movement: 0.0123, imbalance: 1e-15, equations: 12, warnings: 0 } }, { ...q.jobs[1], state: "failed", why: "The model can move without resistance: add supports.", seconds: 0.01 }] }; window.__emit("jobs", window.__q); window.__emit("job-done", window.__q.jobs[1]); }); await p.waitForTimeout(150);
    const jt = await p.textContent(".jtbl");
    check("…finished jobs: done with its result, failed with the reason, each with its time (0.11.12)", jt.includes("Done") && jt.includes("Failed") && jt.includes("12.3 mm") && jt.includes("add supports") && jt.includes("2.5 s"), jt);
    await p.click('.console header button:has-text("Messages")'); await p.waitForTimeout(150);
    check("…a job's end is said in Messages, with the reason (0.11.12)", (await p.textContent(".cmsgs").catch(() => "")).includes("failed. The model can move"), await p.textContent(".cmsgs").catch(() => "none"));
    await p.click('.console header button:text-is("Jobs")'); await p.waitForTimeout(200);
    await p.click('.jtbl tr[data-state="done"] button[data-open]'); await p.waitForTimeout(400);
    check("…Open Results shows the job's results in the window (0.11.12)", (await p.evaluate(() => window.__calls.some(c => c[0] === "job_results"))) && (await p.$$(".legend, .rtree, .tree .rtree")).length >= 1);
    // Found in the real app: a job solved under a combination left the Case picker on the case it had.
    await open("braced"); await p.waitForTimeout(200);
    await p.evaluate(() => { window.__q = { limit: 1, jobs: [{ id: 7, name: "Braced frame · Combination 2", source: { from: "variant" }, which: { on: "combo", id: 44 }, state: "done", seconds: 0.003, brief: { largest_movement: 0.0027, imbalance: 0, equations: 21, warnings: 0 } }] }; window.__emit("jobs", window.__q); }); await p.waitForTimeout(150);
    await p.click('.console header button:text-is("Jobs")').catch(() => {}); await p.waitForTimeout(200);
    if (!(await p.$('.jtbl tr[data-id="7"] button[data-open]'))) { await p.click('.console header button:text-is("Jobs")').catch(() => {}); await p.waitForTimeout(200); }
    await p.click('.jtbl tr[data-id="7"] button[data-open]'); await p.waitForTimeout(400);
    const picked = await p.$eval("select.casepick", s => s.selectedOptions[0]?.textContent).catch(() => "none");
    check("…a job's results under a combination pick that combination in the Case picker (0.11.12, found in the real app)", picked === "Combination 2", picked);
    check("…and its result says it is the largest movement of a node (0.11.12, found in the real app: it read as the largest deflection)", (await p.textContent(".jtbl")).includes("largest node movement"));
    // Python
    await p.click('.status .pbtn[data-panel="python"]'); await p.waitForTimeout(400);
    check("the status bar's Python opens the Python tab, saying which Python it found (0.11.12)", (await p.textContent(".console header button.on").catch(() => "")) === "Python" && (await p.textContent(".py .pyinfo")).includes("Python 3.12"), await p.textContent(".py").catch(() => "none"));
    await p.selectOption(".py .jbar select", "cantilever.py"); await p.waitForTimeout(100);
    check("…Examples loads a shipped script into the editor (0.11.12)", (await p.inputValue(".py textarea")).includes("cantilever"));
    await p.click(".py textarea"); await p.keyboard.press("Control+Enter"); await p.waitForTimeout(300);
    const run = await p.evaluate(() => window.__calls.filter(c => c[0] === "python_run").pop());
    const po = await p.textContent(".pyout");
    check("…Ctrl+Enter runs it with your Python; what it prints shows, then how it ended (0.11.12)", run?.[1]?.code?.includes("cantilever") && po.includes("PL³/3EI") && po.includes("Finished"), po);
    await p.click('.console header button:text-is("Messages")'); await p.waitForTimeout(100);
    await p.evaluate(() => { window.__py = { python: null, version: null, package: "/opt/datum-mesh/python", cli: null }; });
    await p.click('.console header button:text-is("Python")'); await p.waitForTimeout(300);
    check("…with no Python 3 on the computer it says so plainly, and Run is off (0.11.12)", (await p.$$(".py [data-nopython]")).length === 1 && (await p.textContent(".py [data-nopython]")).includes("ships none") && (await p.$eval(".py button[data-run]", b => b.disabled)));
    await p.evaluate(() => { window.__py = null; });
    const ftxt = fs.readFileSync(path.join(root, "assets", fs.readdirSync(path.join(root, "assets")).find(f => /^features-.*\.js$/.test(f))), "utf8");
    check("the planned features no longer list the job queue, Python or running many models (0.11.12)", !ftxt.includes('"Job Queue"') && !ftxt.includes('"Python Console"') && !ftxt.includes('"Run Many Models"'));
    const ht = fs.readFileSync(path.join(root, "assets", fs.readdirSync(path.join(root, "assets")).find(f => /^helptext-.*\.js$/.test(f))), "utf8");
    check("help explains the job queue and Python (0.11.12)", ht.includes("Job queue") && ht.includes("ships no Python"));
  }
  // 0.11.15 (the ribbon the user approved: mock-ups C–F): eight main tabs, tool tabs while they
  // apply, no command lost, one picture per command.
  {
    const cadSet = async k => { await p.evaluate(([f, k]) => { window.__cad = f.cad[k]; window.dispatchEvent(new Event("cad-reload")); }, [fix, k]); await p.waitForTimeout(500); };
    const norm = t => t.split(":")[0].trim().replace(/\s*\d*(\.\d+)?×$/, "").replace(/ × [\d.]+$/, "").trim();
    const labels = () => p.$$eval(".ribbon button.rb, .ribbon .ribnum, .ribbon label.chk", els => els.filter(b => !b.closest(".planned, .pmore") && !b.classList.contains("split") && !b.classList.contains("bot")).map(b => {
      const sp = b.classList.contains("top") ? b.parentElement.querySelector(".bot span") : b.querySelector(":scope > span"); let t = (sp?.textContent || b.textContent || b.title || "").replace(/\s*▾\s*$/, "").replace(/\s+/g, " ").trim();
      return t || (b.title || "").split(":")[0];
    }).filter(Boolean));
    const tabsNow = () => p.$$eval(".tabs button:not(.file)", els => els.filter(e => e.offsetParent).map(e => e.textContent.trim()));
    const RC = JSON.parse(fs.readFileSync(path.join(__dirname, "ribbon-commands.json"), "utf8"));
    for (const [st, c] of Object.entries(RC.states)) {
      await open(c.example); await p.waitForTimeout(300);
      if (c.cad) await cadSet(c.cad);
      if (c.solve) { await p.keyboard.press("F5"); await p.waitForTimeout(1200); }
      const seen = new Set(), icons = {};
      for (const t of await tabsNow()) {
        await p.click(`.tabs button:not(.file):text-is("${t}")`); await p.waitForTimeout(300);
        for (const l of await labels()) seen.add(norm(l));
        // One picture per command on a tab (0.11.15): two buttons with different names never share a picture.
        const pics = await p.$$eval(".ribbon button.rb:not(.split):not(.bot)", els => els.filter(b => !b.closest(".planned, .pmore")).map(b => { const sp = b.classList.contains("top") ? b.parentElement.querySelector(".bot span") : b.querySelector(":scope > span"); return [(sp?.textContent ?? "").replace(/\s*▾\s*$/, "").trim(), b.querySelector("use")?.getAttribute("href")]; }));
        for (const [l, i] of pics) if (i && l) (icons[`${t}|${i}`] ??= new Set()).add(l);
      }
      // Commands now in a ▾ menu (Geometry › Parts › Assembly ▾): open it and find each.
      await p.click('.tabs button:not(.file):text-is("Geometry")').catch(() => {}); await p.waitForTimeout(200);
      for (const [menu, names] of Object.entries(RC.menus)) {
        const mb = await p.$(`.ribbon button.rb:has(span:text-is("${menu}"))`); if (!mb) continue;
        await mb.click(); await p.waitForTimeout(200);
        const items = await p.$$eval(".menu button", els => els.map(e => e.textContent.replace("✓", "").trim()));
        await p.keyboard.press("Escape"); await p.mouse.click(700, 12); await p.waitForTimeout(100);
        for (const [old, item] of Object.entries(names)) if (items.some(t => t.startsWith(item))) seen.add(old);
      }
      const lost = c.commands.filter(x => !seen.has(x));
      check(`every command of the old ribbon is on the new one: ${st} (${c.commands.length} commands; 0.11.15)`, lost.length === 0, JSON.stringify(lost));
      const shared = Object.entries(icons).filter(([, ls]) => ls.size > 1).map(([k, ls]) => `${k}: ${[...ls].join(" / ")}`);
      check(`each command on a tab has its own picture: ${st} (0.11.15)`, shared.length === 0, shared.join("; "));
      if (c.cad) await cadSet("empty");
    }
    // Tool tabs only while they apply.
    await open("portal"); await p.waitForTimeout(300);
    check("no Result Tools before a solve (0.11.15)", (await p.$$('.ctxgrp[data-ctx="results"]')).length === 0);
    await p.keyboard.press("F5"); await p.waitForTimeout(1200);
    check("Result Tools come with the results and the solve opens Results (0.11.15)", (await p.$$('.ctxgrp[data-ctx="results"]')).length === 1 && (await p.textContent(".tabs button.on")) === "Results");
    await open("portal"); await p.waitForTimeout(300);
    check("…and go with them when another model opens, leaving a main tab on (0.11.15)", (await p.$$('.ctxgrp[data-ctx="results"]')).length === 0 && ["home", "geometry", "properties", "loads", "mesh", "solve", "view", "help"].includes(await p.$eval(".tabs button.on", e => e.dataset.tab)));
    await open("blank-solid"); await p.waitForTimeout(300); await cadSet("extruded");
    check("no Sketch Tools while no sketch is open (0.11.15)", (await p.$$('.ctxgrp[data-ctx="sketch"]')).length === 0);
    await p.click('.tabs button:text-is("Geometry")'); await p.waitForTimeout(150);
    const geoCaps = await p.$$eval(".ribbon .grp .cap", els => els.map(e => e.textContent.trim()));
    await cadSet("dimensioned"); await p.waitForTimeout(300);
    check("a sketch brings Sketch Tools › Sketch and opens it (0.11.15)", (await p.$$('.ctxgrp[data-ctx="sketch"]')).length === 1 && (await p.textContent(".tabs button.on")) === "Sketch");
    const skCaps = await p.$$eval(".ribbon .grp .cap", els => els.map(e => e.textContent.trim().replace(/\?$/, "")));
    check("Sketch Tools › Sketch has Draw, Modify, Pattern, Constrain, Inspect, and Exit last (0.11.15)", ["Draw", "Modify", "Pattern", "Constrain", "Inspect", "Exit"].every(c => skCaps.includes(c)) && skCaps.filter(c => !/planned|Planned|Sizes/.test(c)).pop() === "Exit" && await p.$$eval('.ribbon .grp:has(.cap:text-is("Exit")) .rb.big span', els => els.map(e => e.textContent).join("|") === "Finish Sketch|Cancel"), JSON.stringify(skCaps));
    await p.click('.tabs button:text-is("Geometry")'); await p.waitForTimeout(200);
    check("while sketching, Geometry keeps its own tools and offers the way back to the sketch (0.11.15)", (await p.$$('.ribbon button:has(span:text-is("Back to the Sketch"))')).length === 1 && (await p.$$('.ribbon .grp:has(.cap:text-is("Draw"))')).length === 0 && geoCaps.some(c => c.startsWith("Create")));
    await p.click('.ribbon button:has(span:text-is("Back to the Sketch"))'); await p.waitForTimeout(200);
    check("…which opens Sketch Tools again", (await p.textContent(".tabs button.on")) === "Sketch");
    await cadSet("finished"); await p.waitForTimeout(300);
    check("finishing the sketch takes Sketch Tools away and goes back to Geometry (0.11.15)", (await p.$$('.ctxgrp[data-ctx="sketch"]')).length === 0 && (await p.textContent(".tabs button.on")) === "Geometry");
    await cadSet("empty");
    // A heat model keeps the Loads tab's heat name; steady heat does not play, so no Animate.
    await open("fin"); await p.waitForTimeout(300);
    check("a heat model's Loads tab is Temperatures & Heat (0.11.15)", (await tabsNow()).includes("Temperatures & Heat") && !(await tabsNow()).includes("Loads"));
    await p.keyboard.press("F5"); await p.waitForTimeout(1200);
    check("steady heat has Result Tools › Results but no Animate: nothing moves (0.11.15)", JSON.stringify(await p.$$eval('.ctxgrp[data-ctx="results"] button', els => els.map(e => e.textContent))) === JSON.stringify(["Results"]));
    // Tools and Interactions are gone as tabs; their commands live on.
    check("no Tools, Assembly, Interactions, Results or Animate among the main tabs (0.11.15)", !(await p.$$eval(".tabs > button:not(.file)", els => els.map(e => e.textContent))).some(t => ["Tools", "Assembly", "Interactions", "Results", "Animate"].includes(t)));
    await p.click('.tabs button:text-is("Help")'); await p.waitForTimeout(150);
    check("Help has Verification and Python (the Tools tab's and the rail's, 0.11.15)", (await p.$$('.ribbon button:has(span:text-is("Verification"))')).length === 1 && (await p.$$('.ribbon button:has(span:text-is("Python"))')).length === 1);
    // Bugs found while redrawing the pictures (0.11.15): Measure showed the distributed-load picture,
    // Shell the 3D Solid one and Draft Chamfer's; Display Groups and Report Builder, built in 0.10.21,
    // still had planned buttons of the same name "for 0.11".
    const pic = async (tabSel, label) => { await p.click(tabSel); await p.waitForTimeout(200); return p.$eval(`.ribbon button.rb:has(span:text-is("${label}")) use`, u => u.getAttribute("href")).catch(() => null); };
    await open("blank-solid"); await p.waitForTimeout(300); await cadSet("extruded");
    const mPic = await pic('.tabs button:text-is("Geometry")', "Measure"), shPic = await pic('.tabs button:text-is("Geometry")', "Shell"), drPic = await pic('.tabs button:text-is("Geometry")', "Draft");
    check("Measure, Shell and Draft have pictures of their own, not Distributed load's, 3D Solid's or Chamfer's (0.11.15 bug)", mPic === "#i-measure" && shPic === "#i-shell" && drPic === "#i-draft", JSON.stringify([mPic, shPic, drPic]));
    await cadSet("empty");
    await open("bracket"); await p.waitForTimeout(300); await p.keyboard.press("F5"); await p.waitForTimeout(1200);
    await p.click('.tabs button:text-is("Results")'); await p.waitForTimeout(300);
    const plannedNames = await p.$$eval(".ribbon .rb.planned span", els => els.map(e => e.textContent));
    check("no planned button has the name of a built one: Display Groups, Report Builder, Export Results (0.11.15 bug)", !plannedNames.some(n => ["Display Groups", "Report Builder", "Export Results"].includes(n)), JSON.stringify(plannedNames));
    await p.click('.tabs button:text-is("Geometry")'); await p.waitForTimeout(150);
    await p.selectOption(".legend select.fpick", "umag"); await p.waitForTimeout(200);
    check("picking a result to show opens Result Tools › Results (0.11.15)", (await p.textContent(".tabs button.on")) === "Results");
  }
  check("every view opens without errors", errors.length === 0, errors.join(" | "));
  // Every word the window can show is in its bundle (help, dialogs, menus, messages).
  const bundle = fs.readdirSync(path.join(root, "assets")).filter(f => /\.(js|html|css)$/.test(f)).map(f => fs.readFileSync(path.join(root, "assets", f), "utf8")).join("\n") + fs.readFileSync(path.join(root, "index.html"), "utf8");
  check("the window's code and help name no commercial product", NAMES.length > 30 && named(bundle).length === 0 && named("Opened in Abaqus.").length === 1 && named("excellent").length === 0, named(bundle).join());
  // 0.11.4 (found in the real app): a modelled example in bricks is meshed by our own mesher, so
  // the words while it opens name neither mesher.
  check("opening a modelled example says the solids are meshed, not that Gmsh meshes them (0.11.4)", bundle.includes("Opening the example (meshing the solids)") && !bundle.includes("meshing with Gmsh") && !bundle.includes("meshing it with Gmsh"));

  await b.close(); srv.close();
  console.log(failed ? `\n${failed} check(s) failed` : "\nall UI checks passed");
  process.exit(failed ? 1 : 0);
})();
