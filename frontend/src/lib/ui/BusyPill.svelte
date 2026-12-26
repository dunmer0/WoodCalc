<script lang="ts">
  // Indicatorul calculelor care durează, cu butonul de oprire.
  import { stopCalculations } from "../invoke";
  import { busy } from "./busy.svelte";

  let now = $state(Date.now());
  let stopping = $state(false);

  $effect(() => {
    if (!busy.shown) return;
    now = Date.now();
    stopping = false;
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });

  function stop() {
    stopping = true;
    void stopCalculations();
  }
</script>

{#if busy.shown}
  <div class="busy" role="status">
    <span class="spin" aria-hidden="true"></span>
    <span>Se calculează… {Math.max(0, Math.round((now - busy.since) / 1000))} s</span>
    <button class="bare" onclick={stop} disabled={stopping}>{stopping ? "Se oprește…" : "Oprește"}</button>
  </div>
{/if}

<style>
  .busy { position: fixed; z-index: 120; left: 50%; bottom: 22px; transform: translateX(-50%); display: flex; align-items: center; gap: 10px; padding: 8px 10px 8px 14px; border-radius: 999px; background: var(--ink, #1f2933); color: #fff; font-size: 13px; box-shadow: 0 6px 20px rgb(0 0 0 / 0.25); }
  .spin { width: 14px; height: 14px; border: 2px solid rgb(255 255 255 / 0.3); border-top-color: #fff; border-radius: 50%; animation: turn 0.9s linear infinite; }
  button { padding: 4px 12px; border: 1px solid rgb(255 255 255 / 0.45); border-radius: 999px; background: transparent; color: #fff; font: inherit; font-weight: 600; cursor: pointer; }
  button:hover:not(:disabled) { background: rgb(255 255 255 / 0.14); }
  button:disabled { opacity: 0.7; cursor: default; }
  @keyframes turn { to { transform: rotate(360deg); } }
</style>
