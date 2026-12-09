import { useCallback, useEffect, useState } from 'react';
import { Plus, Pencil, Trash2, RefreshCw } from 'lucide-react';
import { api, type GatewayAgent } from '../api/client';
import { t } from '../i18n';
import { PageHeader, Badge, Btn, Modal, TextInput } from '../components/ui';

export default function Agents() {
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

  useEffect(() => { load(); }, [load]);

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

  return (
    <div>
      <PageHeader title={t.nav.agents} hint={t.agents.hint} />

      {error && (
        <div className="mb-4 p-3 rounded-lg bg-red-50 dark:bg-red-950/30 text-red-700 dark:text-red-300 text-sm">
          {error}
          <button onClick={() => setError(null)} className="ml-2 underline">×</button>
        </div>
      )}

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
    </div>
  );
}