<script lang="ts">
  import { subscribeSnapshot, type Snapshot } from "$lib/snapshots";
  import Unavailable from "./Unavailable.svelte";

  type SystemData = {
    cpu_percent: number;
    per_core: number[];
    mem_used_bytes: number;
    mem_total_bytes: number;
    uptime_secs: number;
  };

  let snap = $state<Snapshot<SystemData> | null>(null);

  $effect(() => {
    const un = subscribeSnapshot<SystemData>("system", (s) => (snap = s));
    return () => { un.then((f) => f()); };
  });

  const gib = (b: number) => (b / 1024 ** 3).toFixed(1);
</script>

{#if !snap}
  <Unavailable widget="system" message="waiting…" />
{:else if snap.status === "unavailable"}
  <Unavailable widget="system" message={snap.message} />
{:else}
  <div class="system">
    <div class="row"><span>CPU</span><b>{snap.data.cpu_percent.toFixed(0)}%</b></div>
    <div class="row">
      <span>RAM</span>
      <b>{gib(snap.data.mem_used_bytes)} / {gib(snap.data.mem_total_bytes)} GiB</b>
    </div>
    <div class="cores">
      {#each snap.data.per_core as core}
        <i class="core" style="height: {Math.max(2, core)}%"></i>
      {/each}
    </div>
  </div>
{/if}

<style>
  .system { display: flex; flex-direction: column; gap: 0.4rem; height: 100%; }
  .row { display: flex; justify-content: space-between; font-variant-numeric: tabular-nums; }
  .cores { display: flex; align-items: flex-end; gap: 2px; flex: 1; min-height: 0; }
  .core { flex: 1; background: #4a9eff; border-radius: 1px; }
</style>
