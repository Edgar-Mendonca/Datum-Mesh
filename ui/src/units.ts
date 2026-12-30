// Display units. The engine and the file use SI base units (m, N, Pa, K, W); this is the one place
// the window converts them. SI shows mm, kN and MPa; US shows in, kip and ksi. Frames use metres
// (feet) for coordinates, parts millimetres (inches).
import { out } from "./store";
import { num } from "./api";

export type Q = "len" | "coord" | "force" | "moment" | "dist" | "stress" | "modulus" | "area" | "inertia" | "density" | "temp" | "dtemp" | "flux" | "film" | "cond" | "expansion" | "accel" | "spring" | "rspring" | "heatgen" | "ratio" | "flowlen" | "power" | "rad" | "hz" | "mass" | "time" | "vol" | "vel" | "damp" | "rdamp" | "rotinertia" | "cp" | keyof typeof EL;
type U = [number, string, number?]; // factor from SI, label, offset (temperature)
// 0.11.13: electric quantities, the same in SI and US.
const EL = { volt: [1, "V"], curr: [1, "A"], jd: [1e-6, "A/mm²"], ef: [1, "V/m"], sig: [1e-6, "MS/m"], qs: [1, "C/m²"], qv: [1, "C/m³"], ohm: [1, "Ω"], far: [1e12, "pF"], coul: [1, "C"], joule: [1, "J"] } satisfies Record<string, U>;

const SI: Record<Q, U> = {
  len: [1000, "mm"], coord: [1000, "mm"], force: [1e-3, "kN"], moment: [1e-3, "kN·m"], dist: [1e-3, "kN/m"], stress: [1e-6, "MPa"], modulus: [1e-9, "GPa"],
  area: [1e6, "mm²"], inertia: [1e12, "mm⁴"], density: [1, "kg/m³"], temp: [1, "°C", -273.15], dtemp: [1, "K"], flux: [1, "W/m²"], film: [1, "W/m²·K"],
  cond: [1, "W/m·K"], expansion: [1e6, "µm/m·K"], accel: [1, "m/s²"], spring: [1e-6, "kN/mm"], rspring: [1e-3, "kN·m/rad"], heatgen: [1e-3, "kW/m³"], ratio: [1, ""],
  flowlen: [1, "W/m"], power: [1, "W"], rad: [1, "rad"], hz: [1, "Hz"], mass: [1, "kg"], time: [1, "s"], vol: [1e6, "cm³"], vel: [1, "m/s"],
  damp: [1e-3, "kN·s/m"], rdamp: [1e-3, "kN·m·s/rad"], rotinertia: [1, "kg·m²"], cp: [1, "J/kg·K"], ...EL,
};
const IN = 1 / 0.0254, FT = 1 / 0.3048, KIP = 1 / 4448.2216, KSI = 1 / 6.894757e6;
const US: Record<Q, U> = {
  len: [IN, "in"], coord: [IN, "in"], force: [KIP, "kip"], moment: [KIP * FT, "kip·ft"], dist: [KIP / FT, "kip/ft"], stress: [KSI, "ksi"], modulus: [KSI, "ksi"],
  area: [IN * IN, "in²"], inertia: [IN ** 4, "in⁴"], density: [0.062428, "lb/ft³"], temp: [1.8, "°F", -459.67], dtemp: [1.8, "°F"], flux: [0.317, "BTU/h·ft²"],
  film: [0.17611, "BTU/h·ft²·°F"], cond: [0.57779, "BTU/h·ft·°F"], expansion: [1e6 / 1.8, "µin/in·°F"], accel: [FT, "ft/s²"], spring: [KIP / IN, "kip/in"],
  rspring: [KIP * FT, "kip·ft/rad"], heatgen: [0.096617, "BTU/h·ft³"], ratio: [1, ""],
  flowlen: [1.04002, "BTU/h·ft"], power: [3.41214, "BTU/h"], rad: [1, "rad"], hz: [1, "Hz"], mass: [1 / 0.45359237, "lb"], time: [1, "s"], vol: [1 / 0.0254 ** 3, "in³"], vel: [FT, "ft/s"],
  damp: [KIP / IN, "kip·s/in"], rdamp: [KIP * FT, "kip·ft·s/rad"], rotinertia: [FT * FT / 0.45359237, "lb·ft²"], cp: [2.388459e-4, "BTU/lb·°F"], ...EL,
};

const table = (): Record<Q, U> => {
  const m = out()?.m, us = m?.units === "US", frame = m?.analysis === undefined || m.analysis === "frame" || m.analysis === "space";
  const t = { ...(us ? US : SI) };
  if (frame) t.coord = us ? [FT, "ft"] : [1, "m"];
  return t;
};

/** SI value → display value. */
export const toU = (q: Q, v: number) => { const [f, , o] = table()[q]; return o !== undefined && q === "temp" ? v * f + o : v * f; };
/** Display value → SI value. */
export const fromU = (q: Q, v: number) => { const [f, , o] = table()[q]; return o !== undefined && q === "temp" ? (v - o) / f : v / f; };
export const unit = (q: Q) => table()[q][1];
/** A value with its unit, for labels. */
export const fmt = (q: Q, v: number, sig = 4) => `${num(toU(q, v), sig)}${unit(q) ? " " + unit(q) : ""}`;

/** A grid step (m) turned into the nearest round step (1, 2 or 5 × 10ⁿ) in the units shown for `units`. */
export const niceGrid = (grid: number, units: "SI" | "US", frame: boolean) => {
  const f = units === "US" ? (frame ? FT : IN) : (frame ? 1 : 1000);
  const v = grid * f, p = 10 ** Math.floor(Math.log10(v)), k = v / p;
  return (k < 1.5 ? 1 : k < 3.5 ? 2 : k < 7.5 ? 5 : 10) * p / f;
};
