<script lang="ts">
  import type { Card } from "../lib/engine";

  let {card}:{card:Card}=$props();
  const thirds=$derived(Math.abs(card.ev_thirds));
  const stops=$derived([Math.floor(thirds/3)||"", thirds%3?`${thirds%3}/3`:""].filter(Boolean).join(" "));
  const rows=$derived([
    {label:"White balance", value:card.kelvin?`${card.kelvin} K`:"Your usual setting", tip:card.kelvin?"Use Choose color temperature in the white balance menu.":""},
    {label:"Exposure compensation", value:thirds?`${card.ev_thirds>0?"+":"−"}${stops} EV`:"No change", tip:thirds?"Add this to the exposure you’d normally use.":""},
    {label:"Active D-Lighting", value:card.active_d_lighting==="As shot"?"Your usual setting":card.active_d_lighting, tip:""},
  ]);
</script>
<h2>Set these on your camera</h2>
<dl>
  {#each rows as {label,value,tip} (label)}
    <div><dt>{label}{#if tip}<p>{tip}</p>{/if}</dt><dd>{value}</dd></div>
  {/each}
</dl>
<p>They’re part of the look. The Picture Control can’t store them.</p>
<style>
  h2 { margin:1.6rem 0 .6rem }
  dl > div { display:flex; justify-content:space-between; gap:16px; padding:8px 0; border-bottom:1px solid var(--color-rule) }
  dd { font-weight:650; text-align:right }
  p { color:var(--color-muted); font-size:.91rem; margin-top:.3rem }
</style>
