// Playing results (0.6.4), loaded with the results. Result Tools › Animate on the ribbon (0.11.15;
// a floating panel at the right of the view from 0.10.5, a bar over the drawing before) plays the solution:
// a linear static result grows from no load to the full load; a nonlinear one goes through its
// increments, a time history through its times (both from the engine's frames), and a mode swings.
// Play, pause, a slider to any moment, the speed and looping. The results are not copied into the
// drawing code: the player hands the store a view of them at its position (`setPlayView`), and the
// canvas and the 3D view draw that as they draw any result.
import { Show, createEffect, createSignal, onCleanup } from "solid-js";
import { Results, num } from "./api";
import { rawResults, setPlayView, modeOn, modes, setPhase, animate, setAnimate, stale, setPlayMoment, show, openMenu } from "./store";
import { B, G, S } from "./ribbon";
import { C } from "./cmds";
import { fmt } from "./units";

type Frames = { what: "load" | "time"; field: string; at: number[]; disp: [number, number, number][][]; v: number[][]; more?: { key: string; v: number[][] }[] };
type Any = any; // eslint-disable-line @typescript-eslint/no-explicit-any

export const [playing, setPlaying] = createSignal(false);
/** Where the playing is: 0 (the start) to 1 (the end, the result as solved). */
export const [pos, setPos] = createSignal(1);
export const [speed, setSpeed] = createSignal(1);
export const [loop, setLoop] = createSignal(true);

const framesOf = (r: Results | null): Frames | null => { const f = (r as Any)?.frames as Frames | undefined; return f && f.at.length > 1 ? f : null; };
/** Can this result be played? Steady heat does not move (0.11.10: heat in time plays its temperatures); a response spectrum's peaks, combined from the
 * modes, are not a motion (0.7.4: they played as if growing with a load): its modes are played. */
export const playable = (r: Results | null) => !!r && (r.kind !== "heat" && r.kind !== "solidheat" || !!framesOf(r)) && (r as Any).dynamic?.kind !== "spectrum";

/** A range fixed for a field's colours while playing, so the colours grow with the load. */
const fixed = (v: number[], range: [number, number]) => { (v as Any).range = range; return v; };
const scaleField = (f: Any, s: number) => (f.key === "sf" ? f : { ...f, v: fixed(f.v.map((x: number) => x * s), [f.min, f.max]) });

/** A linear result at a share s of its load: everything in proportion. */
const scaled = (r: Results, s: number): Results => {
  const R = r as Any;
  switch (r.kind) {
    case "solid": return { ...R, disp: R.disp.map((d: number[]) => d.map(x => x * s)), fields: R.fields.map((f: Any) => scaleField(f, s)) };
    case "plane": return { ...R, disp: R.disp.map((d: number[]) => d.map(x => x * s)), fields: R.fields.map((f: Any) => scaleField(f, s)), elem: R.elem.map((f: Any) => scaleField(f, s)) };
    case "frame": return { ...R, disp: R.disp.map((d: number[]) => d.map(x => x * s)), members: R.members.map((mr: Any) => ({ ...mr, d: mr.d.map((p: number[]) => p.map(x => x * s)), n: mr.n.map((x: number) => x * s), v: mr.v.map((x: number) => x * s), m: mr.m.map((x: number) => x * s) })) };
    case "space": return { ...R, disp: R.disp.map((d: number[]) => d.map(x => x * s)), members: R.members.map((mr: Any) => ({ ...mr, d: mr.d.map((p: number[]) => p.map(x => x * s)), n: mr.n.map((x: number) => x * s), vy: mr.vy.map((x: number) => x * s), vz: mr.vz.map((x: number) => x * s), t: mr.t.map((x: number) => x * s), my: mr.my.map((x: number) => x * s), mz: mr.mz.map((x: number) => x * s) })), plates: R.plates ? { ...R.plates, disp: R.plates.disp.map((d: number[]) => d.map(x => x * s)), fields: R.plates.fields.map((f: Any) => scaleField(f, s)) } : R.plates };
    default: return r;
  }
};

/** The largest value of each frame's colour field, over all the frames (for a fixed range). */
const peakOf = new WeakMap<Frames, number>();
const peak = (F: Frames) => { let p = peakOf.get(F); if (p === undefined) { p = 0; for (const v of F.v) for (const x of v) if (x > p) p = x; peakOf.set(F, p); } return p; };

