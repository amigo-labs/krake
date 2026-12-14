<script lang="ts">
  // The quality choice for video plugins (spec youtube-quality): one list for
  // Settings ▸ Downloads and the add dialog.
  import { locale, tr } from "../lib/i18n";
  import { MEDIA_QUALITIES, mediaQualityOr, type MediaQualityName } from "../lib/mediaQuality";

  let {
    value = $bindable(),
    name,
    label,
  }: { value: MediaQualityName; name: string; label: string } = $props();

  // Literal keys, so the i18n key test sees every one of them.
  function optionLabel(q: MediaQualityName): string {
    switch (q) {
      case "best":
        return tr($locale, "quality.best");
      case "audio":
        return tr($locale, "quality.audio");
      default:
        return q;
    }
  }
</script>

<select
  {name}
  {value}
  onchange={(e) => (value = mediaQualityOr((e.currentTarget as HTMLSelectElement).value))}
  aria-label={label}
  class="quality-select"
>
  {#each MEDIA_QUALITIES as q (q)}
    <option value={q} class="quality-option">{optionLabel(q)}</option>
  {/each}
</select>

<style>
  .quality-select {
    border-radius: var(--radius-md, 0.5rem);
    padding: 0.5rem 0.75rem;
    font-size: 0.875rem;
    background: var(--bg-surface-2);
    border: 1px solid var(--border-color);
    color: var(--text-primary);
  }

  .quality-option {
    background: var(--bg-surface-2);
  }
</style>
