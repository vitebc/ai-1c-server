import { useCallback, useEffect, useMemo, useState } from 'react';
import { Upload, Trash2, Pencil, Eye, EyeOff, RefreshCw, Search, Bug } from 'lucide-react';
import { api, authFetch, getToken } from '../api/client';
import type { AppClient, AppRelease, AppSettings, BugReport, BugReportDetail, BugReportStatus } from '../types';
import { t } from '../i18n';
import { errText } from '../errors';
import { PageHeader, TableShell, Th, Td, Row, Badge, IconBtn, Btn, Modal, Field, TextInput, TextArea, Select, Alert, Confirm, Segmented, Card, CardBody, CardTitle } from '../components/ui';

type Tab = 'releases' | 'reports' | 'clients' | 'settings';

const REPORT_STATUSES: BugReportStatus[] = ['new', 'in_progress', 'resolved', 'closed', 'wontfix'];

function statusLabel(s: string): string {
  switch (s) {
    case 'new': return t.appSec.statusNew;
    case 'in_progress': return t.appSec.statusInProgress;
    case 'resolved': return t.appSec.statusResolved;
    case 'closed': return t.appSec.statusClosed;
    case 'wontfix': return t.appSec.statusWontfix;
    default: return s;
  }
}

function statusTone(s: string): 'red' | 'amber' | 'green' | 'neutral' | 'sky' {
  switch (s) {
    case 'new': return 'red';
    case 'in_progress': return 'amber';
    case 'resolved': return 'green';
    case 'closed': return 'neutral';
    default: return 'sky';
  }
}

function fmtSize(bytes: number): string {
  if (!bytes) return '—';
  const units = ['Б', 'КБ', 'МБ', 'ГБ'];
  let i = 0;
  let v = bytes;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return `${v.toFixed(v >= 100 || i === 0 ? 0 : 1)} ${units[i]}`;
}

export default function Application() {
  const [tab, setTab] = useState<Tab>('releases');
  const [releases, setReleases] = useState<AppRelease[]>([]);
  const [clients, setClients] = useState<AppClient[]>([]);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [error, setError] = useState('');

  const load = useCallback(async () => {
    setError('');
    try {
      const ov = await api.getAppOverview();
      setReleases(ov.releases);
      setClients(ov.clients);
      setSettings(ov.settings);
    } catch (e) {
      setError(errText(e, 'Ошибка загрузки'));
    }
  }, []);

  useEffect(() => { load(); }, [load]);

  return (
    <div>
      <PageHeader title={t.appSec.title} hint={t.appSec.hint} right={<Btn variant="ghost" onClick={load}><RefreshCw size={14} /> {t.common.refresh}</Btn>} />
      {error && <Alert tone="red">{error}</Alert>}
      <div className="mb-4">
        <Segmented<Tab>
          options={[
            { key: 'releases', label: `${t.appSec.tabReleases} (${releases.length})` },
            { key: 'reports', label: t.appSec.tabReports },
            { key: 'clients', label: `${t.appSec.tabClients} (${clients.length})` },
            { key: 'settings', label: t.appSec.tabSettings },
          ]}
          value={tab}
          onChange={setTab}
        />
      </div>
      {tab === 'releases' && <ReleasesTab releases={releases} onSaved={load} setError={setError} />}
      {tab === 'reports' && <ReportsTab setError={setError} />}
      {tab === 'clients' && <ClientsTab clients={clients} onSaved={load} setError={setError} />}
      {tab === 'settings' && settings && <SettingsTab settings={settings} onSaved={load} setError={setError} />}
    </div>
  );
}

