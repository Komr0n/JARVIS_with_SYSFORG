// src/lib/jarvis/skill-registry.ts
// Реестр навыков: CRUD + localStorage/Tauri FS хранение

import { Skill, SandboxLevel, validateSkillSandbox } from './sandbox';
export type { Skill };

const isTauri = typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);
const LS_KEY = 'jarvis-skills';
const LEARNED_LS_KEY = 'jarvis-learned-phrases-v2';
const LEGACY_LEARNED_LS_KEY = 'jarvis-learned-phrases';
const STATS_LS_KEY = 'jarvis-skill-stats';
const MAX_LEARNED_PHRASES_PER_SKILL = 20;

// One-time cleanup of poisoned v1 auto-learned phrases created before E5 margin calibration
if (typeof window !== 'undefined' && window.localStorage) {
  try { window.localStorage.removeItem(LEGACY_LEARNED_LS_KEY); } catch { /* ok */ }
}

interface LearnedStore {
  [skillId: string]: { ru: string[]; en: string[] };
}

interface SkillStatsStore {
  [skillId: string]: { executionCount: number; lastExecutedAt: string };
}

let _learnedCache: LearnedStore | null = null;
let _statsCache: SkillStatsStore | null = null;
let _indexSynced = false;

function normalizePhrase(raw: string): string {
  return raw
    .trim()
    .toLowerCase()
    .replace(/^(эй[\s,]+|hey[\s,]+|слушай[\s,]+)?(джарвис|джарвес|дарвис|jarvis|жарвис|джарвіс)[\s,:.;!?-]*/i, '')
    .replace(/[.,!?;:…]+$/g, '')
    .replace(/\s+/g, ' ')
    .trim();
}

function toRustSlots(slots?: Skill['slots']): Record<string, { default?: string; context_words?: string[]; pattern?: string }> | undefined {
  if (!slots || Object.keys(slots).length === 0) return undefined;
  const out: Record<string, { default?: string; context_words?: string[]; pattern?: string }> = {};
  for (const [k, v] of Object.entries(slots)) {
    out[k] = {
      default: v.default,
      context_words: v.contextWords,
      pattern: v.pattern,
    };
  }
  return out;
}

function loadLearnedFromLs(): LearnedStore {
  try {
    const raw = localStorage.getItem(LEARNED_LS_KEY);
    return raw ? (JSON.parse(raw) as LearnedStore) : {};
  } catch {
    return {};
  }
}

function loadStatsFromLs(): SkillStatsStore {
  try {
    const raw = localStorage.getItem(STATS_LS_KEY);
    return raw ? (JSON.parse(raw) as SkillStatsStore) : {};
  } catch {
    return {};
  }
}

async function readLearnedStore(): Promise<LearnedStore> {
  if (_learnedCache) return _learnedCache;
  if (isTauri) {
    try {
      const { readTextFile, exists } = await import('@tauri-apps/plugin-fs');
      const { appDataDir } = await import('@tauri-apps/api/path');
      const path = `${await appDataDir()}sysforge/learned-phrases-v2.json`;
      if (await exists(path)) {
        _learnedCache = JSON.parse(await readTextFile(path)) as LearnedStore;
        return _learnedCache;
      }
    } catch { /* fallback */ }
  }
  _learnedCache = loadLearnedFromLs();
  return _learnedCache;
}

async function writeLearnedStore(store: LearnedStore): Promise<void> {
  _learnedCache = store;
  try { localStorage.setItem(LEARNED_LS_KEY, JSON.stringify(store)); } catch { /* ok */ }
  if (isTauri) {
    try {
      const { writeTextFile, mkdir, exists } = await import('@tauri-apps/plugin-fs');
      const { appDataDir } = await import('@tauri-apps/api/path');
      const dir = `${await appDataDir()}sysforge`;
      if (!(await exists(dir))) await mkdir(dir, { recursive: true });
      await writeTextFile(`${dir}/learned-phrases-v2.json`, JSON.stringify(store, null, 2));
    } catch (err) {
      console.warn('[SkillRegistry] Failed to persist learned phrases:', err);
    }
  }
}

