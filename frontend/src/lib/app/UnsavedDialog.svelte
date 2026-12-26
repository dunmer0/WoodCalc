<script lang="ts">
  // „Salvezi modificările?”: apare înainte de a închide un proiect cu modificări nesalvate
  // (proiect nou, deschidere, închiderea ferestrei).
  import { store } from "../project.svelte";
  import { baseName, file } from "./files.svelte";

  let dlg: HTMLDialogElement | undefined = $state();
  $effect(() => {
    if (!dlg) return;
    if (file.ask && !dlg.open) dlg.showModal();
    if (!file.ask && dlg.open) dlg.close();
  });
</script>

<dialog bind:this={dlg} class="unsaved" aria-labelledby="unsaved-title" oncancel={(e) => { e.preventDefault(); file.ask?.answer("cancel"); }}>
  <h2 id="unsaved-title">Salvezi modificările?</h2>
  <p>
    Proiectul „{store.project.name}” are modificări care nu sunt salvate
    {#if file.path}în <strong>{baseName(file.path)}</strong>{:else}în niciun fișier{/if}.
  </p>
  <p class="muted small">Dacă nu salvezi, ultima stare rămâne o vreme în Fișier → Copii de siguranță.</p>
  <div class="row">
    <!-- svelte-ignore a11y_autofocus -->
    <button class="dark" autofocus onclick={() => file.ask?.answer("save")}>{file.path ? "Salvează" : "Salvează ca…"}</button>
    <button class="outline" onclick={() => file.ask?.answer("discard")}>Nu salva</button>
    <span class="grow"></span>
    <button class="outline" onclick={() => file.ask?.answer("cancel")}>Renunță</button>
  </div>
</dialog>

<style>
  .unsaved { width: min(460px, 92vw); border: 1px solid var(--line, #ddd); border-radius: 10px; padding: 20px 22px; }
  .unsaved::backdrop { background: rgb(0 0 0 / 0.3); }
  h2 { margin: 0 0 8px; font-size: 18px; }
  p { margin: 0 0 8px; }
  .row { display: flex; gap: 8px; margin-top: 16px; }
  .grow { flex: 1; }
</style>