function ReleasesTab({ releases, onSaved, setError }: {
  releases: AppRelease[]; onSaved: () => void; setError: (s: string) => void;
}) {
  const [showUpload, setShowUpload] = useState(false);
  const [edit, setEdit] = useState<AppRelease | null>(null);
  const [del, setDel] = useState<AppRelease | null>(null);

  async function togglePublish(r: AppRelease) {
    try {
      await api.setAppReleasePublish(r.id, !r.published);
      onSaved();
    } catch (e) { setError(errText(e, 'Ошибка')); }
  }

  return (
    <div>
      <div className="flex justify-end mb-3">
        <Btn variant="primary" onClick={() => setShowUpload(true)}><Upload size={14} /> {t.appSec.upload}</Btn>
      </div>
      <TableShell
        colSpan={8}
        empty={releases.length === 0 ? { text: t.appSec.noReleases } : null}
        head={<><Th>{t.appSec.version}</Th><Th>{t.appSec.platform}</Th><Th>{t.appSec.channel}</Th><Th>{t.appSec.size}</Th><Th>{t.appSec.downloads}</Th><Th>{t.appSec.created}</Th><Th right>{t.common.actions}</Th></>}
      >
        {releases.map(r => (
          <Row key={r.id}>
            <Td>
              <div className="flex items-center gap-2">
                <span className="font-mono text-xs font-semibold">{r.version}</span>
                {r.required ? <Badge tone="amber">{t.appSec.mandatory}</Badge> : null}
                {r.published ? <Badge tone="green">{t.appSec.published}</Badge> : <Badge tone="neutral">{t.appSec.draft}</Badge>}
              </div>
            </Td>
            <Td><span className="text-xs">{r.platform}/{r.arch}</span></Td>
            <Td><span className="text-xs text-slate-500">{r.channel}</span></Td>
            <Td><span className="text-xs">{fmtSize(r.size)}</span></Td>
            <Td><span className="text-xs">{r.downloads}</span></Td>
            <Td><span className="text-xs text-slate-500" title={r.created_by}>{r.created_at}</span></Td>
            <Td className="text-right">
              <div className="flex items-center justify-end gap-1">
                <IconBtn title={r.published ? t.appSec.unpublish : t.appSec.publish} onClick={() => togglePublish(r)}>
                  {r.published ? <EyeOff size={14} /> : <Eye size={14} />}
                </IconBtn>
                <IconBtn title={t.common.edit} onClick={() => setEdit(r)}><Pencil size={14} /></IconBtn>
                <IconBtn title={t.common.delete} onClick={() => setDel(r)}><Trash2 size={14} /></IconBtn>
              </div>
            </Td>
          </Row>
        ))}
      </TableShell>
      {showUpload && <UploadModal onClose={() => setShowUpload(false)} onSaved={() => { setShowUpload(false); onSaved(); }} setError={setError} />}
      {edit && <EditReleaseModal item={edit} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); onSaved(); }} setError={setError} />}
      {del && (
        <Confirm title={t.common.deleteConfirmLabel} message={t.appSec.deleteConfirm(del.version)} danger double
          onConfirm={async () => { await api.deleteAppRelease(del.id).catch(e => setError(errText(e, 'Ошибка'))); setDel(null); onSaved(); }}
          onClose={() => setDel(null)} />
      )}
    </div>
  );
}

interface VersionJson {
  version?: string;
  notes?: string;
  platforms?: Record<string, { filename?: string; signature?: string }>;
}

