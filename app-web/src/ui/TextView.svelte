<script lang="ts">
  import { autofocus, useApp } from "./context";
  import Sheet from "./Sheet.svelte";
  let { title, text }: { title: string; text: string } = $props();
  const app = useApp();
</script>

<Sheet {title} close={() => app.close()} save={() => app.close()}>
  <pre>{text}</pre>
  {#snippet foot()}<button class="btn" onclick={() => void app.copy(text)}>Copy</button><button class="btn main" onclick={() => app.close()} use:autofocus>Close</button>{/snippet}
</Sheet>

<style>
  pre { margin: 0; font: inherit; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
</style>