/** A nonlinear result or a history between two of its frames. */
const between = (r: Results, F: Frames, x: number): Results => {
  const k = Math.min(Math.floor(x), F.at.length - 2), t = x - k, a = F.disp[k], b = F.disp[k + 1];
  const d = a.map((p, i) => [p[0] + (b[i][0] - p[0]) * t, p[1] + (b[i][1] - p[1]) * t, p[2] + (b[i][2] - p[2]) * t]);
  const v = F.v.length ? F.v[k].map((p, i) => p + (F.v[k + 1][i] - p) * t) : null;
  const R = r as Any;
  const moved = (f: Any, c: number) => ({ ...f, v: fixed(d.map(p => (c < 3 ? p[c] : Math.hypot(p[0], p[1], p[2]))), [f.min, f.max]) });
  // 0.11.10: the frames' own colour field (von Mises, or the temperature in heat in time) and any
  // more (the temperature in heat and stress together), each between its frames over a fixed range.
  const own = (f: Any, w: number[][]) => { let lo = Infinity, hi = -Infinity; for (const a of w) for (const x of a) { if (x < lo) lo = x; if (x > hi) hi = x; } return { ...f, v: fixed(w[k].map((p, i) => p + (w[k + 1][i] - p) * t), [lo, hi]) }; };
  const more = (f: Any) => { const m = F.more?.find(x => x.key === f.key); return m ? own(f, m.v) : f.key === F.field && F.field === "t" ? own(f, F.v) : f; };
  const keyed = (f: Any) => (f.key === "ux" ? moved(f, 0) : f.key === "uy" ? moved(f, 1) : f.key === "uz" ? moved(f, 2) : f.key === "umag" ? moved(f, 3) : f.key === "vm" && v ? { ...f, v: fixed(v, [0, Math.max(f.max, peak(F))]) } : more(f));
  switch (r.kind) {
    case "heat": case "solidheat": return { ...R, fields: R.fields.map(more) };
    case "solid": return { ...R, disp: d, fields: R.fields.map(keyed) };
    case "plane": return { ...R, disp: d.map(p => [p[0], p[1]]), fields: R.fields.map(keyed) };
    case "frame": case "space": {
      let i = 0;
      const members = R.members.map((mr: Any) => { const n = mr.d.length, s = d.slice(i, i + n); i += n; return { ...mr, d: r.kind === "frame" ? s.map(p => [p[0], p[1]]) : s }; });
      return { ...R, members };
    }
    default: return r;
  }
};

/** The result at position p (0 to 1). */
export const atPos = (r: Results, p: number): Results => {
  if (p >= 1 - 1e-9 || !playable(r)) return r;
  const F = framesOf(r);
  return F ? between(r, F, p * (F.at.length - 1)) : scaled(r, p);
};

/** The value the slider stands at, in words: a share of the load, or a time. */
export const label = () => {
  const r = rawResults(), F = framesOf(r), p = pos();
  if (modeOn()) return "the mode swinging";
  if (!F) return `${Math.round(p * 100)} % of the load`;
  const x = p * (F.at.length - 1), k = Math.min(Math.floor(x), F.at.length - 2), at = F.at[k] + (F.at[k + 1] - F.at[k]) * (x - k);
  return F.what === "time" ? `t = ${fmt("time", at)}` : `load factor ${num(at, 3)}`;
};

/** The result the player's position belongs to. A new result starts at its end, still; mounting
 * the player never resets it (0.10.5: Play pressed on the ribbon while the panel was still loading
 * was undone when it arrived, so the first Play after a solve often did nothing). */
let seen: Results | null = null;
const fresh = () => { const r = rawResults(); if (r !== seen) { seen = r; setPlaying(false); setPos(1); } };

/** Play, or pause; at the end it starts again from the beginning (with Loop off it used to stop at once). */
export const play = () => {
  fresh();
  if (playing()) { setPlaying(false); return; }
  if (pos() >= 1 - 1e-9 && !modeOn()) setPos(0);
  setPlaying(true);
};
/** Back to the start, still. */
export const toStart = () => { fresh(); setPlaying(false); setPos(0); if (modeOn()) setPhase(0); };