function UploadModal({ onClose, onSaved, setError }: { onClose: () => void; onSaved: () => void; setError: (s: string) => void }) {
  const [version, setVersion] = useState('');
  const [platform, setPlatform] = useState('linux');
  const [arch, setArch] = useState('x86_64');
  const [channel, setChannel] = useState('stable');
  const [notes, setNotes] = useState('');
  const [required, setRequired] = useState(false);
  const [published, setPublished] = useState(true);
  const [file, setFile] = useState<File | null>(null);
  const [sigFile, setSigFile] = useState<File | null>(null);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<number | null>(null); // 0..100
  // version.json: содержимое + каталог, из которого ищем инсталлятор и .sig.
  const [vj, setVj] = useState<VersionJson | null>(null);
  const [vjDir, setVjDir] = useState('');

  // Разбор ключа platforms "windows-x86_64" → {platform, arch} (arch: x86_64/x64/aarch64/arm64).
  function parseVjKey(key: string): { platform: string; arch: string } | null {
    const m = key.match(/^(windows|linux|darwin)-(.+)$/);
    if (!m) return null;
    const arch = m[2] === 'x64' ? 'x86_64' : m[2] === 'arm64' ? 'aarch64' : m[2];
    return { platform: m[1], arch };
  }

  function pickVersionJson(files: FileList | null) {
    if (!files || files.length === 0) { setVj(null); setVjDir(''); return; }
    const all = Array.from(files);
    // version.json — из выбранной папки (ищем по имени, если их несколько — первый).
    const vf = all.find(x => x.name.toLowerCase() === 'version.json') || all[0];
    setFolderFiles(all);
    vf.text().then(txt => {
      try {
        const parsed = JSON.parse(txt) as VersionJson;
        setVj(parsed);
        // Каталог version.json: webkitRelativePath = "<имя_папки>/<файл>".
        const rel = (vf as File & { webkitRelativePath?: string }).webkitRelativePath || vf.name;
        setVjDir(rel.includes('/') ? rel.slice(0, rel.lastIndexOf('/')) : '');
        setVersion(parsed.version?.trim() ?? '');
        if (parsed.notes) setNotes(parsed.notes);
        // Автоопределение платформы: если текущий ключ не найден, а в platforms
        // ровно один — переключаем Платформу/Архитектуру под него.
        const keys = Object.keys(parsed.platforms || {});
        if (keys.length > 0) {
          const cur = `${platform}-${arch}`;
          const alt = arch === 'x86_64' ? 'x64' : arch === 'aarch64' ? 'arm64' : arch;
          const found = keys.includes(cur) || keys.includes(`${platform}-${alt}`);
          if (!found && keys.length === 1) {
            const p = parseVjKey(keys[0]);
            if (p) { setPlatform(p.platform); setArch(p.arch); }
          }
        }
      } catch {
        setError('version.json: некорректный JSON');
        setVj(null); setVjDir('');
      }
    });
  }

  // Ключ platforms под текущую Платформу/Архитектуру (windows-x86_64, linux-aarch64...).
  const vjEntry = useMemo(() => {
    if (!vj?.platforms) return null;
    const key = `${platform}-${arch}`;
    if (vj.platforms[key]) return { key, entry: vj.platforms[key] };
    // Fallback: Tauri-названия arch (x64/arm64).
    const alt = arch === 'x86_64' ? 'x64' : arch === 'aarch64' ? 'arm64' : arch;
    const keyAlt = `${platform}-${alt}`;
    if (vj.platforms[keyAlt]) return { key: keyAlt, entry: vj.platforms[keyAlt] };
    return null;
  }, [vj, platform, arch]);

  // Ключи platforms из version.json (для подсказки при несовпадении).
  const vjKeys = useMemo(() => Object.keys(vj?.platforms || {}), [vj]);

  // Нормализация имени файла для сравнения: без пробелов, _/-/пробел = одинаково.
  // CI генерирует "AI_1C_0.1.16_x64_en-US.msi", на диске может быть "AI 1C_0.1.16...".
  function normName(n: string): string {
    return n.toLowerCase().replace(/[\s_\-]/g, '');
  }

  // Файлы выбранной папки (для автоподстановки и подсказки «в папке есть»).
  const [folderFiles, setFolderFiles] = useState<File[] | null>(null);

  // Автопоиск инсталлятора и .sig в папке version.json: как только известен
  // filename из platforms — подставляем файлы сами (без ручного выбора).
  useEffect(() => {
    if (!vjEntry?.entry.filename || !folderFiles) return;
    const base = vjEntry.entry.filename;
    const inst = folderFiles.find(x => normName(x.name) === normName(base));
    const sig = folderFiles.find(x => normName(x.name) === normName(`${base}.sig`));
    setFile(inst ?? null);
    setSigFile(sig ?? null);
  }, [vjEntry, folderFiles]);

  // Автопоиск инсталлятора и .sig в папке version.json.
  const missing = useMemo(() => {
    if (!vjEntry?.entry.filename) return null;
    const dir = vjDir || 'папке version.json';
    const base = vjEntry.entry.filename;
    // file/sigFile — по нормализованным именам (из того же каталога, что и version.json).
    const instOk = !!file && normName(file.name) === normName(base);
    const sigOk = !!sigFile && normName(sigFile.name) === normName(`${base}.sig`);
    if (instOk && sigOk) return [];
    const miss: string[] = [];
    if (!instOk) miss.push(base);
    if (!sigOk) miss.push(`${base}.sig`);
    // Что реально лежит в папке (инсталляторы/подписи) — для диагностики рассинхрона имён.
    const inDir = (folderFiles || [])
      .map(x => x.name)
      .filter(n => /\.(msi|exe|appimage|deb|rpm|sig)$/i.test(n));
    return { dir, miss, inDir };
  }, [vjEntry, vjDir, file, sigFile, folderFiles]);

  function submit() {
    if (!file || !version.trim()) return;
    setBusy(true); setError(''); setProgress(0);
    const fd = new FormData();
    fd.append('file', file);
    // Подпись: файл .sig (выбранный вручную или из папки) либо signature из version.json.
    if (sigFile) fd.append('sig', sigFile);
    const metaObj: Record<string, unknown> = { version: version.trim(), platform, arch, channel, notes, required, published };
    if (!sigFile && vjEntry?.entry.signature) metaObj.signature = vjEntry.entry.signature;
    fd.append('meta', JSON.stringify(metaObj));
    // XMLHttpRequest: fetch не даёт прогресс, а MSI/AppImage весят десятки МБ.
    const xhr = new XMLHttpRequest();
    const base = (import.meta.env.VITE_API_BASE || '').replace(/\/$/, '');
    xhr.open('POST', `${base}/api/admin/app/releases`);
    const token = getToken();
    if (token) xhr.setRequestHeader('Authorization', `Bearer ${token}`);
    xhr.upload.onprogress = (e) => { if (e.lengthComputable) setProgress(Math.round((e.loaded / e.total) * 100)); };
    xhr.onload = () => {
      setBusy(false); setProgress(null);
      if (xhr.status >= 200 && xhr.status < 300) { onSaved(); return; }
      let msg = '';
      try { msg = JSON.parse(xhr.responseText)?.error || ''; } catch { /* не JSON */ }
      setError(msg || `Ошибка загрузки: HTTP ${xhr.status}`);
    };
    xhr.onerror = () => {
      setBusy(false); setProgress(null);
      setError('Не удалось загрузить файл — сервер недоступен или соединение оборвалось (проверьте, что панель открыта через сервер, а не Vite dev)');
    };
    xhr.send(fd);
  }

  return (
    <Modal title={t.appSec.upload} onClose={onClose} wide>
      <div className="space-y-3">
        <Field label={t.appSec.versionJson} hint={t.appSec.versionJsonHint}>
          {/* webkitdirectory: выбираем ПАПКУ с version.json — инсталлятор и .sig берутся из неё автоматически */}
          <input type="file" className="block w-full text-xs text-slate-500 file:mr-3 file:rounded-lg file:border-0 file:bg-blue-50 file:px-3 file:py-2 file:text-xs file:font-medium file:text-blue-700 dark:file:bg-blue-950 dark:file:text-blue-300"
            {...({ webkitdirectory: '' } as object)} onChange={e => pickVersionJson(e.target.files)} />
          {vj && (
            <p className="mt-1 text-[11px] text-slate-400">
              {t.appSec.versionJsonLoaded}: <span className="font-mono">{vj.version}</span>
              {vjEntry ? ` · ${vjEntry.key}` : (
                <> · {t.appSec.vjKeyMissing}{vjKeys.length > 0 && <>: {vjKeys.map(k => <span key={k} className="font-mono"> {k}</span>)}</>}</>
              )}
            </p>
          )}
        </Field>
        <Field label={t.appSec.version}><TextInput mono value={version} onChange={e => setVersion(e.target.value)} placeholder="1.0.0" /></Field>
        <div className="grid grid-cols-3 gap-3">
          <Field label={t.appSec.platform}>
            <Select value={platform} onChange={e => setPlatform(e.target.value)}>
              <option value="linux">linux</option><option value="windows">windows</option><option value="darwin">darwin</option>
            </Select>
          </Field>
          <Field label={t.appSec.arch}>
            <Select value={arch} onChange={e => setArch(e.target.value)}>
              <option value="x86_64">x86_64</option><option value="aarch64">aarch64</option>
            </Select>
          </Field>
          <Field label={t.appSec.channel}><TextInput mono value={channel} onChange={e => setChannel(e.target.value)} /></Field>
        </div>
        {vjEntry?.entry.filename && (
          <Alert tone="blue">
            {t.appSec.vjFoundIn}: <span className="font-mono break-all">{vjDir || '…'}</span> —{' '}
            <span className="font-mono">{vjEntry.entry.filename}</span> + .sig
          </Alert>
        )}
        {missing && !Array.isArray(missing) && (
          <Alert tone="red">
            {t.appSec.vjMissing}: <span className="font-mono break-all">{missing.miss.join(', ')}</span>{' '}
            ({t.appSec.vjInDir} {missing.dir})
            {missing.inDir.length > 0 && (
              <><br />{t.appSec.vjInDirHave}: <span className="font-mono break-all">{missing.inDir.join(', ')}</span></>
            )}
          </Alert>
        )}
        <Field label={t.appSec.file} hint={t.appSec.autoFromFolder}>
          {file
            ? <Badge tone="green"><span className="font-mono break-all">{file.name}</span> · {fmtSize(file.size)}</Badge>
            : <span className="text-xs text-slate-400">{t.common.loading}</span>}
        </Field>
        <Field label={t.appSec.sigFile} hint={t.appSec.autoFromFolder}>
          {sigFile
            ? <Badge tone="green"><span className="font-mono break-all">{sigFile.name}</span></Badge>
            : vjEntry?.entry.signature
              ? <Badge tone="sky">{t.appSec.sigFromJson}</Badge>
              : <span className="text-xs text-slate-400">{t.common.loading}</span>}
        </Field>
        <Field label={t.appSec.notes}><TextArea rows={3} value={notes} onChange={e => setNotes(e.target.value)} /></Field>
        <div className="flex gap-5">
          <label className="flex items-center gap-2 text-xs cursor-pointer"><input type="checkbox" checked={required} onChange={e => setRequired(e.target.checked)} className="rounded accent-blue-600" /> {t.appSec.required}</label>
          <label className="flex items-center gap-2 text-xs cursor-pointer"><input type="checkbox" checked={published} onChange={e => setPublished(e.target.checked)} className="rounded accent-blue-600" /> {t.appSec.published}</label>
        </div>
        {progress !== null && (
          <div className="h-1.5 rounded-full bg-slate-200 dark:bg-slate-800 overflow-hidden">
            <div className="h-full bg-blue-600 transition-all" style={{ width: `${progress}%` }} />
          </div>
        )}
        <div className="flex justify-end gap-2 pt-1">
          <Btn variant="ghost" type="button" onClick={onClose}>{t.common.cancel}</Btn>
          <Btn variant="primary" type="button" disabled={!file || !version.trim() || busy || (missing !== null && !Array.isArray(missing))} onClick={submit}>
            {busy ? (progress !== null ? `${t.appSec.uploading} ${progress}%` : t.appSec.uploading) : t.common.save}
          </Btn>
        </div>
      </div>
    </Modal>
  );
}

