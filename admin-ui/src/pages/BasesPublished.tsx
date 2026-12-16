import { useCallback, useEffect, useState } from 'react';
import { Plus, Pencil, Trash2, Power, Check, X, RefreshCw, Eraser, Search } from 'lucide-react';
import { api } from '../api/client';
import { t } from '../i18n';
import { errText } from '../errors';
import type { BasePublished, OnecUser } from '../types';
import { PageHeader, Btn, IconBtn, Badge, TableShell, Th, Td, Row, TextInput, Alert, Confirm } from '../components/ui';

// Базы 1С (публикации) — отдельный реестр веб-публикаций баз.
// Не связан с мапой bases.conf и search-мапой (раздел «Базы 1С»).

type Tab = 'bases' | 'users';

export default function BasesPublished() {
  const [tab, setTab] = useState<Tab>('bases');
  const [items, setItems] = useState<BasePublished[]>([]);
  const [msg, setMsg] = useState('');
  const [err, setErr] = useState('');
  const [newName, setNewName] = useState('');
  const [newTitle, setNewTitle] = useState('');
  const [newUrl, setNewUrl] = useState('');
  const [editing, setEditing] = useState<BasePublished | null>(null);
  const [delItem, setDelItem] = useState<BasePublished | null>(null);

  // Users tab state
  const [users, setUsers] = useState<OnecUser[]>([]);
  const [syncing, setSyncing] = useState(false);
  const [delUser, setDelUser] = useState<OnecUser | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);
  const [userQuery, setUserQuery] = useState('');

  // Клиентский фильтр списка пользователей: подстрока по логину и базе-источнику.
  const filteredUsers = users.filter(u => {
    const q = userQuery.trim().toLowerCase();
    if (!q) return true;
    return u.username.toLowerCase().includes(q) || (u.source_base || '').toLowerCase().includes(q);
  });

  const load = useCallback(async () => {
    try {
      setItems(await api.getBasesPublished());
    } catch (e) {
      setErr(errText(e, 'Ошибка загрузки'));
    }
  }, []);

  const loadUsers = useCallback(async () => {
    try {
      setUsers(await api.getOnecUsers());
    } catch (e) {
      setErr(errText(e, 'Ошибка загрузки пользователей'));
    }
  }, []);

  useEffect(() => { load(); }, [load]);
  useEffect(() => { if (tab === 'users') loadUsers(); }, [tab, loadUsers]);

  async function doAdd() {
    setMsg(''); setErr('');
    const name = newName.trim();
    const url = newUrl.trim();
    if (!name || !url) { setErr('Заполните имя и URL публикации'); return; }
    try {
      await api.createBasePublished({ name, title: newTitle.trim(), url });
      setNewName(''); setNewTitle(''); setNewUrl('');
      setMsg(`База ${name} добавлена`);
      await load();
    } catch (e) {
      setErr(errText(e, 'Ошибка сохранения'));
    }
  }

  async function doSaveEdit() {
    if (!editing) return;
    setMsg(''); setErr('');
    const name = editing.name.trim();
    const url = editing.url.trim();
    if (!name || !url) { setErr('Заполните имя и URL публикации'); return; }
    try {
      await api.updateBasePublished(editing.id, { ...editing, name, url });
      setEditing(null);
      setMsg(`База ${name} сохранена`);
      await load();
    } catch (e) {
      setErr(errText(e, 'Ошибка сохранения'));
    }
  }

  async function doToggle(item: BasePublished) {
    setMsg(''); setErr('');
    try {
      await api.updateBasePublished(item.id, { enabled: !item.enabled });
      setMsg(`База ${item.name} — ${item.enabled ? 'выключена' : 'включена'}`);
      await load();
    } catch (e) {
      setErr(errText(e, 'Ошибка'));
    }
  }

  async function doDelete() {
    if (!delItem) return;
    setMsg(''); setErr('');
    try {
      await api.deleteBasePublished(delItem.id);
      setDelItem(null);
      setMsg(`База ${delItem.name} удалена`);
      await load();
    } catch (e) {
      setErr(errText(e, 'Ошибка'));
    }
  }

  async function doSync() {
    setSyncing(true); setMsg(''); setErr('');
    try {
      const r = await api.syncOnecUsers();
      setMsg(`Синхронизация: обработано баз — ${r.bases_processed}, добавлено пользователей — ${r.new_users_added}${r.errors.length ? `, ошибок — ${r.errors.length}` : ''}`);
      if (r.errors.length) setErr(r.errors.join('; '));
      await loadUsers();
    } catch (e) {
      setErr(errText(e, 'Ошибка синхронизации'));
    } finally {
      setSyncing(false);
    }
  }

  async function doDeleteUser() {
    if (!delUser) return;
    try {
      await api.deleteOnecUser(delUser.id);
      setDelUser(null);
      setMsg(`Пользователь ${delUser.username} удалён`);
      await loadUsers();
    } catch (e) {
      setErr(errText(e, 'Ошибка удаления'));
    }
  }

  async function doClear() {
    setConfirmClear(false); setMsg(''); setErr('');
    try {
      const r = await api.clearOnecUsers();
      setMsg(`Очищено: удалено записей — ${r.deleted}`);
      await loadUsers();
    } catch (e) {
      setErr(errText(e, 'Ошибка очистки'));
    }
  }

  return (
    <div>
      <PageHeader
        title={t.nav.basesPublished}
        hint="Реестр веб-публикаций баз. Публичный GET /api/bases отдаёт только включённые."
      />

      {/* Tabs */}
      <div className="flex gap-1 mb-4 border-b border-slate-200 dark:border-slate-700">
        <button
          onClick={() => setTab('bases')}
          className={`px-4 py-2 text-sm font-medium rounded-t-lg transition-colors cursor-pointer ${tab === 'bases' ? 'bg-white dark:bg-slate-800 border border-b-0 border-slate-200 dark:border-slate-700 text-slate-900 dark:text-slate-100 -mb-px' : 'text-slate-500 hover:text-slate-700 dark:hover:text-slate-300'}`}
        >
          Публикации
        </button>
        <button
          onClick={() => setTab('users')}
          className={`px-4 py-2 text-sm font-medium rounded-t-lg transition-colors cursor-pointer ${tab === 'users' ? 'bg-white dark:bg-slate-800 border border-b-0 border-slate-200 dark:border-slate-700 text-slate-900 dark:text-slate-100 -mb-px' : 'text-slate-500 hover:text-slate-700 dark:hover:text-slate-300'}`}
        >
          Пользователи 1С
        </button>
      </div>

      {msg && <div className="mb-3"><Alert tone="blue">{msg}</Alert></div>}
      {err && <div className="mb-3"><Alert tone="red">{err}</Alert></div>}

      {tab === 'bases' && (
        <>
          <TableShell
            colSpan={4}
            empty={items.length === 0 ? { text: 'Баз нет' } : null}
            head={<><Th>Имя</Th><Th>Заголовок</Th><Th>URL публикации</Th><Th right>{t.common.actions}</Th></>}
          >
            {items.map(b =>
              editing && editing.id === b.id ? (
                <Row key={b.id}>
                  <Td><TextInput value={editing.name} onChange={e => setEditing({ ...editing, name: e.target.value })} mono className="text-xs" /></Td>
                  <Td><TextInput value={editing.title} onChange={e => setEditing({ ...editing, title: e.target.value })} className="text-xs" /></Td>
                  <Td><TextInput value={editing.url} onChange={e => setEditing({ ...editing, url: e.target.value })} mono className="text-[11px]" /></Td>
                  <Td className="text-right whitespace-nowrap">
                    <IconBtn title="Сохранить" onClick={doSaveEdit}><Check size={15} /></IconBtn>
                    <IconBtn title="Отмена" onClick={() => setEditing(null)}><X size={15} /></IconBtn>
                  </Td>
                </Row>
              ) : (
                <Row key={b.id}>
                  <Td>
                    <span className="font-mono text-xs font-medium text-slate-800 dark:text-slate-100">{b.name}</span>
                    <Badge tone={b.enabled ? 'green' : 'red'} className="ml-2">
                      {b.enabled ? t.common.enabled : t.common.disabled}
                    </Badge>
                  </Td>
                  <Td><span className="text-xs text-slate-600 dark:text-slate-300">{b.title || '—'}</span></Td>
                  <Td><span className="font-mono text-[11px] text-slate-500 break-all">{b.url}</span></Td>
                  <Td className="text-right whitespace-nowrap">
                    <IconBtn title="Редактировать" onClick={() => setEditing({ ...b })}>
                      <Pencil size={14} />
                    </IconBtn>
                    <IconBtn
                      title={b.enabled ? 'Выключить' : 'Включить'}
                      onClick={() => doToggle(b)}
                      className={b.enabled ? 'hover:!text-red-600' : 'hover:!text-emerald-600'}
                    >
                      <Power size={15} />
                    </IconBtn>
                    <IconBtn title="Удалить" onClick={() => setDelItem(b)} className="hover:!text-red-600">
                      <Trash2 size={14} />
                    </IconBtn>
                  </Td>
                </Row>
              )
            )}
          </TableShell>

          <div className="mt-4 border-t border-slate-200 dark:border-slate-800 pt-3">
            <p className="text-xs font-medium text-slate-600 dark:text-slate-300 mb-2">Добавить базу</p>
            <div className="flex flex-col sm:flex-row gap-2">
              <TextInput value={newName} onChange={e => setNewName(e.target.value)} placeholder="Имя" mono className="sm:max-w-[180px]" />
              <TextInput value={newTitle} onChange={e => setNewTitle(e.target.value)} placeholder="Заголовок" className="sm:max-w-[240px]" />
              <TextInput value={newUrl} onChange={e => setNewUrl(e.target.value)} placeholder="http://host/base" mono className="flex-1" />
              <Btn variant="primary" onClick={doAdd}><Plus size={14} /> {t.common.add}</Btn>
            </div>
          </div>

          {delItem && (
            <Confirm
              title={`Удалить базу ${delItem.name}?`}
              confirmLabel={t.common.deleteConfirmLabel}
              danger
              onClose={() => setDelItem(null)}
              onConfirm={doDelete}
            />
          )}
        </>
      )}

      {tab === 'users' && (
        <>
          <div className="flex items-center gap-3 mb-4">
            <Btn variant="primary" onClick={doSync} disabled={syncing}>
              <RefreshCw size={14} className={syncing ? 'animate-spin' : ''} /> {syncing ? 'Синхронизация…' : 'Синхронизировать'}
            </Btn>
            <Btn variant="danger-outline" onClick={() => setConfirmClear(true)} disabled={users.length === 0}>
              <Eraser size={14} /> Очистить
            </Btn>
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

          <TableShell
            colSpan={3}
            empty={users.length === 0
              ? { text: 'Пользователи не синхронизированы' }
              : filteredUsers.length === 0
                ? { text: `Ничего не найдено по запросу «${userQuery.trim()}»` }
                : null}
            head={<><Th>Логин</Th><Th>База-источник</Th><Th right>{t.common.actions}</Th></>}
          >
            {filteredUsers.map(u => (
              <Row key={u.id}>
                <Td><span className="font-mono text-xs font-medium text-slate-800 dark:text-slate-100">{u.username}</span></Td>
                <Td><span className="text-xs text-slate-500">{u.source_base || '—'}</span></Td>
                <Td className="text-right whitespace-nowrap">
                  <IconBtn title="Удалить" onClick={() => setDelUser(u)} className="hover:!text-red-600">
                    <Trash2 size={14} />
                  </IconBtn>
                </Td>
              </Row>
            ))}
          </TableShell>

          {delUser && (
            <Confirm
              title={`Удалить пользователя ${delUser.username}?`}
              confirmLabel={t.common.deleteConfirmLabel}
              danger
              onClose={() => setDelUser(null)}
              onConfirm={doDeleteUser}
            />
          )}

          {confirmClear && (
            <Confirm
              title={`Удалить всех пользователей 1С (${users.length} записей)?`}
              confirmLabel={t.common.deleteConfirmLabel}
              danger
              onClose={() => setConfirmClear(false)}
              onConfirm={doClear}
            />
          )}
        </>
      )}
    </div>
  );
}