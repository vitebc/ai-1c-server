import { Fragment, useCallback, useEffect, useState } from 'react';
import { BarChart3, Users, Database, Bot, Clock, Zap, RefreshCw, X, AlertTriangle, ChevronDown, ChevronRight, Terminal, MessageSquare, Wrench } from 'lucide-react';
import Markdown from 'react-markdown';
import { api } from '../api/client';
import type { Me, StatsRequest, StatsSummary, ChatSessionItem, ChatSessionDetail, AgentRoundStep, OpencodeStatsData, SessionStats } from '../types';
import { t } from '../i18n';
import { PageHeader, Card, CardBody, CardTitle, Badge, Btn, Select, Segmented, IconBtn } from '../components/ui';

type ViewTab = 'requests' | 'dialogs' | 'opencode';

function DialogsView({ fUser, fBase, fAgent }: { fUser: string; fBase: string; fAgent: string }) {
  const [items, setItems] = useState<ChatSessionItem[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(0);
  const pageSize = 50;
  const [loading, setLoading] = useState(false);
  const [detail, setDetail] = useState<ChatSessionDetail | null>(null);
  // Трасс раундов сессии (agent_rounds): пусто для старых запросов.
  const [rounds, setRounds] = useState<AgentRoundStep[] | null>(null);
  const [expanded, setExpanded] = useState<Set<number>>(new Set());
  // Детальная статистика сессии
  const [stats, setStats] = useState<SessionStats | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const params: Record<string, string> = { limit: String(pageSize), offset: String(page * pageSize) };
      if (fUser) params.user_id = fUser;
      if (fBase) params.base_name = fBase;
      if (fAgent) params.agent = fAgent;
      const r = await api.getSessions(params);
      if (r.ok && r.data) {
        setItems(r.data.items || []);
        setTotal(r.data.total || 0);
      }
    } catch { /* ignore */ }
    setLoading(false);
  }, [fUser, fBase, fAgent, page]);

  useEffect(() => { load(); }, [load]);

  const openDialog = async (id: number) => {
    setDetail(null);
    setRounds(null);
    setStats(null);
    setExpanded(new Set());
    try {
      const [m, r, s] = await Promise.all([
        api.getSessionMessages(id),
        api.getSessionRounds(id),
        api.getSessionStats(id),
      ]);
      if (m.ok && m.data) setDetail(m.data);
      if (r.ok && r.data) setRounds(r.data.steps || []);
      if (s.ok && s.data) setStats(s.data);
    } catch { /* ignore */ }
  };

  const toggleRound = (no: number) => {
    setExpanded(prev => {
      const next = new Set(prev);
      if (next.has(no)) next.delete(no); else next.add(no);
      return next;
    });
  };

  return (
    <>
      <Card>
        <CardBody className="overflow-x-auto">
          <CardTitle right={loading ? <RefreshCw size={14} className="animate-spin text-slate-400" /> : undefined}>
            {t.stats.sessionsTable} ({total})
          </CardTitle>
          {items.length === 0 ? (
            <p className="text-[13px] text-slate-400 dark:text-slate-500 p-4">{t.stats.dialogEmpty}</p>
          ) : (
            <table className="w-full text-[12px]">
              <thead>
                <tr className="text-left text-slate-400 dark:text-slate-500 border-b border-slate-200 dark:border-slate-700">
                  <th className="px-3 py-2">{t.stats.sessionUser}</th>
                  <th className="px-3 py-2">{t.stats.base}</th>
                  <th className="px-3 py-2">{t.stats.agent}</th>
                  <th className="px-3 py-2">{t.stats.sessionTitle}</th>
                  <th className="px-3 py-2 text-right" title="Сообщения (пользователь / ассистент)">
                    <MessageSquare size={12} className="inline mr-1" />Сообщ.
                  </th>
                  <th className="px-3 py-2 text-right" title="Вызовы инструментов">
                    <Wrench size={12} className="inline mr-1" />Инстр.
                  </th>
                  <th className="px-3 py-2">{t.stats.lastMessage}</th>
                </tr>
              </thead>
              <tbody>
                {items.map(s => (
                  <tr key={s.id} onClick={() => openDialog(s.id)}
                    className="border-b border-slate-100 dark:border-slate-800 hover:bg-blue-50/60 dark:hover:bg-blue-950/30 cursor-pointer">
                    <td className="px-3 py-2 font-mono">{s.display_name || s.user_id}</td>
                    <td className="px-3 py-2 font-mono">{s.base_name || '—'}</td>
                    <td className="px-3 py-2 font-mono">{s.agent_name || '—'}</td>
                    <td className="px-3 py-2 max-w-[280px] truncate" title={s.title || ''}>{s.title || '—'}</td>
                    <td className="px-3 py-2 text-right font-mono whitespace-nowrap">
                      {s.message_count}
                      {s.user_message_count != null && s.assistant_message_count != null && (
                        <span className="text-slate-400 dark:text-slate-500 ml-1">
                          ({s.user_message_count}П/{s.assistant_message_count}А)
                        </span>
                      )}
                    </td>
                    <td className="px-3 py-2 text-right font-mono">{s.tool_calls_count ?? '—'}</td>
                    <td className="px-3 py-2 whitespace-nowrap font-mono text-[11px]">
                      {s.last_message_at ? new Date(s.last_message_at).toLocaleString('ru-RU', { day: '2-digit', month: '2-digit', year: '2-digit', hour: '2-digit', minute: '2-digit' }) : '—'}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </CardBody>
      </Card>

      {total > pageSize && (
        <div className="flex items-center justify-between mt-3">
          <Btn variant="ghost" disabled={page === 0} onClick={() => setPage(p => p - 1)} className="!text-xs">← {t.stats.prevPage}</Btn>
          <span className="text-[12px] text-slate-400 dark:text-slate-500">Стр. {page + 1} из {Math.ceil(total / pageSize)}</span>
          <Btn variant="ghost" disabled={(page + 1) * pageSize >= total} onClick={() => setPage(p => p + 1)} className="!text-xs">{t.stats.nextPage} →</Btn>
        </div>
      )}

      {/* Drawer с историей диалога */}
      {detail && (
        <div className="fixed inset-0 z-50 flex justify-end">
          <div className="absolute inset-0 bg-black/40" onClick={() => setDetail(null)} />
          <div className="relative w-full max-w-2xl h-full bg-white dark:bg-slate-900 border-l border-slate-200 dark:border-slate-700 shadow-xl flex flex-col">
            <div className="flex items-start justify-between gap-3 px-5 py-4 border-b border-slate-200 dark:border-slate-700">
              <div className="min-w-0">
                <p className="text-[14px] font-semibold text-slate-800 dark:text-slate-100 truncate">{detail.session.title || `Диалог #${detail.session.id}`}</p>
                <p className="text-[12px] text-slate-500 dark:text-slate-400 mt-0.5 font-mono">
                  {detail.session.display_name || detail.session.user_id} · {detail.session.base_name || '—'} · {detail.session.agent_name || '—'}
                </p>
              </div>
              <IconBtn title="Закрыть" onClick={() => setDetail(null)}><X size={16} /></IconBtn>
            </div>
            <div className="flex-1 overflow-y-auto px-5 py-4 space-y-3">
              {detail.messages.length === 0 ? (
                <p className="text-[13px] text-slate-400 dark:text-slate-500">{t.stats.noMessages}</p>
              ) : detail.messages.map((m, i) => (
                <div key={i} className={`flex ${m.role === 'user' ? 'justify-end' : 'justify-start'}`}>
                  <div className={`max-w-[85%] rounded-xl px-3.5 py-2.5 text-[13px] leading-relaxed ${
                    m.role === 'user'
                      ? 'bg-blue-600 text-white dark:bg-blue-500'
                      : 'bg-slate-100 text-slate-800 dark:bg-slate-800 dark:text-slate-200'
                  }`}>
                    {m.role === 'user' ? (
                      <span>{m.content}</span>
                    ) : (
                      <div className="md-preview"><Markdown>{m.content || ''}</Markdown></div>
                    )}
                  </div>
                </div>
              ))}
            </div>

            {/* Статистика сессии */}
            {stats && (
              <div className="border-t border-slate-200 dark:border-slate-700 px-5 py-3 bg-slate-50/50 dark:bg-slate-800/30">
                <p className="text-[11px] font-semibold uppercase tracking-wide text-slate-400 dark:text-slate-500 mb-2">
                  Статистика сессии
                </p>
                <div className="grid grid-cols-2 gap-3 text-[12px]">
                  {/* Сообщения */}
                  <div className="flex items-center gap-2">
                    <MessageSquare size={14} className="text-blue-500" />
                    <span className="text-slate-600 dark:text-slate-300">
                      Сообщения: <strong>{stats.messages.total}</strong>
                      <span className="text-slate-400 ml-1">({stats.messages.user}П / {stats.messages.assistant}А)</span>
                    </span>
                  </div>
                  {/* Инструменты */}
                  <div className="flex items-center gap-2">
                    <Wrench size={14} className="text-emerald-500" />
                    <span className="text-slate-600 dark:text-slate-300">
                      Вызовы инструментов: <strong>{stats.tools.total_calls}</strong>
                      {stats.tools.total_errors > 0 && (
                        <span className="text-red-500 ml-1">({stats.tools.total_errors} ошибок)</span>
                      )}
                    </span>
                  </div>
                  {/* Токены */}
                  {stats.tokens.total > 0 && (
                    <div className="flex items-center gap-2 col-span-2">
                      <Zap size={14} className="text-purple-500" />
                      <span className="text-slate-600 dark:text-slate-300">
                        Токены: <strong>{stats.tokens.total.toLocaleString()}</strong>
                        <span className="text-slate-400 ml-1">
                          ({stats.tokens.prompt.toLocaleString()} in / {stats.tokens.completion.toLocaleString()} out)
                        </span>
                      </span>
                    </div>
                  )}
                </div>
                {/* Топ инструментов */}
                {stats.tools.by_name.length > 0 && (
                  <div className="mt-3">
                    <p className="text-[11px] font-medium text-slate-500 dark:text-slate-400 mb-1.5">Топ инструментов:</p>
                    <div className="flex flex-wrap gap-1.5">
                      {stats.tools.by_name.slice(0, 8).map(t => (
                        <span key={t.name} className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-white dark:bg-slate-800 border border-slate-200 dark:border-slate-700 text-[11px]">
                          <span className="font-mono text-slate-700 dark:text-slate-300">{t.name}</span>
                          <span className="text-slate-400">×{t.count}</span>
                          {t.error_count > 0 && (
                            <span className="text-red-500 text-[10px]">({t.error_count}ош)</span>
                          )}
                        </span>
                      ))}
                      {stats.tools.by_name.length > 8 && (
                        <span className="text-[11px] text-slate-400 px-2 py-0.5">
                          +{stats.tools.by_name.length - 8} ещё
                        </span>
                      )}
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* Трасс раундов: шаги LLM + вызовы инструментов (agent_rounds) */}
            {rounds && rounds.length > 0 && (
              <div className="border-t border-slate-200 dark:border-slate-700 max-h-[45%] overflow-y-auto px-5 py-3">
                <p className="text-[11px] font-semibold uppercase tracking-wide text-slate-400 dark:text-slate-500 mb-2">
                  {t.stats.roundsTrace} ({rounds.length})
                </p>
                <div className="space-y-1.5">
                  {groupRounds(rounds).map(g => (
                    <div key={g.round_no}>
                      <button onClick={() => toggleRound(g.round_no)}
                        className="w-full flex items-center gap-2 text-left text-[12px] font-mono px-2 py-1.5 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800">
                        {expanded.has(g.round_no) ? <ChevronDown size={13} className="text-slate-400 shrink-0" /> : <ChevronRight size={13} className="text-slate-400 shrink-0" />}
                        <span className="font-semibold text-slate-600 dark:text-slate-300">{t.stats.roundLabel} {g.round_no}</span>
                        <span className="text-slate-400 truncate">
                          {g.steps.filter(s => s.role === 'tool').map(s => s.tool_name).join(', ') || t.stats.roundsNoTools}
                        </span>
                      </button>
                      {expanded.has(g.round_no) && (
                        <div className="ml-4 border-l-2 border-slate-200 dark:border-slate-700 pl-3 py-1 space-y-1.5">
                          {g.steps.map((s, j) => (
                            <div key={j} className={`rounded-md px-2.5 py-2 text-[12px] ${
                              s.is_error
                                ? 'bg-red-50 dark:bg-red-950/40 border border-red-200 dark:border-red-900'
                                : s.role === 'assistant'
                                  ? 'bg-slate-50 dark:bg-slate-800/60'
                                  : 'bg-emerald-50/70 dark:bg-emerald-950/30 border border-emerald-100 dark:border-emerald-900/60'
                            }`}>
                              <div className="flex items-center gap-1.5 mb-1">
                                {s.is_error && <AlertTriangle size={12} className="text-red-500 shrink-0" />}
                                <span className={`font-semibold ${s.role === 'assistant' ? 'text-slate-600 dark:text-slate-300' : 'text-emerald-700 dark:text-emerald-400'}`}>
                                  {s.role === 'assistant' ? t.stats.roundStepLlm : s.tool_name}
                                </span>
                              </div>
                              {s.role === 'tool' && s.tool_args && Object.keys(s.tool_args).length > 0 && (
                                <pre className="text-[11px] font-mono text-slate-500 dark:text-slate-400 whitespace-pre-wrap break-all mb-1 max-h-24 overflow-y-auto">
                                  {JSON.stringify(s.tool_args, null, 1)}
                                </pre>
                              )}
                              <pre className="text-[12px] text-slate-700 dark:text-slate-300 whitespace-pre-wrap break-words max-h-48 overflow-y-auto">{s.content}</pre>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        </div>
      )}
    </>
  );
}

/** Понедельник текущей недели (локальное время) — интервал по умолчанию. */
function currentWeekStart(): string {
  const d = new Date();
  const day = (d.getDay() + 6) % 7; // 0 = понедельник
  d.setDate(d.getDate() - day);
  return d.toISOString().slice(0, 10);
}

function todayStr(): string {
  return new Date().toISOString().slice(0, 10);
}

/** Группировка шагов трасса по номерам раундов (вход — хронологический список). */
function groupRounds(steps: AgentRoundStep[]): { round_no: number; steps: AgentRoundStep[] }[] {
  const out: { round_no: number; steps: AgentRoundStep[] }[] = [];
  for (const s of steps) {
    let g = out[out.length - 1];
    if (!g || g.round_no !== s.round_no) {
      g = { round_no: s.round_no, steps: [] };
      out.push(g);
    }
    g.steps.push(s);
  }
  return out;
}

export default function Stats({ me }: { me: Me | null }) {
  const [tab, setTab] = useState<ViewTab>('requests');
  // Вкладка «Диалоги» ходит в /agent-backend/sessions (секция agent-backend):
  // без неё вкладка только давала бы 403 — не показываем её вовсе.
  const canDialogs = !!me?.sections?.includes('agent-backend');

  // Фильтры
  const [fUser, setFUser] = useState('');
  const [fBase, setFBase] = useState('');
  const [fAgent, setFAgent] = useState('');
  const [fClient, setFClient] = useState('');
  const [fFrom, setFFrom] = useState(currentWeekStart());
  const [fTo, setFTo] = useState(todayStr());

  // Данные для фильтров
  const [userIds, setUserIds] = useState<string[]>([]);
  const [baseNames, setBaseNames] = useState<string[]>([]);
  const [agents, setAgents] = useState<string[]>([]);

  // Результаты
  const [summary, setSummary] = useState<StatsSummary | null>(null);
  const [requests, setRequests] = useState<StatsRequest[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(0);
  const pageSize = 50;
  const [loading, setLoading] = useState(false);

  // Вкладка OpenCode: запросы (промпты) через шлюз :9020.
  const [ocData, setOcData] = useState<OpencodeStatsData | null>(null);
  const [ocTotal, setOcTotal] = useState(0);
  const [ocPage, setOcPage] = useState(0);
  const [ocLoading, setOcLoading] = useState(false);
  // Раскрытые строки таблицы OpenCode (id → true): полный текст промпта.
  const [ocExpanded, setOcExpanded] = useState<Record<number, boolean>>({});

  const loadOpencode = useCallback(async () => {
    setOcLoading(true);
    try {
      const params: Record<string, string> = { from: `${fFrom}T00:00:00`, to: `${fTo}T23:59:59` };
      if (fClient) params.client = fClient;
      if (fBase) params.base = fBase;
      const r = await api.getOpencodeStats({ ...params, limit: String(pageSize), offset: String(ocPage * pageSize) });
      if (r.ok && r.data) {
        setOcData(r.data);
        setOcTotal(r.data.total || 0);
      }
    } catch { /* ignore */ }
    setOcLoading(false);
  }, [fClient, fBase, fFrom, fTo, ocPage]);

  useEffect(() => { if (tab === 'opencode') loadOpencode(); }, [tab, loadOpencode]);

  const loadDistinct = useCallback(async () => {
    try {
      const r = await api.getStatsDistinct();
      if (r.ok && r.data) {
        setUserIds(r.data.user_ids || []);
        setBaseNames(r.data.base_names || []);
        setAgents(r.data.agents || []);
      }
    } catch { /* ignore */ }
  }, []);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const params: Record<string, string> = { from: fFrom, to: `${fTo}T23:59:59` };
      if (fUser) params.user_id = fUser;
      if (fBase) params.base_name = fBase;
      if (fAgent) params.agent = fAgent;

      const [sum, req] = await Promise.all([
        api.getStatsSummary(params),
        api.getStatsRequests({ ...params, limit: String(pageSize), offset: String(page * pageSize) }),
      ]);
      if (sum.ok && sum.data) setSummary(sum.data);
      if (req.ok && req.data) {
        setRequests(req.data.items || []);
        setTotal(req.data.total || 0);
      }
    } catch { /* ignore */ }
    setLoading(false);
  }, [fUser, fBase, fAgent, fFrom, fTo, page]);

  useEffect(() => { loadDistinct(); }, [loadDistinct]);
  useEffect(() => { load(); }, [load]);

  const resetFilters = () => {
    setFUser(''); setFBase(''); setFAgent(''); setFClient('');
    setFFrom(currentWeekStart()); setFTo(todayStr());
    setPage(0); setOcPage(0);
  };

  const statCards = [
    { label: t.stats.totalRequests, value: summary?.total_requests ?? 0, icon: BarChart3, chip: 'bg-blue-50 text-blue-600 dark:bg-blue-950 dark:text-blue-300' },
    { label: t.stats.activeUsers, value: summary?.by_user.length ?? 0, icon: Users, chip: 'bg-emerald-50 text-emerald-600 dark:bg-emerald-950 dark:text-emerald-300' },
    { label: t.stats.avgElapsed, value: `${summary?.avg_elapsed_s ?? 0}s`, icon: Clock, chip: 'bg-amber-50 text-amber-600 dark:bg-amber-950 dark:text-amber-300' },
    { label: t.stats.totalTokens, value: (summary?.total_tokens ?? 0).toLocaleString(), icon: Zap, chip: 'bg-purple-50 text-purple-600 dark:bg-purple-950 dark:text-purple-300' },
  ];

  const isDialogs = tab === 'dialogs';
  const isOpencode = tab === 'opencode';

  const tabOptions: { key: ViewTab; label: string }[] = [
    { key: 'requests', label: t.stats.tabRequests },
    ...(canDialogs ? [{ key: 'dialogs' as ViewTab, label: t.stats.tabDialogs }] : []),
    { key: 'opencode', label: t.stats.tabOpencode },
  ];

  const ocTokensTotal = (ocData?.tokens_in_total ?? 0) + (ocData?.tokens_out_total ?? 0);

  const ocCards = [
    { label: t.stats.opencodeTotal, value: ocData?.total ?? 0, icon: BarChart3, chip: 'bg-blue-50 text-blue-600 dark:bg-blue-950 dark:text-blue-300' },
    { label: t.stats.onecRequests, value: ocData?.by_client.find(c => c.key === 'onec')?.count ?? 0, icon: Database, chip: 'bg-emerald-50 text-emerald-600 dark:bg-emerald-950 dark:text-emerald-300' },
    { label: t.stats.ai1cRequests, value: ocData?.by_client.find(c => c.key === 'ai1c')?.count ?? 0, icon: Bot, chip: 'bg-purple-50 text-purple-600 dark:bg-purple-950 dark:text-purple-300' },
    { label: t.stats.activeUsers, value: new Set((ocData?.items || []).filter(r => r.client === 'onec').map(r => r.user_id).filter(Boolean)).size, icon: Users, chip: 'bg-amber-50 text-amber-600 dark:bg-amber-950 dark:text-amber-300' },
    { label: t.stats.ocTotalTokens, value: ocTokensTotal, icon: Zap, chip: 'bg-sky-50 text-sky-600 dark:bg-sky-950 dark:text-sky-300' },
  ];

  /** Форматирование длительности: мс → «42 с» / «3 мин 12 с». */
  function fmtDuration(ms: number | null): string {
    if (ms == null || ms < 0) return '—';
    const s = Math.round(ms / 1000);
    if (s < 60) return `${s} с`;
    const m = Math.floor(s / 60);
    return `${m} мин ${s % 60} с`;
  }

  function fmtTokens(v: number | null): string {
    if (v == null) return '—';
    return v >= 1000 ? `${(v / 1000).toFixed(1)}k` : String(v);
  }

  return (
    <div>
      <PageHeader title={t.stats.title} right={<Segmented value={tab} onChange={setTab} options={tabOptions} />} />

      {/* Фильтры */}
      <Card className="mb-4">
        <CardBody>
          <div className="flex flex-wrap items-end gap-3">
            {!isOpencode && (
            <div className="w-[160px]">
              <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.filterUser}</label>
              <Select value={fUser} onChange={e => { setFUser(e.target.value); setPage(0); }}>
                <option value="">{t.common.all}</option>
                {userIds.map(u => <option key={u} value={u}>{u}</option>)}
              </Select>
            </div>
            )}
            <div className="w-[160px]">
              <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.filterBase}</label>
              <Select value={fBase} onChange={e => { setFBase(e.target.value); setPage(0); }}>
                <option value="">{t.common.all}</option>
                {baseNames.map(b => <option key={b} value={b}>{b}</option>)}
              </Select>
            </div>
            <div className="w-[160px]">
              <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.filterAgent}</label>
              <Select value={fAgent} onChange={e => { setFAgent(e.target.value); setPage(0); }}>
                <option value="">{t.common.all}</option>
                {agents.map(a => <option key={a} value={a}>{a}</option>)}
              </Select>
            </div>
            {isOpencode && (
              <div className="w-[160px]">
                <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.filterClient}</label>
                <Select value={fClient} onChange={e => { setFClient(e.target.value); setOcPage(0); }}>
                  <option value="">{t.stats.clientAll}</option>
                  <option value="onec">{t.stats.clientOnec}</option>
                  <option value="ai1c">{t.stats.clientAi1c}</option>
                </Select>
              </div>
            )}
            {!isDialogs && (
              <div className="w-[150px]">
                <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.filterFrom}</label>
                <input type="date" value={fFrom} onChange={e => { setFFrom(e.target.value); setPage(0); if (isOpencode) setOcPage(0); }}
                  className="w-full rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900 px-2.5 py-1.5 text-[13px] text-slate-700 dark:text-slate-200" />
              </div>
            )}
            {!isDialogs && (
              <div className="w-[150px]">
                <label className="block text-[12px] font-medium text-slate-500 dark:text-slate-400 mb-1">{t.stats.filterTo}</label>
                <input type="date" value={fTo} onChange={e => { setFTo(e.target.value); setPage(0); if (isOpencode) setOcPage(0); }}
                  className="w-full rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900 px-2.5 py-1.5 text-[13px] text-slate-700 dark:text-slate-200" />
              </div>
            )}
          </div>
          <div className="flex items-center justify-end gap-2 mt-3 pt-3 border-t border-slate-200 dark:border-slate-800">
            <Btn variant="ghost" onClick={resetFilters} className="!text-xs">{t.stats.reset}</Btn>
            <Btn variant="outline" onClick={() => { loadDistinct(); if (isOpencode) loadOpencode(); else load(); }} disabled={loading || ocLoading}>
              <RefreshCw size={13} className={(loading || ocLoading) ? 'animate-spin' : ''} /> {t.common.refresh}
            </Btn>
            <Btn variant="primary" onClick={() => { if (isOpencode) loadOpencode(); else load(); }} disabled={loading || ocLoading}>
              {t.stats.apply}
            </Btn>
          </div>
        </CardBody>
      </Card>

      {isOpencode ? (
        <>
          {/* Сводные карточки */}
          <div className="grid grid-cols-2 lg:grid-cols-5 gap-3 mb-4">
            {ocCards.map(c => (
              <Card key={c.label}>
                <CardBody className="flex items-center gap-3">
                  <div className={`p-2.5 rounded-lg ${c.chip}`}><c.icon size={20} /></div>
                  <div className="min-w-0">
                    <p className="text-[11px] text-slate-400 dark:text-slate-500 uppercase tracking-wide">{c.label}</p>
                    <p className="text-xl font-semibold text-slate-800 dark:text-slate-100">{typeof c.value === 'number' && c.value >= 1000 ? c.value.toLocaleString() : c.value}</p>
                  </div>
                </CardBody>
              </Card>
            ))}
          </div>

          {/* Мини-таблицы: по клиентам / базам / серверам */}
          {ocData && (ocData.by_client.length > 0 || ocData.by_base.length > 0 || ocData.by_server.length > 0) && (
            <div className="grid grid-cols-1 lg:grid-cols-3 gap-3 mb-4">
              <Card>
                <CardBody>
                  <CardTitle>{t.stats.byClient}</CardTitle>
                  <table className="w-full text-[12px]">
                    <thead><tr className="text-left text-slate-400 dark:text-slate-500">
                      <th className="pb-1">{t.stats.clientCol}</th><th className="pb-1 text-right">Запросов</th>
                    </tr></thead>
                    <tbody>
                      {ocData.by_client.map(r => (
                        <tr key={r.key} className="border-t border-slate-100 dark:border-slate-800">
                          <td className="py-1">
                            <Badge tone={r.key === 'onec' ? 'blue' : r.key === 'ai1c' ? 'purple' : 'neutral'}>
                              {r.key === 'onec' ? t.stats.clientOnec : r.key === 'ai1c' ? t.stats.clientAi1c : r.key || '—'}
                            </Badge>
                          </td>
                          <td className="py-1 text-right">{r.count}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </CardBody>
              </Card>
              <Card>
                <CardBody>
                  <CardTitle>{t.stats.byBase}</CardTitle>
                  <table className="w-full text-[12px]">
                    <thead><tr className="text-left text-slate-400 dark:text-slate-500">
                      <th className="pb-1">{t.stats.base}</th><th className="pb-1 text-right">Запросов</th>
                    </tr></thead>
                    <tbody>
                      {ocData.by_base.slice(0, 8).map(r => (
                        <tr key={r.key || '(—)'} className="border-t border-slate-100 dark:border-slate-800">
                          <td className="py-1 font-mono flex items-center gap-1"><Database size={12} className="text-slate-400" />{r.key || '—'}</td>
                          <td className="py-1 text-right">{r.count}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </CardBody>
              </Card>
              <Card>
                <CardBody>
                  <CardTitle>{t.stats.byServer}</CardTitle>
                  <table className="w-full text-[12px]">
                    <thead><tr className="text-left text-slate-400 dark:text-slate-500">
                      <th className="pb-1">{t.stats.serverCol}</th><th className="pb-1 text-right">Запросов</th>
                    </tr></thead>
                    <tbody>
                      {ocData.by_server.slice(0, 8).map(r => (
                        <tr key={r.key || '(—)'} className="border-t border-slate-100 dark:border-slate-800">
                          <td className="py-1 font-mono flex items-center gap-1"><Terminal size={12} className="text-slate-400" />{r.key || '—'}</td>
                          <td className="py-1 text-right">{r.count}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </CardBody>
              </Card>
              {ocData.by_agent.length > 0 && (
                <Card>
                  <CardBody>
                    <CardTitle>{t.stats.byAgent}</CardTitle>
                    <table className="w-full text-[12px]">
                      <thead><tr className="text-left text-slate-400 dark:text-slate-500">
                        <th className="pb-1">{t.stats.agentCol}</th><th className="pb-1 text-right">Запросов</th>
                      </tr></thead>
                      <tbody>
                        {ocData.by_agent.slice(0, 8).map(r => (
                          <tr key={r.key || '(—)'} className="border-t border-slate-100 dark:border-slate-800">
                            <td className="py-1 font-mono flex items-center gap-1"><Bot size={12} className="text-slate-400" />{r.key || '—'}</td>
                            <td className="py-1 text-right">{r.count}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </CardBody>
                </Card>
              )}
            </div>
          )}

          {/* Таблица запросов */}
          <Card>
            <CardBody className="overflow-x-auto">
              <CardTitle right={ocLoading ? <RefreshCw size={14} className="animate-spin text-slate-400" /> : undefined}>
                {t.stats.requestsTable} ({ocTotal})
              </CardTitle>
              {(ocData?.items.length ?? 0) === 0 ? (
                <p className="text-[13px] text-slate-400 dark:text-slate-500 p-4">{t.stats.noData}</p>
              ) : (
                <table className="w-full text-[12px]">
                  <thead>
                    <tr className="text-left text-slate-400 dark:text-slate-500 border-b border-slate-200 dark:border-slate-700">
                      <th className="px-3 py-2">{t.stats.time}</th>
                      <th className="px-3 py-2">{t.stats.filterClient}</th>
                      <th className="px-3 py-2">{t.stats.user}</th>
                      <th className="px-3 py-2">{t.stats.base}</th>
                      <th className="px-3 py-2">{t.stats.serverCol}</th>
                      <th className="px-3 py-2">{t.stats.agentCol}</th>
                      <th className="px-3 py-2">{t.stats.pathCol}</th>
                      <th className="px-3 py-2">{t.stats.promptCol}</th>
                      <th className="px-3 py-2 text-right">{t.stats.tokensCol}</th>
                      <th className="px-3 py-2 text-right">{t.stats.timeCol}</th>
                      <th className="px-3 py-2">{t.stats.status}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {(ocData?.items || []).map(r => {
                      const expanded = !!ocExpanded[r.id];
                      return (
                        <Fragment key={r.id}>
                          <tr
                            className="border-b border-slate-100 dark:border-slate-800 hover:bg-slate-50 dark:hover:bg-slate-800/50 cursor-pointer"
                            onClick={() => r.prompt && setOcExpanded(p => ({ ...p, [r.id]: !p[r.id] }))}
                          >
                            <td className="px-3 py-2 whitespace-nowrap font-mono text-[11px]">
                              {r.ts ? new Date(r.ts).toLocaleString('ru-RU', { day: '2-digit', month: '2-digit', year: '2-digit', hour: '2-digit', minute: '2-digit' }) : '—'}
                            </td>
                            <td className="px-3 py-2">
                              <Badge tone={r.client === 'onec' ? 'blue' : 'purple'}>
                                {r.client === 'onec' ? t.stats.clientOnec : t.stats.clientAi1c}
                              </Badge>
                            </td>
                            <td className="px-3 py-2 font-mono">{r.user_id || '—'}</td>
                            <td className="px-3 py-2 font-mono">{r.base || '—'}</td>
                            <td className="px-3 py-2 font-mono">{r.server}</td>
                            <td className="px-3 py-2 font-mono">{r.agent || '—'}</td>
                            <td className="px-3 py-2 font-mono text-[11px] max-w-[140px] truncate" title={r.path}>{r.path}</td>
                            <td className="px-3 py-2">
                              {r.prompt ? (
                                <button
                                  type="button"
                                  className={`text-left text-[12px] max-w-[320px] truncate ${expanded ? 'text-slate-800 dark:text-slate-100' : 'text-slate-500 dark:text-slate-400 hover:text-slate-700 dark:hover:text-slate-200'}`}
                                  title={expanded ? t.stats.hidePrompt : t.stats.showPrompt}
                                >
                                  {r.prompt}
                                </button>
                              ) : (
                                <span className="text-slate-400 dark:text-slate-500">—</span>
                              )}
                            </td>
                            <td className="px-3 py-2 text-right font-mono whitespace-nowrap" title={r.tokens_in != null ? `in: ${r.tokens_in.toLocaleString()} / out: ${r.tokens_out?.toLocaleString() ?? '—'}` : undefined}>
                              {r.tokens_in != null || r.tokens_out != null ? `${fmtTokens(r.tokens_in)} / ${fmtTokens(r.tokens_out)}` : '—'}
                            </td>
                            <td className="px-3 py-2 text-right font-mono whitespace-nowrap">{fmtDuration(r.duration_ms)}</td>
                            <td className="px-3 py-2">
                              <Badge tone={r.status >= 200 && r.status < 400 ? 'green' : 'red'}>{r.status}</Badge>
                            </td>
                          </tr>
                          {expanded && r.prompt && (
                            <tr className="border-b border-slate-100 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-950/40">
                              <td colSpan={10} className="px-3 py-2">
                                <pre className="whitespace-pre-wrap break-words font-mono text-[12px] leading-relaxed text-slate-700 dark:text-slate-200 max-h-64 overflow-y-auto">{r.prompt}</pre>
                              </td>
                            </tr>
                          )}
                        </Fragment>
                      );
                    })}
                  </tbody>
                </table>
              )}
            </CardBody>
          </Card>

          {/* Пагинация */}
          {ocTotal > pageSize && (
            <div className="flex items-center justify-between mt-3">
              <Btn variant="ghost" disabled={ocPage === 0} onClick={() => setOcPage(p => p - 1)} className="!text-xs">← {t.stats.prevPage}</Btn>
              <span className="text-[12px] text-slate-400 dark:text-slate-500">Стр. {ocPage + 1} из {Math.ceil(ocTotal / pageSize)}</span>
              <Btn variant="ghost" disabled={(ocPage + 1) * pageSize >= ocTotal} onClick={() => setOcPage(p => p + 1)} className="!text-xs">{t.stats.nextPage} →</Btn>
            </div>
          )}
        </>
      ) : isDialogs ? (
        <DialogsView fUser={fUser} fBase={fBase} fAgent={fAgent} />
      ) : (
        <>
      {/* Сводные карточки */}
      <div className="grid grid-cols-2 lg:grid-cols-4 gap-3 mb-4">
        {statCards.map(c => (
          <Card key={c.label}>
            <CardBody className="flex items-center gap-3">
              <div className={`p-2.5 rounded-lg ${c.chip}`}><c.icon size={20} /></div>
              <div className="min-w-0">
                <p className="text-[11px] text-slate-400 dark:text-slate-500 uppercase tracking-wide">{c.label}</p>
                <p className="text-xl font-semibold text-slate-800 dark:text-slate-100">{c.value}</p>
              </div>
            </CardBody>
          </Card>
        ))}
      </div>

      {/* Мини-таблицы: по пользователям / базам / агентам */}
      {summary && (summary.by_user.length > 0 || summary.by_base.length > 0 || summary.by_agent.length > 0) && (
        <div className="grid grid-cols-1 lg:grid-cols-3 gap-3 mb-4">
          <Card>
            <CardBody>
              <CardTitle>{t.stats.byUser}</CardTitle>
              <table className="w-full text-[12px]">
                <thead><tr className="text-left text-slate-400 dark:text-slate-500">
                  <th className="pb-1">{t.stats.user}</th><th className="pb-1 text-right">Запросов</th><th className="pb-1 text-right">Токенов</th>
                </tr></thead>
                <tbody>
                  {summary.by_user.slice(0, 8).map(r => (
                    <tr key={r.user_id} className="border-t border-slate-100 dark:border-slate-800">
                      <td className="py-1 font-mono">{r.user_id}</td>
                      <td className="py-1 text-right">{r.count}</td>
                      <td className="py-1 text-right">{r.tokens.toLocaleString()}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </CardBody>
          </Card>
          <Card>
            <CardBody>
              <CardTitle>{t.stats.byBase}</CardTitle>
              <table className="w-full text-[12px]">
                <thead><tr className="text-left text-slate-400 dark:text-slate-500">
                  <th className="pb-1">{t.stats.base}</th><th className="pb-1 text-right">Запросов</th>
                </tr></thead>
                <tbody>
                  {summary.by_base.slice(0, 8).map(r => (
                    <tr key={r.base_name} className="border-t border-slate-100 dark:border-slate-800">
                      <td className="py-1 font-mono flex items-center gap-1"><Database size={12} className="text-slate-400" />{r.base_name}</td>
                      <td className="py-1 text-right">{r.count}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </CardBody>
          </Card>
          <Card>
            <CardBody>
              <CardTitle>{t.stats.byAgent}</CardTitle>
              <table className="w-full text-[12px]">
                <thead><tr className="text-left text-slate-400 dark:text-slate-500">
                  <th className="pb-1">{t.stats.agent}</th><th className="pb-1 text-right">Запросов</th>
                </tr></thead>
                <tbody>
                  {summary.by_agent.slice(0, 8).map(r => (
                    <tr key={r.agent} className="border-t border-slate-100 dark:border-slate-800">
                      <td className="py-1 font-mono flex items-center gap-1"><Bot size={12} className="text-slate-400" />{r.agent}</td>
                      <td className="py-1 text-right">{r.count}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </CardBody>
          </Card>
        </div>
      )}

      {/* Таблица запросов */}
      <Card>
        <CardBody className="overflow-x-auto">
          <CardTitle>{t.stats.requestsTable} ({total})</CardTitle>
          <div className="overflow-x-auto -mx-4 px-4">
          {requests.length === 0 ? (
            <p className="text-[13px] text-slate-400 dark:text-slate-500 p-4">{t.stats.noData}</p>
          ) : (
            <table className="w-full text-[12px]">
              <thead>
                <tr className="text-left text-slate-400 dark:text-slate-500 border-b border-slate-200 dark:border-slate-700">
                  <th className="px-3 py-2">{t.stats.time}</th>
                  <th className="px-3 py-2">{t.stats.user}</th>
                  <th className="px-3 py-2">{t.stats.base}</th>
                  <th className="px-3 py-2">{t.stats.agent}</th>
                  <th className="px-3 py-2">{t.stats.model}</th>
                  <th className="px-3 py-2">{t.stats.question}</th>
                  <th className="px-3 py-2">{t.stats.status}</th>
                  <th className="px-3 py-2 text-right">{t.stats.tokens}</th>
                  <th className="px-3 py-2 text-right">{t.stats.elapsed}</th>
                </tr>
              </thead>
              <tbody>
                {requests.map(r => (
                  <tr key={r.id} className="border-b border-slate-100 dark:border-slate-800 hover:bg-slate-50 dark:hover:bg-slate-800/50">
                    <td className="px-3 py-2 whitespace-nowrap font-mono text-[11px]">
                      {r.created_at ? new Date(r.created_at).toLocaleString('ru-RU', { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' }) : '—'}
                    </td>
                    <td className="px-3 py-2 font-mono">{r.user_id}</td>
                    <td className="px-3 py-2 font-mono">{r.base_name || '—'}</td>
                    <td className="px-3 py-2 font-mono">{r.agent || '—'}</td>
                    <td className="px-3 py-2 font-mono text-[11px] max-w-[140px] truncate" title={r.model || ''}>{r.model || '—'}</td>
                    <td className="px-3 py-2 max-w-[200px] truncate" title={r.question}>{r.question}</td>
                    <td className="px-3 py-2">
                      <Badge tone={r.status === 'ok' ? 'green' : 'red'}>{r.status}</Badge>
                    </td>
                    <td className="px-3 py-2 text-right font-mono">{r.total_tokens.toLocaleString()}</td>
                    <td className="px-3 py-2 text-right font-mono">{r.elapsed_s}s</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          </div>
        </CardBody>
      </Card>

      {/* Пагинация */}
      {total > pageSize && (
        <div className="flex items-center justify-between mt-3">
          <Btn variant="ghost" disabled={page === 0} onClick={() => setPage(p => p - 1)} className="!text-xs">
            ← {t.stats.prevPage}
          </Btn>
          <span className="text-[12px] text-slate-400 dark:text-slate-500">
            Стр. {page + 1} из {Math.ceil(total / pageSize)}
          </span>
          <Btn variant="ghost" disabled={(page + 1) * pageSize >= total} onClick={() => setPage(p => p + 1)} className="!text-xs">
            {t.stats.nextPage} →
          </Btn>
        </div>
      )}
        </>
      )}
    </div>
  );
}
