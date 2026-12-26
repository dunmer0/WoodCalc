<script lang="ts" module>
  // lucrul nesalvat se oferă o singură dată, la pornirea aplicației, nu la fiecare proiect nou
  let offered = false;
</script>

<script lang="ts">
  // Pe pagina de pornire: lucrul nesalvat de data trecută (dacă e) și fișierele recente.
  import { onMount } from "svelte";
  import { backupList, baseName, desktop, dirName, openBackup, openProjectFile, openRecentFile, recentFiles, type BackupInfo, type RecentFile } from "./files.svelte";

  let recent = $state<RecentFile[]>([]);
  let lost = $state<BackupInfo | null>(null);
  /** Lucrul nesalvat mai vechi de atât nu se mai oferă la pornire (rămâne în Copii de siguranță). */
  const OFFER_DAYS = 14;

  onMount(async () => {
    if (!desktop) return;
    recent = (await recentFiles()).filter((f) => !f.missing).slice(0, 6);
    if (offered) return;
    offered = true;
    const newest = (await backupList().catch(() => null))?.items.find((b) => b.kind !== "previous");
    if (newest?.kind === "unsaved" && Date.now() / 1000 - newest.saved < OFFER_DAYS * 86400) lost = newest;
  });
  const when = (s: number) => new Date(s * 1000).toLocaleString("ro-RO", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });
</script>

{#if desktop}
  {#if lost}
    <div class="lost" role="status">
      <div>
        <strong>Ultima dată aplicația s-a închis cu modificări nesalvate.</strong><br />
        <span class="muted">„{lost.name}”, starea din {when(lost.saved)}.</span>
      </div>
      <button class="dark" onclick={() => { const id = lost!.id; lost = null; void openBackup(id); }}>Recuperează</button>
      <button class="ghost small" aria-label="Ascunde" onclick={() => (lost = null)}>✕</button>
    </div>
  {/if}
  <div class="start">
    <button class="outline" onclick={openProjectFile}>Deschide un proiect…</button>
    {#if recent.length}
      <h2>Fișiere recente</h2>
      <ul>
        {#each recent as f (f.path)}
          <li><button class="bare" title={f.path} onclick={() => openRecentFile(f.path)}>
            <span class="name">{baseName(f.path).replace(/\.woodcalc\.json$/i, "")}</span>
            <span class="muted small">{dirName(f.path)} · {when(f.used)}</span>
          </button></li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}

<style>
  .lost { display: flex; align-items: center; gap: 12px; max-width: 640px; margin: 18px auto; text-align: left; padding: 12px 14px; background: #fff8e6; border: 1px solid #ecd9a6; border-left: 4px solid #c98a00; border-radius: 8px; }
  .lost > div { flex: 1; }
  .start { max-width: 640px; margin: 18px auto 0; }
  ul { text-align: left; }
  h2 { margin: 18px 0 6px; font-size: 12px; font-weight: 600; text-transform: uppercase; letter-spacing: .05em; color: var(--muted); }
  ul { list-style: none; margin: 0 auto; padding: 0; max-width: 420px; }
  li button { width: 100%; display: flex; flex-direction: column; align-items: flex-start; gap: 1px; padding: 8px 10px; border: 0; border-radius: 6px; background: none; color: var(--ink); text-align: left; }
  li button:hover, li button:focus-visible { background: #f1ede7; }
  .name { font-weight: 500; }
</style>
