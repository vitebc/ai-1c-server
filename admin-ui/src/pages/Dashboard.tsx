import { useEffect, useState } from 'react';
import { Server, Brain, FileJson, Monitor, Bug } from 'lucide-react';
import { api } from '../api/client';
import type { DashboardData } from '../types';
import { t } from '../i18n';
import { PageHeader, Card, CardBody } from '../components/ui';

export default function Dashboard() {
  const [counts, setCounts] = useState({ servers: 0, skills: 0, configs: 0, appClients: 0, bugNew: 0, bugInProgress: 0 });

  useEffect(() => {
    api.getDashboard().then((d: DashboardData) => {
      setCounts({ servers: d.servers, skills: d.skills, configs: d.configs, appClients: d.app_clients, bugNew: d.bug_new, bugInProgress: d.bug_in_progress });
    }).catch(() => {});
  }, []);

  const cards = [
    { label: t.dash.mcpServers, value: counts.servers, icon: Server, chip: 'bg-blue-50 text-blue-600 dark:bg-blue-950 dark:text-blue-300' },
    { label: t.dash.skills, value: counts.skills, icon: Brain, chip: 'bg-sky-50 text-sky-600 dark:bg-sky-950 dark:text-sky-300' },
    { label: t.dash.configs, value: counts.configs, icon: FileJson, chip: 'bg-emerald-50 text-emerald-600 dark:bg-emerald-950 dark:text-emerald-300' },
    { label: t.dash.appClients, value: counts.appClients, icon: Monitor, chip: 'bg-violet-50 text-violet-600 dark:bg-violet-950 dark:text-violet-300' },
    { label: t.dash.bugReports, value: `${counts.bugNew} / ${counts.bugInProgress}`, icon: Bug, chip: 'bg-red-50 text-red-600 dark:bg-red-950 dark:text-red-300' },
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
      </div>

    </div>
  );
}
