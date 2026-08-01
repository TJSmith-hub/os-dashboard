<script lang="ts">
  import { snapshotStore } from "$lib/snapshot-store.svelte";
  import SnapshotGate from "./SnapshotGate.svelte";

  type GpuData = {
    name: string;
    gpu_percent: number;
    mem_percent: number;
    vram_used_bytes: number;
    vram_total_bytes: number;
    temp_c: number;
    power_watts: number;
  };

  const store = snapshotStore<GpuData>("gpu");

  const gib = (b: number) => (b / 1024 ** 3).toFixed(1);
</script>

<SnapshotGate widget="gpu" snapshot={store.current}>
  {#snippet children(data)}
    <div class="gpu">
      <div class="name">{data.name}</div>
      <div class="row"><span>Load</span><b>{data.gpu_percent}%</b></div>
      <div class="row">
        <span>VRAM</span>
        <b>{gib(data.vram_used_bytes)} / {gib(data.vram_total_bytes)} GiB</b>
      </div>
      <div class="row"><span>Temp</span><b>{data.temp_c}°C</b></div>
      <div class="row"><span>Power</span><b>{data.power_watts.toFixed(0)} W</b></div>
    </div>
  {/snippet}
</SnapshotGate>

<style>
  .gpu { display: flex; flex-direction: column; gap: 0.3rem; height: 100%; }
  .name { opacity: 0.6; font-size: 0.85rem; }
  .row { display: flex; justify-content: space-between; font-variant-numeric: tabular-nums; }
</style>
