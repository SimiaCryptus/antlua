import { describe, expect, it } from 'vitest';
import {
  clampFloatRect,
  computeDeskTracks,
  createPresetLayout,
  dockPanelState,
  getDockedInZone,
  loadLayout,
  MIN_CENTER,
  MIN_FLOAT_H,
  MIN_FLOAT_W,
  movePanelInZone,
  saveLayout,
  STORAGE_KEY,
  type StorageLike,
} from './layoutEngine';

const PANEL_IDS = ['grammar', 'input', 'lua', 'output'] as const;

function memoryStorage(initial: Record<string, string> = {}): StorageLike & { store: Record<string, string> } {
  const store = { ...initial };
  return {
    store,
    getItem: (k) => (k in store ? store[k] : null),
    setItem: (k, v) => {
      store[k] = v;
    },
    removeItem: (k) => {
      delete store[k];
    },
  };
}

describe('layoutEngine', () => {
  it('creates valid presets for grid, columns, workbench, and focus', () => {
    const grid = createPresetLayout('grid', PANEL_IDS, 1280);
    expect(grid.version).toBe(1);
    expect(grid.preset).toBe('grid');
    expect(getDockedInZone(grid.panels, 'left')).toEqual(['grammar', 'lua']);
    expect(getDockedInZone(grid.panels, 'center')).toEqual(['input', 'output']);
    expect(getDockedInZone(grid.panels, 'right')).toEqual([]);
    expect(getDockedInZone(grid.panels, 'bottom')).toEqual([]);

    const workbench = createPresetLayout('workbench', PANEL_IDS, 1280);
    expect(getDockedInZone(workbench.panels, 'left')).toEqual(['grammar']);
    expect(getDockedInZone(workbench.panels, 'center')).toEqual(['input']);
    expect(getDockedInZone(workbench.panels, 'right')).toEqual(['lua']);
    expect(getDockedInZone(workbench.panels, 'bottom')).toEqual(['output']);

    const focus = createPresetLayout('focus', PANEL_IDS, 1280);
    expect(focus.panels.grammar.hidden).toBe(true);
    expect(focus.panels.input.hidden).toBe(true);
    expect(getDockedInZone(focus.panels, 'center')).toEqual(['lua']);
    expect(getDockedInZone(focus.panels, 'right')).toEqual(['output']);
  });

  it('defensively deserializes corrupt, partial, and stale localStorage payloads', () => {
    const fallback = createPresetLayout('grid', PANEL_IDS, 1280);

    // Invalid JSON clears storage and returns fallback
    const badJson = memoryStorage({ [STORAGE_KEY]: '{not-json' });
    const res1 = loadLayout(badJson, PANEL_IDS, fallback);
    expect(res1).toEqual(fallback);
    expect(badJson.store[STORAGE_KEY]).toBeUndefined();

    // Partial + invalid types + unknown panel IDs
    const partial = memoryStorage({
      [STORAGE_KEY]: JSON.stringify({
        version: 1,
        sizes: { left: 420, right: 'bad', bottom: NaN },
        activeMobilePanel: 'nonexistent',
        panels: {
          grammar: { zone: 'right', index: 0, floating: true, hidden: 'nope', collapsed: true, height: 10 },
          stalePanel: { zone: 'left', index: 0 },
        },
      }),
    });
    const res2 = loadLayout(partial, PANEL_IDS, fallback);
    expect(res2.sizes.left).toBe(420);
    expect(res2.sizes.right).toBe(fallback.sizes.right);
    expect(res2.sizes.bottom).toBe(fallback.sizes.bottom);
    expect(res2.activeMobilePanel).toBe(fallback.activeMobilePanel);
    expect(res2.panels.grammar.zone).toBe('right');
    expect(res2.panels.grammar.floating).toBe(true);
    expect(res2.panels.grammar.hidden).toBe(false);
    expect(res2.panels.grammar.collapsed).toBe(true);
    expect(res2.panels.grammar.height).toBeNull(); // below MIN_FLOAT_H rejected
    expect(res2.panels.stalePanel).toBeUndefined();
    expect(res2.panels.output).toEqual(fallback.panels.output);
  });

  it('degrades silently when storage throws', () => {
    const throwing: StorageLike = {
      getItem: () => {
        throw new Error('SecurityError');
      },
      setItem: () => {
        throw new Error('QuotaExceededError');
      },
    };
    const fallback = createPresetLayout('grid', PANEL_IDS, 1280);
    expect(() => saveLayout(throwing, fallback)).not.toThrow();
    expect(loadLayout(throwing, PANEL_IDS, fallback)).toEqual(fallback);
  });

  it('proportionally clamps left and right docks to preserve MIN_CENTER', () => {
    const tracks = computeDeskTracks(
      800,
      600,
      { left: 360, right: 380, bottom: 240 },
      { left: 1, center: 1, right: 1, bottom: 1 },
    );
    const totalSides = tracks.shown.left + tracks.shown.right;
    // 800 - 320 (MIN_CENTER) - 12 (2 splitters) = 468
    expect(totalSides).toBeLessThanOrEqual(800 - MIN_CENTER - 12 + 0.01);
    expect(tracks.shown.left).toBeGreaterThan(0);
    expect(tracks.shown.right).toBeGreaterThan(0);
    expect(tracks.shown.bottom).toBe(240);

    // Empty docks collapse to 0px
    const empty = computeDeskTracks(
      1200,
      700,
      { left: 400, right: 400, bottom: 300 },
      { left: 0, center: 1, right: 0, bottom: 0 },
    );
    expect(empty.shown).toEqual({ left: 0, right: 0, bottom: 0 });
  });

  it('clamps floating rects within viewport bounds with reachable title bar', () => {
    const clamped = clampFloatRect({ x: 2000, y: 1500, w: 100, h: 50 }, 1000, 700);
    expect(clamped.w).toBe(MIN_FLOAT_W);
    expect(clamped.h).toBe(MIN_FLOAT_H);
    expect(clamped.x).toBe(1000 - 120);
    expect(clamped.y).toBe(700 - 40);
  });

  it('docks and reorders panels cleanly within a zone', () => {
    const grid = createPresetLayout('grid', PANEL_IDS, 1280);
    const swapped = movePanelInZone(grid.panels, 'lua', -1);
    expect(getDockedInZone(swapped, 'left')).toEqual(['lua', 'grammar']);

    const redocked = dockPanelState(swapped, 'output', 'left', 'grammar');
    expect(getDockedInZone(redocked, 'left')).toEqual(['lua', 'output', 'grammar']);
    expect(redocked.output.zone).toBe('left');
    expect(redocked.output.floating).toBe(false);
    expect(redocked.output.hidden).toBe(false);
  });
});
