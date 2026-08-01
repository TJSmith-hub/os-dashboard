<script lang="ts">
  import { snapshotStore } from "$lib/snapshot-store.svelte";
  import SnapshotGate from "./SnapshotGate.svelte";

  type SystemData = {
    cpu_percent: number;
    per_core: number[];
    mem_used_bytes: number;
    mem_total_bytes: number;
    uptime_secs: number;
  };

  const store = snapshotStore<SystemData>("system");

  const gib = (b: number) => (b / 1024 ** 3).toFixed(1);
</script>

<SnapshotGate widget="system" snapshot={store.current}>
  {#snippet children(data)}
    <div class="system">
      <div class="row"><span>CPU</span><b>{data.cpu_percent.toFixed(0)}%</b></div>
      <div class="row">
        <span>RAM</span>
        <b>{gib(data.mem_used_bytes)} / {gib(data.mem_total_bytes)} GiB</b>
      </div>
      <div class="cores">
        {#each data.per_core as core}
          <i class="core" style="height: {Math.max(2, core)}%"></i>
        {/each}
      </div>
    </div>
  {/snippet}
</SnapshotGate>

<style>
  .system { display: flex; flex-direction: column; gap: 0.4rem; height: 100%; }
  .row { display: flex; justify-content: space-between; font-variant-numeric: tabular-nums; }
  .cores { display: flex; align-items: flex-end; gap: 2px; flex: 1; min-height: 0; }
  .core { flex: 1; background: #4a9eff; border-radius: 1px; }
</style>
