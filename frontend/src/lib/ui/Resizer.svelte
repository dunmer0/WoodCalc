<script lang="ts">
  // Mâner de redimensionare pe marginea unui panou lateral: tragi cu mouse-ul sau cu săgețile; dublu-click revine la mărimea inițială.
  import { PANE_DEFAULTS, saveUi, ui } from "../ui.svelte";

  let { pane, label }: { pane: "sideW" | "checksW" | "tableH"; label: string } = $props();
  /** tabelul crește în sus, din marginea lui de sus */
  const vertical = $derived(pane === "tableH");
  const MIN = $derived(vertical ? 120 : 180);
  /** marginea pe care stă mânerul: sidebar-ul crește spre dreapta, verificările spre stânga */
  const dir = $derived(pane === "sideW" ? 1 : -1);
  const max = () => Math.max(MIN + 40, Math.round((vertical ? window.innerHeight : window.innerWidth) * 0.6));
  const clamp = (w: number) => Math.round(Math.min(max(), Math.max(MIN, w)));

  let dragging = $state(false);
  function down(e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const x0 = vertical ? e.clientY : e.clientX, w0 = ui[pane];
    dragging = true;
    const move = (ev: PointerEvent) => (ui[pane] = clamp(w0 + dir * ((vertical ? ev.clientY : ev.clientX) - x0)));
    const up = () => {
      dragging = false;
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      saveUi();
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
  }
  function key(e: KeyboardEvent) {
    const step = e.shiftKey ? 50 : 10;
    if (e.key === (vertical ? "ArrowUp" : "ArrowLeft")) ui[pane] = clamp(ui[pane] - dir * step);
    else if (e.key === (vertical ? "ArrowDown" : "ArrowRight")) ui[pane] = clamp(ui[pane] + dir * step);
    else return;
    e.preventDefault();
    saveUi();
  }
  function reset() {
    ui[pane] = PANE_DEFAULTS[pane];
    saveUi();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="resizer {vertical ? 'top' : pane === 'sideW' ? 'right' : 'left'}" class:dragging role="separator" aria-orientation={vertical ? "horizontal" : "vertical"} aria-label={label}
  aria-valuenow={ui[pane]} aria-valuemin={MIN} tabindex="0" title="Trage ca să schimbi {vertical ? 'înălțimea' : 'lățimea'} · dublu-click: valoarea inițială"
  onpointerdown={down} ondblclick={reset} onkeydown={key}></div>

<style>
  .resizer { position: absolute; top: 0; bottom: 0; width: 8px; cursor: col-resize; z-index: 5; touch-action: none; }
  .resizer.right { right: -4px; }
  .resizer.left { left: -4px; }
  .resizer.top { top: -5px; bottom: auto; left: 0; right: 0; width: auto; height: 9px; cursor: row-resize; }
  .resizer.top::after { top: 3px; bottom: auto; left: 0; right: 0; width: auto; height: 2px; }
  .resizer::after { content: ""; position: absolute; top: 0; bottom: 0; left: 3px; width: 2px; background: transparent; transition: background 0.15s; }
  .resizer:hover::after, .resizer:focus-visible::after, .resizer.dragging::after { background: var(--blue, #1d5fa8); }
  .resizer:focus-visible { outline: none; }
</style>