function EditReleaseModal({ item, onClose, onSaved, setError }: {
  item: AppRelease; onClose: () => void; onSaved: () => void; setError: (s: string) => void;
}) {
  const [notes, setNotes] = useState(item.notes);
  const [required, setRequired] = useState(item.required);
  const [busy, setBusy] = useState(false);

  async function submit() {
    setBusy(true); setError('');
    try {
      await api.updateAppRelease(item.id, { notes, required });
      onSaved();
    } catch (e) { setError(errText(e, 'Ошибка')); } finally { setBusy(false); }
  }

  return (
    <Modal title={`${t.appSec.editTitle} ${item.version}`} onClose={onClose}>
      <div className="space-y-3">
        <Field label={t.appSec.notes}><TextArea rows={4} value={notes} onChange={e => setNotes(e.target.value)} /></Field>
        <label className="flex items-center gap-2 text-xs cursor-pointer"><input type="checkbox" checked={required} onChange={e => setRequired(e.target.checked)} className="rounded accent-blue-600" /> {t.appSec.required}</label>
        <div className="text-xs text-slate-500 space-y-1">
          <p>{t.appSec.file}: <span className="font-mono">{item.file_name}</span></p>
          <p>{t.appSec.sha256}: <span className="font-mono break-all">{item.sha256}</span></p>
        </div>
        <div className="flex justify-end gap-2 pt-1">
          <Btn variant="ghost" type="button" onClick={onClose}>{t.common.cancel}</Btn>
          <Btn variant="primary" type="button" disabled={busy} onClick={submit}>{t.common.save}</Btn>
        </div>
      </div>
    </Modal>
  );
}