/** Pause where it is. */
export const pause = () => setPlaying(false);
/** Go to a moment, 0 (the start) to 1 (the result as solved), paused. */
export const goTo = (p: number) => { fresh(); setPlaying(false); setPos(Math.min(1, Math.max(0, p))); if (modeOn()) setPhase(Math.sin(pos() * 2 * Math.PI)); };
/** Is there something to play now? */
const live = () => (playable(rawResults()) && !stale()) || (modeOn() && !!modes());

/** The player itself (0.11.15: no panel of its own): hands the drawing the result at its position,
 * runs the clock, and says the moment for the legend. Mounted with the results (main.tsx). */
export const Player = () => {
  setPlayView(() => (r: Results) => atPos(r, pos()));
  onCleanup(() => { setPlayView(null); setPlaying(false); setPos(1); setPlayMoment(null); });
  createEffect(fresh);
  // The clock: a whole run takes 3 s at speed 1 (a mode swings once in 1.2 s).
  createEffect(() => {
    if (!playing()) return;
    let raf = 0, last = performance.now();
    const tick = (t: number) => {
      const dt = (t - last) / 1000; last = t;
      if (modeOn()) { setPos(p => (p + dt * speed() / 1.2) % 1); setPhase(Math.sin(pos() * 2 * Math.PI)); }
      else {
        let p = pos() + dt * speed() / 3;
        if (p >= 1) { if (loop()) p = 0; else { p = 1; setPlaying(false); } }
        setPos(p);
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    onCleanup(() => cancelAnimationFrame(raf));
  });
  // Modes keep their own swinging until the player takes over.
  createEffect(() => { if (modeOn() && playing() && animate()) setAnimate(false); });
  // The legend's line: the moment while playing or short of the end.
  createEffect(() => setPlayMoment(live() && (playing() || pos() < 1 - 1e-9) ? label() : null));
  return null;
};

/** Result Tools › Animate (0.11.15, the mock-ups the user approved): Play, Pause, To the Start,
 *  Loop and Speed; a wide slider to any moment (the load of a static result, the increment of a
 *  nonlinear one, the time of a history, the swing of a mode); the deformed shape and its scale. */
export const AnimateGroups = () => {
  const off = () => !live();
  return <>
    <G l="Play" h="animate"><B big i="play" l="Play" on={playing()} off={off()} run={play} title="Play the result: a static one grows from no load, a nonlinear one goes through its increments, a time history through its times, a mode swings (pressed again: pause)" />
      <B big i="pause" l="Pause" off={off() || !playing()} run={pause} title="Stop where it is; Play goes on from there" />
      <S><B i="first" l="To the Start" off={off()} run={toStart} title="Back to the start, still" /><B i="loop" l="Loop" on={loop()} off={off()} run={() => setLoop(!loop())} title="Play again from the start at the end, or stop there" />
        <B i="speed" l={`Speed ${speed()}×`} off={off()} dd={e => openMenu(e, [0.25, 0.5, 1, 2, 4].map(x => ({ label: `${x}×`, on: speed() === x, run: () => setSpeed(x) })))} title="How fast it plays" /></S></G>
    <G l="Moment" h="animate"><div class="pmoment" title="Go to any moment">
      <span class="plabel mono">{live() ? label() : "nothing to play"}</span>
      <input type="range" min="0" max="1000" value={Math.round(pos() * 1000)} disabled={off()} aria-label="Moment" onInput={e => goTo(+e.currentTarget.value / 1000)} />
      <small>{modeOn() ? "the mode's swing" : (rawResults() as Any)?.frames?.what === "time" ? "the time" : (rawResults() as Any)?.frames ? "the increments of the load" : "the load, from none to all of it"}</small></div></G>
    <Show when={rawResults()?.kind !== "heat" && rawResults()?.kind !== "solidheat"}>
      <G l="Show" h="animate"><S><B i="deform" l="Deformed Shape" on={show().deformed} off={!rawResults()} run={() => C.show({ deformed: !show().deformed })} />
        <B i="scale" l={`Shape Scale × ${+show().scale.toPrecision(3)}`} off={!rawResults()} dd={e => openMenu(e, [0.5, 1, 2, 5].map(x => ({ label: `× ${x}`, on: show().scale === x, run: () => C.show({ scale: x }) })))} title="How much the movement is enlarged, over the scale the drawing picks" /></S></G></Show>
  </>;
};
export default AnimateGroups;
