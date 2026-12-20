<script lang="ts">
  // Live copy of what "MPHcam Camera" shows. Frames come as JPEG over a Tauri channel,
  // and only while the window is visible.
  import { onMount, untrack } from "svelte";
  import { Video, LoaderCircle, RotateCcw } from "@lucide/svelte";
  import { subscribePreview, onPreviewClear, setPreviewActive, setPreviewWidth, setView } from "./api";
  import { t } from "./i18n";

  let {
    streaming,
    cameraOn,
    live,
    empty,
    waiting,
    mirror,
    rotation,
    captureWidth,
    captureHeight,
    gyroEnabled,
    gyroSensitivity,
    viewZoom,
    viewCx,
    viewCy,
    guard,
    letterbox,
  }: {
    streaming: boolean;
    cameraOn: boolean;
    /** Chip over the picture while streaming, e.g. "30 fps". */
    live: string;
    /** What the stage says with no picture and the camera off. */
    empty: { title: string; hint: string };
    /** What it says while the camera is on but no frame has come yet. */
    waiting: { title: string; hint: string };
    /** Picture settings that place the picture in the frame; needed to map clicks. */
    mirror: boolean;
    rotation: number;
    /** Captured size before rotation, so the placed picture's aspect can be derived. */
    captureWidth: number;
    captureHeight: number;
    gyroEnabled: boolean;
    /** Gyroscope pan speed as a percentage (100 = normal). */
    gyroSensitivity: number;
    /** Digital view from the backend snapshot; changes made elsewhere (presets, lens
        switch, camera off) are followed, our own wheel/drag echoes are a no-op. */
    viewZoom: number;
    viewCx: number;
    viewCy: number;
    /** True while the frame-budget performance guard is shedding enhancements. */
    guard: boolean;
    /** Cinematic 2.39:1 bars reduce the picture height inside the frame. */
    letterbox: boolean;
  } = $props();

  let canvas: HTMLCanvasElement;
  let stage: HTMLDivElement;
  let hasFrame = $state(false);
  let drawing = false;

  // --- Digital view: zoom/center in the rotated picture (the backend's `sanitize_view`). ---
  // Clicking sets the zoom anchor; the wheel then zooms around that point, dragging pans,
  // and double-click (or the reset button) goes back to the whole picture.
  const VIEW_MIN = 1;
  const VIEW_MAX = 8;
  let view = $state({ zoom: 1, cx: 0.5, cy: 0.5 });
  /** Zoom anchor in picture coordinates (0..1 across the rotated, pre-mirror picture). */
  let anchor = $state<{ x: number; y: number } | null>(null);
  let dragging = $state(false);
  let gyroStatus = $state<"active" | "unavailable" | "denied" | null>(null);

  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

  function sanitizeView(v: { zoom: number; cx: number; cy: number }) {
    const zoom = Number.isFinite(v.zoom) ? clamp(v.zoom, VIEW_MIN, VIEW_MAX) : VIEW_MIN;
    if (zoom <= VIEW_MIN) return { zoom: VIEW_MIN, cx: 0.5, cy: 0.5 };
    const half = 0.5 / zoom;
    const center = (n: number) => (Number.isFinite(n) ? clamp(n, half, 1 - half) : 0.5);
    return { zoom, cx: center(v.cx), cy: center(v.cy) };
  }

  let viewQueued = false;
  function pushView(immediate = false) {
    const send = () => {
      viewQueued = false;
      setView(view.zoom, view.cx, view.cy).catch(() => {});
    };
    if (immediate) return send();
    if (viewQueued) return;
    viewQueued = true;
    requestAnimationFrame(send);
  }

  function applyView(next: { zoom: number; cx: number; cy: number }) {
    view = sanitizeView(next);
    pushView();
  }

  function resetView() {
    view = { zoom: VIEW_MIN, cx: 0.5, cy: 0.5 };
    anchor = null;
    pushView(true);
  }

  // Follow view changes made elsewhere (zoom presets, lens switch, camera off): the
  // backend publishes the digital view in every snapshot, and our own wheel/drag updates
  // echo back here with the same values, which is a no-op.
  $effect(() => {
    const next = sanitizeView({ zoom: viewZoom, cx: viewCx, cy: viewCy });
    const cur = untrack(() => view);
    if (Math.abs(cur.zoom - next.zoom) > 1e-4 || Math.abs(cur.cx - next.cx) > 1e-4 || Math.abs(cur.cy - next.cy) > 1e-4) {
      view = next;
    }
  });

  /** The placed picture's rectangle as fractions of the whole frame (mirrors `frame::fit`). */
  function placeFrac() {
    const bw = canvas?.width || 960;
    const bh = canvas?.height || 540;
    const turned = rotation === 90 || rotation === 270;
    const sw = turned ? captureHeight : captureWidth;
    const sh = turned ? captureWidth : captureHeight;
    let pw = bw;
    let ph = bh;
    if (sw * bh > sh * bw) {
      ph = Math.round((sh * bw) / Math.max(1, sw));
    } else {
      pw = Math.round((sw * bh) / Math.max(1, sh));
    }
    pw = clamp(pw, 1, bw);
    ph = clamp(ph, 1, bh);
    let py = (bh - ph) / 2;
    if (letterbox) {
      const h239 = Math.round(pw / 2.39);
      if (h239 > 0 && h239 < ph) {
        py += Math.floor((ph - h239) / 2);
        ph = h239;
      }
    }
    return { x: (bw - pw) / 2 / bw, y: py / bh, w: pw / bw, h: ph / bh };
  }

  /** How the canvas backing fits inside its element (`object-fit: contain`). */
  function displayed() {
    const el = canvas.getBoundingClientRect();
    const scale = Math.min(el.width / Math.max(1, canvas.width), el.height / Math.max(1, canvas.height));
    return { el, dw: canvas.width * scale, dh: canvas.height * scale, ox: el.left + (el.width - canvas.width * scale) / 2, oy: el.top + (el.height - canvas.height * scale) / 2 };
  }

  /** Pointer → picture coordinates (rotated, pre-mirror), clamped to the picture. */
  function pointerPicture(e: { clientX: number; clientY: number }) {
    if (!canvas || canvas.width === 0) return null;
    const { dw, dh, ox, oy } = displayed();
    const p = placeFrac();
    let x = ((e.clientX - ox) / dw - p.x) / p.w;
    let y = ((e.clientY - oy) / dh - p.y) / p.h;
    x = clamp(x, 0, 1);
    y = clamp(y, 0, 1);
    if (mirror) x = 1 - x;
    return { x, y };
  }

  /** Anchor → percentage position inside the stage, for the marker. */
  function anchorPercent() {
    if (!anchor || !canvas) return { x: 50, y: 50 };
    const el = canvas.getBoundingClientRect();
    if (el.width === 0) return { x: 50, y: 50 };
    const scale = Math.min(el.width / Math.max(1, canvas.width), el.height / Math.max(1, canvas.height));
    const fx = placeFrac().x + (mirror ? 1 - anchor.x : anchor.x) * placeFrac().w;
    const fy = placeFrac().y + anchor.y * placeFrac().h;
    return {
      x: (((el.width - canvas.width * scale) / 2 + fx * canvas.width * scale) / el.width) * 100,
      y: (((el.height - canvas.height * scale) / 2 + fy * canvas.height * scale) / el.height) * 100,
    };
  }

  function onWheel(e: WheelEvent) {
    if (!streaming || !hasFrame) return;
    e.preventDefault();
    const point = pointerPicture(e);
    if (!point) return;
    // The clicked point is the anchor; before any click, the point under the wheel is.
    const a = anchor ?? point;
    if (!anchor) anchor = point;
    const unit = e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? 400 : 100;
    const factor = clamp(Math.exp((-e.deltaY / unit) * 0.12), 0.5, 2);
    const zoom = clamp(view.zoom * factor, VIEW_MIN, VIEW_MAX);
    // Keep the anchor under the same screen spot: s = 0.5 + (a - c) * zoom_old.
    const sx = 0.5 + (a.x - view.cx) * view.zoom;
    const sy = 0.5 + (a.y - view.cy) * view.zoom;
    applyView({ zoom, cx: a.x - (sx - 0.5) / zoom, cy: a.y - (sy - 0.5) / zoom });
  }

  let drag: { id: number; startX: number; startY: number; startView: { zoom: number; cx: number; cy: number }; moved: boolean } | null = null;

  function onPointerDown(e: PointerEvent) {
    if (!streaming || !hasFrame || drag) return;
    canvas.setPointerCapture(e.pointerId);
    drag = { id: e.pointerId, startX: e.clientX, startY: e.clientY, startView: { ...view }, moved: false };
  }

  function onPointerMove(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.id) return;
    const dx = e.clientX - drag.startX;
    const dy = e.clientY - drag.startY;
    if (!drag.moved && Math.hypot(dx, dy) < 4) return;
    drag.moved = true;
    dragging = true;
    const { dw, dh } = displayed();
    const p = placeFrac();
    const dsx = ((mirror ? -1 : 1) * dx) / Math.max(1, dw * p.w);
    const dsy = dy / Math.max(1, dh * p.h);
    applyView({ zoom: drag.startView.zoom, cx: drag.startView.cx - dsx / drag.startView.zoom, cy: drag.startView.cy - dsy / drag.startView.zoom });
  }

  function onPointerUp(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.id) return;
    const wasDrag = drag.moved;
    drag = null;
    dragging = false;
    // A press that did not drag is the single click that sets the zoom anchor.
    if (!wasDrag && streaming && hasFrame) {
      const p = pointerPicture(e);
      if (p) anchor = p;
    }
  }

  onMount(() => {
    // A CPU-backed canvas: with GPU decoding of 40 JPEGs a second WebView2's GPU process holds
    // about 500 MB more memory for nothing.
    const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
    subscribePreview(async (jpeg) => {
      if (drawing) return; // drop a frame rather than queue them
      drawing = true;
      try {
        const bitmap = await createImageBitmap(new Blob([jpeg], { type: "image/jpeg" }));
        if (canvas.width !== bitmap.width || canvas.height !== bitmap.height) {
          canvas.width = bitmap.width;
          canvas.height = bitmap.height;
        }
        ctx.drawImage(bitmap, 0, 0);
        bitmap.close();
        hasFrame = true;
      } finally {
        drawing = false;
      }
    });
    const unlisten = onPreviewClear(() => {
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      hasFrame = false;
    });
    const onVisibility = () => setPreviewActive(!document.hidden);
    document.addEventListener("visibilitychange", onVisibility);
    // Not passive, so wheel zoom can stop the stage from scrolling the page/panel.
    stage.addEventListener("wheel", onWheel, { passive: false });

    // Ask for JPEGs as wide as the picture is on screen (it is letterboxed inside the canvas).
    let sentWidth = 0;
    const measure = () => {
      const aspect = canvas.width / canvas.height || 16 / 9;
      const shown = Math.min(canvas.clientWidth, canvas.clientHeight * aspect) * devicePixelRatio;
      const width = Math.ceil(shown / 16) * 16;
      if (width > 0 && width !== sentWidth) {
        sentWidth = width;
        setPreviewWidth(width);
      }
    };
    const sizer = new ResizeObserver(measure);
    sizer.observe(canvas);
    // Moving to a monitor with other scaling keeps the CSS size but changes the pixels.
    let scale = matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
    const onScale = () => {
      scale.removeEventListener("change", onScale);
      scale = matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
      scale.addEventListener("change", onScale);
      measure();
    };
    scale.addEventListener("change", onScale);
    return () => {
      sizer.disconnect();
      scale.removeEventListener("change", onScale);
      document.removeEventListener("visibilitychange", onVisibility);
      stage.removeEventListener("wheel", onWheel);
      unlisten.then((f) => f());
    };
  });

  $effect(() => {
    if (!cameraOn) {
      hasFrame = false;
      view = { zoom: 1, cx: 0.5, cy: 0.5 };
      anchor = null;
    }
  });

  // Gyroscope look-around: the Generic Sensor API where the platform has it, else
  // `deviceorientation`. Either may be absent or refused (most Windows PCs have no
  // gyroscope at all) — then `gyroStatus` says so and dragging still pans. Rotation
  // about the device z axis pans across, about x tilts up/down; tiny rates are ignored.
  $effect(() => {
    if (!gyroEnabled || !streaming) {
      gyroStatus = null;
      return;
    }
    let stopped = false;
    let lastT = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let stopSensor: (() => void) | null = null;

    const applyRates = (yaw: number, pitch: number, dt: number) => {
      const dz = 0.02;
      const y = Math.abs(yaw) > dz ? yaw : 0;
      const x = Math.abs(pitch) > dz ? pitch : 0;
      if ((!x && !y) || view.zoom <= VIEW_MIN) return;
      const s = (gyroSensitivity / 100) * 0.22;
      applyView({ zoom: view.zoom, cx: view.cx + y * dt * s, cy: view.cy + x * dt * s });
    };

    const startOrientation = () => {
      if (stopped || stopSensor) return;
      let lastBeta: number | null = null;
      let lastGamma: number | null = null;
      const onOrient = (e: DeviceOrientationEvent) => {
        if (e.beta === null || e.gamma === null) return;
        const dt = lastT ? (e.timeStamp - lastT) / 1000 : 0.016;
        lastT = e.timeStamp;
        if (lastBeta !== null && dt > 0 && dt < 0.5) {
          const toRad = Math.PI / 180;
          applyRates((((e.gamma - (lastGamma ?? e.gamma)) * toRad) / dt), (((e.beta - lastBeta) * toRad) / dt), dt);
        }
        lastBeta = e.beta;
        lastGamma = e.gamma;
        gyroStatus = "active";
      };
      const enable = () => window.addEventListener("deviceorientation", onOrient);
      const doe = DeviceOrientationEvent as unknown as { requestPermission?: () => Promise<string> };
      if (typeof doe.requestPermission === "function") {
        doe.requestPermission()
          .then((r) => {
            if (stopped) return;
            if (r === "granted") enable();
            else gyroStatus = "denied";
          })
          .catch(() => {
            if (!stopped) gyroStatus = "unavailable";
          });
      } else {
        enable();
      }
      stopSensor = () => window.removeEventListener("deviceorientation", onOrient);
      timer = setTimeout(() => {
        if (!stopped && gyroStatus !== "active") gyroStatus = "unavailable";
      }, 2500);
    };

    const start = async () => {
      try {
        const query = (await navigator.permissions?.query({ name: "gyroscope" as PermissionName })) ?? null;
        if (stopped) return;
        if (query?.state === "denied") {
          gyroStatus = "denied";
          return;
        }
      } catch {
        // Permission queries for sensors are not supported everywhere; just try.
      }
      const ctor = (window as unknown as {
        Gyroscope?: new (opts?: { frequency?: number }) => {
          x: number | null;
          y: number | null;
          z: number | null;
          timestamp: number | null;
          start: () => void;
          stop: () => void;
          addEventListener: (type: string, cb: (e?: unknown) => void) => void;
        };
      }).Gyroscope;
      if (!ctor) {
        startOrientation();
        return;
      }
      try {
        const sensor = new ctor({ frequency: 60 });
        sensor.addEventListener("reading", () => {
          if (stopped) return;
          const now = sensor.timestamp ?? performance.now();
          const dt = lastT ? (now - lastT) / 1000 : 0.016;
          lastT = now;
          if (dt > 0 && dt < 0.5) applyRates(sensor.z ?? 0, sensor.x ?? 0, dt);
          gyroStatus = "active";
        });
        sensor.addEventListener("error", (e) => {
          if (stopped) return;
          const err = (e as { error?: { name?: string } } | undefined)?.error;
          if (err?.name === "NotAllowedError") gyroStatus = "denied";
          else startOrientation();
        });
        sensor.start();
        stopSensor = () => sensor.stop();
        timer = setTimeout(() => {
          if (!stopped && gyroStatus !== "active") startOrientation();
        }, 1500);
      } catch {
        startOrientation();
      }
    };
    void start();
    return () => {
      stopped = true;
      if (timer) clearTimeout(timer);
      stopSensor?.();
    };
  });
