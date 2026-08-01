<script lang="ts">
  let { widget = "unknown", message = "" }: { widget?: string; message?: string } = $props();
</script>

<div class="unavailable">
  <span class="key">{widget}</span>
  <span class="msg">{message || "unavailable"}</span>
</div>

<style>
  .unavailable {
    display: flex;
    flex-direction: column;
    justify-content: center;
    height: 100%;
    opacity: 0.4;
  }
  .key { font-size: 0.8rem; text-transform: uppercase; }
  .msg { font-size: 0.9rem; }
</style>
