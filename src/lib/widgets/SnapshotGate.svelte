<script lang="ts" generics="T">
  import type { Snippet } from "svelte";
  import type { Snapshot } from "$lib/snapshots";
  import Unavailable from "./Unavailable.svelte";

  let {
    widget,
    snapshot,
    children,
  }: {
    widget: string;
    snapshot: Snapshot<T> | null;
    children: Snippet<[T]>;
  } = $props();
</script>

{#if !snapshot}
  <Unavailable {widget} message="waiting…" />
{:else if snapshot.status === "unavailable"}
  <Unavailable {widget} message={snapshot.message} />
{:else}
  {@render children(snapshot.data)}
{/if}
