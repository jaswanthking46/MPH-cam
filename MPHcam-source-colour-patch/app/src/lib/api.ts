// Types and calls mirroring src-tauri/src/app (Snapshot and commands).

import { invoke, Channel } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface Settings {
  onboardingDone: boolean;
  facing: "back" | "front";
  cameraId: string | null;
  /** 30 or 60; a lens without a regular 60 uses high-speed below, or runs at 30. */
  fps: 30 | 60;
  /** Let 60 fps come from the phone's high-speed (slow-motion) session. On by default. */
  allowHighSpeed: boolean;
  mirror: boolean;
  rotation: 0 | 90 | 180 | 270;
  color: ColorAdjust;
  colorPresets: Record<string, ColorPreset>;
  /** Filter preset id: natural, vivid, portrait, night, vintage, mono, warm, cool, dramatic, cinematic. */
  filter: string;
  /** Beauty smoothing 0..100. */
  beauty: number;
  /** Automatic black/white level grading from the frame histogram. */
  /** The codec the phone encodes with. */
  codec: "h264" | "h265";
  autoGrade: boolean;
  /** Ease digital view movements (pan/zoom) so they do not jitter. */
  stabilize: boolean;
  /** Cinematic 2.39:1 letterbox bars in the output frame. */
  cinematicBars: boolean;
  bitrateMbps: number | null;
  /** The chosen resolution: the virtual camera's size, and the capture size when the lens has it. */
  vcamWidth: number;
  vcamHeight: number;
  launchAtLogin: boolean;
  closeToTray: boolean;
  autoStartCamera: boolean;
  /** `null` = same as Windows. */
  language: string | null;
  checkUpdates: boolean;
  /** The version whose "What's new" was last shown; `null` on a fresh install. */
  lastSeenVersion: string | null;
  /** The picked phone's serial; `null` = the first ready one, USB first. */
  phone: string | null;
  /** Write a detailed log to a file for bug reports. */
  detailedLog: boolean;
}

/** Picture adjustments made on the PC, each from -100 to 100. */
export interface ColorAdjust {
  brightness: number;
  contrast: number;
  saturation: number;
  warmth: number;
}

export interface ColorPreset {
  color: ColorAdjust;
  filter: string;
  beauty: number;
  autoGrade: boolean;
  cinematicBars: boolean;
}

export type Status =
  | { kind: "waitingForDevice" }
  | { kind: "connecting"; serial: string }
  | { kind: "streaming"; serial: string; device: string; width: number; height: number }
  | { kind: "reconnecting"; serial: string; attempt: number; tries: number }
  | { kind: "noPicture"; serial: string }
  | { kind: "error"; message: string }
  | { kind: "stopped" };

export interface DeviceView {
  serial: string;
  model: string;
  name: string | null;
  wifi: boolean;
  state: string;
}

/** A phone remembered for Wi-Fi. */
export interface WifiPhoneView {
  id: string;
  name: string | null;
  /** The serial it is connected under, when it is connected. */
  serial: string | null;
  /** Switched over from the cable: not encrypted, gone after the phone restarts. */
  plain: boolean;
}

export interface CameraView {
  id: string;
  facing: string;
  megapixels: number;
  zoomMin: number | null;
  zoomMax: number | null;
}

export interface CaptureMode {
  size: [number, number];
  fps: number;
  highSpeed: boolean;
}

export interface FpsOption {
  /** The setting: 30 or 60. */
  value: number;
  /** What the phone is asked for (120 in high-speed). */
  fps: number;
  highSpeed: boolean;
}

export type Notice =
  | { kind: "lensHidden"; id: string }
  | { kind: "highSpeedOff" }
  | { kind: "startFailed"; message: string }
  /** H.265 fell back to H.264; `pc` is true when this PC could not decode it. */
  | { kind: "codecFallback"; pc: boolean };

export interface Snapshot {
  settings: Settings;
  cameraOn: boolean;
  status: Status | null;
  device: DeviceView | null;
  cameras: CameraView[];
  /** Ids of the active phone's lenses hidden after they gave no picture. */
  hiddenCameras: string[];
  selectedCamera: string | null;
  /** Resolutions the lens captures as they are (all while its list is unknown). */
  resolutions: [number, number][];
  /** Frame rates offered at the chosen resolution. */
  fpsOptions: FpsOption[];
  /** What the phone is asked for, once its lens list is known. */
  capture: CaptureMode | null;
  /** At the chosen resolution, 60 fps on this lens comes only from high-speed, behind a setting. */
  highSpeedOffered: boolean;
  /** This PC can decode H.265, so the settings show the codec picker. */
  hevc: boolean;
  torch: boolean;
  fps: number;
  /** Frames the phone sends per second in the current stats window. */
  captureFps: number;
  /** Frames dropped in the current stats window. */
  dropped: number;
  /** True while the frame-budget performance guard is shedding enhancements. */
  guard: boolean;
  /** Bits per second the phone streams at; 0 when not streaming. */
  bitrate: number;
  /** Every phone adb lists. */
  devices: DeviceView[];
  wifiPhones: WifiPhoneView[];
  /** As the phone last reported it. */
  zoom: number;
  zoomRange: [number, number] | null;
  /** Digital view zoom from the preview (wheel/drag); combined with `zoom`. */
  viewZoom: number;
  viewCx: number;
  viewCy: number;
  problem: string | null;
  notice: Notice | null;
  /** Running from a portable folder rather than installed. */
  portable: boolean;
  /** Portable only: "MPHcam Camera" still has to be added to Windows. */
  cameraMissing: boolean;
  mica: boolean;
  /** The language in use. */
  language: string;
  /** What "same as Windows" resolves to. */
  systemLanguage: string;
}