// ─── Баг-репорты ─────────────────────────────────────────────────────

const REPORT_POLL_MS = 5000;

function ReportsTab({ setError }: { setError: (s: string) => void }) {
  const [reports, setReports] = useState<BugReport[]>([]);
  const [counts, setCounts] = useState<Record<string, number>>({});
  const [status, setStatus] = useState('all');
  const [search, setSearch] = useState('');
  const [detail, setDetail] = useState<BugReportDetail | null>(null);
  const [del, setDel] = useState<BugReport | null>(null);
  const [clearing, setClearing] = useState(false);

  const load = useCallback(async () => {
    try {
      const data = await api.getBugReports({ status: status === 'all' ? undefined : status });
      setReports(data.reports);
      setCounts(data.counts || {});
    } catch (e) { setError(errText(e, 'Ошибка загрузки')); }
  }, [status]);

  useEffect(() => { load(); }, [load]);
  useEffect(() => {
    const timer = setInterval(load, REPORT_POLL_MS);
    return () => clearInterval(timer);
  }, [load]);

  async function submitSearch(e: React.FormEvent) {
    e.preventDefault();
    try {
      const data = await api.getBugReports({ status: status === 'all' ? undefined : status, search: search || undefined });
      setReports(data.reports);
      setCounts(data.counts || {});
    } catch (e) { setError(errText(e, 'Ошибка поиска')); }
  }

  async function changeStatus(r: BugReport, s: BugReportStatus, comment?: string) {
    try {
      await api.setBugReportStatus(r.id, s, comment);
      load();
      if (detail?.report.id === r.id) setDetail({ ...detail, report: { ...detail.report, status: s, admin_comment: comment ?? detail.report.admin_comment } });
    } catch (e) { setError(errText(e, 'Ошибка')); }
  }

  const newCount = counts['new'] || 0;

  return (
    <div>
      <div className="flex gap-2 mb-3 flex-wrap items-center">
        <Select value={status} onChange={e => setStatus(e.target.value)} className="!w-auto" title={t.appSec.reportStatus}>
          <option value="all">{t.appSec.allStatuses}{newCount > 0 ? ` (${newCount})` : ''}</option>
          {REPORT_STATUSES.map(s => (
            <option key={s} value={s}>{statusLabel(s)}{counts[s] ? ` (${counts[s]})` : ''}</option>
          ))}
        </Select>
        <form onSubmit={submitSearch} className="flex gap-1">
          <TextInput value={search} onChange={e => setSearch(e.target.value)} placeholder={t.appSec.searchPh} className="!w-64" />
          <Btn variant="outline" type="submit"><Search size={14} /></Btn>
        </form>
        <span className="ml-auto text-xs text-slate-400 flex items-center gap-1"><Bug size={13} /> {reports.length}</span>
        <Btn variant="danger-outline" disabled={reports.length === 0} onClick={() => setClearing(true)}><Trash2 size={14} /> {t.appSec.clearReports}</Btn>
      </div>
      <TableShell
        colSpan={7}
        empty={reports.length === 0 ? { text: t.appSec.noReports } : null}
        head={<><Th>{t.appSec.reportTitle}</Th><Th>{t.appSec.reportClient}</Th><Th>{t.clients.version}</Th><Th>{t.appSec.platform}</Th><Th>{t.appSec.reportStatus}</Th><Th>{t.appSec.reportCreated}</Th><Th right>{t.common.actions}</Th></>}
      >
        {reports.map(r => (
          <Row key={r.id}>
            <Td>
              <button type="button" className="text-left hover:underline text-xs font-medium line-clamp-1" onClick={() => api.getBugReport(r.id).then(setDetail).catch(e => setError(errText(e, 'Ошибка')))}>
                #{r.id} · {r.title}
              </button>
            </Td>
            <Td><span className="text-xs">{r.hostname ? `${r.hostname}${r.user_name ? ` (${r.user_name})` : ''}` : (r.client_id ? r.client_id.slice(0, 8) + '…' : '—')}</span></Td>
            <Td><span className="text-xs font-mono">{r.version || '—'}</span></Td>
            <Td><span className="text-xs text-slate-500">{r.platform || '—'}</span></Td>
            <Td><Badge tone={statusTone(r.status)}>{statusLabel(r.status)}</Badge></Td>
            <Td><span className="text-xs text-slate-500">{r.created_at}</span></Td>
            <Td className="text-right">
              <div className="flex items-center justify-end gap-1">
                <Select value={r.status} onChange={e => changeStatus(r, e.target.value as BugReportStatus)} className="!w-auto !text-xs" title={t.appSec.reportStatus}>
                  {REPORT_STATUSES.map(s => <option key={s} value={s}>{statusLabel(s)}</option>)}
                </Select>
                <IconBtn title={t.common.delete} onClick={() => setDel(r)}><Trash2 size={14} /></IconBtn>
              </div>
            </Td>
          </Row>
        ))}
      </TableShell>
      {detail && <ReportDetailModal detail={detail} onClose={() => setDetail(null)} onStatus={(s, comment) => changeStatus(detail.report, s, comment)} />}
      {del && (
        <Confirm title={t.common.deleteConfirmLabel} message={t.appSec.deleteReportConfirm(del.id)} danger double
          onConfirm={async () => { await api.deleteBugReport(del.id).catch(e => setError(errText(e, 'Ошибка'))); setDel(null); load(); }}
          onClose={() => setDel(null)} />
      )}
      {clearing && (
        <Confirm title={t.appSec.clearReports} message={t.appSec.clearReportsConfirm} danger double
          onConfirm={async () => { await api.clearBugReports().catch(e => setError(errText(e, 'Ошибка'))); setClearing(false); load(); }}
          onClose={() => setClearing(false)} />
      )}
    </div>
  );
}

