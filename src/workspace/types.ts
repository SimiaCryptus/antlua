import type { ReactNode } from 'react';

export type DockZone = 'left' | 'center' | 'right' | 'bottom';
export type SideZone = 'left' | 'right' | 'bottom';
export type LayoutPresetId = 'grid' | 'columns' | 'workbench' | 'focus';

export interface FloatRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface PersistedPanelState {
  zone: DockZone;
  index: number;
  floating: boolean;
  hidden: boolean;
  collapsed: boolean;
  height: number | null;
  rect: FloatRect | null;
}

export interface DeskSizes {
  left: number;
  right: number;
  bottom: number;
}

export interface PersistedWorkspaceLayout {
  version: 1;
  preset?: LayoutPresetId;
  sizes: DeskSizes;
  activeMobilePanel: string;
  panels: Record<string, PersistedPanelState>;
}

export interface PanelDefinition {
  id: string;
  title: string;
  shortTitle: string;
  icon: ReactNode;
  grow?: boolean;
  headerExtra?: ReactNode;
  content: ReactNode;
}

export type MenuItem =
  | {
      label: string;
      action: () => void;
      checked?: boolean;
      disabled?: boolean;
    }
  | 'separator';
