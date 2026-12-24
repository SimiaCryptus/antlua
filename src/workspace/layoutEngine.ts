import type {
  DeskSizes,
  DockZone,
  FloatRect,
  LayoutPresetId,
  PersistedPanelState,
  PersistedWorkspaceLayout,
  SideZone,
} from './types';

export const STORAGE_KEY = 'antlua.layout.v1';

export const DOCK_ZONES: readonly DockZone[] = ['left', 'center', 'right', 'bottom'];
export const SIDE_ZONES: readonly SideZone[] = ['left', 'right', 'bottom'];
export const HIT_ORDER: readonly DockZone[] = ['left', 'right', 'bottom', 'center'];

export const SPLITTER_SIZE = 6;
export const MIN_CENTER = 320;
export const MIN_LEFT = 160;
export const MIN_RIGHT = 200;
export const MIN_BOTTOM = 100;
export const MIN_FLOAT_W = 260;
export const MIN_FLOAT_H = 120;
export const DROP_EDGE = 72;

export const DEFAULT_SIZES: DeskSizes = {
  left: 560,
  right: 360,
  bottom: 240,
};

export interface PresetDescriptor {
  id: LayoutPresetId;
  label: string;
}

export const LAYOUT_PRESETS: readonly PresetDescriptor[] = [
  { id: 'grid', label: '2×2 Grid' },
  { id: 'columns', label: 'Columns' },
  { id: 'workbench', label: 'Workbench' },
  { id: 'focus', label: 'Focus (Lua + Output)' },
];

export function clamp(v: number, lo: number, hi: number): number {
  return Math.min(Math.max(v, lo), Math.max(lo, hi));
}

export function isDockZone(v: unknown): v is DockZone {
  return typeof v === 'string' && (DOCK_ZONES as readonly string[]).includes(v);
}

function isPresetId(v: unknown): v is LayoutPresetId {
  return typeof v === 'string' && LAYOUT_PRESETS.some((p) => p.id === v);
}

function finiteNum(v: unknown): number | null {
  return typeof v === 'number' && Number.isFinite(v) ? v : null;
}

function asObj(v: unknown): Record<string, unknown> {
  return typeof v === 'object' && v !== null ? (v as Record<string, unknown>) : {};
}

function readRect(v: unknown): FloatRect | null {
  const r = asObj(v);
  const x = finiteNum(r.x);
  const y = finiteNum(r.y);
  const w = finiteNum(r.w);
  const h = finiteNum(r.h);
  return x !== null && y !== null && w !== null && h !== null ? { x, y, w, h } : null;
}

function makePanelState(
  zone: DockZone,
  index: number,
  hidden = false,
): PersistedPanelState {
  return {
    zone,
    index,
    floating: false,
    hidden,
    collapsed: false,
    height: null,
    rect: null,
  };
}

export function createPresetLayout(
  preset: LayoutPresetId,
  panelIds: readonly string[],
  viewportWidth = 1280,
): PersistedWorkspaceLayout {
  const panels: Record<string, PersistedPanelState> = {};
  const halfWidth = Math.round(clamp(viewportWidth * 0.48, 300, 760));

  if (preset === 'columns') {
    const map: Record<string, [DockZone, number, boolean]> = {
      grammar: ['left', 0, false],
      input: ['center', 0, false],
      lua: ['center', 1, false],
      output: ['right', 0, false],
    };
    panelIds.forEach((id, i) => {
      const cfg = map[id] ?? ['center', i, false];
      panels[id] = makePanelState(cfg[0], cfg[1], cfg[2]);
    });
    return {
      version: 1,
      preset,
      sizes: { left: 320, right: 380, bottom: 240 },
      activeMobilePanel: panelIds[0] ?? 'grammar',
      panels,
    };
  }

  if (preset === 'workbench') {
    const map: Record<string, [DockZone, number, boolean]> = {
      grammar: ['left', 0, false],
      input: ['center', 0, false],
      lua: ['right', 0, false],
      output: ['bottom', 0, false],
    };
    panelIds.forEach((id, i) => {
      const cfg = map[id] ?? ['center', i, false];
      panels[id] = makePanelState(cfg[0], cfg[1], cfg[2]);
    });
    return {
      version: 1,
      preset,
      sizes: { left: 310, right: 380, bottom: 230 },
      activeMobilePanel: panelIds[0] ?? 'grammar',
      panels,
    };
  }

  if (preset === 'focus') {
    const map: Record<string, [DockZone, number, boolean]> = {
      grammar: ['left', 0, true],
      input: ['left', 1, true],
      lua: ['center', 0, false],
      output: ['right', 0, false],
    };
    panelIds.forEach((id, i) => {
      const cfg = map[id] ?? ['center', i, false];
      panels[id] = makePanelState(cfg[0], cfg[1], cfg[2]);
    });
    return {
      version: 1,
      preset,
      sizes: { left: 320, right: Math.round(clamp(viewportWidth * 0.44, 320, 640)), bottom: 240 },
      activeMobilePanel: panelIds.includes('lua') ? 'lua' : (panelIds[0] ?? 'grammar'),
      panels,
    };
  }

  // Default: 'grid' (2x2 Grid: left has Grammar + Lua, center has Input + Output)
  const gridMap: Record<string, [DockZone, number, boolean]> = {
    grammar: ['left', 0, false],
    lua: ['left', 1, false],
    input: ['center', 0, false],
    output: ['center', 1, false],
  };
  panelIds.forEach((id, i) => {
    const cfg = gridMap[id] ?? ['center', i, false];
    panels[id] = makePanelState(cfg[0], cfg[1], cfg[2]);
  });
  return {
    version: 1,
    preset: 'grid',
    sizes: { left: halfWidth, right: DEFAULT_SIZES.right, bottom: DEFAULT_SIZES.bottom },
    activeMobilePanel: panelIds[0] ?? 'grammar',
    panels,
  };
}

