import { useCallback, useEffect, useState } from 'react';
import { InstalledPlugin, PluginInstallPreview, PluginManifest, plugins } from '../../lib/jarvis/plugins';

const fieldStyle = { background: '#101923', color: '#e5eef8', border: '1px solid #45566b', borderRadius: 4, padding: 6 };

export function PluginCatalogPanel() {
  const [items, setItems] = useState<InstalledPlugin[]>([]);
  const [query, setQuery] = useState('');
  const [manifestText, setManifestText] = useState('');
  const [manifest, setManifest] = useState<PluginManifest | null>(null);
  const [preview, setPreview] = useState<PluginInstallPreview | null>(null);
  const [status, setStatus] = useState('');
  const [busy, setBusy] = useState(false);
  const refresh = useCallback(async () => { setItems(await plugins.list()); }, []);
  useEffect(() => { void refresh().catch((e: unknown) => setStatus(String(e))); }, [refresh]);

  const perform = async (action: () => Promise<void>) => {
    setBusy(true);
    try { await action(); await refresh(); setStatus('Готово'); }
    catch (e) { setStatus(String(e)); }
    finally { setBusy(false); }
  };
  const changeText = (text: string) => { setManifestText(text); setManifest(null); setPreview(null); };
  const inspect = () => perform(async () => {
    const parsed: unknown = JSON.parse(manifestText);
    if (!parsed || typeof parsed !== 'object' || !('id' in parsed) || typeof parsed.id !== 'string' ||
        !('version' in parsed) || typeof parsed.version !== 'string') throw new Error('В манифесте нужны id и version');
    const candidate = parsed as PluginManifest;
    const result = await plugins.previewInstall(candidate);
    setManifest(candidate); setPreview(result);
  });
  const existing = manifest ? items.find((p) => p.manifest.id === manifest.id) : undefined;
  const visible = items.filter(({ manifest: m }) => `${m.name} ${m.id} ${m.description}`.toLowerCase().includes(query.trim().toLowerCase()));

  return <section style={{ display: 'grid', gap: 10 }}>
    <h3>Каталог плагинов</h3>
    <div style={{ display: 'flex', gap: 6 }}>
      <input style={fieldStyle} value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Поиск плагина" />
      <button disabled={busy} onClick={() => void perform(async () => {})}>Обновить</button>
    </div>
    {!visible.length && <p>Плагины не найдены.</p>}
    {visible.map((plugin) => <details key={plugin.manifest.id}>
      <summary>{plugin.manifest.name} · {plugin.manifest.version} · {plugin.state}</summary>
      <p>{plugin.manifest.description}</p>
      <p>Автор: {plugin.manifest.author} · API {plugin.manifest.api_version}</p>
      <p>Инструменты: {plugin.manifest.tools.map((t) => t.tool_id).join(', ') || 'нет'}</p>
      <p>Зависимости: {plugin.manifest.dependencies.map((d) => d.plugin_id).join(', ') || 'нет'}</p>
      <p>{plugin.sandbox_note}</p>
      {plugin.last_error && <p role="alert">{plugin.last_error}</p>}
      <div style={{ display: 'flex', gap: 6 }}>
        <button disabled={busy} onClick={() => void perform(async () => {
          await plugins.setEnabled(plugin.manifest.id, plugin.state !== 'enabled');
        })}>{plugin.state === 'enabled' ? 'Отключить' : 'Включить'}</button>
        <button disabled={busy} onClick={() => {
          if (window.confirm(`Удалить плагин ${plugin.manifest.name}?`)) {
            void perform(() => plugins.uninstall(plugin.manifest.id));
          }
        }}>Удалить</button>
        <button onClick={() => changeText(JSON.stringify(plugin.manifest, null, 2))}>Загрузить манифест</button>
      </div>
    </details>)}
    <h3>Установка и обновление</h3>
    <input type="file" accept=".json,application/json" onChange={(e) => {
      const file = e.target.files?.[0];
      if (file) void file.text().then(changeText).catch((err: unknown) => setStatus(String(err)));
    }} />
    <textarea style={fieldStyle} value={manifestText} onChange={(e) => changeText(e.target.value)} placeholder="Манифест JSON" rows={6} />
    <button disabled={busy || !manifestText.trim()} onClick={() => void inspect()}>Предпросмотр</button>
    {preview && manifest && <div>
      <p>{preview.name} · {preview.version} · {preview.api_compatible ? 'API совместим' : 'API несовместим'}</p>
      <p>Инструменты: {preview.tools.join(', ') || 'нет'}</p>
      <p>Запрошенные scopes: {preview.requested_scopes.join(', ') || 'нет'}</p>
      <p>Недостающие зависимости: {preview.missing_dependencies.join(', ') || 'нет'}</p>
      <p>{preview.sandbox_note}</p>
      {preview.error && <p role="alert">{preview.error}</p>}
      <button disabled={busy || !preview.api_compatible || !!preview.error || preview.requested_scopes.length > 0}
        onClick={() => void perform(async () => {
          if (existing) await plugins.update(manifest, []);
          else await plugins.install(manifest, []);
          changeText('');
        })}>{existing ? 'Обновить плагин' : 'Установить плагин'}</button>
      {!!preview.requested_scopes.length && <p>Установка с дополнительными scopes через эту форму недоступна.</p>}
    </div>}
    <div role="status">{status}</div>
  </section>;
}
