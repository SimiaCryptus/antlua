import { useState } from 'react';
import { ChevronDown, ChevronRight, Copy } from 'lucide-react';
import type { ParseNode, ParseTree } from '../engine/types';

interface ParseTreeViewProps {
  tree: ParseTree | null;
  selectedId: number | null;
  onSelect: (node: ParseNode) => void;
  onCopySelector: (selector: string) => void;
}

export function ParseTreeView({
  tree,
  selectedId,
  onSelect,
  onCopySelector,
}: ParseTreeViewProps) {
  if (!tree) {
    return (
      <div className="p-4 text-xs text-slate-400">
        Run or parse input to inspect the ANTLR4 Concrete Syntax Tree.
      </div>
    );
  }

  return (
    <div className="h-full overflow-auto p-2 font-mono text-xs">
      <TreeNodeRow
        tree={tree}
        nodeId={tree.root}
        depth={0}
        selectedId={selectedId}
        onSelect={onSelect}
        onCopySelector={onCopySelector}
      />
    </div>
  );
}

function TreeNodeRow({
  tree,
  nodeId,
  depth,
  selectedId,
  onSelect,
  onCopySelector,
}: {
  tree: ParseTree;
  nodeId: number;
  depth: number;
  selectedId: number | null;
  onSelect: (node: ParseNode) => void;
  onCopySelector: (selector: string) => void;
}) {
  const [open, setOpen] = useState(depth < 4);
  const node = tree.nodes[nodeId];
  if (!node) return null;

  const hasChildren = node.children.length > 0;
  const isSelected = selectedId === node.id;
  const snippet = !hasChildren
    ? tree.source.slice(node.span.start_byte, node.span.end_byte).slice(0, 48)
    : '';

  const selector = node.field_name
    ? `${node.field_name}: (${node.type_name}) @target`
    : `(${node.type_name}) @target`;

  return (
    <div>
      <div
        className={`group flex items-center gap-1 rounded px-1.5 py-0.5 cursor-pointer ${
          isSelected ? 'bg-indigo-600/35 text-indigo-100' : 'hover:bg-slate-800/70'
        }`}
        style={{ paddingLeft: `${depth * 14 + 4}px` }}
        onClick={() => onSelect(node)}
      >
        {hasChildren ? (
          <button
            type="button"
            className="text-slate-400 hover:text-slate-100"
            onClick={(e) => {
              e.stopPropagation();
              setOpen((o) => !o);
            }}
            aria-label={open ? 'Collapse node' : 'Expand node'}
          >
            {open ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronRight className="h-3.5 w-3.5" />}
          </button>
        ) : (
          <span className="inline-block w-3.5" />
        )}
        {node.field_name && <span className="text-amber-300">{node.field_name}:</span>}
        <span
          className={
            node.kind.kind === 'error'
              ? 'text-rose-400 font-semibold'
              : node.kind.kind === 'token'
                ? 'text-emerald-300'
                : 'text-sky-300'
          }
        >
          {node.type_name}
        </span>
        <span className="text-[10px] text-slate-500">
          [{node.span.start_line}:{node.span.start_col}]
        </span>
        {snippet && (
          <span className="truncate text-slate-300">= {JSON.stringify(snippet)}</span>
        )}
        <button
          type="button"
          title={`Copy query selector: ${selector}`}
          className="ml-auto opacity-0 group-hover:opacity-100 text-slate-400 hover:text-indigo-300"
          onClick={(e) => {
            e.stopPropagation();
            onCopySelector(selector);
          }}
        >
          <Copy className="h-3 w-3" />
        </button>
      </div>
      {hasChildren && open && (
        <div>
          {node.children.map((cid) => (
            <TreeNodeRow
              key={cid}
              tree={tree}
              nodeId={cid}
              depth={depth + 1}
              selectedId={selectedId}
              onSelect={onSelect}
              onCopySelector={onCopySelector}
            />
          ))}
        </div>
      )}
    </div>
  );
}
