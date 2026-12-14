<script lang="ts">
  let {
    label,
    value = $bindable(),
    min,
    max,
    step = 0.01,
    nullable = false,
    fallback = 0,
    hint = '',
  }: {
    label: string;
    value: number | null;
    min: number;
    max: number;
    step?: number;
    nullable?: boolean;
    fallback?: number;
    hint?: string;
  } = $props();

  let on = $derived(value !== null && value !== undefined);
</script>

<div class="field">
  <div class="row">
    {#if nullable}
      <input
        type="checkbox"
        checked={on}
        onchange={(e) => (value = (e.target as HTMLInputElement).checked ? fallback : null)}
        aria-label="Send {label}"
      />
    {/if}
    <span class="label grow" style="margin:0">{label}</span>
    <input
      class="num"
      type="number"
      {min}
      {max}
      {step}
      disabled={!on}
      value={on ? value : ''}
      oninput={(e) => {
        const v = parseFloat((e.target as HTMLInputElement).value);
        if (!Number.isNaN(v)) value = v;
      }}
    />
  </div>
  {#if on}
    <input type="range" {min} {max} {step} bind:value />
  {/if}
  {#if hint}<div class="hint">{hint}</div>{/if}
</div>

<style>
  .num {
    width: 96px !important;
    padding: 3px 6px !important;
    text-align: right;
  }
  .num:disabled {
    opacity: 0.4;
  }
</style>
