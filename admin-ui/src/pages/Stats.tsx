import { useCallback, useEffect, useState } from 'react';
import { BarChart3, Users, Zap, RefreshCw, Terminal, Bot, Database, MessageSquare, ChevronDown, ChevronRight, Plug } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { api } from '../api/client';
import type { Me, OcSessionsData, OcSessionDetail, OcGroupAgg } from '../types';
import { t } from '../i18n';
import { errText } from '../errors';
import { PageHeader, Card, CardBody, CardTitle, Badge, Btn, IconBtn, Select, TableShell, Th, Td, Row, Modal, Alert, monoCls } from '../components/ui';
import { SessionDialogModal, fmtTs } from '../components/SessionDialogModal';

const PAGE_SIZE = 50;

function todayStr(): string {
  return new Date().toISOString().slice(0, 10);
}

function monthStart(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-01`;
}

function fmtNum(v: number): string {
  return v >= 1_000_000 ? `${(v / 1_000_000).toFixed(1)}M` : v >= 1000 ? `${(v / 1000).toFixed(1)}k` : String(v);
}

/// Русская плюрализация для «N сервер/сервера/серверов».
function serversWord(n: number): string {
  const m10 = n % 10;
  const m100 = n % 100;
  if (m10 === 1 && m100 !== 11) return 'сервер';
  if (m10 >= 2 && m10 <= 4 && (m100 < 12 || m100 > 14)) return 'сервера';
  return 'серверов';
}

function outcomeBadge(outcome: string | null) {
  if (outcome === 'succeeded') return <Badge tone="green">{t.stats.ocOutcomeSucceeded}</Badge>;
  if (outcome === 'failed') return <Badge tone="red">{t.stats.ocOutcomeFailed}</Badge>;
  if (outcome === 'interrupted') return <Badge tone="amber">{t.stats.ocOutcomeInterrupted}</Badge>;
  return <Badge tone="neutral">—</Badge>;
}

// ─── Мини-таблица группировки (сервер / агент / пользователь / база) ──

function GroupTable({ title, icon, rows }: { title: string; icon: React.ReactNode; rows: OcGroupAgg[] }) {
  return (
    <Card>
      <CardBody>
        <CardTitle right={<span className="text-[11px] text-slate-400">{rows.length}</span>}>
          <span className="inline-flex items-center gap-1.5">{icon}{title}</span>
        </CardTitle>
        {rows.length === 0 ? (
          <p className="text-[12px] text-slate-400 dark:text-slate-500 py-2">—</p>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-[12px]">
              <thead>
                <tr className="text-left text-slate-400 dark:text-slate-500">
                  <th className="pb-1 pr-2 font-medium">Имя</th>
                  <th className="pb-1 px-2 text-right font-medium" title={t.stats.ocSessions}>{t.stats.ocSessions}</th>
                  <th className="pb-1 px-2 text-right font-medium" title={t.stats.ocTokensIn}>вх</th>
                  <th className="pb-1 px-2 text-right font-medium" title={t.stats.ocTokensOut}>исх</th>
                  <th className="pb-1 pr-2 text-right font-medium" title={t.stats.ocColMsgs}>{t.stats.ocColMsgs}</th>
                </tr>
              </thead>
              <tbody>
                {rows.slice(0, 8).map(r => (
                  <tr key={r.key} className="border-t border-slate-100 dark:border-slate-800">
                    <td className="py-1 pr-2 font-mono text-[11px] truncate max-w-[160px]" title={r.key}>{r.key}</td>
                    <td className="py-1 px-2 text-right font-mono">{r.sessions}</td>
                    <td className="py-1 px-2 text-right font-mono">{fmtNum(r.tokens_in)}</td>
                    <td className="py-1 px-2 text-right font-mono">{fmtNum(r.tokens_out)}</td>
                    <td className="py-1 pr-2 text-right font-mono text-slate-500 dark:text-slate-400">{fmtNum(r.messages ?? 0)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </CardBody>
    </Card>
  );
}

// ─── Детальная статистика сессии (модалка) ───────────────────────────

function SessionDetailModal({ serverId, sessionId, title, onClose }: {
  serverId: string;
  sessionId: string;
  title: string;
  onClose: () => void;
}) {
  const [data, setData] = useState<OcSessionDetail | null>(null);
  const [err, setErr] = useState('');
  const [loading, setLoading] = useState(true);
  // Раскрытые MCP-группы (имя → true).
  const [openMcp, setOpenMcp] = useState<Record<string, boolean>>({});

  useEffect(() => {
    let cancelled = false;
    api.getOcSessionDetail(serverId, sessionId)
      .then(r => {
        if (cancelled) return;
        if (r.ok && r.data) setData(r.data);
        else setErr(r.error || 'Ошибка');
      })
      .catch(e => { if (!cancelled) setErr(errText(e, 'Ошибка')); })
      .finally(() => { if (!cancelled) setLoading(false); });
    return () => { cancelled = true; };
  }, [serverId, sessionId]);

  const st = data?.system_tools;

  return (
    <Modal title={`${title || sessionId.slice(0, 24)}… — ${t.stats.ocSessionDetail}`} onClose={onClose} xwide fill>
      {err && <Alert tone="red">{err}</Alert>}
      {loading && !err && <p className="text-sm text-slate-500 dark:text-slate-400">{t.stats.ocLoading}</p>}
      {data && (
        <div className="flex-1 min-h-0 overflow-y-auto space-y-4 pr-1">
          {/* Мета */}
          <div className="grid grid-cols-2 md:grid-cols-4 gap-2 text-[12px]">
            <div><span className="text-slate-400 block">{t.stats.ocColUser}</span><span className="font-medium">{data.meta.user || '—'}</span></div>
            <div><span className="text-slate-400 block">{t.stats.ocColBase}</span><span className="font-medium">{data.meta.base || '—'}</span></div>
            <div><span className="text-slate-400 block">{t.stats.ocColAgent}</span><span className={monoCls}>{data.meta.agent || '—'}</span></div>
            <div><span className="text-slate-400 block">Модель</span><span className={monoCls}>{data.meta.model || data.meta.provider || '—'}</span></div>
            <div><span className="text-slate-400 block">{t.stats.ocColCreated}</span><span>{fmtTs(data.meta.created)}</span></div>
            <div><span className="text-slate-400 block">Статус</span>{outcomeBadge(data.meta.outcome)}</div>
            <div><span className="text-slate-400 block">Клиент</span><span>{data.meta.client === 'onec' ? '1С' : data.meta.client === 'ai1c' ? 'AI-1C' : '—'}</span></div>
          </div>

          {/* Токены + сообщения */}
          <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
            <Card><CardBody className="!py-3">
              <p className="text-[10px] text-slate-400 uppercase tracking-wide">{t.stats.ocTokensIn}</p>
              <p className="text-lg font-semibold font-mono">{data.meta.tokens_in.toLocaleString()}</p>
            </CardBody></Card>
            <Card><CardBody className="!py-3">
              <p className="text-[10px] text-slate-400 uppercase tracking-wide">{t.stats.ocTokensOut}</p>
              <p className="text-lg font-semibold font-mono">{data.meta.tokens_out.toLocaleString()}</p>
            </CardBody></Card>
            <Card><CardBody className="!py-3">
              <p className="text-[10px] text-slate-400 uppercase tracking-wide">{t.stats.ocCacheRead}</p>
              <p className="text-lg font-semibold font-mono">{data.meta.cache_read.toLocaleString()}</p>
            </CardBody></Card>
            <Card><CardBody className="!py-3">
              <p className="text-[10px] text-slate-400 uppercase tracking-wide">{t.stats.ocMessagesBlock}</p>
              <p className="text-lg font-semibold font-mono" title={`${t.stats.ocUserMsgs}: ${data.messages.user} / ${t.stats.ocAssistantMsgs}: ${data.messages.assistant}`}>
                {data.messages.total}
                <span className="text-[11px] font-normal text-slate-400 ml-2">{data.messages.user} / {data.messages.assistant}</span>
              </p>
            </CardBody></Card>
          </div>

          {/* Инструменты (MCP) */}
          <div>
            <CardTitle right={<span className="text-[11px] text-slate-400">{data.tools.total_calls} {t.stats.ocCalls.toLowerCase()}</span>}>
              {t.stats.ocToolsBlock}
            </CardTitle>
            {data.tools.by_mcp.length === 0 ? (
              <p className="text-[12px] text-slate-400 py-2">—</p>
            ) : (
              <div className="space-y-1.5 mt-2">
                {data.tools.by_mcp.map(g => {
                  const open = !!openMcp[g.name];
                  return (
                    <div key={g.name} className="rounded-lg border border-slate-200 dark:border-slate-800 overflow-hidden">
                      <button
                        type="button"
                        onClick={() => setOpenMcp(p => ({ ...p, [g.name]: !p[g.name] }))}
                        className="w-full flex items-center gap-2 px-3 py-2 text-left hover:bg-slate-50 dark:hover:bg-slate-800/50 cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
                      >
                        {open ? <ChevronDown size={14} className="text-slate-400 shrink-0" /> : <ChevronRight size={14} className="text-slate-400 shrink-0" />}
                        <span className={`text-[13px] font-medium ${g.name === 'builtin' ? 'text-slate-500 dark:text-slate-400 italic' : ''}`}>
                          {g.name === 'builtin' ? t.stats.ocBuiltinGroup : g.name}
                        </span>
                        <span className="ml-auto flex items-center gap-3 text-[11px] font-mono shrink-0">
                          <span title={t.stats.ocTotalCalls}>{g.calls}</span>
                          {g.failed > 0 && <span className="text-red-500" title={t.stats.ocFailed}>{g.failed} ✗</span>}
                          {g.unfinished > 0 && <span className="text-amber-500" title={t.stats.ocUnfinished}>{g.unfinished} …</span>}
                          {g.duration_p50_ms != null && <span className="text-slate-400" title={t.stats.ocDurationP50}>{(g.duration_p50_ms / 1000).toFixed(1)} с</span>}
                        </span>
                      </button>
                      {open && (
                        <div className="border-t border-slate-200 dark:border-slate-800 overflow-x-auto">
                          <table className="w-full text-[12px]">
                            <thead>
                              <tr className="text-left text-slate-400 dark:text-slate-500">
                                <th className="px-3 py-1.5 font-medium">{t.stats.ocToolName}</th>
                                <th className="px-2 py-1.5 text-right font-medium" title={t.stats.ocCalls}>{t.stats.ocCalls}</th>
                                <th className="px-2 py-1.5 text-right font-medium" title={t.stats.ocSucceeded}>{t.stats.ocSucceeded}</th>
                                <th className="px-2 py-1.5 text-right font-medium" title={t.stats.ocFailed}>{t.stats.ocFailed}</th>
                                <th className="px-3 py-1.5 text-right font-medium" title={t.stats.ocDurationP50}>{t.stats.ocDurationP50}</th>
                              </tr>
                            </thead>
                            <tbody>
                              {g.tools.map(tool => (
                                <tr key={tool.name} className="border-t border-slate-100 dark:border-slate-800">
                                  <td className={`px-3 py-1.5 font-mono text-[11px] ${g.name === 'builtin' ? '' : 'pl-6'} truncate max-w-[280px]`} title={tool.name}>{tool.name}</td>
                                  <td className="px-2 py-1.5 text-right font-mono">{tool.calls}</td>
                                  <td className="px-2 py-1.5 text-right font-mono text-green-600 dark:text-green-400">{tool.succeeded}</td>
                                  <td className="px-2 py-1.5 text-right font-mono text-red-500">{tool.failed || '—'}</td>
                                  <td className="px-3 py-1.5 text-right font-mono text-slate-400">{tool.duration_p50_ms != null ? `${(tool.duration_p50_ms / 1000).toFixed(1)} с` : '—'}</td>
                                </tr>
                              ))}
                            </tbody>
                          </table>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {/* System & tools (OpenCode ≥ 2.6) */}
          <div>
            <CardTitle right={st?.available && st.window?.limit ? (
              <span className="text-[11px] text-slate-400 font-mono">
                {fmtNum(st.window.measured ?? 0)} / {fmtNum(st.window.limit)} токенов
              </span>
            ) : undefined}>
              {t.stats.ocSystemToolsBlock}
            </CardTitle>
            {!st?.available ? (
              <p className="text-[12px] text-slate-400 py-2">{st?.reason || t.stats.ocNoContextUsage}</p>
            ) : (
              <div className="grid grid-cols-1 md:grid-cols-2 gap-3 mt-2">
                {([['system', st.system ?? []], ['tools', st.tools ?? []]] as const).map(([kind, parts]) => (
                  <div key={kind} className="rounded-lg border border-slate-200 dark:border-slate-800 overflow-hidden">
                    <p className="px-3 py-1.5 text-[11px] font-semibold uppercase tracking-wide text-slate-400 bg-slate-50 dark:bg-slate-900/60 border-b border-slate-200 dark:border-slate-800">
                      {kind === 'system' ? t.stats.ocSystemParts : t.stats.ocToolParts}
                    </p>
                    <div className="max-h-56 overflow-y-auto divide-y divide-slate-100 dark:divide-slate-800/70">
                      {parts.length === 0 && <p className="px-3 py-2 text-[12px] text-slate-400">—</p>}
                      {parts.map((p, i) => (
                        <div key={i} className="px-3 py-1.5 flex items-baseline gap-2 text-[12px]">
                          <span className="truncate" title={p.text || p.label || ''}>{p.label || '—'}</span>
                          <span className={`ml-auto shrink-0 font-mono text-slate-400 ${p.source ? 'text-[10px]' : ''}`} title={p.source || undefined}>
                            {p.tokens != null ? `${fmtNum(p.tokens)} ток.` : ''}
                          </span>
                        </div>
                      ))}
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      )}
    </Modal>
  );
}

// ─── Страница ────────────────────────────────────────────────────────

export default function Stats(_props: { me: Me | null }) {
  // Фильтры
  const [fServer, setFServer] = useState('');
  const [fAgent, setFAgent] = useState('');
  const [fUser, setFUser] = useState('');
  const [fBase, setFBase] = useState('');
  const [fFrom, setFFrom] = useState(monthStart());
  const [fTo, setFTo] = useState(todayStr());

  // Данные
  const [data, setData] = useState<OcSessionsData | null>(null);
  const [page, setPage] = useState(0);
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState('');

  // Модалки: деталь сессии и полный диалог.
  const [detail, setDetail] = useState<{ serverId: string; sessionId: string; title: string } | null>(null);
  const [dialog, setDialog] = useState<{ serverId: string; session: { id: string; title?: string | null; user?: string | null } } | null>(null);

  const load = useCallback(async (refresh = false) => {
    setLoading(true);
    setErr('');
    try {
      const params: Record<string, string> = {
        from: fFrom ? `${fFrom}T00:00:00` : '',
        to: fTo ? `${fTo}T23:59:59` : '',
        server: fServer, agent: fAgent, user: fUser, base: fBase,
        limit: String(PAGE_SIZE), offset: String(page * PAGE_SIZE),
      };
      if (refresh) params.refresh = '1';
      const r = await api.getOcSessions(params);
      if (r.ok && r.data) setData(r.data);
      else setErr(r.error || 'Ошибка');
    } catch (e) { setErr(errText(e, 'Ошибка')); }
    setLoading(false);
  }, [fFrom, fTo, fServer, fAgent, fUser, fBase, page]);

  useEffect(() => { load(); }, [load]);

  const resetFilters = () => {
    setFServer(''); setFAgent(''); setFUser(''); setFBase('');
    setFFrom(monthStart()); setFTo(todayStr());
    setPage(0);
  };

  const s = data?.summary;
  const mcpServers = s?.mcp_server_count ?? 0;
  const cards: { label: string; value: number | string; icon: LucideIcon; chip: string; sub?: string }[] = [
    { label: t.stats.ocSessions, value: s?.sessions ?? 0, icon: BarChart3, chip: 'bg-blue-50 text-blue-600 dark:bg-blue-950 dark:text-blue-300' },
    { label: t.stats.ocUsers, value: s?.users ?? 0, icon: Users, chip: 'bg-amber-50 text-amber-600 dark:bg-amber-950 dark:text-amber-300' },
    { label: t.stats.ocTokensIn, value: fmtNum(s?.tokens_in ?? 0), icon: Zap, chip: 'bg-sky-50 text-sky-600 dark:bg-sky-950 dark:text-sky-300' },
    { label: t.stats.ocTokensOut, value: fmtNum(s?.tokens_out ?? 0), icon: Zap, chip: 'bg-violet-50 text-violet-600 dark:bg-violet-950 dark:text-violet-300' },
    { label: t.stats.ocCacheRead, value: fmtNum(s?.cache_read ?? 0), icon: Zap, chip: 'bg-emerald-50 text-emerald-600 dark:bg-emerald-950 dark:text-emerald-300' },
    { label: t.stats.ocKpiMessages, value: s?.messages ?? 0, icon: MessageSquare, chip: 'bg-teal-50 text-teal-600 dark:bg-teal-950 dark:text-teal-300' },
    { label: t.stats.ocKpiMcp, value: s?.mcp_calls ?? 0, sub: `${mcpServers} ${serversWord(mcpServers)}`, icon: Plug, chip: 'bg-rose-50 text-rose-600 dark:bg-rose-950 dark:text-rose-300' },
  ];

  const total = data?.total ?? 0;
  const f = data?.filters;

  return (
    <div>
      <PageHeader title={t.stats.ocSessionsTitle} hint={t.stats.ocRefreshHint} />

      {err && <div className="mb-3"><Alert tone="red">{err}</Alert></div>}
      {(data?.server_errors.length ?? 0) > 0 && (
        <div className="mb-3">
          <Alert tone="amber">
            {t.stats.ocServerErrors}: {data!.server_errors.map(e => `${e.server} — ${e.error}`).join('; ')}
          </Alert>
        </div>
      )}

      {/* Фильтры */}
      <Card className="mb-4">
        <CardBody>
          <div className="flex flex-wrap items-end gap-3">
            <div className="w-[160px]">
              <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.ocFilterServer}</label>
              <Select value={fServer} onChange={e => { setFServer(e.target.value); setPage(0); }}>
                <option value="">{t.common.all}</option>
                {(f?.servers ?? []).map(x => <option key={x} value={x}>{x}</option>)}
              </Select>
            </div>
            <div className="w-[160px]">
              <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.ocColAgent}</label>
              <Select value={fAgent} onChange={e => { setFAgent(e.target.value); setPage(0); }}>
                <option value="">{t.common.all}</option>
                {(f?.agents ?? []).map(x => <option key={x} value={x}>{x}</option>)}
              </Select>
            </div>
            <div className="w-[200px]">
              <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.ocFilterUser}</label>
              <Select value={fUser} onChange={e => { setFUser(e.target.value); setPage(0); }}>
                <option value="">{t.common.all}</option>
                {(f?.users ?? []).map(x => <option key={x} value={x}>{x}</option>)}
              </Select>
            </div>
            <div className="w-[160px]">
              <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.ocColBase}</label>
              <Select value={fBase} onChange={e => { setFBase(e.target.value); setPage(0); }}>
                <option value="">{t.common.all}</option>
                {(f?.bases ?? []).map(x => <option key={x} value={x}>{x}</option>)}
              </Select>
            </div>
            <div className="w-[150px]">
              <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.filterFrom}</label>
              <input type="date" value={fFrom} onChange={e => { setFFrom(e.target.value); setPage(0); }}
                className="w-full rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900 px-2.5 py-1.5 text-[13px] text-slate-700 dark:text-slate-200" />
            </div>
            <div className="w-[150px]">
              <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.filterTo}</label>
              <input type="date" value={fTo} onChange={e => { setFTo(e.target.value); setPage(0); }}
                className="w-full rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900 px-2.5 py-1.5 text-[13px] text-slate-700 dark:text-slate-200" />
            </div>
          </div>
          <div className="flex items-center justify-end gap-2 mt-3 pt-3 border-t border-slate-200 dark:border-slate-800">
            <Btn variant="ghost" onClick={resetFilters} className="!text-xs">{t.stats.reset}</Btn>
            <Btn variant="outline" onClick={() => load(true)} disabled={loading}>
              <RefreshCw size={13} className={loading ? 'animate-spin' : ''} /> {t.common.refresh}
            </Btn>
          </div>
        </CardBody>
      </Card>

      {/* KPI-карточки */}
      <div className="grid grid-cols-2 md:grid-cols-4 xl:grid-cols-7 gap-3 mb-4">
        {cards.map(c => (
          <Card key={c.label}>
            <CardBody className="flex items-center gap-3">
              <div className={`p-2.5 rounded-lg ${c.chip}`}><c.icon size={18} /></div>
              <div className="min-w-0">
                <p className="text-[11px] text-slate-400 dark:text-slate-500 uppercase tracking-wide truncate">{c.label}</p>
                <p className="text-xl font-semibold text-slate-800 dark:text-slate-100 font-mono">{typeof c.value === 'number' ? c.value.toLocaleString('ru-RU') : c.value}</p>
                {c.sub && <p className="text-[10px] text-slate-400 dark:text-slate-500 truncate">{c.sub}</p>}
              </div>
            </CardBody>
          </Card>
        ))}
      </div>

      {/* Разбивки */}
      <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-3 mb-4">
        <GroupTable title={t.stats.ocByServer} icon={<Terminal size={13} className="text-slate-400" />} rows={data?.by_server ?? []} />
        <GroupTable title={t.stats.ocByAgent} icon={<Bot size={13} className="text-slate-400" />} rows={data?.by_agent ?? []} />
        <GroupTable title={t.stats.ocByUser} icon={<Users size={13} className="text-slate-400" />} rows={data?.by_user ?? []} />
        <GroupTable title={t.stats.ocByBase} icon={<Database size={13} className="text-slate-400" />} rows={data?.by_base ?? []} />
      </div>

      {/* Таблица сессий */}
      <Card>
        <CardBody className="overflow-x-auto">
          <CardTitle right={loading ? <RefreshCw size={14} className="animate-spin text-slate-400" /> : undefined}>
            {t.stats.ocSessions} ({total})
          </CardTitle>
          <TableShell colSpan={10} empty={total === 0 && !loading ? { text: t.stats.ocNoSessions } : null}
            head={<><Th>{t.stats.ocColCreated}</Th><Th>{t.stats.ocColTitle}</Th><Th>{t.stats.ocColUser}</Th><Th>{t.stats.ocColAgent}</Th><Th>{t.stats.ocColServer}</Th><Th>{t.stats.ocColBase}</Th><Th right>{t.stats.ocColTokens}</Th><Th right>{t.stats.ocColMsgs}</Th><Th>Статус</Th><Th right>{t.common.actions}</Th></>}>
            {(data?.items ?? []).map(r => {
              const openDetail = () => setDetail({ serverId: r.server_id, sessionId: r.id, title: r.title || '' });
              return (
                <Row key={r.id} className="cursor-pointer" onClick={openDetail}>
                  <Td><span className="text-xs text-slate-500 dark:text-slate-400 whitespace-nowrap">{fmtTs(r.created)}</span></Td>
                  <Td>
                    <button type="button" className="text-sm font-medium text-slate-800 dark:text-slate-100 hover:underline cursor-pointer text-left focus:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 rounded"
                      onClick={e => { e.stopPropagation(); openDetail(); }}>
                      {r.title || <span className={monoCls + ' text-xs'}>{r.id.slice(0, 24)}…</span>}
                    </button>
                  </Td>
                  <Td><span className="text-sm">{r.user || '—'}</span></Td>
                  <Td><span className={monoCls + ' text-xs'}>{r.agent || '—'}</span></Td>
                  <Td><span className="text-sm">{r.server_name}</span></Td>
                  <Td>{r.base ? <Badge tone="sky">{r.base}</Badge> : '—'}</Td>
                  <Td className="text-right">
                    <span className={monoCls + ' text-xs text-slate-500 dark:text-slate-400'} title={`${r.tokens_in.toLocaleString()} / ${r.tokens_out.toLocaleString()}`}>
                      {fmtNum(r.tokens_in)} / {fmtNum(r.tokens_out)}
                    </span>
                  </Td>
                  <Td className="text-right">
                    <span className={monoCls + ' text-xs text-slate-500 dark:text-slate-400'}>{(r.messages ?? 0).toLocaleString('ru-RU')}</span>
                  </Td>
                  <Td>{outcomeBadge(r.outcome)}</Td>
                  <Td className="text-right">
                    <IconBtn title={t.stats.ocOpenDialog} onClick={e => { e.stopPropagation(); setDialog({ serverId: r.server_id, session: { id: r.id, title: r.title, user: r.user } }); }}>
                      <MessageSquare size={15} />
                    </IconBtn>
                  </Td>
                </Row>
              );
            })}
          </TableShell>
        </CardBody>
      </Card>

      {/* Пагинация */}
      {total > PAGE_SIZE && (
        <div className="flex items-center justify-between mt-3">
          <Btn variant="ghost" disabled={page === 0} onClick={() => setPage(p => p - 1)} className="!text-xs">← {t.stats.prevPage}</Btn>
          <span className="text-[12px] text-slate-400 dark:text-slate-500">Стр. {page + 1} из {Math.ceil(total / PAGE_SIZE)}</span>
          <Btn variant="ghost" disabled={(page + 1) * PAGE_SIZE >= total} onClick={() => setPage(p => p + 1)} className="!text-xs">{t.stats.nextPage} →</Btn>
        </div>
      )}

      {detail && (
        <SessionDetailModal serverId={detail.serverId} sessionId={detail.sessionId} title={detail.title} onClose={() => setDetail(null)} />
      )}
      {dialog && (
        <SessionDialogModal serverId={dialog.serverId} session={dialog.session} onClose={() => setDialog(null)} />
      )}
    </div>
  );
}