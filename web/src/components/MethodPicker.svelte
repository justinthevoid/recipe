<script lang="ts">
  let {matching=$bindable(),disabled}:{matching:boolean; disabled:boolean}=$props();
</script>
<fieldset {disabled}>
  <legend>Conversion</legend>
  <label><input type="radio" name="method" value={true} bind:group={matching}/>
    <span>Closest colors<small>Matches the whole look and lists the camera settings that go with it.</small></span></label>
  <label><input type="radio" name="method" value={false} bind:group={matching}/>
    <span>Setting by setting<small>Copies each slider to its nearest Nikon control.</small></span></label>
</fieldset>
<style>
  fieldset { display:grid; gap:4px; margin-bottom:18px }
  legend { font-weight:650; font-size:.95rem; margin-bottom:4px }
  label { display:flex; gap:10px; align-items:baseline; padding:6px 0; font-size:.95rem; cursor:pointer }
  input { flex:none }
  small { display:block; font-size:.81rem; color:var(--color-muted) }
</style>
