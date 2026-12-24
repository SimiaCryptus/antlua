import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from 'react';
import { createPortal } from 'react-dom';
import { Maximize2, Minimize2 } from 'lucide-react';
import {
  clamp,
  clampFloatRect,
  computeDeskTracks,
  createPresetLayout,
  DEFAULT_SIZES,
  DOCK_ZONES,
  dockPanelState,
  DROP_EDGE,
  getDockedInZone,
  HIT_ORDER,
  LAYOUT_PRESETS,
  loadLayout,
  MIN_FLOAT_H,
  movePanelInZone,
  saveLayout,
  SIDE_ZONES,
} from './layoutEngine';
import type {
  DeskSizes,
  DockZone,
  FloatRect,
  LayoutPresetId,
  MenuItem,
  PanelDefinition,
  PersistedWorkspaceLayout,
  SideZone,
} from './types';

export interface WorkspaceTopbarControls {
  windowsButtonRef: React.RefObject<HTMLButtonElement | null>;
  windowsMenuOpen: boolean;
  onToggleWindowsMenu: () => void;
  isMobile: boolean;
}

interface WorkspaceProps {
  panels: readonly PanelDefinition[];
  renderTopbar: (controls: WorkspaceTopbarControls) => ReactNode;
  banner?: ReactNode;
  mobileQuery?: string;
}

interface OpenMenuState {
  owner: 'windows' | string;
  anchor: HTMLElement;
  items: MenuItem[];
}

interface DropHintRects {
  left: { left: number; top: number; width: number; height: number };
  right: { left: number; top: number; width: number; height: number };
  bottom: { left: number; top: number; width: number; height: number };
  center: { left: number; top: number; width: number; height: number };
}

function isInteractiveTarget(t: EventTarget | null): boolean {
  return t instanceof Element && t.closest('button, input, select, textarea, a, [role="tab"]') !== null;
}

