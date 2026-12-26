<script lang="ts">
  // Copiile de siguranță de pe disc: lucrul nesalvat din fiecare sesiune și versiunea
  // dinaintea fiecărei salvări peste un fișier existent.
  import Modal from "../ui/Modal.svelte";
  import { backupList, openBackup, type BackupInfo, type BackupKind } from "./files.svelte";

  let { open = $bindable(false) }: { open: boolean } = $props();
  let items = $state<BackupInfo[]>([]);
  let dir = $state("");
  let error = $state("");

  $effect(() => {
    if (!open) return;
    backupList().then((l) => { items = l.items; dir = l.dir; error = ""; }, (e) => (error = String(e)));
  });

  const KINDS: Record<BackupKind, string> = {
    unsaved: "lucru nesalvat",
    saved: "la fel cu fișierul salvat",
    previous: "fișierul dinaintea unei salvări",
  };
  const when = (s: number) => new Date(s * 1000).toLocaleString("ro-RO", { day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit" });
  const size = (b: number) => (b < 1e6 ? `${Math.max(1, Math.round(b / 1024))} KB` : `${(b / 1048576).toFixed(1).replace(".", ",")} MB`);
  async function restore(b: BackupInfo) {
    open = false;
    await openBackup(b.id);
  }
</script>

<Modal bind:open title="Copii de siguranță" width={720}>
  <p class="muted small">
    Aplicația scrie singură pe disc proiectul în lucru, la câteva secunde după fiecare modificare, și păstrează fișierul vechi de fiecare dată când salvezi peste el.
    O copie se deschide ca proiect nesalvat: fișierul tău rămâne neatins până alegi „Salvează”.
  </p>
  {#if error}<p class="bad">{error}</p>{/if}
  {#if items.length}
    <table class="list">
      <thead><tr><th>Proiect</th><th>Ce este</th><th>Scrisă la</th><th class="num">Mărime</th><th></th></tr></thead>
      <tbody>
        {#each items as b (b.id)}
          <tr>
            <td>{b.name}</td>
            <td class:warn={b.kind === "unsaved"}>{KINDS[b.kind]}</td>
            <td class="num">{when(b.saved)}</td>
            <td class="num">{size(b.size)}</td>
            <td><button class="outline small" onclick={() => restore(b)}>Deschide</button></td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else if !error}
    <p class="muted">Nu e nicio copie încă. Prima apare la câteva secunde după ce adaugi ceva în proiect.</p>
  {/if}
  {#if dir}<p class="muted small dir">Dosarul copiilor: <span class="mono">{dir}</span></p>{/if}
</Modal>

<style>
  .list { width: 100%; border-collapse: collapse; margin: 10px 0; }
  .list th, .list td { padding: 6px 8px; border-bottom: 1px solid var(--line, #e5e5e5); text-align: left; font-size: 13px; }
  .list .num { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .warn { color: #8a5a00; }
  .dir { user-select: text; overflow-wrap: anywhere; }
</style>
