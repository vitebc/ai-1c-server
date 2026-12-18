import { useCallback, useEffect, useState } from 'react';
import { Plus, Pencil, Trash2, Power, Check, X } from 'lucide-react';
import { api } from '../api/client';
import { t } from '../i18n';
import { errText } from '../errors';
import type { BasePublished } from '../types';
import { PageHeader, Btn, IconBtn, Badge, TableShell, Th, Td, Row, TextInput, Alert, Confirm } from '../components/ui';

// Базы 1С (публикации) — отдельный реестр веб-публикаций баз.
// Не связан с мапой bases.conf и search-мапой (раздел «Базы 1С»).

export default function BasesPublished() {
  const [items, setItems] = useState<BasePublished[]>([]);
  const [msg, setMsg] = useState('');
  const [err, setErr] = useState('');
  const [newName, setNewName] = useState('');
  const [newTitle, setNewTitle] = useState('');
  const [newUrl, setNewUrl] = useState('');
  const [editing, setEditing] = useState<BasePublished | null>(null);
  const [delItem, setDelItem] = useState<BasePublished | null>(null);

  const load = useCallback(async () => {
    try {
      setItems(await api.getBasesPublished());
    } catch (e) {
      setErr(errText(e, 'Ошибка загрузки'));
    }
  }, []);

  useEffect(() => { load(); }, [load]);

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

  return (
    <div>
      <PageHeader
        title={t.nav.basesPublished}
        hint="Реестр веб-публикаций баз. Публичный GET /api/bases отдаёт только включённые."
      />
      {msg && <div className="mb-3"><Alert tone="blue">{msg}</Alert></div>}
      {err && <div className="mb-3"><Alert tone="red">{err}</Alert></div>}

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
    </div>
  );
}