export const getState = () => invoke<Snapshot>("get_state");
export const setCamera = (on: boolean) => invoke<void>("set_camera", { on });
export const changeColorPreset = (action: "save" | "rename" | "delete", name: string,
  newName: string | null = null, preset: ColorPreset | null = null, replace = false) =>
  invoke<void>("change_color_preset", { action, name, newName, preset, replace });
export const updateSettings = (patch: Partial<Settings>) => invoke<void>("update_settings", { patch });
export const setTorch = (on: boolean) => invoke<void>("set_torch", { on });
export const zoom = (zoomIn: boolean) => invoke<void>("zoom", { zoomIn });
export const setZoom = (value: number) => invoke<void>("set_zoom", { value });
/** The preview's digital view: zoom, and the crop center across the rotated picture (0..1). */
export const setView = (zoom: number, cx: number, cy: number) => invoke<void>("set_view", { zoom, cx, cy });
export const dismissNotice = () => invoke<void>("dismiss_notice");
export const showHiddenLenses = () => invoke<void>("show_hidden_lenses");
export const openUrl = (url: string) => invoke<void>("open_url", { url });
export const setPreviewActive = (active: boolean) => invoke<void>("set_preview_active", { active });
/** How wide the picture is shown, in physical pixels, so no wider JPEGs are made. */
export const setPreviewWidth = (width: number) => invoke<void>("set_preview_width", { width });
export const setCameraRegistered = (on: boolean) => invoke<void>("set_camera_registered", { on });
export const selectPhone = (serial: string | null) => invoke<void>("select_phone", { serial });
/** A new QR code for pairing over Wi-Fi, as SVG. */
export const wifiQrStart = () => invoke<string>("wifi_qr_start");
/** Resolves with the phone's serial once it scanned the code and paired; rejects with an error code. */
export const wifiQrWait = () => invoke<string>("wifi_qr_wait");
export const wifiQrCancel = () => invoke<void>("wifi_qr_cancel");
export const wifiPairCode = (code: string, address: string | null) => invoke<string>("wifi_pair_code", { code, address });
export const wifiConnect = (address: string) => invoke<string>("wifi_connect", { address });
export const wifiFromCable = () => invoke<string>("wifi_from_cable");
export const wifiForget = (id: string) => invoke<void>("wifi_forget", { id });
/** Saves a bug report to Downloads and opens the new-issue form; returns the file's path. */
export const saveReport = () => invoke<string>("save_report");
export const openLogFolder = () => invoke<void>("open_log_folder");

export type UpdatePhase = "idle" | "checking" | "upToDate" | "available" | "downloading" | "installing" | "error";

export interface UpdateView {
  phase: UpdatePhase;
  /** The newer version, once one was found. */
  version: string | null;
  /** Its release notes (Markdown). */
  notes: string | null;
  /** 0..1 while downloading, when the size is known. */
  progress: number | null;
  error: string | null;
  portable: boolean;
}

export const updateState = () => invoke<UpdateView>("update_state");
export const checkForUpdates = () => invoke<void>("check_for_updates");
/** Resolves only on failure: on success the app restarts as the new version. */
export const installUpdate = () => invoke<void>("install_update");

export function onUpdate(cb: (u: UpdateView) => void): Promise<UnlistenFn> {
  return listen<UpdateView>("update", (e) => cb(e.payload));
}

export function onState(cb: (s: Snapshot) => void): Promise<UnlistenFn> {
  return listen<Snapshot>("state", (e) => cb(e.payload));
}

export function onPreviewClear(cb: () => void): Promise<UnlistenFn> {
  return listen("preview-clear", () => cb());
}

/** JPEG frames of the preview, as raw bytes. */
export function subscribePreview(cb: (jpeg: ArrayBuffer) => void): Promise<void> {
  const channel = new Channel<ArrayBuffer>();
  channel.onmessage = cb;
  return invoke("subscribe_preview", { channel });
}
