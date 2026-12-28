import { useEffect, useState } from 'react';
import { api } from '../api/client';
import { errText } from '../errors';
import { t } from '../i18n';
import { Alert, Modal, monoCls } from './ui';
import { ChevronDown, ChevronRight } from 'lucide-react';

export type DialogSession = {
  id: string;
  title?: string | null;
  user?: string | null;
};

export type ToolCall = {
  name: string;
  status: string;
  call_id?: string | null;
  input?: unknown;
  output?: string | null;
  duration_ms?: number | null;
  truncated?: boolean;
};

export type DialogMessage = {
  role: 'user' | 'assistant';
  text: string;
  time?: number | null;
  agent?: string | null;
  model?: string | null;
  tools?: ToolCall[];
};

export function fmtTs(ms?: number | null): string {
  if (!ms) return '—';
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, '0');
  return `${p(d.getDate())}.${p(d.getMonth() + 1)}.${d.getFullYear()} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

function fmtDuration(ms?: number | null): string {
  if (ms == null || ms < 0) return '—';
  if (ms < 1000) return `${ms} мс`;
  return `${(ms / 1000).toFixed(1)} сек`;
}

const INPUT_LIMIT = 500;
const OUTPUT_LIMIT = 1000;

/** Карточка tool call: свёрнутая (иконка + имя + статус) и развёрнутая
 *  (аргументы, результат, длительность, полный callID). */
function ToolCallCard({ tool }: { tool: ToolCall }) {
  const [expanded, setExpanded] = useState(false);
  const [showFullInput, setShowFullInput] = useState(false);
  const [showFullOutput, setShowFullOutput] = useState(false);

  const statusIcon = tool.status === 'completed' ? '✓' : tool.status === 'error' ? '✗' : '…';
  const statusCls = tool.status === 'completed'
    ? 'text-green-600 dark:text-green-400'
    : tool.status === 'error' ? 'text-red-600 dark:text-red-400' : 'text-slate-500';

  const inputStr = tool.input != null ? JSON.stringify(tool.input, null, 2) : '';
  const inputTruncated = inputStr.length > INPUT_LIMIT;
  const inputShown = showFullInput || !inputTruncated ? inputStr : inputStr.slice(0, INPUT_LIMIT) + '…';

  const outputStr = tool.output || '';
  const outputTruncated = outputStr.length > OUTPUT_LIMIT || tool.truncated;
  const outputShown = showFullOutput || !outputTruncated ? outputStr : outputStr.slice(0, OUTPUT_LIMIT) + '…';

  return (
    <div className="rounded border border-slate-200 dark:border-slate-700 bg-slate-100 dark:bg-slate-800/60 overflow-hidden">
      <button
        type="button"
        onClick={() => setExpanded(e => !e)}
        className="w-full flex items-center gap-2 px-2 py-1 text-left hover:bg-slate-200/50 dark:hover:bg-slate-700/40 cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
      >
        {expanded ? <ChevronDown size={12} className="text-slate-400 shrink-0" /> : <ChevronRight size={12} className="text-slate-400 shrink-0" />}
        <span className={statusCls + ' shrink-0'}>{statusIcon}</span>
        <span className={`${monoCls} text-[11px] text-slate-700 dark:text-slate-300 truncate`} title={tool.name}>{tool.name}</span>
        {tool.duration_ms != null && (
          <span className="text-[10px] text-slate-400 ml-auto shrink-0">{fmtDuration(tool.duration_ms)}</span>
        )}
      </button>
      {expanded && (
        <div className="border-t border-slate-200 dark:border-slate-700 px-3 py-2 space-y-2">
          {/* Аргументы */}
          {inputStr && (
            <div>
              <p className="text-[10px] font-semibold uppercase tracking-wide text-slate-400 mb-1">Аргументы</p>
              <pre className={`${monoCls} text-[11px] whitespace-pre-wrap break-words text-slate-700 dark:text-slate-300 bg-white dark:bg-slate-900 rounded px-2 py-1.5 max-h-48 overflow-y-auto`}>{inputShown}</pre>
              {inputTruncated && (
                <button type="button" onClick={() => setShowFullInput(v => !v)}
                  className="text-[10px] text-blue-600 dark:text-blue-400 hover:underline cursor-pointer mt-1">
                  {showFullInput ? 'Свернуть' : 'Показать полностью'}
                </button>
              )}
            </div>
          )}
          {/* Результат */}
          {outputStr && (
            <div>
              <p className="text-[10px] font-semibold uppercase tracking-wide text-slate-400 mb-1">Результат</p>
              <pre className={`${monoCls} text-[11px] whitespace-pre-wrap break-words text-slate-700 dark:text-slate-300 bg-white dark:bg-slate-900 rounded px-2 py-1.5 max-h-48 overflow-y-auto`}>{outputShown}</pre>
              {outputTruncated && (
                <button type="button" onClick={() => setShowFullOutput(v => !v)}
                  className="text-[10px] text-blue-600 dark:text-blue-400 hover:underline cursor-pointer mt-1">
                  {showFullOutput ? 'Свернуть' : 'Показать полностью'}
                </button>
              )}
            </div>
          )}
          {/* Мета */}
          <div className="flex items-center gap-3 text-[10px] text-slate-400">
            {tool.duration_ms != null && <span>Длительность: {fmtDuration(tool.duration_ms)}</span>}
            {tool.call_id && <span className={monoCls} title="Call ID">{tool.call_id}</span>}
          </div>
        </div>
      )}
    </div>
  );
}

/** Полный диалог сессии OpenCode (общий для страницы OpenCode и статистики). */
export function SessionDialogModal({ serverId, session, onClose }: {
  serverId: string;
  session: DialogSession;
  onClose: () => void;
}) {
  const [msgs, setMsgs] = useState<DialogMessage[] | null>(null);
  const [err, setErr] = useState('');

  useEffect(() => {
    let cancelled = false;
    setMsgs(null);
    api.getOpencodeServerSessionMessages(serverId, session.id)
      .then(r => { if (!cancelled) setMsgs(r.messages as DialogMessage[]); })
      .catch(e => { if (!cancelled) setErr(errText(e, 'Ошибка')); });
    return () => { cancelled = true; };
  }, [serverId, session.id]);

  return (
    <Modal title={`${session.title || session.id.slice(0, 24)}…`} onClose={onClose} wide fill>
      {err && <Alert tone="red">{err}</Alert>}
      {!msgs && !err && <p className="text-sm text-slate-500 dark:text-slate-400">{t.opencode.ocLoadingMessages}</p>}
      {msgs && msgs.length === 0 && <p className="text-sm text-slate-500 dark:text-slate-400">{t.opencode.ocNoMessages}</p>}
      {msgs && msgs.length > 0 && (
        <div className="flex-1 min-h-0 overflow-y-auto space-y-3 pr-1">
          {msgs.map((m, i) => (
            <div key={i} className={`rounded-lg border px-3 py-2 ${m.role === 'user' ? 'border-blue-200 bg-blue-50 dark:border-blue-900/60 dark:bg-blue-950/30' : 'border-slate-200 bg-slate-50 dark:border-slate-800 dark:bg-slate-950/40'}`}>
              <div className="flex items-center gap-2 mb-1">
                <span className={`text-xs font-semibold ${m.role === 'user' ? 'text-blue-700 dark:text-blue-300' : 'text-slate-600 dark:text-slate-300'}`}>
                  {m.role === 'user' ? (session.user || 'Пользователь') : (m.agent || 'assistant')}
                </span>
                {m.model && <span className={monoCls + ' text-[10px] text-slate-400'}>{m.model}</span>}
                <span className="text-[10px] text-slate-400 ml-auto">{fmtTs(m.time)}</span>
              </div>
              {m.text && <pre className="whitespace-pre-wrap break-words text-sm text-slate-800 dark:text-slate-200 font-sans m-0">{m.text}</pre>}
              {m.tools && m.tools.length > 0 && (
                <div className="mt-2 space-y-1">
                  {m.tools.map((tool, ti) => (
                    <ToolCallCard key={ti} tool={tool} />
                  ))}
                </div>
              )}
            </div>
          ))}
        </div>
      )}
    </Modal>
  );
}