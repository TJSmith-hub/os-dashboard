<script lang="ts">
  import { slotStyle, type WidgetSlot } from "$lib/grid";
  import { resolveWidget } from "$lib/registry";
  import { loadLayout } from "$lib/layout-source";

  let slots = $state<WidgetSlot[]>([]);
  let loadError = $state<string | null>(null);

  $effect(() => {
    loadLayout().then((result) => {
      if (result.ok) slots = result.slots;
      else loadError = result.error;
    });
  });
</script>

<main class="grid">
  {#if loadError}
    <p class="error">{loadError}</p>
  {:else}
    {#each slots as slot (`${slot.widget}-${slot.x}-${slot.y}`)}
      {@const Widget = resolveWidget(slot.widget)}
      <section class="cell" style={slotStyle(slot)}>
        <Widget widget={slot.widget} />
      </section>
    {/each}
  {/if}
</main>

<style>
  :global(body) {
    margin: 0;
    background: #101014;
    color: #e8e8ea;
    font-family: system-ui, sans-serif;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(12, 1fr);
    grid-auto-rows: minmax(0, 1fr);
    gap: 0.75rem;
    padding: 0.75rem;
    height: 100vh;
    box-sizing: border-box;
  }
  .cell {
    background: #1a1a20;
    border-radius: 0.5rem;
    padding: 1rem;
    overflow: hidden;
  }
  .error { grid-column: 1 / -1; color: #ff8a8a; }
</style>