function readPanelState(v: unknown, def: PersistedPanelState): PersistedPanelState {
  if (typeof v !== 'object' || v === null) return { ...def };
  const r = v as Record<string, unknown>;
  const bool = (x: unknown, d: boolean): boolean => (typeof x === 'boolean' ? x : d);
  const h = finiteNum(r.height);
  return {
    zone: isDockZone(r.zone) ? r.zone : def.zone,
    index: finiteNum(r.index) ?? def.index,
    floating: bool(r.floating, def.floating),
    hidden: bool(r.hidden, def.hidden),
    collapsed: bool(r.collapsed, def.collapsed),
    height: h !== null && h >= MIN_FLOAT_H ? h : null,
    rect: readRect(r.rect),
  };
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem?(key: string): void;
}

export function loadLayout(
  storage: StorageLike | null | undefined,
  panelIds: readonly string[],
  fallback: PersistedWorkspaceLayout,
): PersistedWorkspaceLayout {
  if (!storage) return fallback;
  try {
    const raw = storage.getItem(STORAGE_KEY);
    if (!raw) return fallback;
    const parsed = asObj(JSON.parse(raw) as unknown);
    const savedPanels = asObj(parsed.panels);
    const savedSizes = asObj(parsed.sizes);

    const panels: Record<string, PersistedPanelState> = {};
    for (const id of panelIds) {
      const def = fallback.panels[id] ?? makePanelState('center', 0);
      panels[id] = readPanelState(savedPanels[id], def);
    }

    const sizes: DeskSizes = {
      left: finiteNum(savedSizes.left) ?? fallback.sizes.left,
      right: finiteNum(savedSizes.right) ?? fallback.sizes.right,
      bottom: finiteNum(savedSizes.bottom) ?? fallback.sizes.bottom,
    };

    const activeMobile =
      typeof parsed.activeMobilePanel === 'string' && panelIds.includes(parsed.activeMobilePanel)
        ? parsed.activeMobilePanel
        : fallback.activeMobilePanel;

    const preset = isPresetId(parsed.preset) ? parsed.preset : undefined;

    return {
      version: 1,
      preset,
      sizes,
      activeMobilePanel: activeMobile,
      panels,
    };
  } catch {
    try {
      storage.removeItem?.(STORAGE_KEY);
    } catch {
      // ignore storage errors
    }
    return fallback;
  }
}

export function saveLayout(
  storage: StorageLike | null | undefined,
  layout: PersistedWorkspaceLayout,
): void {
  if (!storage) return;
  try {
    storage.setItem(STORAGE_KEY, JSON.stringify(layout));
  } catch {
    // storage unavailable or quota exceeded; degrade silently
  }
}

export function clampFloatRect(rect: FloatRect, vw: number, vh: number): FloatRect {
  const maxW = Math.max(MIN_FLOAT_W, vw - 16);
  const maxH = Math.max(MIN_FLOAT_H, vh - 16);
  const w = clamp(rect.w, MIN_FLOAT_W, maxW);
  const h = clamp(rect.h, MIN_FLOAT_H, maxH);
  const x = clamp(rect.x, 120 - w, vw - 120);
  const y = clamp(rect.y, 0, Math.max(0, vh - 40));
  return { x, y, w, h };
}