// Превью вложения: клик открывает полноразмерную картинку в новой вкладке.
// <img> не может унести Authorization — грузим файл через authFetch (JWT)
// и рисуем из ObjectURL; при ошибке (401/404) показываем заглушку с именем.
function AttachmentThumb({ id, name }: { id: number; name: string }) {
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let objectUrl: string | null = null;
    authFetch(`/app/bug-reports/${id}/files/${encodeURIComponent(name)}`)
      .then(res => {
        if (!res.ok) throw new Error(String(res.status));
        return res.blob();
      })
      .then(blob => { objectUrl = URL.createObjectURL(blob); setSrc(objectUrl); })
      .catch(() => setFailed(true));
    return () => { if (objectUrl) URL.revokeObjectURL(objectUrl); };
  }, [id, name]);

  if (failed) {
    return (
      <span className="flex items-center gap-2 rounded-lg border border-slate-300 dark:border-slate-700 px-3 py-2 text-xs">
        <span className="text-slate-400">⚠</span>
        <span className="font-mono break-all max-w-[280px]">{name}</span>
      </span>
    );
  }
  if (!src) {
    return (
      <div className="h-24 w-36 rounded-lg border border-slate-300 dark:border-slate-700 bg-slate-100 dark:bg-slate-900 animate-pulse" />
    );
  }
  return (
    <button type="button" title={name} onClick={() => window.open(src, '_blank')}
      className="block rounded-lg border border-slate-300 dark:border-slate-700 overflow-hidden hover:opacity-80 transition-opacity">
      <img src={src} alt={name} loading="lazy"
        className="h-24 w-auto max-w-[240px] object-cover" />
    </button>
  );
}

