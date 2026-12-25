import { useEffect, useState } from 'react';
import { integrations, IntegrationView } from '../../lib/jarvis/integrations';

export function IntegrationsPanel() {
  const [items, setItems] = useState<IntegrationView[]>([]);
  const [message, setMessage] = useState('');
  const [revision, setRevision] = useState(0);
  const [loading, setLoading] = useState(true);
  useEffect(() => {
    let active = true;
    setLoading(true);
    setMessage('');
    integrations.list().then((list) => { if (active) setItems(list); })
      .catch((error: unknown) => { if (active) setMessage(String(error)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [revision]);

  return <section style={{ display: 'grid', gap: 10, fontSize: 12 }}>
    <h3>Интеграции</h3>
    <button disabled={loading} onClick={() => setRevision((n) => n + 1)}>Обновить список</button>
    {loading && <p>Загрузка…</p>}
    {!loading && !items.length && !message && <p>Интеграций пока нет.</p>}
    {items.map((item) => <article key={item.id} style={{ border: '1px solid var(--border-color)', padding: 8 }}>
      <strong>{item.name}</strong> · {item.kind}
      <div>Состояние: {item.status}</div>
      <div>Включена: {item.enabled ? 'да' : 'нет'} · Секрет настроен: {item.secret_configured ? 'да' : 'нет'}</div>
      {item.endpoint && <div>Endpoint: {item.endpoint}</div>}
      {item.last_error && <div role="alert">{item.last_error}</div>}
      {item.kind === 'mcp_server' && <div>MCP tools обнаружено: {item.discovered_tools.length}</div>}
    </article>)}
    <div role="status">{message}</div>
  </section>;
}
