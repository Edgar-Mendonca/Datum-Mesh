// Hint cards over the views (0.10.11, the user: "it pops up every time and does not close").
// Each hint has a × that closes it for now and a "Don't show again" that closes it for good (kept
// in this window's storage: a convenience, nothing in the model). Help › Show Hints Again brings
// them all back.
import { JSX, Show, createSignal } from "solid-js";

const KEY = "datum-mesh-hints-off";
const read = (): string[] => { try { return JSON.parse(localStorage.getItem(KEY) ?? "[]"); } catch { return []; } };
const [off, setOff] = createSignal<string[]>(read());
/** Hints closed for now (until the window is opened again). */
const [closed, setClosed] = createSignal<string[]>([]);
const save = (v: string[]) => { setOff(v); try { localStorage.setItem(KEY, JSON.stringify(v)); } catch { /* storage off */ } };
/** Shows every hint again (Help menu). */
export const showHintsAgain = () => { save([]); setClosed([]); };
export const hintShown = (id: string) => !off().includes(id) && !closed().includes(id);

/** A hint card: title, text and maybe a button; closable, and never in the way of clicks. */
export const Hint = (p: { id: string; title: string; children: JSX.Element; class?: string }) => (
  <Show when={hintShown(p.id)}>
    <div class={`empty corner hint ${p.class ?? ""}`} data-hint={p.id} onPointerDown={e => e.stopPropagation()} onPointerUp={e => e.stopPropagation()}>
      <div class="hhead"><b>{p.title}</b><button class="x" title="Close this hint" onClick={() => setClosed([...closed(), p.id])}>×</button></div>
      <span>{p.children}</span>
      <button class="link hoff" onClick={() => save([...off(), p.id])}>Don't show again</button>
    </div>
  </Show>
);
