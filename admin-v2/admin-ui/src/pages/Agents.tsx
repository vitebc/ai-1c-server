import { useCallback, useEffect, useState } from 'react';
import { Plus, Pencil, Trash2, RefreshCw, Shield, KeyRound, Search } from 'lucide-react';
import { api, type GatewayAgent, type AgentAccessRecord, type OnecUser } from '../api/client';
import { t } from '../i18n';
import { PageHeader, Badge, Btn, Modal, TextInput, Segmented } from '../components/ui';

type Tab = 'agents' | 'access';

export default function Agents() {
  const [tab, setTab] = useState<Tab>('agents');
  const [agents, setAgents] = useState<GatewayAgent[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Edit/create modal state
  const [editing, setEditing] = useState<GatewayAgent | null>(null);
  const [creating, setCreating] = useState(false);
  const [formName, setFormName] = useState('');
  const [formTitle, setFormTitle] = useState('');
  const [formBody, setFormBody] = useState('');
  const [formMode, setFormMode] = useState('');
  const [formModel, setFormModel] = useState('');
  const [saving, setSaving] = useState(false);

  // Access tab state
  const [users, setUsers] = useState<OnecUser[]>([]);
  const [accessRecords, setAccessRecords] = useState<AgentAccessRecord[]>([]);
  const [loadingAccess, setLoadingAccess] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [editingAccess, setEditingAccess] = useState<string | null>(null);
  const [selectedAgents, setSelectedAgents] = useState<Set<string>>(new Set());
  // Поиск по списку пользователей вкладки «Доступ»: подстрока по логину и базе.
  const [userQuery, setUserQuery] = useState('');

  const filteredUsers = users.filter(u => {
    const q = userQuery.trim().toLowerCase();
    if (!q) return true;
    return u.username.toLowerCase().includes(q) || (u.source_base || '').toLowerCase().includes(q);
  });

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await api.getGatewayAgents();
      setAgents(res.data || []);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  const loadAccess = useCallback(async () => {
    setLoadingAccess(true);
    setError(null);
    try {
      const [usersRes, accessRes] = await Promise.all([
        api.getOnecUsers(),
        api.getAgentAccess(),
      ]);
      setUsers(usersRes.users || []);
      setAccessRecords(accessRes.records || []);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoadingAccess(false);
    }
  }, []);

  useEffect(() => { load(); }, [load]);
  useEffect(() => { if (tab === 'access') loadAccess(); }, [tab, loadAccess]);

  function openCreate() {
    setCreating(true);
    setEditing(null);
    setFormName('');
    setFormTitle('');
    setFormBody('');
    setFormMode('');
    setFormModel('');
  }

  function openEdit(a: GatewayAgent) {
    setCreating(false);
    setEditing(a);
    setFormName(a.name);
    setFormTitle(a.title || '');
    setFormBody('');
    setFormMode(a.mode || '');
    setFormModel(a.model || '');
  }

  function closeModal() {
    setCreating(false);
    setEditing(null);
  }

  async function handleSave() {
    const serverId = editing?.server_id;
    if (!serverId) return;
    setSaving(true);
    try {
      // Build frontmatter from fields
      const fmParts: string[] = [];
      if (formTitle) fmParts.push(`title: "${formTitle}"`);
      if (formMode) fmParts.push(`mode: ${formMode}`);
      if (formModel) fmParts.push(`model: ${formModel}`);
      const frontmatter = fmParts.length ? fmParts.join('\n') : undefined;

      await api.putOpencodeAgent(serverId, {
        name: formName || editing?.name,
        frontmatter,
        body: formBody,
      });
      closeModal();
      load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  }

  async function handleDelete(a: GatewayAgent) {
    if (!confirm(t.agents.deleteConfirm(a.name))) return;
    try {
      await api.deleteOpencodeAgent(a.server_id, a.name);
      load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  // ─── Access tab handlers ───────────────────────────────────────────
  async function handleSyncUsers() {
    setSyncing(true);
    setError(null);
    try {
      const res = await api.syncOnecUsers();
      if (res.errors.length > 0) {
        setError(t.access.syncErrors(res.errors));
      } else {
        alert(t.access.syncSuccess(res.new_users_added));
      }
      loadAccess();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSyncing(false);
    }
  }

  function openEditAccess(userLogin: string) {
    setEditingAccess(userLogin);
    const record = accessRecords.find(r => r.user_login === userLogin);
    if (record?.agents) {
      setSelectedAgents(new Set(record.agents.map(a => `${a.server_id}:${a.agent}`)));
    } else {
      // No record = all agents allowed, select all
      setSelectedAgents(new Set(agents.map(a => `${a.server_id}:${a.name}`)));
    }
  }

  function toggleAgent(serverId: string, agentName: string) {
    const key = `${serverId}:${agentName}`;
    setSelectedAgents(prev => {
      const next = new Set(prev);
      if (next.has(key)) {
        next.delete(key);
      } else {
        next.add(key);
      }
      return next;
    });
  }

  async function handleSaveAccess() {
    if (!editingAccess) return;
    try {
      const agentsList = Array.from(selectedAgents).map(key => {
        const [server_id, agent] = key.split(':');
        return { server_id, agent };
      });
      await api.putAgentAccess(editingAccess, agentsList);
      setEditingAccess(null);
      loadAccess();
      alert(t.access.accessSaved);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  async function handleResetAccess(userLogin: string) {
    if (!confirm(t.access.confirmReset(userLogin))) return;
    try {
      await api.deleteAgentAccess(userLogin);
      loadAccess();
      alert(t.access.accessReset);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  function getAccessForUser(userLogin: string): AgentAccessRecord | undefined {
    return accessRecords.find(r => r.user_login === userLogin);
  }

  return (
    <div>
      <PageHeader 
        title={t.nav.agents} 
        hint={tab === 'agents' ? t.agents.hint : t.access.hint}
        right={
          <Segmented
            value={tab}
            onChange={setTab}
            options={[
              { key: 'agents', label: t.access.tabAgents },
              { key: 'access', label: t.access.tabAccess },
            ]}
          />
        }
      />

      {error && (
        <div className="mb-4 p-3 rounded-lg bg-red-50 dark:bg-red-950/30 text-red-700 dark:text-red-300 text-sm">
          {error}
          <button onClick={() => setError(null)} className="ml-2 underline">×</button>
        </div>
      )}

      {tab === 'agents' && (
        <>
          <div className="flex items-center gap-2 mb-4">
            <Btn onClick={openCreate}><Plus size={14} /> {t.agents.newAgent}</Btn>
            <Btn variant="outline" onClick={load}><RefreshCw size={14} /> {t.common.refresh}</Btn>
          </div>

          {loading ? (
            <p className="text-sm text-slate-500">{t.common.loading}</p>
          ) : agents.length === 0 ? (
            <p className="text-sm text-slate-500">{t.agents.noAgents}</p>
          ) : (
            <div className="overflow-x-auto border border-slate-200 dark:border-slate-800 rounded-lg">
              <table className="w-full text-sm">
                <thead>
                  <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900/50">
                    <th className="text-left px-3 py-2 font-medium text-slate-600 dark:text-slate-400">{t.agents.name}</th>
                    <th className="text-left px-3 py-2 font-medium text-slate-600 dark:text-slate-400">{t.agents.server}</th>
                    <th className="text-left px-3 py-2 font-medium text-slate-600 dark:text-slate-400">{t.agents.mode}</th>
                    <th className="text-left px-3 py-2 font-medium text-slate-600 dark:text-slate-400">{t.agents.model}</th>
                    <th className="px-3 py-2 w-24"></th>
                  </tr>
                </thead>
                <tbody>
                  {agents.map((a, i) => (
                    <tr key={`${a.server_id}-${a.name}-${i}`} className="border-b border-slate-100 dark:border-slate-800/50 last:border-0 hover:bg-slate-50 dark:hover:bg-slate-800/30">
                      <td className="px-3 py-2 font-mono text-[13px]">{a.name}</td>
                      <td className="px-3 py-2">
                        <Badge tone="blue">{a.server_title || a.server}</Badge>
                      </td>
                      <td className="px-3 py-2 text-slate-600 dark:text-slate-400">{a.mode || '—'}</td>
                      <td className="px-3 py-2 text-slate-600 dark:text-slate-400 truncate max-w-[200px]">{a.model || '—'}</td>
                      <td className="px-3 py-2">
                        <div className="flex gap-1 justify-end">
                          <button onClick={() => openEdit(a)} className="p-1.5 rounded hover:bg-slate-200 dark:hover:bg-slate-700 text-slate-500 cursor-pointer" title={t.common.edit}>
                            <Pencil size={14} />
                          </button>
                          <button onClick={() => handleDelete(a)} className="p-1.5 rounded hover:bg-red-100 dark:hover:bg-red-900/30 text-red-500 cursor-pointer" title={t.common.delete}>
                            <Trash2 size={14} />
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}

      {tab === 'access' && (
        <>
          <div className="flex items-center gap-2 mb-4">
            <Btn onClick={handleSyncUsers} disabled={syncing}>
              <RefreshCw size={14} className={syncing ? 'animate-spin' : ''} /> 
              {syncing ? t.access.syncing : t.access.syncUsers}
            </Btn>
            <Btn variant="outline" onClick={loadAccess}><RefreshCw size={14} /> {t.common.refresh}</Btn>
            <div className="relative ml-auto">
              <Search size={14} className="absolute left-2.5 top-1/2 -translate-y-1/2 text-slate-400 pointer-events-none" />
              <TextInput
                value={userQuery}
                onChange={e => setUserQuery(e.target.value)}
                placeholder="Поиск: логин или база…"
                className="pl-8 w-[240px] text-xs"
              />
            </div>
            <span className="text-xs text-slate-500 whitespace-nowrap">
              {userQuery.trim() ? `${filteredUsers.length} из ${users.length}` : `Всего: ${users.length}`}
            </span>
          </div>

          {loadingAccess ? (
            <p className="text-sm text-slate-500">{t.common.loading}</p>
          ) : users.length === 0 ? (
            <p className="text-sm text-slate-500">{t.access.noUsers}</p>
          ) : filteredUsers.length === 0 ? (
            <p className="text-sm text-slate-500">Ничего не найдено по запросу «{userQuery.trim()}»</p>
          ) : (
            <div className="overflow-x-auto border border-slate-200 dark:border-slate-800 rounded-lg">
              <table className="w-full text-sm">
                <thead>
                  <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900/50">
                    <th className="text-left px-3 py-2 font-medium text-slate-600 dark:text-slate-400">{t.access.user}</th>
                    <th className="text-left px-3 py-2 font-medium text-slate-600 dark:text-slate-400">{t.access.base}</th>
                    <th className="text-left px-3 py-2 font-medium text-slate-600 dark:text-slate-400">{t.access.allowedAgents}</th>
                    <th className="px-3 py-2 w-32"></th>
                  </tr>
                </thead>
                <tbody>
                  {filteredUsers.map(u => {
                    const record = getAccessForUser(u.username);
                    const isAllAllowed = !record?.agents;
                    const agentCount = record?.agents?.length || 0;
                    
                    return (
                      <tr key={u.id} className="border-b border-slate-100 dark:border-slate-800/50 last:border-0 hover:bg-slate-50 dark:hover:bg-slate-800/30">
                        <td className="px-3 py-2 font-mono text-[13px]">{u.username}</td>
                        <td className="px-3 py-2">
                          <Badge tone="blue">{u.source_base}</Badge>
                        </td>
                        <td className="px-3 py-2">
                          {isAllAllowed ? (
                            <span className="inline-flex items-center gap-1 text-emerald-600 dark:text-emerald-400">
                              <Shield size={14} /> {t.access.allAgents}
                            </span>
                          ) : agentCount === 0 ? (
                            <span className="inline-flex items-center gap-1 text-red-600 dark:text-red-400">
                              <Shield size={14} /> {t.access.noAgentsAllowed}
                            </span>
                          ) : (
                            <span className="inline-flex items-center gap-1 text-amber-600 dark:text-amber-400">
                              <KeyRound size={14} /> {agentCount} agents
                            </span>
                          )}
                        </td>
                        <td className="px-3 py-2">
                          <div className="flex gap-1 justify-end">
                            <button 
                              onClick={() => openEditAccess(u.username)} 
                              className="p-1.5 rounded hover:bg-slate-200 dark:hover:bg-slate-700 text-slate-500 cursor-pointer" 
                              title={t.access.editAccess}
                            >
                              <Pencil size={14} />
                            </button>
                            {!isAllAllowed && (
                              <button 
                                onClick={() => handleResetAccess(u.username)} 
                                className="p-1.5 rounded hover:bg-red-100 dark:hover:bg-red-900/30 text-red-500 cursor-pointer" 
                                title={t.access.resetAccess}
                              >
                                <Trash2 size={14} />
                              </button>
                            )}
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}

      {/* Edit modal */}
      {editing && (
        <Modal title={t.agents.editAgent} onClose={closeModal}>
          <div className="space-y-3">
            <div>
              <label className="block text-xs font-medium text-slate-600 dark:text-slate-400 mb-1">{t.agents.agentName}</label>
              <TextInput value={formName} onChange={e => setFormName(e.target.value)} disabled />
            </div>
            <div>
              <label className="block text-xs font-medium text-slate-600 dark:text-slate-400 mb-1">{t.agents.title}</label>
              <TextInput value={formTitle} onChange={e => setFormTitle(e.target.value)} />
            </div>
            <div>
              <label className="block text-xs font-medium text-slate-600 dark:text-slate-400 mb-1">{t.agents.mode}</label>
              <TextInput value={formMode} onChange={e => setFormMode(e.target.value)} placeholder="primary / subagent" />
            </div>
            <div>
              <label className="block text-xs font-medium text-slate-600 dark:text-slate-400 mb-1">{t.agents.model}</label>
              <TextInput value={formModel} onChange={e => setFormModel(e.target.value)} placeholder="provider/model" />
            </div>
            <div>
              <label className="block text-xs font-medium text-slate-600 dark:text-slate-400 mb-1">{t.agents.body}</label>
              <textarea
                value={formBody}
                onChange={e => setFormBody(e.target.value)}
                className="w-full h-40 p-2 text-sm font-mono border border-slate-300 dark:border-slate-700 rounded-lg bg-white dark:bg-slate-900 text-slate-900 dark:text-slate-100 resize-y"
              />
            </div>
            <div className="flex gap-2 justify-end pt-2">
              <Btn variant="outline" onClick={closeModal}>{t.common.cancel}</Btn>
              <Btn onClick={handleSave} disabled={saving || !formBody.trim()}>
                {saving ? t.common.saving : t.common.save}
              </Btn>
            </div>
          </div>
        </Modal>
      )}

      {/* Create modal */}
      {creating && (
        <Modal title={t.agents.newAgent} onClose={closeModal}>
          <div className="space-y-3">
            <p className="text-xs text-slate-500">{t.agents.hint}</p>
            <p className="text-sm text-slate-600 dark:text-slate-400">
              Для создания нового агента используйте вкладку OpenCode → сервер → Агенты.
            </p>
            <div className="flex justify-end">
              <Btn variant="outline" onClick={closeModal}>{t.common.close}</Btn>
            </div>
          </div>
        </Modal>
      )}

      {/* Access edit modal */}
      {editingAccess && (
        <Modal title={t.access.editAccess} onClose={() => setEditingAccess(null)}>
          <div className="space-y-3">
            <p className="text-xs text-slate-500">{t.access.selectAgents}</p>
            <div className="max-h-96 overflow-y-auto space-y-2">
              {agents.length === 0 ? (
                <p className="text-sm text-slate-500">{t.agents.noAgents}</p>
              ) : (
                agents.map((a, i) => {
                  const key = `${a.server_id}:${a.name}`;
                  const isSelected = selectedAgents.has(key);
                  return (
                    <label 
                      key={`${key}-${i}`} 
                      className="flex items-center gap-2 p-2 rounded-lg hover:bg-slate-50 dark:hover:bg-slate-800/50 cursor-pointer"
                    >
                      <input
                        type="checkbox"
                        checked={isSelected}
                        onChange={() => toggleAgent(a.server_id, a.name)}
                        className="rounded border-slate-300 dark:border-slate-600"
                      />
                      <div className="flex-1 min-w-0">
                        <div className="text-sm font-medium text-slate-800 dark:text-slate-200">{a.name}</div>
                        <div className="text-xs text-slate-500 dark:text-slate-400">{a.server_title || a.server}</div>
                      </div>
                    </label>
                  );
                })
              )}
            </div>
            <div className="flex gap-2 justify-end pt-2">
              <Btn variant="outline" onClick={() => setEditingAccess(null)}>{t.common.cancel}</Btn>
              <Btn onClick={handleSaveAccess}>{t.access.saveAccess}</Btn>
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}