export interface ComputedTracks {
  shown: DeskSizes;
  gridTemplateColumns: string;
  gridTemplateRows: string;
}

export function computeDeskTracks(
  deskW: number,
  deskH: number,
  sizes: DeskSizes,
  counts: Record<DockZone, number>,
): ComputedTracks {
  const safeW = Math.max(0, deskW);
  const safeH = Math.max(0, deskH);
  const hasLeft = counts.left > 0;
  const hasRight = counts.right > 0;
  const hasBottom = counts.bottom > 0;

  // Allow up to 55% for left when right is empty (so 2x2 grid can be 50/50),
  // otherwise keep left <= 45% and right <= 50% per workspace standards.
  const leftMaxRatio = hasRight ? 0.45 : 0.55;
  let l = hasLeft ? clamp(sizes.left, MIN_LEFT, safeW * leftMaxRatio) : 0;
  let r = hasRight ? clamp(sizes.right, MIN_RIGHT, safeW * 0.5) : 0;

  const avail = safeW - MIN_CENTER - (l ? SPLITTER_SIZE : 0) - (r ? SPLITTER_SIZE : 0);
  if (l + r > avail && l + r > 0) {
    const k = Math.max(avail, 0) / (l + r);
    l *= k;
    r *= k;
  }

  const b = hasBottom ? clamp(sizes.bottom, MIN_BOTTOM, safeH * 0.7) : 0;
  const px = (n: number) => `${Math.round(n)}px`;

  return {
    shown: { left: l, right: r, bottom: b },
    gridTemplateColumns: `${px(l)} ${px(l ? SPLITTER_SIZE : 0)} minmax(0, 1fr) ${px(r ? SPLITTER_SIZE : 0)} ${px(r)}`,
    gridTemplateRows: `minmax(0, 1fr) ${px(b ? SPLITTER_SIZE : 0)} ${px(b)}`,
  };
}

export function getDockedInZone(
  panels: Record<string, PersistedPanelState>,
  zone: DockZone,
): string[] {
  return Object.entries(panels)
    .filter(([, s]) => s.zone === zone && !s.floating && !s.hidden)
    .sort((a, b) => a[1].index - b[1].index)
    .map(([id]) => id);
}

export function normalizeZoneIndices(
  panels: Record<string, PersistedPanelState>,
): Record<string, PersistedPanelState> {
  const next: Record<string, PersistedPanelState> = {};
  for (const [id, st] of Object.entries(panels)) {
    next[id] = { ...st };
  }
  for (const z of DOCK_ZONES) {
    const ids = Object.entries(next)
      .filter(([, s]) => s.zone === z)
      .sort((a, b) => a[1].index - b[1].index)
      .map(([id]) => id);
    ids.forEach((id, idx) => {
      next[id] = { ...next[id], index: idx };
    });
  }
  return next;
}

export function dockPanelState(
  panels: Record<string, PersistedPanelState>,
  panelId: string,
  targetZone: DockZone,
  beforePanelId?: string | null,
): Record<string, PersistedPanelState> {
  const current = panels[panelId];
  if (!current) return panels;

  const next = normalizeZoneIndices(panels);
  const targetList = Object.entries(next)
    .filter(([id, s]) => s.zone === targetZone && id !== panelId)
    .sort((a, b) => a[1].index - b[1].index)
    .map(([id]) => id);

  let insertAt = targetList.length;
  if (beforePanelId && targetList.includes(beforePanelId)) {
    insertAt = targetList.indexOf(beforePanelId);
  }
  targetList.splice(insertAt, 0, panelId);

  next[panelId] = {
    ...next[panelId],
    zone: targetZone,
    floating: false,
    hidden: false,
  };
  targetList.forEach((id, idx) => {
    next[id] = { ...next[id], index: idx };
  });

  return normalizeZoneIndices(next);
}

export function movePanelInZone(
  panels: Record<string, PersistedPanelState>,
  panelId: string,
  dir: -1 | 1,
): Record<string, PersistedPanelState> {
  const current = panels[panelId];
  if (!current || current.floating || current.hidden) return panels;

  const docked = getDockedInZone(panels, current.zone);
  const pos = docked.indexOf(panelId);
  const swapPos = pos + dir;
  if (pos < 0 || swapPos < 0 || swapPos >= docked.length) return panels;

  const otherId = docked[swapPos];
  const next = normalizeZoneIndices(panels);
  const idxA = next[panelId].index;
  const idxB = next[otherId].index;
  next[panelId] = { ...next[panelId], index: idxB };
  next[otherId] = { ...next[otherId], index: idxA };
  return normalizeZoneIndices(next);
}
