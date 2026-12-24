import { useEffect, useRef } from 'react';
import * as monaco from 'monaco-editor';
import editorWorker from 'monaco-editor/esm/vs/editor/editor.worker?worker';

const monacoGlobal = self as unknown as {
  MonacoEnvironment?: { getWorker: () => Worker };
};
if (!monacoGlobal.MonacoEnvironment) {
  monacoGlobal.MonacoEnvironment = {
    getWorker() {
      return new editorWorker();
    },
  };
}

interface CodeEditorProps {
  value: string;
  onChange: (next: string) => void;
  language?: string;
  readOnly?: boolean;
  highlightLine?: number | null;
  onRunShortcut?: () => void;
}

export function CodeEditor({
  value,
  onChange,
  language = 'plaintext',
  readOnly = false,
  highlightLine = null,
  onRunShortcut,
}: CodeEditorProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const editorRef = useRef<monaco.editor.IStandaloneCodeEditor | null>(null);
  const onChangeRef = useRef(onChange);
  const onRunRef = useRef(onRunShortcut);

  onChangeRef.current = onChange;
  onRunRef.current = onRunShortcut;

  useEffect(() => {
    if (!containerRef.current) return;
    const editor = monaco.editor.create(containerRef.current, {
      value,
      language,
      theme: 'vs-dark',
      readOnly,
      automaticLayout: true,
      minimap: { enabled: false },
      fontSize: 13,
      lineNumbersMinChars: 3,
      scrollBeyondLastLine: false,
      wordWrap: 'on',
      tabSize: 2,
      padding: { top: 8, bottom: 8 },
    });

    const sub = editor.onDidChangeModelContent(() => {
      const next = editor.getValue();
      onChangeRef.current(next);
    });

    editor.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.Enter, () => {
      onRunRef.current?.();
    });

    editorRef.current = editor;

    const el = containerRef.current;
    const triggerLayout = () => {
      requestAnimationFrame(() => editor.layout());
    };
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(triggerLayout) : null;
    ro?.observe(el);
    const panelEl = el.closest('.panel');
    panelEl?.addEventListener('panelshow', triggerLayout);

    return () => {
      panelEl?.removeEventListener('panelshow', triggerLayout);
      ro?.disconnect();
      sub.dispose();
      editor.dispose();
      editorRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const editor = editorRef.current;
    if (!editor) return;
    if (editor.getValue() !== value) {
      editor.setValue(value);
    }
  }, [value]);

  useEffect(() => {
    const editor = editorRef.current;
    const model = editor?.getModel();
    if (model) {
      monaco.editor.setModelLanguage(model, language);
    }
  }, [language]);

  useEffect(() => {
    const editor = editorRef.current;
    if (editor && highlightLine && highlightLine > 0) {
      editor.revealLineInCenter(highlightLine);
      editor.setPosition({ lineNumber: highlightLine, column: 1 });
    }
  }, [highlightLine]);

  return <div ref={containerRef} className="code-editor-host h-full w-full min-h-0 min-w-0" />;
}