function getSafeStorage(): Storage | null {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

export function Workspace({
  panels,
  renderTopbar,
  banner,
  mobileQuery = '(max-width: 760px)',
}: WorkspaceProps) {
  const panelIds = useMemo(() => panels.map((p) => p.id), [panels]);
  const panelIdsKey = panelIds.join(',');

  const [isMobile, setIsMobile] = useState<boolean>(() => {
    if (typeof window === 'undefined' || !window.matchMedia) return false;
    return window.matchMedia(mobileQuery).matches;
  });

  const [layout, setLayout] = useState<PersistedWorkspaceLayout>(() => {
    const vw = typeof window !== 'undefined' ? window.innerWidth : 1280;
    const fallback = createPresetLayout('grid', panelIds, vw);
    return loadLayout(getSafeStorage(), panelIds, fallback);
  });

  const [maximizedId, setMaximizedId] = useState<string | null>(null);
  const [zMap, setZMap] = useState<Record<string, number>>({});
  const zTopRef = useRef(60);

  const [deskSize, setDeskSize] = useState<{ w: number; h: number }>({ w: 1280, h: 720 });
  const [activeSplitter, setActiveSplitter] = useState<SideZone | null>(null);
  const [dragHints, setDragHints] = useState<{ rects: DropHintRects; target: DockZone | null } | null>(null);
  const [menuState, setMenuState] = useState<OpenMenuState | null>(null);
  const [menuPos, setMenuPos] = useState<{ left: number; top: number }>({ left: 8, top: 8 });

  const deskRef = useRef<HTMLElement | null>(null);
  const dockRefs = useRef<Record<DockZone, HTMLDivElement | null>>({
    left: null,
    center: null,
    right: null,
    bottom: null,
  });
  const panelElRefs = useRef<Record<string, HTMLElement | null>>({});
  const menuBtnRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  const mobileTabRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  const windowsBtnRef = useRef<HTMLButtonElement | null>(null);
  const menuElRef = useRef<HTMLDivElement | null>(null);

  // Persistent portal host elements so React never unmounts panel trees (preserving Monaco editors!)
  const hostMapRef = useRef<Record<string, HTMLDivElement>>({});
  const getHostEl = useCallback((id: string): HTMLDivElement => {
    let host = hostMapRef.current[id];
    if (!host) {
      host = document.createElement('div');
      host.className = 'panel-slot';
      host.dataset.panelSlot = id;
      hostMapRef.current[id] = host;
    }
    return host;
  }, []);

  const layoutRef = useRef(layout);
  layoutRef.current = layout;

  const persistLayout = useCallback((next: PersistedWorkspaceLayout) => {
    saveLayout(getSafeStorage(), next);
  }, []);

  const updateAndSave = useCallback(
    (updater: (prev: PersistedWorkspaceLayout) => PersistedWorkspaceLayout) => {
      setLayout((prev) => {
        const next = updater(prev);
        persistLayout(next);
        return next;
      });
    },
    [persistLayout],
  );

  const notifyPanelShow = useCallback((panelId?: string) => {
    requestAnimationFrame(() => {
      if (panelId) {
        panelElRefs.current[panelId]?.dispatchEvent(new CustomEvent('panelshow', { bubbles: false }));
      } else {
        for (const el of Object.values(panelElRefs.current)) {
          el?.dispatchEvent(new CustomEvent('panelshow', { bubbles: false }));
        }
      }
      window.dispatchEvent(new Event('resize'));
    });
  }, []);

  // Sync body.is-mobile class and media query listener
  useEffect(() => {
    const mq = window.matchMedia(mobileQuery);
    const apply = (matches: boolean) => {
      setIsMobile(matches);
      document.body.classList.toggle('is-mobile', matches);
      setMenuState(null);
      if (matches) setMaximizedId(null);
      notifyPanelShow();
    };
    apply(mq.matches);
    const onChange = (ev: MediaQueryListEvent) => apply(ev.matches);
    mq.addEventListener('change', onChange);
    return () => {
      mq.removeEventListener('change', onChange);
      document.body.classList.remove('is-mobile');
    };
  }, [mobileQuery, notifyPanelShow]);

  // Measure desk dimensions and re-clamp floating rects on window resize (rAF-debounced)
  const measureDesk = useCallback(() => {
    const desk = deskRef.current;
    if (!desk) return;
    setDeskSize({ w: desk.clientWidth, h: desk.clientHeight });
    setLayout((prev) => {
      let changed = false;
      const nextPanels = { ...prev.panels };
      for (const [id, st] of Object.entries(prev.panels)) {
        if (st.floating && st.rect) {
          const clamped = clampFloatRect(st.rect, window.innerWidth, window.innerHeight);
          if (
            clamped.x !== st.rect.x ||
            clamped.y !== st.rect.y ||
            clamped.w !== st.rect.w ||
            clamped.h !== st.rect.h
          ) {
            nextPanels[id] = { ...st, rect: clamped };
            changed = true;
          }
        }
      }
      return changed ? { ...prev, panels: nextPanels } : prev;
    });
  }, []);

  useLayoutEffect(() => {
    measureDesk();
    const desk = deskRef.current;
    if (!desk) return;
    let rafId = 0;
    const schedule = () => {
      cancelAnimationFrame(rafId);
      rafId = requestAnimationFrame(measureDesk);
    };
    window.addEventListener('resize', schedule);
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(schedule) : null;
    ro?.observe(desk);
    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener('resize', schedule);
      ro?.disconnect();
    };
  }, [measureDesk]);

  // Place persistent portal hosts into their assigned docks only when zone or order changes
  useLayoutEffect(() => {
    for (const z of DOCK_ZONES) {
      const dockEl = dockRefs.current[z];
      if (!dockEl) continue;
      const ordered = panelIds
        .filter((id) => (layout.panels[id]?.zone ?? 'center') === z)
        .sort((a, b) => (layout.panels[a]?.index ?? 0) - (layout.panels[b]?.index ?? 0));

      ordered.forEach((id, i) => {
        const host = getHostEl(id);
        const at = dockEl.children[i] ?? null;
        if (at !== host) {
          dockEl.insertBefore(host, at);
        }
      });
    }
  }, [layout.panels, panelIds, panelIdsKey, getHostEl]);

  // Escape exits maximized state when no menu or modal dialog is open
  useEffect(() => {
    if (!maximizedId) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      if (menuState) return;
      if (document.querySelector('dialog[open]')) return;
      e.preventDefault();
      setMaximizedId(null);
      notifyPanelShow();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [maximizedId, menuState, notifyPanelShow]);

  // Compute dock counts & CSS grid tracks
  const dockCounts = useMemo<Record<DockZone, number>>(() => {
    const counts: Record<DockZone, number> = { left: 0, center: 0, right: 0, bottom: 0 };
    for (const id of panelIds) {
      const st = layout.panels[id];
      if (st && !st.floating && !st.hidden) {
        counts[st.zone] += 1;
      }
    }
    return counts;
  }, [layout.panels, panelIds]);

  const tracks = useMemo(
    () => computeDeskTracks(deskSize.w, deskSize.h, layout.sizes, dockCounts),
    [deskSize.w, deskSize.h, layout.sizes, dockCounts],
  );

  // ---- Panel actions

  const raisePanel = useCallback(
    (id: string) => {
      if (isMobile) return;
      const st = layoutRef.current.panels[id];
      if (!st?.floating) return;
      zTopRef.current += 1;
      const nextZ = zTopRef.current;
      setZMap((prev) => (prev[id] === nextZ ? prev : { ...prev, [id]: nextZ }));
    },
    [isMobile],
  );

  const defaultFloatRect = useCallback((id: string): FloatRect => {
    const el = panelElRefs.current[id];
    const r = el?.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const w = clamp(r?.width || 440, 340, 560);
    const h = clamp(r?.height || 360, 220, vh * 0.62);
    const x = r?.width ? r.left + 24 : (vw - w) / 2;
    const y = r?.height ? r.top + 24 : (vh - h) / 3;
    return clampFloatRect({ x, y, w, h }, vw, vh);
  }, []);

  const showPanel = useCallback(
    (id: string) => {
      if (isMobile) {
        updateAndSave((prev) => ({ ...prev, activeMobilePanel: id }));
        window.scrollTo({ top: 0 });
        mobileTabRefs.current[id]?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      } else {
        updateAndSave((prev) => {
          const cur = prev.panels[id];
          if (!cur) return prev;
          return {
            ...prev,
            panels: {
              ...prev.panels,
              [id]: { ...cur, hidden: false, collapsed: false },
            },
          };
        });
        raisePanel(id);
      }
      notifyPanelShow(id);
    },
    [isMobile, notifyPanelShow, raisePanel, updateAndSave],
  );

  const hidePanel = useCallback(
    (id: string) => {
      if (isMobile) return;
      const el = panelElRefs.current[id];
      const hadFocus = Boolean(el && document.activeElement && el.contains(document.activeElement));
      if (maximizedId === id) setMaximizedId(null);
      updateAndSave((prev) => {
        const cur = prev.panels[id];
        if (!cur) return prev;
        return {
          ...prev,
          preset: undefined,
          panels: {
            ...prev.panels,
            [id]: { ...cur, hidden: true },
          },
        };
      });
      if (hadFocus) {
        requestAnimationFrame(() => windowsBtnRef.current?.focus());
      }
      notifyPanelShow();
    },
    [isMobile, maximizedId, notifyPanelShow, updateAndSave],
  );

  const toggleCollapse = useCallback(
    (id: string) => {
      if (isMobile) return;
      if (maximizedId === id) setMaximizedId(null);
      updateAndSave((prev) => {
        const cur = prev.panels[id];
        if (!cur) return prev;
        return {
          ...prev,
          panels: {
            ...prev.panels,
            [id]: { ...cur, collapsed: !cur.collapsed },
          },
        };
      });
      notifyPanelShow(id);
    },
    [isMobile, maximizedId, notifyPanelShow, updateAndSave],
  );

  const toggleMaximize = useCallback(
    (id: string) => {
      if (isMobile) return;
      setMaximizedId((prev) => (prev === id ? null : id));
      updateAndSave((prev) => {
        const cur = prev.panels[id];
        if (!cur) return prev;
        if (!cur.collapsed && !cur.hidden) return prev;
        return {
          ...prev,
          panels: {
            ...prev.panels,
            [id]: { ...cur, hidden: false, collapsed: false },
          },
        };
      });
      notifyPanelShow(id);
    },
    [isMobile, notifyPanelShow, updateAndSave],
  );

  const dockPanel = useCallback(
    (id: string, zone: DockZone, beforePanelId?: string | null) => {
      if (maximizedId === id) setMaximizedId(null);
      updateAndSave((prev) => ({
        ...prev,
        preset: undefined,
        panels: dockPanelState(prev.panels, id, zone, beforePanelId),
      }));
      notifyPanelShow(id);
    },
    [maximizedId, notifyPanelShow, updateAndSave],
  );

  const floatPanel = useCallback(
    (id: string) => {
      if (isMobile) return;
      if (maximizedId === id) setMaximizedId(null);
      const rect = layoutRef.current.panels[id]?.rect ?? defaultFloatRect(id);
      zTopRef.current += 1;
      const nextZ = zTopRef.current;
      setZMap((prev) => ({ ...prev, [id]: nextZ }));
      updateAndSave((prev) => {
        const cur = prev.panels[id];
        if (!cur) return prev;
        return {
          ...prev,
          preset: undefined,
          panels: {
            ...prev.panels,
            [id]: { ...cur, floating: true, hidden: false, rect },
          },
        };
      });
      notifyPanelShow(id);
    },
    [defaultFloatRect, isMobile, maximizedId, notifyPanelShow, updateAndSave],
  );

  const movePanel = useCallback(
    (id: string, dir: -1 | 1) => {
      updateAndSave((prev) => ({
        ...prev,
        preset: undefined,
        panels: movePanelInZone(prev.panels, id, dir),
      }));
      requestAnimationFrame(() => menuBtnRefs.current[id]?.focus());
    },
    [updateAndSave],
  );

  const resetPanelSize = useCallback(
    (id: string) => {
      updateAndSave((prev) => {
        const cur = prev.panels[id];
        if (!cur) return prev;
        return {
          ...prev,
          panels: {
            ...prev.panels,
            [id]: {
              ...cur,
              height: null,
              rect: cur.rect ? clampFloatRect({ ...cur.rect, w: 460, h: 360 }, window.innerWidth, window.innerHeight) : null,
            },
          },
        };
      });
      notifyPanelShow(id);
    },
    [notifyPanelShow, updateAndSave],
  );

  const applyPreset = useCallback(
    (preset: LayoutPresetId) => {
      setMaximizedId(null);
      const next = createPresetLayout(preset, panelIds, window.innerWidth);
      setLayout(next);
      persistLayout(next);
      notifyPanelShow();
    },
    [notifyPanelShow, panelIds, persistLayout],
  );

  const resetLayout = useCallback(() => {
    applyPreset('grid');
  }, [applyPreset]);

  // ---- Menus (Panel ⋮ and Topbar Windows)

  const closeMenu = useCallback((restoreFocus = false) => {
    setMenuState((prev) => {
      if (prev && restoreFocus && prev.anchor.isConnected) {
        requestAnimationFrame(() => prev.anchor.focus());
      }
      return null;
    });
  }, []);

  const buildPanelMenuItems = useCallback(
    (id: string): MenuItem[] => {
      const st = layoutRef.current.panels[id];
      if (!st) return [];
      const docked = getDockedInZone(layoutRef.current.panels, st.zone);
      const pos = docked.indexOf(id);
      const isMax = maximizedId === id;

      const items: MenuItem[] = DOCK_ZONES.map((z) => ({
        label: `Dock ${z}`,
        checked: !st.floating && st.zone === z,
        action: () => dockPanel(id, z),
      }));
      items.push(
        {
          label: 'Float',
          checked: st.floating,
          action: () => floatPanel(id),
        },
        'separator',
        {
          label: 'Move up',
          disabled: st.floating || pos <= 0,
          action: () => movePanel(id, -1),
        },
        {
          label: 'Move down',
          disabled: st.floating || pos < 0 || pos >= docked.length - 1,
          action: () => movePanel(id, 1),
        },
        {
          label: isMax ? 'Restore' : 'Maximize',
          action: () => toggleMaximize(id),
        },
        {
          label: 'Reset size',
          action: () => resetPanelSize(id),
        },
        {
          label: st.collapsed ? 'Expand' : 'Collapse',
          action: () => toggleCollapse(id),
        },
        {
          label: 'Hide',
          action: () => hidePanel(id),
        },
      );
      return items;
    },
    [dockPanel, floatPanel, hidePanel, maximizedId, movePanel, resetPanelSize, toggleCollapse, toggleMaximize],
  );

  const buildWindowsMenuItems = useCallback((): MenuItem[] => {
    const cur = layoutRef.current;
    const items: MenuItem[] = panels.map((p) => {
      const st = cur.panels[p.id];
      const checked = isMobile ? cur.activeMobilePanel === p.id : !st?.hidden;
      return {
        label: p.title,
        checked,
        action: () => {
          if (isMobile || st?.hidden) showPanel(p.id);
          else hidePanel(p.id);
        },
      };
    });

    if (!isMobile) {
      items.push('separator');
      for (const preset of LAYOUT_PRESETS) {
        items.push({
          label: `Preset: ${preset.label}`,
          checked: cur.preset === preset.id,
          action: () => applyPreset(preset.id),
        });
      }
    }

    items.push('separator', {
      label: 'Reset layout',
      action: resetLayout,
    });
    return items;
  }, [applyPreset, hidePanel, isMobile, panels, resetLayout, showPanel]);

  const toggleMenu = useCallback(
    (owner: 'windows' | string, anchor: HTMLElement | null, items: MenuItem[]) => {
      if (!anchor) return;
      setMenuState((prev) => {
        if (prev?.owner === owner) return null;
        return { owner, anchor, items };
      });
    },
    [],
  );

  // Position and focus popup menu whenever it opens
  useLayoutEffect(() => {
    if (!menuState || !menuElRef.current) return;
    const menuEl = menuElRef.current;
    const r = menuState.anchor.getBoundingClientRect();
    const mw = menuEl.offsetWidth || 210;
    const mh = menuEl.offsetHeight || 200;
    const left = clamp(r.right - mw, 8, Math.max(8, window.innerWidth - mw - 8));
    const below = r.bottom + 4;
    const top = below + mh > window.innerHeight - 8 ? Math.max(8, r.top - mh - 4) : below;
    setMenuPos({ left: Math.round(left), top: Math.round(top) });
    menuEl.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus();
  }, [menuState]);

  // Close popup menu on outside pointerdown
  useEffect(() => {
    if (!menuState) return;
    const onPointerDown = (e: PointerEvent) => {
      const t = e.target;
      if (!(t instanceof Node)) return;
      if (menuElRef.current?.contains(t)) return;
      if (menuState.anchor.contains(t)) return;
      closeMenu(false);
    };
    document.addEventListener('pointerdown', onPointerDown, true);
    return () => document.removeEventListener('pointerdown', onPointerDown, true);
  }, [closeMenu, menuState]);

  const handleMenuKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    const menuEl = menuElRef.current;
    if (!menuEl) return;
    const buttons = Array.from(menuEl.querySelectorAll<HTMLButtonElement>('button:not(:disabled)'));
    const idx = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'Escape') {
      e.preventDefault();
      closeMenu(true);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (buttons.length === 0) return;
      const next = e.key === 'ArrowDown' ? (idx + 1) % buttons.length : (idx - 1 + buttons.length) % buttons.length;
      buttons[next]?.focus();
    } else if (e.key === 'Home') {
      e.preventDefault();
      buttons[0]?.focus();
    } else if (e.key === 'End') {
      e.preventDefault();
      buttons[buttons.length - 1]?.focus();
    } else if (e.key === 'Tab') {
      closeMenu(false);
    }
  };

  // ---- Splitters (Pointer + Keyboard + Double-Click)

  const handleSplitterPointerDown = (side: SideZone, e: ReactPointerEvent<HTMLDivElement>) => {
    if (isMobile || e.button !== 0) return;
    e.preventDefault();
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    const startX = e.clientX;
    const startY = e.clientY;
    const base = tracks.shown[side];
    setActiveSplitter(side);
    document.body.classList.add('is-resizing');

    let latestSize = base;
    const onMove = (ev: PointerEvent) => {
      const delta =
        side === 'left'
          ? ev.clientX - startX
          : side === 'right'
            ? startX - ev.clientX
            : startY - ev.clientY;
      latestSize = Math.max(0, base + delta);
      setLayout((prev) => ({
        ...prev,
        preset: undefined,
        sizes: { ...prev.sizes, [side]: latestSize },
      }));
    };

    const onEnd = () => {
      el.removeEventListener('pointermove', onMove);
      el.removeEventListener('pointerup', onEnd);
      el.removeEventListener('pointercancel', onEnd);
      setActiveSplitter(null);
      document.body.classList.remove('is-resizing');
      setLayout((prev) => {
        const finalSizes: DeskSizes = { ...prev.sizes, [side]: Math.round(latestSize) };
        const next: PersistedWorkspaceLayout = { ...prev, preset: undefined, sizes: finalSizes };
        persistLayout(next);
        return next;
      });
      notifyPanelShow();
    };

    el.addEventListener('pointermove', onMove);
    el.addEventListener('pointerup', onEnd);
    el.addEventListener('pointercancel', onEnd);
  };

  const handleSplitterKeyDown = (side: SideZone, e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (isMobile) return;
    const growKey = side === 'left' ? 'ArrowRight' : side === 'right' ? 'ArrowLeft' : 'ArrowUp';
    const shrinkKey = side === 'left' ? 'ArrowLeft' : side === 'right' ? 'ArrowRight' : 'ArrowDown';
    const step = e.shiftKey ? 64 : 16;
    let nextVal: number | null = null;
    if (e.key === growKey) nextVal = Math.round(tracks.shown[side] + step);
    else if (e.key === shrinkKey) nextVal = Math.max(0, Math.round(tracks.shown[side] - step));
    else if (e.key === 'Home') nextVal = DEFAULT_SIZES[side];
    else return;

    e.preventDefault();
    updateAndSave((prev) => ({
      ...prev,
      preset: undefined,
      sizes: { ...prev.sizes, [side]: nextVal },
    }));
    notifyPanelShow();
  };

  const handleSplitterDoubleClick = (side: SideZone) => {
    if (isMobile) return;
    const resetVal =
      side === 'left' && dockCounts.right === 0
        ? Math.round(deskSize.w * 0.48)
        : DEFAULT_SIZES[side];
    updateAndSave((prev) => ({
      ...prev,
      sizes: { ...prev.sizes, [side]: resetVal },
    }));
    notifyPanelShow();
  };

  // ---- Dragging panel header (6px deadzone + drop hints + midpoint insertion)

  const computeDropHints = useCallback((): DropHintRects => {
    const desk = deskRef.current;
    const d = desk ? desk.getBoundingClientRect() : new DOMRect(0, 48, window.innerWidth, window.innerHeight - 48);
    const cx = d.left + d.width / 2;
    const cy = d.top + d.height / 2;
    return {
      left: { left: d.left, top: d.top, width: DROP_EDGE, height: d.height },
      right: { left: d.right - DROP_EDGE, top: d.top, width: DROP_EDGE, height: d.height },
      bottom: {
        left: d.left + DROP_EDGE,
        top: d.bottom - DROP_EDGE,
        width: Math.max(0, d.width - 2 * DROP_EDGE),
        height: DROP_EDGE,
      },
      center: { left: cx - 90, top: cy - 55, width: 180, height: 110 },
    };
  }, []);

  const hitTestZone = (rects: DropHintRects, x: number, y: number): DockZone | null => {
    for (const z of HIT_ORDER) {
      const r = rects[z];
      if (x >= r.left && x <= r.left + r.width && y >= r.top && y <= r.top + r.height) {
        return z;
      }
    }
    return null;
  };

  const findInsertionBeforeId = (dragId: string, zone: DockZone, clientX: number, clientY: number): string | null => {
    const horizontal = zone === 'bottom';
    const pos = horizontal ? clientX : clientY;
    const docked = getDockedInZone(layoutRef.current.panels, zone);
    for (const otherId of docked) {
      if (otherId === dragId) continue;
      const el = panelElRefs.current[otherId];
      if (!el) continue;
      const r = el.getBoundingClientRect();
      const mid = horizontal ? r.left + r.width / 2 : r.top + r.height / 2;
      if (pos < mid) return otherId;
    }
    return null;
  };

  const handleHeaderPointerDown = (id: string, e: ReactPointerEvent<HTMLElement>) => {
    if (isMobile || maximizedId === id || e.button !== 0 || isInteractiveTarget(e.target)) return;
    const head = e.currentTarget;
    const panelEl = panelElRefs.current[id];
    if (!panelEl) return;

    const startRect = panelEl.getBoundingClientRect();
    const startX = e.clientX;
    const startY = e.clientY;
    const offX = startX - startRect.left;
    const offY = startY - startRect.top;
    let dragging = false;
    let currentTarget: DockZone | null = null;
    let hintRects: DropHintRects | null = null;
    let latestRect: FloatRect = {
      x: startRect.left,
      y: startRect.top,
      w: clamp(startRect.width, 300, window.innerWidth - 32),
      h: clamp(startRect.height, 200, window.innerHeight * 0.65),
    };

    head.setPointerCapture(e.pointerId);

    const onMove = (ev: PointerEvent) => {
      if (!dragging) {
        if (Math.hypot(ev.clientX - startX, ev.clientY - startY) < 6) return;
        dragging = true;
        closeMenu(false);
        document.body.classList.add('is-dragging');
        hintRects = computeDropHints();
        zTopRef.current += 1;
        const nextZ = zTopRef.current;
        setZMap((prev) => ({ ...prev, [id]: nextZ }));

        const st = layoutRef.current.panels[id];
        if (st && !st.floating) {
          latestRect = clampFloatRect(
            {
              x: startRect.left,
              y: startRect.top,
              w: clamp(startRect.width, 320, window.innerWidth - 32),
              h: clamp(startRect.height, 220, window.innerHeight * 0.65),
            },
            window.innerWidth,
            window.innerHeight,
          );
        } else if (st?.rect) {
          latestRect = st.rect;
        }
      }

      latestRect = clampFloatRect(
        {
          ...latestRect,
          x: ev.clientX - offX,
          y: ev.clientY - offY,
        },
        window.innerWidth,
        window.innerHeight,
      );

      setLayout((prev) => {
        const cur = prev.panels[id];
        if (!cur) return prev;
        return {
          ...prev,
          preset: undefined,
          panels: {
            ...prev.panels,
            [id]: { ...cur, floating: true, hidden: false, rect: latestRect },
          },
        };
      });

      if (hintRects) {
        currentTarget = hitTestZone(hintRects, ev.clientX, ev.clientY);
        setDragHints({ rects: hintRects, target: currentTarget });
      }
    };

    const onEnd = (ev: PointerEvent) => {
      head.removeEventListener('pointermove', onMove);
      head.removeEventListener('pointerup', onEnd);
      head.removeEventListener('pointercancel', onEnd);
      if (!dragging) return;
      document.body.classList.remove('is-dragging');
      setDragHints(null);

      const target = ev.type === 'pointerup' ? currentTarget : null;
      if (target) {
        const beforeId = findInsertionBeforeId(id, target, ev.clientX, ev.clientY);
        dockPanel(id, target, beforeId);
      } else {
        setLayout((prev) => {
          persistLayout(prev);
          return prev;
        });
        notifyPanelShow(id);
      }
    };

    head.addEventListener('pointermove', onMove);
    head.addEventListener('pointerup', onEnd);
    head.addEventListener('pointercancel', onEnd);
  };

  // ---- Panel bottom-right resize grip

  const handleGripPointerDown = (id: string, e: ReactPointerEvent<HTMLDivElement>) => {
    if (isMobile || maximizedId === id || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const grip = e.currentTarget;
    const panelEl = panelElRefs.current[id];
    if (!panelEl) return;

    grip.setPointerCapture(e.pointerId);
    const startRect = panelEl.getBoundingClientRect();
    const startX = e.clientX;
    const startY = e.clientY;
    document.body.classList.add('is-resizing');

    const onMove = (ev: PointerEvent) => {
      const dx = ev.clientX - startX;
      const dy = ev.clientY - startY;
      setLayout((prev) => {
        const cur = prev.panels[id];
        if (!cur) return prev;
        if (cur.floating) {
          const base = cur.rect ?? { x: startRect.left, y: startRect.top, w: startRect.width, h: startRect.height };
          const nextRect = clampFloatRect(
            { ...base, w: startRect.width + dx, h: startRect.height + dy },
            window.innerWidth,
            window.innerHeight,
          );
          return {
            ...prev,
            panels: { ...prev.panels, [id]: { ...cur, rect: nextRect } },
          };
        }
        return {
          ...prev,
          panels: {
            ...prev.panels,
            [id]: { ...cur, height: Math.max(MIN_FLOAT_H, Math.round(startRect.height + dy)) },
          },
        };
      });
    };

    const onEnd = () => {
      grip.removeEventListener('pointermove', onMove);
      grip.removeEventListener('pointerup', onEnd);
      grip.removeEventListener('pointercancel', onEnd);
      document.body.classList.remove('is-resizing');
      setLayout((prev) => {
        persistLayout(prev);
        return prev;
      });
      notifyPanelShow(id);
    };

    grip.addEventListener('pointermove', onMove);
    grip.addEventListener('pointerup', onEnd);
    grip.addEventListener('pointercancel', onEnd);
  };

  // ---- Mobile bottom tabbar keyboard navigation

  const handleMobileTabKeyDown = (e: ReactKeyboardEvent<HTMLButtonElement>, idx: number) => {
    const count = panels.length;
    if (count === 0) return;
    let nextIdx: number | null = null;
    if (e.key === 'ArrowRight') nextIdx = (idx + 1) % count;
    else if (e.key === 'ArrowLeft') nextIdx = (idx - 1 + count) % count;
    else if (e.key === 'Home') nextIdx = 0;
    else if (e.key === 'End') nextIdx = count - 1;
    if (nextIdx !== null) {
      e.preventDefault();
      const target = panels[nextIdx];
      showPanel(target.id);
      mobileTabRefs.current[target.id]?.focus();
    }
  };

  const activeMobileId = panelIds.includes(layout.activeMobilePanel)
    ? layout.activeMobilePanel
    : (panelIds[0] ?? '');

  return (
    <div className="workspace-shell">
      {renderTopbar({
        windowsButtonRef: windowsBtnRef,
        windowsMenuOpen: menuState?.owner === 'windows',
        onToggleWindowsMenu: () => toggleMenu('windows', windowsBtnRef.current, buildWindowsMenuItems()),
        isMobile,
      })}

      {banner}

      <main
        ref={deskRef}
        className={`desk${isMobile ? ' is-mobile' : ''}`}
        aria-label="Workspace"
        style={
          isMobile
            ? undefined
            : {
                gridTemplateColumns: tracks.gridTemplateColumns,
                gridTemplateRows: tracks.gridTemplateRows,
              }
        }
      >
        {DOCK_ZONES.map((zone) => (
          <div
            key={zone}
            ref={(el) => {
              dockRefs.current[zone] = el;
            }}
            className={`dock${dockCounts[zone] === 0 ? ' is-empty' : ''}`}
            data-dock={zone}
          />
        ))}

        {SIDE_ZONES.map((side) => {
          const isHorizontal = side === 'bottom';
          const hidden = isMobile || dockCounts[side] === 0;
          return (
            <div
              key={side}
              className={`splitter${isHorizontal ? ' splitter-h' : ''}${activeSplitter === side ? ' is-active' : ''}`}
              data-split={side}
              role="separator"
              aria-orientation={isHorizontal ? 'horizontal' : 'vertical'}
              aria-label={`Resize ${side} dock`}
              tabIndex={hidden ? -1 : 0}
              hidden={hidden}
              onPointerDown={(e) => handleSplitterPointerDown(side, e)}
              onKeyDown={(e) => handleSplitterKeyDown(side, e)}
              onDoubleClick={() => handleSplitterDoubleClick(side)}
            />
          );
        })}
      </main>

      {/* Portal each panel into its persistent host node so React never unmounts editors */}
      {panels.map((def) => {
        const st = layout.panels[def.id] ?? {
          zone: 'center' as DockZone,
          index: 0,
          floating: false,
          hidden: false,
          collapsed: false,
          height: null,
          rect: null,
        };
        const isActiveMobile = isMobile && activeMobileId === def.id;
        const isMax = !isMobile && maximizedId === def.id;
        const isFloating = !isMobile && !isMax && st.floating && !st.hidden;
        const isHidden = !isMobile && !isMax && st.hidden;
        const isCollapsed = !isMobile && !isMax && st.collapsed;
        const hasCustomHeight = !isMobile && !isMax && !isFloating && !isCollapsed && st.height !== null && st.zone !== 'bottom';

        const panelStyle: React.CSSProperties = {};
        if (isFloating) {
          const r = st.rect ?? { x: 80, y: 80, w: 460, h: 360 };
          panelStyle.left = `${Math.round(r.x)}px`;
          panelStyle.top = `${Math.round(r.y)}px`;
          panelStyle.width = `${Math.round(r.w)}px`;
          if (!isCollapsed) panelStyle.height = `${Math.round(r.h)}px`;
          panelStyle.zIndex = zMap[def.id] ?? 60;
        } else if (hasCustomHeight && st.height !== null) {
          panelStyle.height = `${Math.round(st.height)}px`;
        }

        const panelDomId = `panel-${def.id}`;
        const titleDomId = `${panelDomId}-title`;
        const bodyDomId = `${panelDomId}-body`;
        const collapseVerb = isCollapsed ? 'Expand' : 'Collapse';

        return createPortal(
          <section
            id={panelDomId}
            ref={(el) => {
              panelElRefs.current[def.id] = el;
            }}
            className={[
              'panel',
              isHidden ? 'is-hidden' : '',
              isCollapsed ? 'is-collapsed' : '',
              isFloating ? 'is-floating' : '',
              isMax ? 'is-maximized' : '',
              isActiveMobile ? 'is-active' : '',
              hasCustomHeight ? 'has-size' : '',
            ]
              .filter(Boolean)
              .join(' ')}
            data-panel={def.id}
            data-grow={def.grow !== false ? '' : undefined}
            role={isMobile ? 'tabpanel' : 'region'}
            aria-labelledby={isMobile ? `mobile-tab-${def.id}` : titleDomId}
            style={panelStyle}
            onPointerDownCapture={() => raisePanel(def.id)}
          >
            <header
              className="panel-head"
              onPointerDown={(e) => handleHeaderPointerDown(def.id, e)}
              onDoubleClick={(e) => {
                if (isMobile || isInteractiveTarget(e.target)) return;
                toggleCollapse(def.id);
              }}
            >
              <span className="panel-icon" aria-hidden="true">
                {def.icon}
              </span>
              <h2 id={titleDomId} className="panel-title">
                {def.title}
              </h2>
              {def.headerExtra && <div className="panel-head-extra">{def.headerExtra}</div>}
              <div className="panel-tools">
                <button
                  type="button"
                  className="panel-btn"
                  aria-label={`${collapseVerb} ${def.title}`}
                  title={`${collapseVerb} ${def.title}`}
                  aria-controls={bodyDomId}
                  aria-expanded={!isCollapsed}
                  onClick={() => toggleCollapse(def.id)}
                >
                  {isCollapsed ? '▸' : '▾'}
                </button>
                <button
                  type="button"
                  className="panel-btn"
                  aria-label={isMax ? `Restore ${def.title}` : `Maximize ${def.title}`}
                  title={isMax ? `Restore ${def.title} (Esc)` : `Maximize ${def.title}`}
                  aria-pressed={isMax}
                  onClick={() => toggleMaximize(def.id)}
                >
                  {isMax ? <Minimize2 className="h-3.5 w-3.5" /> : <Maximize2 className="h-3.5 w-3.5" />}
                </button>
                <button
                  ref={(el) => {
                    menuBtnRefs.current[def.id] = el;
                  }}
                  type="button"
                  className="panel-btn"
                  aria-label={`${def.title} window options`}
                  title={`${def.title} window options`}
                  aria-haspopup="menu"
                  aria-expanded={menuState?.owner === def.id}
                  onClick={() =>
                    toggleMenu(def.id, menuBtnRefs.current[def.id], buildPanelMenuItems(def.id))
                  }
                >
                  ⋮
                </button>
                <button
                  type="button"
                  className="panel-btn"
                  aria-label={`Hide ${def.title}`}
                  title={`Hide ${def.title}`}
                  onClick={() => hidePanel(def.id)}
                >
                  ×
                </button>
              </div>
            </header>

            <div id={bodyDomId} className="panel-body flush">
              {def.content}
            </div>

            <div
              className="panel-grip"
              aria-hidden="true"
              onPointerDown={(e) => handleGripPointerDown(def.id, e)}
              onDoubleClick={() => resetPanelSize(def.id)}
            />
          </section>,
          getHostEl(def.id),
          def.id,
        );
      })}

      {/* Visual Drop Hints while dragging */}
      {dragHints && (
        <div className="drop-hints" aria-hidden="true">
          {DOCK_ZONES.map((z) => {
            const r = dragHints.rects[z];
            return (
              <div
                key={z}
                className={`drop-hint${dragHints.target === z ? ' is-target' : ''}`}
                data-zone={z}
                style={{
                  left: `${Math.round(r.left)}px`,
                  top: `${Math.round(r.top)}px`,
                  width: `${Math.round(r.width)}px`,
                  height: `${Math.round(r.height)}px`,
                }}
              >
                Dock {z}
              </div>
            );
          })}
        </div>
      )}

      {/* Popup Menu (Panel ⋮ options or Topbar Windows menu) */}
      {menuState && (
        <div
          ref={menuElRef}
          className="panel-menu"
          role="menu"
          style={{ left: `${menuPos.left}px`, top: `${menuPos.top}px` }}
          onKeyDown={handleMenuKeyDown}
        >
          {menuState.items.map((item, idx) => {
            if (item === 'separator') {
              return <hr key={`sep-${idx}`} role="separator" />;
            }
            const isCheckable = item.checked !== undefined;
            return (
              <button
                key={`${item.label}-${idx}`}
                type="button"
                role={isCheckable ? 'menuitemcheckbox' : 'menuitem'}
                aria-checked={isCheckable ? item.checked : undefined}
                disabled={item.disabled}
                onClick={() => {
                  closeMenu(true);
                  item.action();
                }}
              >
                {item.label}
              </button>
            );
          })}
        </div>
      )}

      {/* Mobile Bottom Tabbar */}
      <nav className="tabbar" role="tablist" aria-label="Workspace panels">
        {panels.map((p, idx) => {
          const isSelected = activeMobileId === p.id;
          return (
            <button
              key={p.id}
              ref={(el) => {
                mobileTabRefs.current[p.id] = el;
              }}
              id={`mobile-tab-${p.id}`}
              type="button"
              role="tab"
              className="tab"
              aria-selected={isSelected}
              aria-controls={`panel-${p.id}`}
              tabIndex={isSelected ? 0 : -1}
              onClick={() => showPanel(p.id)}
              onKeyDown={(e) => handleMobileTabKeyDown(e, idx)}
            >
              <span className="tab-icon" aria-hidden="true">
                {p.icon}
              </span>
              <span className="tab-label">{p.shortTitle}</span>
            </button>
          );
        })}
      </nav>
    </div>
  );
}
