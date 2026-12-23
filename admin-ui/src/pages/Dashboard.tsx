import { useEffect, useState } from 'react';
import { Server, Brain, FileJson, Users, Code } from 'lucide-react';
import { api } from '../api/client';
import type { BslLsState, DashboardData } from '../types';
import { t } from '../i18n';
import { PageHeader, Card, CardBody, CardTitle, Badge, StatusDot, Alert } from '../components/ui';

export default function Dashboard() {
  const [counts, setCounts] = useState({ servers: 0, skills: 0, configs: 0, clients: 0 });
  const [bsl, setBsl] = useState<BslLsState | null>(null);

  useEffect(() => {
    api.getDashboard().then((d: DashboardData) => {
      setCounts({ servers: d.servers, skills: d.skills, configs: d.configs, clients: d.clients });
      setBsl(d.bsl);
    }).catch(() => {});
  }, []);

  const cards = [
    { label: t.dash.mcpServers, value: counts.servers, icon: Server, chip: 'bg-blue-50 text-blue-600 dark:bg-blue-950 dark:text-blue-300' },
    { label: t.dash.skills, value: counts.skills, icon: Brain, chip: 'bg-sky-50 text-sky-600 dark:bg-sky-950 dark:text-sky-300' },
    { label: t.dash.configs, value: counts.configs, icon: FileJson, chip: 'bg-emerald-50 text-emerald-600 dark:bg-emerald-950 dark:text-emerald-300' },
    { label: t.dash.clients, value: counts.clients, icon: Users, chip: 'bg-amber-50 text-amber-600 dark:bg-amber-950 dark:text-amber-300' },
  ];

  return (
    <div>
      <PageHeader title={t.dash.title} />
      <div className="grid grid-cols-2 lg:grid-cols-5 gap-3 mb-5">
        {cards.map(c => (
          <Card key={c.label}><CardBody className="flex items-center gap-3">
            <div className={`p-2.5 rounded-lg ${c.chip}`}>
              <c.icon size={20} />
            </div>
            <div className="min-w-0">
              <p className="text-xl font-bold tabular-nums text-slate-900 dark:text-slate-100">{c.value}</p>
              <p className="text-xs text-slate-500 dark:text-slate-400 truncate">{c.label}</p>
            </div>
          </CardBody></Card>
        ))}
        <Card><CardBody className="flex items-center gap-3">
          <div className={`p-2.5 rounded-lg ${bsl?.status === 'running' ? 'bg-emerald-50 text-emerald-600 dark:bg-emerald-950 dark:text-emerald-300' : bsl?.status === 'error' ? 'bg-red-50 text-red-600 dark:bg-red-950 dark:text-red-300' : 'bg-slate-100 text-slate-400 dark:bg-slate-800'}`}>
            <Code size={20} />
          </div>
          <div className="min-w-0">
            <p className="text-xl font-bold text-slate-900 dark:text-slate-100">
              {bsl?.status === 'running' ? t.common.running : bsl?.status === 'error' ? t.common.error : t.common.stopped}
            </p>
            <p className="text-xs text-slate-500 dark:text-slate-400">BSL LS</p>
          </div>
        </CardBody></Card>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 mb-4">
        <Card><CardBody>
          <CardTitle>{t.dash.bsl}</CardTitle>
          <div className="flex items-center justify-between py-1.5">
            <span className="text-[13px] text-slate-500">{t.bsl.status}</span>
            <Badge tone={bsl?.status === 'running' ? 'green' : bsl?.status === 'error' ? 'red' : 'neutral'}>
              <StatusDot status={bsl?.status} />{bsl?.status || '—'}
            </Badge>
          </div>
          {bsl?.pid != null && (
            <div className="flex items-center justify-between py-1.5 border-t border-slate-100 dark:border-slate-800 mt-1">
              <span className="text-[13px] text-slate-500">{t.dash.pid}</span>
              <span className="text-[13px] font-mono text-slate-700 dark:text-slate-300">{bsl.pid}</span>
            </div>
          )}
          {bsl?.error && (
            <div className="mt-2"><Alert tone="red"><span className="font-mono">{bsl.error}</span></Alert></div>
          )}
        </CardBody></Card>
        {/* REMOVED: Agent Backend card disabled (agent backend removed) */}
      </div>

    </div>
  );
}
