<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  let {children, type="button", ...props}:HTMLButtonAttributes & {children:Snippet} = $props();
</script>
<button type={type} class="action" {...props}>{@render children()}</button>
