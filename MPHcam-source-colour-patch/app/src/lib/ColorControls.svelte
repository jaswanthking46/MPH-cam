<script lang="ts">
  // "Color" row of the Picture card: four sliders applied on the PC, live while streaming.
  import { ChevronDown, RotateCcw } from "@lucide/svelte";
  import * as api from "./api";
  import type { ColorAdjust } from "./api";
  import { t } from "./i18n";
  import type { Key } from "./locales/en";
  import Select from "./Select.svelte";
  import Toggle from "./Toggle.svelte";

  let {
    value,
    language,
    filter,
    beauty,
    autoGrade,
    stabilize,
    letterbox,
  }: {
    value: ColorAdjust;
    language: string;
    filter: string;
    beauty: number;
    autoGrade: boolean;
    stabilize: boolean;
    letterbox: boolean;
  } = $props();

  const FILTERS: { value: string; label: Key }[] = [
    { value: "natural", label: "filter.natural" },
    { value: "vivid", label: "filter.vivid" },
    { value: "portrait", label: "filter.portrait" },
    { value: "night", label: "filter.night" },
    { value: "vintage", label: "filter.vintage" },
    { value: "mono", label: "filter.mono" },
    { value: "warm", label: "filter.warm" },
    { value: "cool", label: "filter.cool" },
    { value: "dramatic", label: "filter.dramatic" },
    { value: "cinematic", label: "filter.cinematic" },
  ];
  let beautyDraft = $state<number | null>(null);
  const beautyShown = $derived(beautyDraft ?? beauty);

  const NEUTRAL: ColorAdjust = { brightness: 0, contrast: 0, saturation: 0, warmth: 0 };
  const SLIDERS: { key: keyof ColorAdjust; label: Key }[] = [
    { key: "brightness", label: "ctl.color.brightness" },
    { key: "contrast", label: "ctl.color.contrast" },
    { key: "saturation", label: "ctl.color.saturation" },
    { key: "warmth", label: "ctl.color.warmth" },
  ];

  let open = $state(false);
  // What the sliders show: the saved values, or the one being dragged. Dragging only
  // changes this local copy; the backend is told on release (or after 300 ms at most),
  // so the whole snapshot is not rebuilt on every slider tick.
  let local = $state<ColorAdjust>({ ...NEUTRAL });
  let sending = false;
  let queued: ColorAdjust | null = null;
  let commitTimer: ReturnType<typeof setTimeout> | undefined;
  let beautyTimer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    const v = value;
    if (!sending && !commitTimer) local = { ...v };
  });

  const adjusted = $derived(
    SLIDERS.some((s) => local[s.key] !== 0) || filter !== "natural" || beauty > 0 || autoGrade || stabilize || letterbox,
  );
  const format = $derived(new Intl.NumberFormat(language, { signDisplay: "exceptZero" }));

  // While one save is on its way, only the latest waits behind it (batched saves).
  async function send(next: ColorAdjust) {
    if (sending) {
      queued = next;
      return;
    }
    sending = true;
    try {
      await api.updateSettings({ color: next });
      while (queued) {
        const q: ColorAdjust = queued;
        queued = null;
        await api.updateSettings({ color: q });
      }
    } catch {
      // Not saved: show what is.
      queued = null;
      local = { ...value };
    } finally {
      sending = false;
    }
  }

  /** Drag: update the local preview only; save at most 300 ms later. */
  function drag(next: ColorAdjust) {
    local = next;
    if (commitTimer) clearTimeout(commitTimer);
    commitTimer = setTimeout(() => {
      commitTimer = undefined;
      send(next);
    }, 300);
  }

  /** Release / click: save now. */
  function set(next: ColorAdjust) {
    local = next;
    if (commitTimer) {
      clearTimeout(commitTimer);
      commitTimer = undefined;
    }
    send(next);
  }

  /** Beauty drag: local percentage only; save at most 300 ms later. */
  function dragBeauty(v: number) {
    beautyDraft = v;
    if (beautyTimer) clearTimeout(beautyTimer);
    beautyTimer = setTimeout(() => {
      beautyTimer = undefined;
      commitBeauty(v);
    }, 300);
  }

  function commitBeauty(v: number) {
    if (beautyTimer) {
      clearTimeout(beautyTimer);
      beautyTimer = undefined;
    }
    api.updateSettings({ beauty: v }).catch(() => {});
    beautyDraft = null;
  }
