import { useRef, type KeyboardEvent, type ReactNode } from 'react';

export interface PanelTabItem<T extends string = string> {
  id: T;
  label: string;
  content: ReactNode;
}

interface PanelTabsProps<T extends string> {
  panelId: string;
  ariaLabel: string;
  tabs: readonly PanelTabItem<T>[];
  activeTab: T;
  onChange: (tabId: T) => void;
  extraControls?: ReactNode;
  footer?: ReactNode;
}

/**
 * WAI-ARIA tablist + tabpanel strip that preserves DOM nodes across tab switches
 * (using CSS `hidden` rather than unmounting) so Monaco editors retain cursor/undo state.
 */
export function PanelTabs<T extends string>({
  panelId,
  ariaLabel,
  tabs,
  activeTab,
  onChange,
  extraControls,
  footer,
}: PanelTabsProps<T>) {
  const tabRefs = useRef<Record<string, HTMLButtonElement | null>>({});

  const handleKeyDown = (e: KeyboardEvent<HTMLButtonElement>, idx: number) => {
    const count = tabs.length;
    if (count === 0) return;

    let nextIdx: number | null = null;
    if (e.key === 'ArrowRight') {
      nextIdx = (idx + 1) % count;
    } else if (e.key === 'ArrowLeft') {
      nextIdx = (idx - 1 + count) % count;
    } else if (e.key === 'Home') {
      nextIdx = 0;
    } else if (e.key === 'End') {
      nextIdx = count - 1;
    }

    if (nextIdx !== null) {
      e.preventDefault();
      const target = tabs[nextIdx];
      onChange(target.id);
      tabRefs.current[target.id]?.focus();
    }
  };

  return (
    <div className="panel-tabs-shell">
      <div className="panel-tabbar-row">
        <div role="tablist" aria-label={ariaLabel} className="panel-tablist">
          {tabs.map((tab, idx) => {
            const isSelected = tab.id === activeTab;
            const tabDomId = `${panelId}-tab-${tab.id}`;
            const panelDomId = `${panelId}-tabpanel-${tab.id}`;
            return (
              <button
                key={tab.id}
                ref={(el) => {
                  tabRefs.current[tab.id] = el;
                }}
                id={tabDomId}
                type="button"
                role="tab"
                aria-selected={isSelected}
                aria-controls={panelDomId}
                tabIndex={isSelected ? 0 : -1}
                onClick={() => onChange(tab.id)}
                onKeyDown={(e) => handleKeyDown(e, idx)}
                className={`panel-tab-btn${isSelected ? ' is-selected' : ''}`}
              >
                {tab.label}
              </button>
            );
          })}
        </div>
        {extraControls && <div className="panel-tabbar-extra">{extraControls}</div>}
      </div>

      <div className="panel-tabpanels">
        {tabs.map((tab) => {
          const isSelected = tab.id === activeTab;
          const tabDomId = `${panelId}-tab-${tab.id}`;
          const panelDomId = `${panelId}-tabpanel-${tab.id}`;
          return (
            <div
              key={tab.id}
              id={panelDomId}
              role="tabpanel"
              aria-labelledby={tabDomId}
              hidden={!isSelected}
              className="panel-tabpanel"
            >
              {tab.content}
            </div>
          );
        })}
      </div>

      {footer}
    </div>
  );
}