async function readStatsStore(): Promise<SkillStatsStore> {
  if (_statsCache) return _statsCache;
  _statsCache = loadStatsFromLs();
  return _statsCache;
}

function writeStatsStore(store: SkillStatsStore): void {
  _statsCache = store;
  try { localStorage.setItem(STATS_LS_KEY, JSON.stringify(store)); } catch { /* ok */ }
}

// ─── Сериализация ─────────────────────────────────────────────────────────────

function serializeSkill(skill: Skill): string {
  return JSON.stringify(skill, null, 2);
}

function deserializeSkill(raw: string): Skill {
  return JSON.parse(raw) as Skill;
}

// ─── Tauri FS операции ────────────────────────────────────────────────────────

async function getTauriSkillsDir(): Promise<string> {
  const { appDataDir } = await import('@tauri-apps/api/path');
  const base = await appDataDir();
  return `${base}sysforge/skills`;
}

async function tauriSaveSkill(skill: Skill): Promise<void> {
  const { writeTextFile, mkdir, exists } = await import('@tauri-apps/plugin-fs');
  const dir = await getTauriSkillsDir();
  const dirExists = await exists(dir);
  if (!dirExists) await mkdir(dir, { recursive: true });
  await writeTextFile(`${dir}/${skill.id}.json`, serializeSkill(skill));
}

async function tauriLoadSkill(id: string): Promise<Skill | null> {
  try {
    const { readTextFile, exists } = await import('@tauri-apps/plugin-fs');
    const dir = await getTauriSkillsDir();
    const path = `${dir}/${id}.json`;
    const fileExists = await exists(path);
    if (!fileExists) return null;
    const raw = await readTextFile(path);
    return deserializeSkill(raw);
  } catch {
    return null;
  }
}

async function tauriListSkills(): Promise<Skill[]> {
  try {
    const { readDir, readTextFile, exists } = await import('@tauri-apps/plugin-fs');
    const dir = await getTauriSkillsDir();
    const dirExists = await exists(dir);
    if (!dirExists) return [];
    const entries = await readDir(dir);
    const skills: Skill[] = [];
    for (const entry of entries) {
      if (entry.name?.endsWith('.json')) {
        try {
          const raw = await readTextFile(`${dir}/${entry.name}`);
          skills.push(deserializeSkill(raw));
        } catch { /* пропускаем битые файлы */ }
      }
    }
    return skills;
  } catch {
    return [];
  }
}

async function tauriDeleteSkill(id: string): Promise<void> {
  const { remove, exists } = await import('@tauri-apps/plugin-fs');
  const dir = await getTauriSkillsDir();
  const path = `${dir}/${id}.json`;
  const fileExists = await exists(path);
  if (fileExists) await remove(path);
}

// ─── localStorage операции ────────────────────────────────────────────────────

function lsGetAll(): Record<string, Skill> {
  try {
    const raw = localStorage.getItem(LS_KEY);
    return raw ? JSON.parse(raw) : {};
  } catch {
    return {};
  }
}

function lsSetAll(skills: Record<string, Skill>): void {
  localStorage.setItem(LS_KEY, JSON.stringify(skills));
}

// ─── SkillRegistry ────────────────────────────────────────────────────────────