</script>

<div
  bind:this={stage}
  class="stage"
  class:dim={cameraOn && !streaming && hasFrame}
  class:zoomable={streaming && hasFrame}
  class:dragging>
  <canvas
    bind:this={canvas}
    width="960"
    height="540"
    class:hidden={!hasFrame}
    onpointerdown={onPointerDown}
    onpointermove={onPointerMove}
    onpointerup={onPointerUp}
    onpointercancel={onPointerUp}
    ondblclick={() => streaming && hasFrame && resetView()}></canvas>

  {#if anchor && streaming && hasFrame}
    <div class="anchor" style="left:{anchorPercent().x}%;top:{anchorPercent().y}%" aria-hidden="true"></div>
  {/if}

  {#if streaming && hasFrame && (view.zoom > 1 || anchor)}
    <button
      class="reset-view"
      title={t("view.reset")}
      aria-label={t("view.reset")}
      onclick={(e) => {
        e.stopPropagation();
        resetView();
      }}
      onpointerdown={(e) => e.stopPropagation()}>
      <RotateCcw size={14} /><span>{t("view.reset")}</span>
    </button>
  {/if}

  {#if streaming && hasFrame && (view.zoom > 1 || gyroEnabled)}
    <div class="view-hint" aria-hidden="true">
      {gyroStatus === "unavailable" ? t("gyro.unavailable") : gyroStatus === "denied" ? t("gyro.denied") : t("view.hint")}
    </div>
  {/if}

  {#if !hasFrame}
    <div class="empty">
      {#if cameraOn}
        <LoaderCircle size={28} class="spin" aria-hidden="true" />
        <span class="title">{waiting.title}</span>
        {#if waiting.hint}<span class="hint">{waiting.hint}</span>{/if}
      {:else}
        <Video size={32} aria-hidden="true" />
        <span class="title">{empty.title}</span>
        {#if empty.hint}<span class="hint">{empty.hint}</span>{/if}
      {/if}
    </div>
  {/if}

  {#if streaming && hasFrame}
    <div class="chip" aria-hidden="true">
      <span class="dot"></span>{live}{#if guard}<span class="guard">· {t("guard.note")}</span>{/if}
    </div>
  {/if}
</div>

<style>
  .stage {
    position: relative;
    height: 100%;
    min-height: 0;
    border-radius: 8px;
    overflow: hidden;
    background: var(--stage);
    outline: 1px solid var(--stage-outline);
    outline-offset: -1px;
    touch-action: none;
  }
  .stage.zoomable {
    cursor: crosshair;
  }
  .stage.dragging {
    cursor: grabbing;
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
    touch-action: none;
    transition-property: opacity;
    transition-duration: 200ms;
  }
  .hidden {
    visibility: hidden;
  }
  .dim canvas {
    opacity: 0.35;
  }
  .empty {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 24px;
    text-align: center;
    color: var(--stage-text);
  }
  .title {
    margin-top: 4px;
    font-size: 16px;
    font-weight: 600;
    color: #fff;
    text-wrap: balance;
  }
  .hint {
    max-width: 36ch;
    font-size: 13px;
    text-wrap: pretty;
  }
  .empty :global(.spin) {
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      rotate: 360deg;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .empty :global(.spin) {
      animation: none;
    }
  }
  .chip {
    position: absolute;
    inset-block-start: 12px;
    inset-inline-start: 12px;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    padding: 0 10px 0 8px;
    border-radius: 12px;
    background: rgb(0 0 0 / 0.55);
    backdrop-filter: blur(8px);
    color: #fff;
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .guard {
    font-weight: 400;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #f03a2e;
  }
  .anchor {
    position: absolute;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid rgb(255 255 255 / 0.9);
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.45);
    transform: translate(-50%, -50%);
    pointer-events: none;
  }
  .reset-view {
    position: absolute;
    inset-block-start: 12px;
    inset-inline-end: 12px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 10px;
    border-radius: 13px;
    border: 1px solid rgb(255 255 255 / 0.25);
    background: rgb(0 0 0 / 0.55);
    backdrop-filter: blur(8px);
    color: #fff;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  .reset-view:hover {
    background: rgb(0 0 0 / 0.72);
  }
  .view-hint {
    position: absolute;
    inset-block-end: 12px;
    inset-inline-start: 50%;
    transform: translateX(-50%);
    max-width: calc(100% - 24px);
    padding: 5px 10px;
    border-radius: 999px;
    background: rgb(0 0 0 / 0.55);
    backdrop-filter: blur(8px);
    color: #fff;
    font-size: 12px;
    font-weight: 600;
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
  }
</style>
