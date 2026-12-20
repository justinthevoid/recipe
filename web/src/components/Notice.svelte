<script lang="ts">
  import { CircleAlert } from "@lucide/svelte";

  let {message}:{message:string}=$props();
</script>
<p role="alert" class="mt-4 flex gap-2 text-sm text-[#85391d]"><CircleAlert size={18} class="shrink-0"/>{message}</p>
