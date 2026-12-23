<script lang="ts">
  import { ICONS, type IconName } from "./icons";
  let { name, size = 20 }: { name: IconName; size?: number } = $props();
</script>

<svg style:width="{size}px" style:height="{size}px" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={ICONS[name]}></path></svg>

<style>
  svg { flex: none; display: block; }
</style>