export class SkillRegistry {
  async saveSkill(skill: Skill): Promise<void> {
    const validation = validateSkillSandbox(skill);
    if (!validation.valid) {
      throw new Error(
        `Навык "${skill.id}" требует sandbox выше указанного ` +
          `(инструмент "${validation.violatingTool}" превышает "${skill.sandbox}")`
      );
    }

    if (isTauri) {
      await tauriSaveSkill(skill);
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        const allPhrases = [...(skill.phrases.ru || []), ...(skill.phrases.en || [])];
        await invoke('jarvis_reindex_skill', {
          skillId: skill.id,
          phrases: allPhrases,
          slots: toRustSlots(skill.slots) ?? null,
        }).catch(() => {});
      } catch { /* ONNX может быть недоступен */ }
    } else {
      const all = lsGetAll();
      all[skill.id] = skill;
      lsSetAll(all);
    }
  }

  async loadSkill(id: string): Promise<Skill | null> {
    if (isTauri) {
      const found = await tauriLoadSkill(id);
      if (found) return found;
    } else {
      const all = lsGetAll();
      if (all[id]) return all[id];
    }
    return null;
  }

  async listSkills(): Promise<Skill[]> {
    const userSkills = isTauri ? await tauriListSkills() : Object.values(lsGetAll());
    const stats = await readStatsStore();
    return userSkills.map((s) => ({
      ...s,
      executionCount: Math.max(s.executionCount || 0, stats[s.id]?.executionCount || 0),
      lastExecutedAt: stats[s.id]?.lastExecutedAt || s.lastExecutedAt,
    }));
  }

  /** All skills (builtins merged with auto-learned phrases + user-created skills). */
  async getAllSkills(): Promise<Skill[]> {
    const [learned, stats, userSkills] = await Promise.all([
      readLearnedStore(),
      readStatsStore(),
      this.listSkills(),
    ]);
    const userIds = new Set(userSkills.map((s) => s.id));
    const builtins = this.getBuiltinSkills()
      .filter((b) => !userIds.has(b.id))
      .map((b) => {
        const extra = learned[b.id];
        const st = stats[b.id];
        const ru = Array.from(new Set([...(b.phrases.ru || []), ...(extra?.ru || [])]));
        const en = Array.from(new Set([...(b.phrases.en || []), ...(extra?.en || [])]));
        return {
          ...b,
          phrases: { ru, en },
          executionCount: st?.executionCount ?? b.executionCount,
          lastExecutedAt: st?.lastExecutedAt ?? b.lastExecutedAt,
        };
      });
    return [...builtins, ...userSkills];
  }

  /**
   * Auto-learn a new phrase phrasing for an existing skill (builtin or user).
   * Persists to disk/localStorage and immediately re-indexes the Rust intent engine.
   */
  async learnPhrase(skillId: string, rawPhrase: string): Promise<boolean> {
    const phrase = normalizePhrase(rawPhrase);
    if (!phrase || phrase.length < 4 || phrase.length > 80) return false;
    // Do not learn questions or complaints
    if (/(почему|зачем|что\s+случил|не\s+работа|не\s+открыл|не\s+запусти|привет|спасибо)/i.test(phrase)) {
      return false;
    }

    const isCyrillic = /[а-яё]/i.test(phrase);
    const langKey: 'ru' | 'en' = isCyrillic ? 'ru' : 'en';

    const allSkills = await this.getAllSkills();
    const skill = allSkills.find((s) => s.id === skillId);
    if (!skill) return false;

    const existing = [...(skill.phrases.ru || []), ...(skill.phrases.en || [])].map(normalizePhrase);
    if (existing.includes(phrase)) return false;

    if (skill.createdBy === 'user') {
      const target = await this.loadSkill(skillId);
      if (!target) return false;
      const list = [...(target.phrases[langKey] || [])];
      if (list.length >= MAX_LEARNED_PHRASES_PER_SKILL + 10) return false;
      list.push(phrase);
      target.phrases = { ...target.phrases, [langKey]: list };
      await this.saveSkill(target);
      console.info(`[SkillRegistry] Learned phrase "${phrase}" for user skill "${skillId}"`);
      return true;
    }

    // Built-in skill: store learned alias separately so builtins stay clean
    const store = await readLearnedStore();
    const entry = store[skillId] || { ru: [], en: [] };
    if (entry[langKey].length >= MAX_LEARNED_PHRASES_PER_SKILL) return false;
    entry[langKey] = [...entry[langKey], phrase];
    store[skillId] = entry;
    await writeLearnedStore(store);

    if (isTauri) {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        const combinedPhrases = Array.from(new Set([
          ...(skill.phrases.ru || []),
          ...(skill.phrases.en || []),
          phrase,
        ]));
        await invoke('jarvis_reindex_skill', {
          skillId: skill.id,
          phrases: combinedPhrases,
          slots: toRustSlots(skill.slots) ?? null,
        }).catch(() => {});
      } catch { /* ok */ }
    }
    console.info(`[SkillRegistry] Learned phrase "${phrase}" for builtin skill "${skillId}"`);
    return true;
  }

  /** Record skill execution count without duplicating builtin skills into user storage. */
  async recordExecution(skill: Skill): Promise<void> {
    const stats = await readStatsStore();
    const prev = stats[skill.id]?.executionCount ?? skill.executionCount ?? 0;
    stats[skill.id] = {
      executionCount: prev + 1,
      lastExecutedAt: new Date().toISOString(),
    };
    writeStatsStore(stats);
    if (skill.createdBy === 'user') {
      const target = await this.loadSkill(skill.id);
      if (target) {
        target.executionCount = stats[skill.id].executionCount;
        target.lastExecutedAt = stats[skill.id].lastExecutedAt;
        if (isTauri) {
          await tauriSaveSkill(target).catch(() => {});
        } else {
          const all = lsGetAll();
          all[target.id] = target;
          lsSetAll(all);
        }
      }
    }
  }

  /** Synchronize ALL builtin (+ learned) and user skills into the Rust semantic index. */
  async syncIntentIndex(force = false): Promise<void> {
    if (!isTauri) return;
    if (_indexSynced && !force) return;
    _indexSynced = true;
    try {
      const allSkills = await this.getAllSkills();
      const payload = allSkills.map((s) => ({
        id: s.id,
        phrases: Array.from(new Set([...(s.phrases.ru || []), ...(s.phrases.en || [])])),
        slots: toRustSlots(s.slots) ?? null,
      }));
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('jarvis_build_intent_index', { skills: payload, replace: true });
      console.info(`[SkillRegistry] Synced ${payload.length} skills to Rust intent index`);
    } catch (err) {
      _indexSynced = false;
      console.warn('[SkillRegistry] Failed to sync intent index:', err);
    }
  }

  async deleteSkill(id: string): Promise<void> {
    if (isTauri) {
      await tauriDeleteSkill(id);
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('jarvis_reindex_skill', {
          skillId: id,
          phrases: null,
          slots: null,
        }).catch(() => {});
      } catch { /* ok */ }
    } else {
      const all = lsGetAll();
      delete all[id];
      lsSetAll(all);
    }
  }

  async exportSkill(id: string): Promise<string> {
    const skill = await this.loadSkill(id);
    if (!skill) {
      const builtin = this.getBuiltinSkills().find((s) => s.id === id);
      if (builtin) return JSON.stringify(builtin, null, 2);
      throw new Error(`Навык "${id}" не найден.`);
    }
    return JSON.stringify(skill, null, 2);
  }

  async importSkillFromContent(content: string): Promise<Skill> {
    const skill = JSON.parse(content) as Skill;
    if (!skill.id || !skill.displayName || !Array.isArray(skill.steps)) {
      throw new Error('Некорректная структура файла навыка (отсутствуют id, displayName или steps).');
    }
    const validation = validateSkillSandbox(skill);
    if (!validation.valid) {
      throw new Error(`Импорт отклонён: навык требует уровень безопасности выше заявленного (${validation.violatingTool})`);
    }
    await this.saveSkill(skill);
    return skill;
  }

  /** Создать новый навык с дефолтными значениями */
  createEmpty(): Skill {
    return {
      id: `skill-${Date.now()}`,
      displayName: 'Новый навык',
      description: '',
      category: 'general',
      createdBy: 'user',
      sandbox: SandboxLevel.Minimal,
      phrases: { ru: [], en: [] },
      slots: {},
      steps: [],
      executionCount: 0,
      createdAt: new Date().toISOString(),
    };
  }

  /** Встроенные системные навыки */
  getBuiltinSkills(): Skill[] {
    return [
      {
        id: 'builtin-ping-gateway',
        displayName: 'Пинг шлюза',
        description: 'Пингует 192.168.1.1 и возвращает результат',
        category: 'network',
        createdBy: 'system',
        sandbox: SandboxLevel.Standard,
        phrases: {
          ru: [
            'пингани шлюз',
            'проверь пинг до роутера',
            'пингуй гейтвей',
            'какой пинг',
            'проверь задержку сети',
            'пропингуй шлюз',
            'проверь соединение со шлюзом',
          ],
          en: ['ping the gateway', 'check gateway latency', 'test router ping', 'ping network gateway'],
        },
        slots: { host: { default: '192.168.1.1', pattern: 'ip_or_hostname' } },
        steps: [{ tool: 'ping_host', args: { host: '{host}' } }],
        executionCount: 0,
        createdAt: new Date().toISOString(),
      },
      {
        id: 'builtin-system-status',
        displayName: 'Статус системы',
        description: 'Показывает CPU, RAM и состояние системы',
        category: 'system',
        createdBy: 'system',
        sandbox: SandboxLevel.Standard,
        phrases: {
          ru: [
            'статус системы',
            'как система',
            'покажи состояние',
            'что с железом',
            'нагрузка на систему',
            'состояние пк',
            'мониторинг системы',
          ],
          en: ['system status', 'show system info', 'how is the system', 'hardware load', 'pc status'],
        },
        slots: {},
        steps: [{ tool: 'get_system_status', args: {} }],
        executionCount: 0,
        createdAt: new Date().toISOString(),
      },
      {
        id: 'builtin-open-processes',
        displayName: 'Диспетчер задач',
        description: 'Открывает менеджер процессов',
        category: 'system',
        createdBy: 'system',
        sandbox: SandboxLevel.Minimal,
        phrases: {
          ru: [
            'открой процессы',
            'диспетчер задач',
            'покажи процессы',
            'запущенные программы',
            'список процессов',
            'управление процессами',
            'менеджер задач',
          ],
          en: ['open processes', 'task manager', 'show processes', 'running programs', 'process manager'],
        },
        slots: {},
        steps: [{ tool: 'open_app', args: { appId: 'processes' } }],
        executionCount: 0,
        createdAt: new Date().toISOString(),
      },
      {
        id: 'builtin-open-calc',
        displayName: 'Калькулятор Windows',
        description: 'Запускает системный калькулятор',
        category: 'system',
        createdBy: 'system',
        sandbox: SandboxLevel.Minimal,
        phrases: {
          ru: [
            'калькулятор',
            'открой калькулятор',
            'посчитай',
            'запусти калькулятор',
            'включи калькулятор',
            'запусти расчет',
            'вызови калькулятор',
          ],
          en: ['calculator', 'open calculator', 'launch calc', 'start calculator'],
        },
        slots: {},
        steps: [{ tool: 'open_system_app', args: { program: 'calc.exe', displayName: 'Калькулятор' } }],
        executionCount: 0,
        createdAt: new Date().toISOString(),
      },
      {
        id: 'builtin-close-calc',
        displayName: 'Закрыть калькулятор',
        description: 'Завершает работу процесса калькулятора',
        category: 'system',
        createdBy: 'system',
        sandbox: SandboxLevel.Standard,
        phrases: {
          ru: [
            'закрой калькулятор',
            'заверши калькулятор',
            'выключи калькулятор',
            'убери калькулятор',
            'выруби кальк',
            'закрой расчет',
          ],
          en: ['close calculator', 'quit calculator', 'kill calc', 'exit calculator'],
        },
        slots: {},
        steps: [{ tool: 'close_os_app', args: { appName: 'CalculatorApp.exe', allProcessNames: ['CalculatorApp.exe', 'calc.exe', 'calculatorapp', 'calc'] } }],
        executionCount: 0,
        createdAt: new Date().toISOString(),
      },
      {
        id: 'builtin-open-notepad',
        displayName: 'Блокнот',
        description: 'Открывает текстовый редактор Блокнот',
        category: 'system',
        createdBy: 'system',
        sandbox: SandboxLevel.Minimal,
        phrases: {
          ru: [
            'блокнот',
            'открой блокнот',
            'запусти блокнот',
            'текстовый документ',
            'создай заметку',
            'включи блокнот',
            'открой текстовый редактор',
          ],
          en: ['notepad', 'open notepad', 'launch notepad', 'text editor', 'new note'],
        },
        slots: {},
        steps: [{ tool: 'open_system_app', args: { program: 'notepad.exe', displayName: 'Блокнот' } }],
        executionCount: 0,
        createdAt: new Date().toISOString(),
      },
      {
        id: 'builtin-close-notepad',
        displayName: 'Закрыть блокнот',
        description: 'Завершает процесс Блокнота',
        category: 'system',
        createdBy: 'system',
        sandbox: SandboxLevel.Standard,
        phrases: {
          ru: [
            'закрой блокнот',
            'заверши блокнот',
            'выключи блокнот',
            'убери блокнот',
            'выруби блокнот',
            'закрой редактор заметок',
          ],
          en: ['close notepad', 'quit notepad', 'kill notepad', 'exit notepad'],
        },
        slots: {},
        steps: [{ tool: 'close_os_app', args: { appName: 'notepad.exe', allProcessNames: ['notepad.exe', 'notepad'] } }],
        executionCount: 0,
        createdAt: new Date().toISOString(),
      },
      {
        id: 'builtin-open-browser',
        displayName: 'Браузер',
        description: 'Открывает веб-браузер',
        category: 'general',
        createdBy: 'system',
        sandbox: SandboxLevel.Minimal,
        phrases: {
          ru: [
            'браузер',
            'открой браузер',
            'в интернет',
            'интернет',
            'запусти веб-браузер',
            'открой хром',
            'выйди в сеть',
          ],
          en: ['browser', 'open browser', 'web', 'launch browser', 'open web'],
        },
        slots: { url: { default: 'https://google.com', pattern: 'url' } },
        steps: [{ tool: 'open_url', args: { url: '{url}' } }],
        executionCount: 0,
        createdAt: new Date().toISOString(),
      },
      {
        id: 'builtin-theme-dark',
        displayName: 'Тёмная тема',
        description: 'Переключает тему на Dark',
        category: 'general',
        createdBy: 'system',
        sandbox: SandboxLevel.Minimal,
        phrases: {
          ru: [
            'тёмная тема',
            'включи тёмную тему',
            'ночной режим',
            'сделай темно',
            'переключи на темную',
            'темный стиль оформления',
          ],
          en: ['dark theme', 'set dark theme', 'night mode', 'dark mode', 'switch to dark'],
        },
        slots: {},
        steps: [{ tool: 'set_theme', args: { theme: 'dark' } }],
        executionCount: 0,
        createdAt: new Date().toISOString(),
      },
      {
        id: 'builtin-bg-matrix',
        displayName: 'Фон Матрица',
        description: 'Устанавливает анимированный фон Matrix Rain',
        category: 'general',
        createdBy: 'system',
        sandbox: SandboxLevel.Minimal,
        phrases: {
          ru: [
            'фон матрица',
            'включи матрицу',
            'матричный фон',
            'анимация матрицы',
            'зеленый код матрицы',
            'эффект дождя матрицы',
          ],
          en: ['matrix background', 'set matrix bg', 'matrix mode', 'matrix rain', 'matrix wallpaper'],
        },
        slots: {},
        steps: [{ tool: 'set_background', args: { background: 'matrix' } }],
        executionCount: 0,
        createdAt: new Date().toISOString(),
      },
    ];
  }
}

export const skillRegistry = new SkillRegistry();