function ReportDetailModal({ detail, onClose, onStatus }: {
  detail: BugReportDetail; onClose: () => void; onStatus: (s: BugReportStatus, comment?: string) => void;
}) {
  const r = detail.report;
  const c = detail.client;
  const [comment, setComment] = useState(r.admin_comment || '');
  return (
    <Modal title={`#${r.id} · ${r.title}`} onClose={onClose} wide>
      <div className="space-y-3">
        <div className="flex items-center gap-2 flex-wrap">
          <Badge tone={statusTone(r.status)}>{statusLabel(r.status)}</Badge>
          <span className="text-xs text-slate-500">{t.appSec.reportCreated}: {r.created_at}</span>
          {r.updated_at !== r.created_at && <span className="text-xs text-slate-400">{t.appSec.reportUpdated}: {r.updated_at}</span>}
        </div>
        <Field label={t.appSec.reportMsg}>
          <pre className="whitespace-pre-wrap break-words rounded-lg bg-slate-100 dark:bg-slate-950 p-3 text-xs max-h-64 overflow-y-auto">{r.message}</pre>
        </Field>
        {r.attachments.length > 0 && (
          <Field label={t.appSec.attachments}>
            <div className="flex gap-2 flex-wrap">
              {r.attachments.map(name => (
                <AttachmentThumb key={name} id={r.id} name={name} />
              ))}
            </div>
          </Field>
        )}
        <Card>
          <CardBody>
            <CardTitle>{t.appSec.clientInfo}</CardTitle>
            {c || r.client_id ? (
              <div className="grid grid-cols-2 gap-x-6 gap-y-1 text-xs">
                <p>ID: <span className="font-mono break-all">{r.client_id || '—'}</span></p>
                <p>{t.clients.version}: <span className="font-mono">{c?.version || r.version || '—'}</span></p>
                <p>{t.appSec.platform}: {c?.platform || r.platform || '—'}</p>
                <p>{t.appSec.clientHost}: {c?.hostname || r.hostname || '—'}{c?.user_name ? ` (${c.user_name})` : ''}</p>
                <p>{t.appSec.firstSeen}: {c?.first_seen_at || '—'}</p>
                <p>{t.appSec.lastSeen}: {c?.last_seen_at || '—'}</p>
              </div>
            ) : (
              <p className="text-xs text-slate-400">—</p>
            )}
          </CardBody>
        </Card>
        <Field label={t.appSec.reportComment}>
          <TextArea value={comment} onChange={e => setComment(e.target.value)} rows={3} placeholder={t.appSec.reportCommentPh} />
        </Field>
        <div className="flex items-center justify-between pt-1">
          <Select value={r.status} onChange={e => onStatus(e.target.value as BugReportStatus, comment)} className="!w-auto" title={t.appSec.reportStatus}>
            {REPORT_STATUSES.map(s => <option key={s} value={s}>{statusLabel(s)}</option>)}
          </Select>
          <Btn variant="ghost" onClick={onClose}>{t.common.close}</Btn>
        </div>
      </div>
    </Modal>
  );
}

function ClientsTab({ clients, onSaved, setError }: {
  clients: AppClient[]; onSaved: () => void; setError: (s: string) => void;
}) {
  const [clearing, setClearing] = useState(false);

  return (
    <div>
      <div className="flex justify-end mb-3">
        <Btn variant="danger-outline" disabled={clients.length === 0} onClick={() => setClearing(true)}><Trash2 size={14} /> {t.appSec.clearClients}</Btn>
      </div>
      <TableShell
        colSpan={6}
        empty={clients.length === 0 ? { text: t.appSec.noClients } : null}
        head={<><Th>{t.appSec.clientId}</Th><Th>{t.clients.version}</Th><Th>{t.appSec.platform}</Th><Th>{t.appSec.clientHost}</Th><Th>{t.appSec.firstSeen}</Th><Th>{t.appSec.lastSeen}</Th></>}
      >
        {clients.map(c => (
          <Row key={c.client_id}>
            <Td><span className="font-mono text-xs text-slate-500 dark:text-slate-400">{c.client_id}</span></Td>
            <Td><span className="text-xs font-mono">{c.version || '—'}</span></Td>
            <Td><span className="text-xs">{c.platform || '—'}</span></Td>
            <Td><span className="text-xs">{c.hostname ? `${c.hostname}${c.user_name ? ` (${c.user_name})` : ''}` : '—'}</span></Td>
            <Td><span className="text-xs text-slate-500">{c.first_seen_at || '—'}</span></Td>
            <Td><span className="text-xs text-slate-500">{c.last_seen_at || '—'}</span></Td>
          </Row>
        ))}
      </TableShell>
      {clearing && (
        <Confirm title={t.appSec.clearClients} message={t.appSec.clearClientsConfirm} danger double
          onConfirm={async () => { await api.clearAppClients().catch(e => setError(errText(e, 'Ошибка'))); setClearing(false); onSaved(); }}
          onClose={() => setClearing(false)} />
      )}
    </div>
  );
}

