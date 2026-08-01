<script lang="ts">
  // The clock is rendered locally — it is not a provider and takes no snapshot.
  let now = $state(new Date());
  $effect(() => {
    const id = setInterval(() => (now = new Date()), 1000);
    return () => clearInterval(id);
  });
</script>

<div class="clock">
  <div class="time">{now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</div>
  <div class="date">{now.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}</div>
</div>

<style>
  .clock { display: flex; flex-direction: column; justify-content: center; height: 100%; }
  .time { font-size: 3.5rem; font-variant-numeric: tabular-nums; line-height: 1; }
  .date { opacity: 0.6; }
</style>
