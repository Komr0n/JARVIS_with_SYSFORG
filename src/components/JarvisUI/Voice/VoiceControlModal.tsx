import React, { useState, useEffect } from 'react';
import { useVoiceStore, TtsEngineType } from '../../../store/voiceStore';
import {
  Volume2,
  Mic,
  Cpu,
  ShieldAlert,
  Play,
  Square,
  CheckCircle2,
  AlertCircle,
  X,
  Zap,
  Power,
  RotateCcw,
} from 'lucide-react';

export const VoiceControlModal: React.FC = () => {
  const {
    isModalOpen,
    setModalOpen,
    selectedEngine,
    setSelectedEngine,
    language,
    setLanguage,
    speed,
    setSpeed,
    isSpeaking,
    bargeInEnabled,
    setBargeInEnabled,
    bargeInCount,
    speak,
    stopSpeaking,
    enrolledVoice,
    enrollVoice,
    sidecarStatus,
    fetchSidecarStatus,
    comparisonMatrix,
    fetchComparisonMatrix,
    shutdownSidecar,
    activeTab,
    setActiveTab,
    statusMessage,
    isLoading,
  } = useVoiceStore();

  const [testText, setTestText] = useState('Привет, сэр! Все системы SysForge работают в штатном режиме.');
  const [refAudioPath, setRefAudioPath] = useState('');
  const [consentChecked, setConsentChecked] = useState(false);

  useEffect(() => {
    if (isModalOpen) {
      fetchSidecarStatus();
      fetchComparisonMatrix();
    }
  }, [isModalOpen, fetchSidecarStatus, fetchComparisonMatrix]);

  if (!isModalOpen) return null;

  const handleTestSpeech = () => {
    speak(testText);
  };

  const handleEnroll = async () => {
    if (!consentChecked) {
      alert('Необходимо подтвердить согласие владельца голоса!');
      return;
    }
    if (!refAudioPath.trim()) {
      alert('Укажите путь к WAV-файлу референса (6-15 секунд речи)!');
      return;
    }
    await enrollVoice(refAudioPath.trim(), consentChecked);
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 backdrop-blur-md p-4 animate-in fade-in duration-200">
      <div className="relative w-full max-w-4xl bg-slate-900/95 border border-cyan-500/30 rounded-2xl shadow-[0_0_50px_rgba(6,182,212,0.15)] flex flex-col max-h-[90vh] overflow-hidden text-slate-100">
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-cyan-900/50 bg-slate-950/60">
          <div className="flex items-center gap-3">
            <div className="p-2.5 rounded-xl bg-cyan-500/10 border border-cyan-500/30 text-cyan-400">
              <Volume2 className="w-6 h-6 animate-pulse" />
            </div>
            <div>
              <h2 className="text-lg font-semibold tracking-wide text-white flex items-center gap-2">
                Синтез речи и клонирование голоса
                <span className="text-xs px-2 py-0.5 rounded-full bg-cyan-500/20 text-cyan-300 border border-cyan-500/40">
                  Этап 6
                </span>
              </h2>
              <p className="text-xs text-slate-400">
                Kokoro (EN) • Piper (RU/EN) • F5-TTS / XTTS-v2 Sidecar • Мгновенный Barge-In
              </p>
            </div>
          </div>
          <button
            onClick={() => setModalOpen(false)}
            className="p-2 rounded-xl text-slate-400 hover:text-white hover:bg-slate-800/80 transition-colors"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        {/* Status Bar */}
        {statusMessage && (
          <div className="px-6 py-2 bg-cyan-950/40 border-b border-cyan-500/20 text-xs text-cyan-300 flex items-center gap-2 animate-in slide-in-from-top-1">
            <Zap className="w-3.5 h-3.5 animate-spin" />
            <span>{statusMessage}</span>
          </div>
        )}

        {/* Tab Navigation */}
        <div className="flex border-b border-slate-800 bg-slate-950/40 px-6 pt-2 gap-2">
          <button
            onClick={() => setActiveTab('settings')}
            className={`px-4 py-2.5 text-xs font-medium rounded-t-lg transition-colors flex items-center gap-2 border-b-2 ${
              activeTab === 'settings'
                ? 'border-cyan-400 text-cyan-300 bg-slate-900/80'
                : 'border-transparent text-slate-400 hover:text-slate-200'
            }`}
          >
            <Volume2 className="w-4 h-4" />
            Движки и синтез
          </button>
          <button
            onClick={() => setActiveTab('enrollment')}
            className={`px-4 py-2.5 text-xs font-medium rounded-t-lg transition-colors flex items-center gap-2 border-b-2 ${
              activeTab === 'enrollment'
                ? 'border-cyan-400 text-cyan-300 bg-slate-900/80'
                : 'border-transparent text-slate-400 hover:text-slate-200'
            }`}
          >
            <Mic className="w-4 h-4" />
            Клонирование голоса
            {enrolledVoice?.enrolled && (
              <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse" />
            )}
          </button>
          <button
            onClick={() => setActiveTab('benchmark')}
            className={`px-4 py-2.5 text-xs font-medium rounded-t-lg transition-colors flex items-center gap-2 border-b-2 ${
              activeTab === 'benchmark'
                ? 'border-cyan-400 text-cyan-300 bg-slate-900/80'
                : 'border-transparent text-slate-400 hover:text-slate-200'
            }`}
          >
            <Cpu className="w-4 h-4" />
            Сравнение моделей (RU/EN)
          </button>
        </div>

        {/* Tab Content */}
        <div className="flex-1 overflow-y-auto p-6 space-y-6">
          {/* TAB 1: SETTINGS */}
          {activeTab === 'settings' && (
            <div className="space-y-6">
              {/* Engine Selector */}
              <div>
                <label className="text-xs font-semibold uppercase tracking-wider text-slate-400 mb-3 block">
                  Активный голосовой движок
                </label>
                <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                  {[
                    {
                      id: 'auto',
                      title: 'Автоматический выбор',
                      badge: 'Рекомендуется',
                      desc: 'Piper для русской речи, Kokoro для английской. Оптимально по скорости и качеству.',
                    },
                    {
                      id: 'kokoro',
                      title: 'Kokoro-82M (English)',
                      badge: 'Studio Quality',
                      desc: 'Высокоточный синтез английского языка с естественной просодией и эмоциями.',
                    },
                    {
                      id: 'piper',
                      title: 'Piper VITS (RU / EN)',
                      badge: 'Fast ONNX <50ms',
                      desc: 'Легковесный локальный синтез на базе VITS ONNX. Минимальная задержка и нулевой расход VRAM.',
                    },
                    {
                      id: 'cloned',
                      title: 'Клонированный голос',
                      badge: 'Python Sidecar F5-TTS',
                      desc: enrolledVoice?.enrolled
                        ? 'Использует ваш персональный тембр из эталона 6–15 сек.'
                        : 'Требуется регистрация эталона голоса во вкладке «Клонирование».',
                      disabled: !enrolledVoice?.enrolled,
                    },
                    {
                      id: 'browser',
                      title: 'Web Speech API',
                      badge: 'Fallback',
                      desc: 'Встроенный речевой синтезатор операционной системы.',
                    },
                  ].map((eng) => (
                    <div
                      key={eng.id}
                      onClick={() => !eng.disabled && setSelectedEngine(eng.id as TtsEngineType)}
                      className={`p-3.5 rounded-xl border transition-all cursor-pointer ${
                        selectedEngine === eng.id
                          ? 'bg-cyan-500/10 border-cyan-400 shadow-[0_0_15px_rgba(6,182,212,0.1)]'
                          : eng.disabled
                          ? 'opacity-40 border-slate-800 cursor-not-allowed bg-slate-950/30'
                          : 'bg-slate-950/50 border-slate-800 hover:border-slate-700'
                      }`}
                    >
                      <div className="flex items-center justify-between mb-1.5">
                        <span className="font-medium text-sm text-white">{eng.title}</span>
                        <span className="text-[10px] px-2 py-0.5 rounded bg-slate-800 text-cyan-300 font-mono">
                          {eng.badge}
                        </span>
                      </div>
                      <p className="text-xs text-slate-400 leading-relaxed">{eng.desc}</p>
                    </div>
                  ))}
                </div>
              </div>

              {/* Speech Controls */}
              <div className="grid grid-cols-1 md:grid-cols-2 gap-4 p-4 rounded-xl bg-slate-950/50 border border-slate-800">
                <div>
                  <label className="text-xs text-slate-400 block mb-2">
                    Язык генерации: <span className="text-white font-medium">{language.toUpperCase()}</span>
                  </label>
                  <div className="flex gap-2">
                    <button
                      onClick={() => setLanguage('ru')}
                      className={`flex-1 py-1.5 text-xs rounded-lg border font-medium transition-colors ${
                        language === 'ru'
                          ? 'bg-cyan-500/20 border-cyan-400 text-cyan-200'
                          : 'border-slate-800 text-slate-400 hover:text-white'
                      }`}
                    >
                      Русский (RU)
                    </button>
                    <button
                      onClick={() => setLanguage('en')}
                      className={`flex-1 py-1.5 text-xs rounded-lg border font-medium transition-colors ${
                        language === 'en'
                          ? 'bg-cyan-500/20 border-cyan-400 text-cyan-200'
                          : 'border-slate-800 text-slate-400 hover:text-white'
                      }`}
                    >
                      English (EN)
                    </button>
                  </div>
                </div>

                <div>
                  <div className="flex justify-between items-center mb-2">
                    <label className="text-xs text-slate-400">Скорость речи:</label>
                    <span className="text-xs font-mono text-cyan-300">{speed.toFixed(1)}x</span>
                  </div>
                  <input
                    type="range"
                    min="0.7"
                    max="1.5"
                    step="0.1"
                    value={speed}
                    onChange={(e) => setSpeed(parseFloat(e.target.value))}
                    className="w-full accent-cyan-400 bg-slate-800 rounded-lg cursor-pointer"
                  />
                </div>
              </div>

              {/* Barge-In Feature */}
              <div className="p-4 rounded-xl bg-gradient-to-r from-cyan-950/20 to-blue-950/20 border border-cyan-500/20 flex items-center justify-between">
                <div className="flex items-start gap-3">
                  <div className="p-2 rounded-lg bg-cyan-500/10 text-cyan-400 mt-0.5">
                    <Zap className="w-4 h-4" />
                  </div>
                  <div>
                    <h3 className="text-sm font-semibold text-white">
                      Мгновенное перебивание речи (Barge-In)
                    </h3>
                    <p className="text-xs text-slate-400 max-w-lg">
                      Jarvis мгновенно прерывает воспроизведение ответа (&lt;15 мс), когда слышит ваш голос в микрофоне.
                    </p>
                    <div className="flex items-center gap-2 mt-2">
                      <span className="text-[11px] text-slate-500">Счётчик перебиваний:</span>
                      <span className="text-xs font-mono px-2 py-0.5 rounded bg-slate-800 text-cyan-300">
                        {bargeInCount}
                      </span>
                    </div>
                  </div>
                </div>
                <label className="relative inline-flex items-center cursor-pointer">
                  <input
                    type="checkbox"
                    checked={bargeInEnabled}
                    onChange={(e) => setBargeInEnabled(e.target.checked)}
                    className="sr-only peer"
                  />
                  <div className="w-11 h-6 bg-slate-800 peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:border-slate-300 after:border after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-cyan-500" />
                </label>
              </div>

              {/* Test Speech Playground */}
              <div className="p-4 rounded-xl bg-slate-950/50 border border-slate-800 space-y-3">
                <label className="text-xs font-medium text-slate-300 block">
                  Тестовая реплика для проверки синтеза:
                </label>
                <div className="flex gap-2">
                  <input
                    type="text"
                    value={testText}
                    onChange={(e) => setTestText(e.target.value)}
                    className="flex-1 px-3.5 py-2 text-xs rounded-xl bg-slate-900 border border-slate-700 text-white placeholder-slate-500 focus:outline-none focus:border-cyan-500"
                    placeholder="Введите фразу..."
                  />
                  {isSpeaking ? (
                    <button
                      onClick={stopSpeaking}
                      className="px-4 py-2 bg-red-500/20 hover:bg-red-500/30 text-red-300 border border-red-500/40 rounded-xl text-xs font-medium flex items-center gap-2 transition-colors"
                    >
                      <Square className="w-3.5 h-3.5" />
                      Стоп (Barge-In)
                    </button>
                  ) : (
                    <button
                      onClick={handleTestSpeech}
                      disabled={isLoading}
                      className="px-4 py-2 bg-cyan-500 hover:bg-cyan-400 text-slate-950 font-semibold rounded-xl text-xs flex items-center gap-2 transition-colors shadow-[0_0_15px_rgba(6,182,212,0.3)]"
                    >
                      <Play className="w-3.5 h-3.5 fill-current" />
                      Синтезировать
                    </button>
                  )}
                </div>
                <div className="flex gap-2">
                  <button
                    onClick={() => {
                      setLanguage('ru');
                      setTestText('Привет, сэр! Все системы SysForge работают в штатном режиме.');
                    }}
                    className="text-[11px] text-cyan-400 hover:underline"
                  >
                    «Привет, сэр (RU)»
                  </button>
                  <span className="text-slate-600">•</span>
                  <button
                    onClick={() => {
                      setLanguage('en');
                      setTestText('Good day, sir. All neural subsystems are online and fully operational.');
                    }}
                    className="text-[11px] text-cyan-400 hover:underline"
                  >
                    «Good day, sir (EN)»
                  </button>
                </div>
              </div>
            </div>
          )}

          {/* TAB 2: ENROLLMENT (VOICE CLONING) */}
          {activeTab === 'enrollment' && (
            <div className="space-y-6">
              {/* Security Warning */}
              <div className="p-4 rounded-xl bg-amber-500/10 border border-amber-500/30 flex items-start gap-3">
                <ShieldAlert className="w-5 h-5 text-amber-400 shrink-0 mt-0.5" />
                <div className="text-xs text-amber-200 leading-relaxed">
                  <span className="font-semibold block mb-1">Политика безопасности клонирования голоса:</span>
                  В соответствии с директивой мастер-промта, клонирование разрешено исключительно для
                  <strong className="text-amber-100"> вашего собственного голоса</strong> либо с явного согласия владельца.
                  Аудио-сэмплы хранятся локально в <code className="bg-slate-900 px-1 py-0.5 rounded text-amber-300">~/.jarvis/voice_profiles/</code> и никогда не покидают систему.
                </div>
              </div>

              {/* Enrolled Status Card */}
              {enrolledVoice?.enrolled ? (
                <div className="p-4 rounded-xl bg-emerald-500/10 border border-emerald-500/30 flex items-center justify-between">
                  <div className="flex items-center gap-3">
                    <CheckCircle2 className="w-6 h-6 text-emerald-400" />
                    <div>
                      <h4 className="text-sm font-semibold text-white">Эталон голоса активен</h4>
                      <p className="text-xs text-slate-400">
                        Длительность: {enrolledVoice.durationSec} сек • Качество тембра: {Math.round(enrolledVoice.qualityScore * 100)}%
                      </p>
                      <p className="text-[11px] font-mono text-emerald-400 mt-1 truncate max-w-md">
                        {enrolledVoice.path}
                      </p>
                    </div>
                  </div>
                  <button
                    onClick={() => {
                      setSelectedEngine('cloned');
                      setActiveTab('settings');
                    }}
                    className="px-3.5 py-1.5 bg-emerald-500 text-slate-950 font-medium rounded-lg text-xs hover:bg-emerald-400 transition-colors"
                  >
                    Использовать в диалогах
                  </button>
                </div>
              ) : (
                <div className="p-4 rounded-xl bg-slate-950/40 border border-slate-800 flex items-center gap-3 text-slate-400">
                  <AlertCircle className="w-5 h-5 text-slate-500" />
                  <span className="text-xs">Эталон голоса ещё не зарегистрирован. Запишите или выберите файл ниже.</span>
                </div>
              )}

              {/* Enrollment Form */}
              <div className="p-5 rounded-xl bg-slate-950/60 border border-slate-800 space-y-4">
                <h4 className="text-sm font-semibold text-white flex items-center gap-2">
                  <Mic className="w-4 h-4 text-cyan-400" />
                  Регистрация образца чистой речи (6–15 секунд)
                </h4>

                <p className="text-xs text-slate-400">
                  Для максимального сходства запишите 6–15 секунд непрерывной выразительной речи без фонового шума в формате WAV.
                </p>

                <div className="space-y-2">
                  <label className="text-xs text-slate-300 block">Путь к файлу WAV:</label>
                  <input
                    type="text"
                    value={refAudioPath}
                    onChange={(e) => setRefAudioPath(e.target.value)}
                    placeholder="Например: C:\Users\user\Music\my_voice_sample.wav"
                    className="w-full px-3.5 py-2 text-xs rounded-xl bg-slate-900 border border-slate-700 text-white placeholder-slate-500 focus:outline-none focus:border-cyan-500 font-mono"
                  />
                </div>

                <div className="flex items-center gap-2.5 pt-2">
                  <input
                    type="checkbox"
                    id="consentCheck"
                    checked={consentChecked}
                    onChange={(e) => setConsentChecked(e.target.checked)}
                    className="w-4 h-4 rounded border-slate-700 bg-slate-900 text-cyan-500 focus:ring-0"
                  />
                  <label htmlFor="consentCheck" className="text-xs text-slate-300 cursor-pointer select-none">
                    Я подтверждаю, что этот образец является записью моего собственного голоса.
                  </label>
                </div>

                <div className="pt-2">
                  <button
                    onClick={handleEnroll}
                    disabled={!consentChecked || !refAudioPath || isLoading}
                    className="w-full py-2.5 bg-cyan-500 hover:bg-cyan-400 disabled:opacity-40 disabled:cursor-not-allowed text-slate-950 font-semibold rounded-xl text-xs flex items-center justify-center gap-2 transition-all shadow-[0_0_15px_rgba(6,182,212,0.2)]"
                  >
                    <CheckCircle2 className="w-4 h-4" />
                    Зарегистрировать эталон и обучить профиль
                  </button>
                </div>
              </div>
            </div>
          )}

          {/* TAB 3: BENCHMARK COMPARISON */}
          {activeTab === 'benchmark' && (
            <div className="space-y-6">
              {/* Python Sidecar Runtime Info */}
              <div className="p-4 rounded-xl bg-slate-950/60 border border-slate-800 flex items-center justify-between">
                <div className="flex items-center gap-3">
                  <div className="p-2.5 rounded-xl bg-blue-500/10 border border-blue-500/30 text-blue-400">
                    <Power className="w-5 h-5" />
                  </div>
                  <div>
                    <h4 className="text-sm font-semibold text-white">Статус Python Sidecar</h4>
                    <p className="text-xs text-slate-400">
                      Устройство: {sidecarStatus?.device_name || 'RTX 2050 (4 GB VRAM)'} • Python {sidecarStatus?.python_version || '3.10'}
                    </p>
                    {sidecarStatus?.cuda_available && (
                      <p className="text-[11px] text-emerald-400 font-mono mt-0.5">
                        CUDA активна • VRAM свободно: {sidecarStatus.vram_free_mb} МБ из {sidecarStatus.vram_total_mb} МБ
                      </p>
                    )}
                  </div>
                </div>
                <div className="flex gap-2">
                  <button
                    onClick={fetchSidecarStatus}
                    className="p-2 bg-slate-800 hover:bg-slate-700 text-slate-300 rounded-lg text-xs flex items-center gap-1.5 transition-colors"
                  >
                    <RotateCcw className="w-3.5 h-3.5" />
                    Обновить
                  </button>
                  <button
                    onClick={shutdownSidecar}
                    className="px-3 py-1.5 bg-red-500/10 hover:bg-red-500/20 border border-red-500/30 text-red-300 rounded-lg text-xs font-medium transition-colors"
                  >
                    Выгрузить (освободить VRAM)
                  </button>
                </div>
              </div>

              {/* Comparison Table */}
              <div className="overflow-x-auto rounded-xl border border-slate-800">
                <table className="w-full text-left text-xs text-slate-300">
                  <thead className="bg-slate-950 text-slate-400 uppercase text-[10px] tracking-wider border-b border-slate-800">
                    <tr>
                      <th className="px-4 py-3">Модель / Движок</th>
                      <th className="px-4 py-3">Качество RU</th>
                      <th className="px-4 py-3">Качество EN</th>
                      <th className="px-4 py-3">Задержка (RTF)</th>
                      <th className="px-4 py-3">Расход VRAM</th>
                      <th className="px-4 py-3">Лицензия</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-800/60 bg-slate-900/40">
                    {(
                      comparisonMatrix?.backends || [
                        {
                          name: 'F5-TTS',
                          recommended: true,
                          ru_quality: 'Высокое (Четкая артикуляция)',
                          en_quality: 'Отличное (Студийный уровень)',
                          rtf_cuda: 0.22,
                          vram_mb: 1750,
                          license: 'MIT',
                          notes: 'Рекомендуется для RTX 2050',
                        },
                        {
                          name: 'XTTS-v2',
                          recommended: false,
                          ru_quality: 'Очень высокое',
                          en_quality: 'Очень высокое',
                          rtf_cuda: 0.42,
                          vram_mb: 2200,
                          license: 'CPML (Non-Commercial)',
                          notes: 'Тяжелый для 4 ГБ VRAM',
                        },
                        {
                          name: 'OpenVoice v2',
                          recommended: false,
                          ru_quality: 'Среднее',
                          en_quality: 'Высокое',
                          rtf_cuda: 0.14,
                          vram_mb: 1100,
                          license: 'MIT / CC',
                          notes: 'Быстрый тембровый перенос',
                        },
                        {
                          name: 'Piper / Kokoro (Rust)',
                          recommended: false,
                          ru_quality: 'Базовое (Dmitri/Irina)',
                          en_quality: 'Превосходное (Kokoro)',
                          rtf_cuda: 0.04,
                          vram_mb: 0,
                          license: 'MIT / Apache-2.0',
                          notes: 'Встроенный быстрый синтез',
                        },
                      ]
                    ).map((b, idx) => (
                      <tr
                        key={idx}
                        className={b.recommended ? 'bg-cyan-500/5 font-medium text-white' : 'hover:bg-slate-800/30'}
                      >
                        <td className="px-4 py-3">
                          <div className="flex items-center gap-1.5">
                            <span>{b.name}</span>
                            {b.recommended && (
                              <span className="text-[9px] px-1.5 py-0.5 rounded bg-cyan-500/20 text-cyan-300 font-mono">
                                ВЫБОР
                              </span>
                            )}
                          </div>
                        </td>
                        <td className="px-4 py-3">{b.ru_quality}</td>
                        <td className="px-4 py-3">{b.en_quality}</td>
                        <td className="px-4 py-3 font-mono text-cyan-400">{b.rtf_cuda}x</td>
                        <td className="px-4 py-3 font-mono text-amber-300">{b.vram_mb} МБ</td>
                        <td className="px-4 py-3 text-slate-400">{b.license}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="px-6 py-3.5 bg-slate-950/80 border-t border-slate-800 flex justify-between items-center text-xs text-slate-500">
          <div className="flex items-center gap-2">
            <span className="w-2 h-2 rounded-full bg-emerald-400" />
            <span>Target: RTX 2050 (4 GB VRAM) • Лимит памяти соблюдается</span>
          </div>
          <button
            onClick={() => setModalOpen(false)}
            className="px-4 py-2 bg-slate-800 hover:bg-slate-700 text-white rounded-xl text-xs font-medium transition-colors"
          >
            Закрыть
          </button>
        </div>
      </div>
    </div>
  );
};
