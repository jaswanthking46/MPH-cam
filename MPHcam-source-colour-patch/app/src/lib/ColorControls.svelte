<script lang="ts">
  // "Color" row of the Picture card: four sliders applied on the PC, live while streaming.
  import { ChevronDown, RotateCcw } from "@lucide/svelte";
  import * as api from "./api";
  import type { ColorAdjust, ColorPreset } from "./api";
  import { t } from "./i18n";
  import type { Key } from "./locales/en";
  import Select from "./Select.svelte";
  import Toggle from "./Toggle.svelte";

  let {
    value,
    presets,
    language,
    filter,
    beauty,
    autoGrade,
    stabilize,
    letterbox,
  }: {
    value: ColorAdjust;
    presets: Record<string, ColorPreset>;
    language: string;
    filter: string;
    beauty: number;
    autoGrade: boolean;
    stabilize: boolean;
    letterbox: boolean;
  } = $props();

  const FILTERS: { value: string; label: Key }[] = [
    { value: "none", label: "filter.none" },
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
  const DEFAULT_ID = "builtin:default";
  const DEFAULT_LOOK: ColorPreset = {
    color: { brightness: 0, contrast: 0, saturation: 0, warmth: 0 },
    filter: "none", beauty: 0, autoGrade: false, cinematicBars: false,
  };
  let presetName = $state("");
  let selectedPreset = $state("");
  let selectedName = $derived(selectedPreset.startsWith("user:") ? selectedPreset.slice(5) : null);
  let presetError = $state("");
  let presetBusy = $state(false);
  let replaceName = $state("");
  let deleteName = $state("");

  async function savePreset() {
    const name = presetName.trim();
    if (!name || presetBusy) return;
    if (Object.prototype.hasOwnProperty.call(presets, name) && replaceName !== name) {
      replaceName = name;
      presetError = "This preset exists. Press Replace to update it.";
      return;
    }
    presetBusy = true;
    try {
      const look: ColorPreset = { color: { ...local }, filter, beauty: beautyShown, autoGrade, cinematicBars: letterbox };
      await api.changeColorPreset("save", name, null, look, replaceName === name);
      selectedPreset = "user:" + name;
      presetName = ""; replaceName = ""; presetError = "";
    } catch (e) { presetError = String(e); }
    finally { presetBusy = false; }
  }

  async function applyPreset(id: string) {
    selectedPreset = id;
    replaceName = ""; deleteName = ""; presetError = "";
    const look = id === DEFAULT_ID ? DEFAULT_LOOK : id.startsWith("user:") ? presets[id.slice(5)] : null;
    if (!look) return;
    if (commitTimer) { clearTimeout(commitTimer); commitTimer = undefined; }
    if (beautyTimer) { clearTimeout(beautyTimer); beautyTimer = undefined; }
    beautyDraft = null;
    try {
      await colorWrite.catch(() => {});
      local = { ...look.color };
      await api.updateSettings({ ...look });
    } catch (e) { presetError = String(e); }
  }

  async function renamePreset() {
    const name = presetName.trim();
    if (!selectedName || !name || presetBusy) return;
    presetBusy = true;
    try {
      await api.changeColorPreset("rename", selectedName, name);
      selectedPreset = "user:" + name;
      presetName = ""; replaceName = ""; presetError = "";
    } catch (e) { presetError = String(e); }
    finally { presetBusy = false; }
  }

  async function deletePreset() {
    if (!selectedName || presetBusy) return;
    if (deleteName !== selectedName) {
      deleteName = selectedName; presetError = "Press Delete again to confirm."; return;
    }
    presetBusy = true;
    try {
      await api.changeColorPreset("delete", selectedName);
      selectedPreset = ""; deleteName = ""; presetError = "";
    } catch (e) { presetError = String(e); }
    finally { presetBusy = false; }
  }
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
  let pendingColor = $state(false);
  let colorWrite: Promise<void> = Promise.resolve();
  let colorRevision = 0;
  let commitTimer: ReturnType<typeof setTimeout> | undefined;
  let beautyTimer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    const v = value;
    if (!pendingColor && !commitTimer) local = { ...v };
  });

  const adjusted = $derived(
    SLIDERS.some((s) => local[s.key] !== 0) || filter !== "none" && filter !== "natural" || beauty > 0 || autoGrade || stabilize || letterbox,
  );
  const format = $derived(new Intl.NumberFormat(language, { signDisplay: "exceptZero" }));

  // Serialize slider writes so applying a preset cannot be overwritten by an older drag.
  function send(next: ColorAdjust) {
    const revision = ++colorRevision;
    pendingColor = true;
    colorWrite = colorWrite.catch(() => {}).then(() => api.updateSettings({ color: next }));
    void colorWrite.catch(() => { local = { ...value }; }).finally(() => {
      if (revision === colorRevision) pendingColor = false;
    });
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
      <label class="preset">
        <span>Saved presets</span>
        <select bind:value={selectedPreset} onchange={(e) => applyPreset(e.currentTarget.value)}>
          <option value="">Select preset</option>
          <option value={DEFAULT_ID}>Default</option>
          {#each Object.keys(presets).sort() as name}<option value={"user:" + name}>{name}</option>{/each}
        </select>
      </label>
      <div class="preset">
        <input class="preset-name" type="text" maxlength="64" placeholder="Preset name" bind:value={presetName} oninput={() => { replaceName = ""; deleteName = ""; presetError = ""; }} />
        <button class="reset" disabled={!presetName.trim() || presetBusy} onclick={savePreset}>{replaceName === presetName.trim() && replaceName ? "Replace" : "Save"}</button>
        <button class="reset" disabled={!selectedName || !presetName.trim() || presetBusy} onclick={renamePreset}>Rename</button>
        <button class="reset" disabled={!selectedName || presetBusy} onclick={deletePreset}>{deleteName && deleteName === selectedName ? "Confirm delete" : "Delete"}</button>
      </div>
      {#if presetError}<span role="alert">{presetError}</span>{/if}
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
      <button class="reset" disabled={!adjusted} onclick={() => { set({ ...NEUTRAL }); void api.updateSettings({ filter: "none", beauty: 0, autoGrade: false, cinematicBars: false, stabilize: false }); selectedPreset = ""; }}>
        <RotateCcw size={14} />
        {t("ctl.color.reset")}
      </button>
    </div>
  {/if}
</div>

<style>
  .preset { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; font-size: 13px; }
  .preset-name { width: 110px; height: 28px; color: var(--text); background: var(--control); border: 1px solid var(--stroke); border-radius: 6px; }
  .preset select { flex: 1; color: var(--text); background: var(--control); }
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
