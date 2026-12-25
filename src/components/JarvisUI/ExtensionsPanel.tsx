import { useEffect, useRef, useState } from 'react';
import { subagents, RoleProfile } from '../../lib/jarvis/subagents';
import { getOrchestrator } from '../../lib/jarvis/orchestrator';
import { runTextAssignments, TextReport } from '../../lib/jarvis/text-delegation';
import { PluginCatalogPanel } from './PluginCatalogPanel';

export function ExtensionsPanel() {
  const [roles, setRoles] = useState<RoleProfile[]>([]);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);
  const [revision, setRevision] = useState(0);
  const [goal, setGoal] = useState('');
  const [reports, setReports] = useState<TextReport[]>([]);
  const [running, setRunning] = useState(false);
  const controller = useRef<AbortController | null>(null);

  useEffect(() => () => controller.current?.abort(), []);

  const delegate = async () => {
    if (!goal.trim() || controller.current) return;
    const current = new AbortController();
    controller.current = current;
    setRunning(true);
    setReports([]);
    setError('');
    try {
      const result = await runTextAssignments(
        [{ role: 'researcher', goal }, { role: 'developer', goal }], '',
        (prompt, history, signal) => getOrchestrator().processCommand(prompt, history, signal), current.signal,
      );
      setReports(result);
    } catch (e) { setError(String(e)); }
    finally { controller.current = null; setRunning(false); }
  };

  useEffect(() => {
    let active = true;
    setLoading(true);
    setError('');
    subagents.listRoles().then((profiles) => {
      if (active) { setRoles(profiles); }
    }).catch((e: unknown) => { if (active) setError(String(e)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [revision]);

  return <div style={{ display: 'grid', gap: 10, fontSize: 12 }}>
    <button onClick={() => setRevision((n) => n + 1)} disabled={loading}>Обновить каталог</button>
    {loading && <p>Загрузка…</p>}
    {error && <p role="alert">{error}</p>}
    <h3>Роли субагентов</h3>
    {roles.map((role) => <div key={role.role_id}>
      <strong>{role.display_name}</strong> · {role.timeout_ms / 1000} с
      <div>{role.description}</div>
    </div>)}
    {!loading && !roles.length && <p>Роли недоступны.</p>}
    <h3>Текстовое делегирование</h3>
    <textarea value={goal} onChange={(e) => setGoal(e.target.value)} maxLength={1000} placeholder="Задача для исследователя и разработчика" />
    <div><button disabled={running || !goal.trim()} onClick={() => void delegate()}>Запросить выводы</button>{' '}
      {running && <button onClick={() => controller.current?.abort()}>Отменить</button>}</div>
    {reports.map((report) => <div key={report.role}>
      <strong>{report.role} · {report.status}</strong><p style={{ whiteSpace: 'pre-wrap' }}>{report.summary}</p>
    </div>)}
    <PluginCatalogPanel />
  </div>;
}