function SettingsTab({ settings, onSaved, setError }: {
  settings: AppSettings; onSaved: () => void; setError: (s: string) => void;
}) {
  const [enabled, setEnabled] = useState(settings.enabled);
  const [baseUrl, setBaseUrl] = useState(settings.base_url);
  const [channel, setChannel] = useState(settings.channel);
  const [requireSig, setRequireSig] = useState(settings.require_signature);
  const [pubkey, setPubkey] = useState(settings.pubkey || '');
  const [busy, setBusy] = useState(false);

  // Предпросмотр.
  const [pvVersion, setPvVersion] = useState('');
  const [pvPlatform, setPvPlatform] = useState('linux');
  const [pvArch, setPvArch] = useState('x86_64');
  const [pvResult, setPvResult] = useState<{ status: number; body?: Record<string, unknown> | null; note?: string; error?: string } | null>(null);

  async function save() {
    setBusy(true); setError('');
    try {
      await api.putAppSettings({ enabled, base_url: baseUrl, channel, require_signature: requireSig, pubkey });
      onSaved();
    } catch (e) { setError(errText(e, 'Ошибка')); } finally { setBusy(false); }
  }

  async function preview() {
    try {
      setPvResult(await api.getAppUpdatePreview({ version: pvVersion || undefined, platform: pvPlatform, arch: pvArch, channel }));
    } catch (e) { setError(errText(e, 'Ошибка')); }
  }

  const checkUrl = `${(baseUrl || 'http://192.168.60.39:9020').replace(/\/$/, '')}/api/update/check?version={{current_version}}&platform={{target}}&arch={{arch}}`;

  return (
    <div className="grid gap-4 lg:grid-cols-2">
      <Card>
        <CardBody>
          <CardTitle>{t.appSec.tabSettings}</CardTitle>
          <div className="space-y-3">
            <label className="flex items-center gap-2 text-xs cursor-pointer"><input type="checkbox" checked={enabled} onChange={e => setEnabled(e.target.checked)} className="rounded accent-blue-600" /> {t.appSec.enabled}</label>
            <Field label={t.appSec.baseUrl} hint={t.appSec.baseUrlHint}><TextInput mono value={baseUrl} onChange={e => setBaseUrl(e.target.value)} placeholder="http://192.168.60.39:9020" /></Field>
            <div className="grid grid-cols-2 gap-3">
              <Field label={t.appSec.channelLabel}><TextInput mono value={channel} onChange={e => setChannel(e.target.value)} /></Field>
              <label className="flex items-end gap-2 pb-2 text-xs cursor-pointer"><input type="checkbox" checked={requireSig} onChange={e => setRequireSig(e.target.checked)} className="rounded accent-blue-600" /> {t.appSec.requireSig}</label>
            </div>
            <Field label={t.appSec.pubkey} hint={t.appSec.pubkeyHint}><TextArea rows={2} mono value={pubkey} onChange={e => setPubkey(e.target.value)} /></Field>
            <p className="text-xs text-slate-500">{t.appSec.releasesDir}: <span className="font-mono break-all">{settings.releases_dir}</span></p>
            <div className="flex justify-end"><Btn variant="primary" disabled={busy} onClick={save}>{t.common.save}</Btn></div>
          </div>
        </CardBody>
      </Card>
      <Card>
        <CardBody>
          <CardTitle>{t.appSec.previewTitle}</CardTitle>
          <div className="space-y-3">
            <div className="grid grid-cols-2 gap-3">
              <Field label={t.appSec.previewCurrent}><TextInput mono value={pvVersion} onChange={e => setPvVersion(e.target.value)} placeholder="1.0.0" /></Field>
              <Field label={t.appSec.platform}>
                <Select value={pvPlatform} onChange={e => setPvPlatform(e.target.value)}>
                  <option value="linux">linux</option><option value="windows">windows</option><option value="darwin">darwin</option>
                </Select>
              </Field>
            </div>
            <Field label={t.appSec.arch}>
              <Select value={pvArch} onChange={e => setPvArch(e.target.value)}>
                <option value="x86_64">x86_64</option><option value="aarch64">aarch64</option>
              </Select>
            </Field>
            <Btn variant="outline" onClick={preview}><Eye size={14} /> {t.appSec.previewBtn}</Btn>
            {pvResult && (
              pvResult.status === 200
                ? <Alert tone="green">{t.appSec.previewOk(String(pvResult.body?.version ?? ''))}<pre className="mt-2 text-[11px] font-mono whitespace-pre-wrap break-all">{JSON.stringify(pvResult.body, null, 2)}</pre></Alert>
                : <Alert tone={pvResult.status === 500 ? 'red' : 'blue'}>{pvResult.error || (pvResult.note ?? t.appSec.previewNoUpdate)}</Alert>
            )}
          </div>
        </CardBody>
      </Card>
      <Card className="lg:col-span-2">
        <CardBody>
          <CardTitle>{t.appSec.checkUrl}</CardTitle>
          <p className="text-xs text-slate-500 mb-2">{t.appSec.clientConfigHint}</p>
          <code className="block rounded-lg bg-slate-100 dark:bg-slate-950 p-3 text-[11px] font-mono break-all">{checkUrl}</code>
        </CardBody>
      </Card>
    </div>
  );
}
