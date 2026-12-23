// Colour Bands (0.10.21), loaded when first opened: how many bands, banded or smooth, the colour
// scale, and a fixed range for the result shown (values outside it are drawn grey). The count, the
// style and the scale are saved with the options; the range lasts for the session. Nothing here
// calculates a result: it only says how the engine's values are coloured.
import { createSignal } from "solid-js";
import { Dialog, Row } from "./ui";
import { openDialog, opts, setOpts, call, setOut, toast, partRes, solidRes } from "./store";
import { curField, fixRange, setFixRange, palette, rangeOf } from "./parts";
import { toU, fromU, unit } from "./units";
import { num, Out } from "./api";

export const bandsDialog = () => {
  const d = curField(), o = opts(), r = partRes() ?? solidRes();
  const f = r?.fields.find(x => x.key === d.key), auto = f ? rangeOf(d, f.v, true) : null;
  const fx = fixRange()[d.key] ?? [null, null], show = (v: number | null) => (v == null ? "" : num(toU(d.q, v), 6));
  const [n, setN] = createSignal(o.bands || 12), [smooth, setSmooth] = createSignal(!!o.smooth), [kind, setKind] = createSignal(o.contours);
  const [lo, setLo] = createSignal(show(fx[0])), [hi, setHi] = createSignal(show(fx[1]));
  const read = (s: string) => { const t = s.trim().replace("−", "-").replace(",", "."); return t === "" ? null : Number.isFinite(+t) ? fromU(d.q, +t) : NaN; };
  const ok = async () => {
    const a = read(lo()), b = read(hi());
    if (Number.isNaN(a) || Number.isNaN(b)) { toast("The range takes numbers, or nothing to follow the result."); return false; }
    if (a != null && b != null && !(a < b)) { toast("The lowest value must be under the highest."); return false; }
    setFixRange({ ...fixRange(), [d.key]: [a, b] });
    const next = { ...opts(), bands: Math.max(6, Math.min(24, Math.round(n()))), smooth: smooth(), contours: kind() };
    const res = await call<Out>("set_options", { opts: next });
    setOpts(next); if (res) setOut(res);
  };
  openDialog(() => <Dialog title="Colour Bands" help="contours" okText="Apply" ok={ok}>
    <p class="muted small">How the result is coloured. The count, the style and the scale are kept for every model; a fixed range is for {d.name} in this session, and values outside it are grey.</p>
    <div class="form">
      <Row label="Bands"><span class="bandn"><input type="range" min="6" max="24" step="1" value={n()} disabled={smooth()} onInput={e => setN(+e.currentTarget.value)} /><b class="mono">{smooth() ? "smooth" : n()}</b></span></Row>
      <Row label="Style"><span class="seg"><button classList={{ on: !smooth() }} onClick={() => setSmooth(false)} title="Separate bands, each one colour: values are read off the legend">Banded</button><button classList={{ on: smooth() }} onClick={() => setSmooth(true)} title="Colours blend from low to high">Smooth</button></span></Row>
      <Row label="Colours"><select value={kind()} onChange={e => setKind(e.currentTarget.value as typeof o.contours)}><option value="rainbow">Blue to red</option><option value="viridis">Viridis (colour-blind safe)</option><option value="coolwarm">Cool to warm (for signed values)</option></select></Row>
      <Row label={`Lowest (${unit(d.q)})`}><input class="mono" value={lo()} placeholder={auto ? `${num(toU(d.q, auto[0]), 4)} (the result's)` : "the result's"} onInput={e => setLo(e.currentTarget.value)} /></Row>
      <Row label={`Highest (${unit(d.q)})`}><input class="mono" value={hi()} placeholder={auto ? `${num(toU(d.q, auto[1]), 4)} (the result's)` : "the result's"} onInput={e => setHi(e.currentTarget.value)} /></Row>
    </div>
    <p class="bandprev">{palette(kind(), d.reverse, smooth() ? 48 : n()).map(c => <i style={{ background: c }} />)}</p>
  </Dialog>);
};
