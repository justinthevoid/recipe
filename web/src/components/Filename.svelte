<script lang="ts">
  import { validName } from "../lib/conversion";

  let {name=$bindable(),target}:{name:string; target:string}=$props();
</script>
<label>
  Download as
  <span><input required maxlength="100" autocomplete="off" spellcheck="false" bind:value={name}
    aria-invalid={!validName(name)} aria-describedby="extension"/><span id="extension">.{target}</span></span>
</label>
<style>
  label { display:flex; align-items:center; gap:16px; margin:18px 0; white-space:nowrap }
  label > span { display:flex; align-items:center; min-width:0; flex:1; padding:9px 12px; border:1px solid #858379; border-radius:5px; background:white; color:var(--color-muted) }
  input { flex:1; min-width:0; color:var(--color-ink); outline:none }
  label > span:focus-within { outline:2px solid var(--color-action); outline-offset:2px }
</style>