</script>

<div class="row color">
  <button class="head" aria-expanded={open} onclick={() => (open = !open)}>
    <span class="row-text">
      <span>{t("ctl.color")}</span>
      <span class="row-hint">{adjusted ? t("ctl.color.adjusted") : t("ctl.color.original")}</span>
    </span>
    <span class="chevron" class:open><ChevronDown size={18} /></span>
  </button>

  {#if open}
    <div class="sliders">
      {#each SLIDERS as s (s.key)}
        <label class="slider">
          <span class="name">{t(s.label)}</span>
          <input
            type="range"
            min="-100"
            max="100"
            step="1"
            value={local[s.key]}
            oninput={(e) => drag({ ...local, [s.key]: Number(e.currentTarget.value) })}
            onchange={(e) => set({ ...local, [s.key]: Number(e.currentTarget.value) })}
            ondblclick={() => set({ ...local, [s.key]: 0 })} />
          <output>{format.format(local[s.key])}</output>
        </label>
      {/each}
      <Select
        label={t("enh.filter")}
        value={filter}
        onchange={(v) => api.updateSettings({ filter: v })}
        options={FILTERS.map((f) => ({ value: f.value, label: t(f.label) }))} />
      <Toggle label={t("enh.auto")} checked={autoGrade} onchange={(v) => api.updateSettings({ autoGrade: v })} />
      <label class="slider">
        <span class="name">{t("enh.beauty")}</span>
        <input
          type="range"
          min="0"
          max="100"
          step="1"
          value={beautyShown}
          aria-label={t("enh.beauty")}
          oninput={(e) => dragBeauty(Number(e.currentTarget.value))}
          onchange={(e) => commitBeauty(Number(e.currentTarget.value))} />
        <output>{beautyShown}%</output>
      </label>
      <Toggle label={t("enh.stabilize")} hint={t("enh.stabilize.hint")} checked={stabilize} onchange={(v) => api.updateSettings({ stabilize: v })} />
      <Toggle
        label={t("enh.letterbox")}
        hint={t("enh.letterbox.hint")}
        checked={letterbox}
        onchange={(v) => api.updateSettings({ cinematicBars: v })} />
      <button class="reset" disabled={!adjusted} onclick={() => set({ ...NEUTRAL })}>
        <RotateCcw size={14} />
        {t("ctl.color.reset")}
      </button>
    </div>
  {/if}
</div>

<style>
  .color {
    flex-direction: column;
    align-items: stretch;
    gap: 0;
    padding: 0;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 44px;
    padding: 4px 12px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }
  .head:focus-visible {
    outline: 2px solid var(--text);
    outline-offset: -2px;
    border-radius: 8px;
  }
  .chevron {
    display: grid;
    color: var(--text-2);
    transition-property: rotate;
    transition-duration: 150ms;
    transition-timing-function: cubic-bezier(0.2, 0, 0, 1);
  }
  .chevron.open {
    rotate: 180deg;
  }
  .sliders {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 0 12px 10px;
  }
  /* Name and value on top, the slider full width below: long names in some languages. */
  .slider {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas: "name value" "range range";
    align-items: center;
    column-gap: 8px;
    font-size: 13px;
  }
  .name {
    grid-area: name;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-2);
  }
  input {
    grid-area: range;
    width: 100%;
    min-width: 0;
    height: 20px;
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }
  output {
    grid-area: value;
    font-variant-numeric: tabular-nums;
  }
  .reset {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: flex-end;
    height: 28px;
    margin-top: 4px;
    padding: 0 10px;
    border: 1px solid var(--stroke);
    border-radius: 14px;
    background: var(--control);
    color: var(--text);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
    transition-property: scale, background-color;
    transition-duration: 150ms;
  }
  .reset:hover:not(:disabled) {
    background: var(--control-hover);
  }
  .reset:active:not(:disabled) {
    scale: 0.96;
  }
  .reset:disabled {
    color: var(--text-3);
    cursor: default;
  }
</style>
