import { useEffect, useState } from 'react';
import { api } from '../api/client';
import { errText } from '../errors';
import { t } from '../i18n';
import { Alert, Modal, monoCls } from './ui';

export type DialogSession = {
  id: string;
  title?: string | null;
  user?: string | null;
};

export function fmtTs(ms?: number | null): string {
  if (!ms) return '—';
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, '0');
  return `${p(d.getDate())}.${p(d.getMonth() + 1)}.${d.getFullYear()} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

export type DialogMessage = {
  role: 'user' | 'assistant';
  text: string;
  time?: number | null;
  agent?: string | null;
  model?: string | null;
  tools?: { name: string; status: string; call_id?: string | null }[];
};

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
                    <div key={ti} className="flex items-center gap-2 text-[11px] font-mono px-2 py-1 rounded bg-slate-100 dark:bg-slate-800/60 border border-slate-200 dark:border-slate-700">
                      <span className={tool.status === 'completed' ? 'text-green-600 dark:text-green-400' : tool.status === 'error' ? 'text-red-600 dark:text-red-400' : 'text-slate-500'}>
                        {tool.status === 'completed' ? '✓' : tool.status === 'error' ? '✗' : '…'}
                      </span>
                      <span className="text-slate-700 dark:text-slate-300 truncate" title={tool.name}>{tool.name}</span>
                      {tool.call_id && <span className="text-slate-400 text-[10px] ml-auto shrink-0">{tool.call_id.slice(0, 8)}</span>}
                    </div>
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