import React, { useState } from 'react';
import { JarvisOrb3D } from './JarvisOrb3D';
import type { JarvisState } from '../../lib/jarvis/voice-service';
import { useTeacherStore } from '../../store/teacherStore';
import { useVoiceStore } from '../../store/voiceStore';

interface JarvisFirstHUDProps {
  state: JarvisState;
  onToggleMic: () => void;
  onOpenSettings: () => void;
  onOpenDesktop: () => void;
  onOpenChat: () => void;
  onOpenLogs: () => void;
  lastTranscript?: string;
  lastResponse?: string;
  onSendCommand?: (text: string) => void;
}

export const JarvisFirstHUD: React.FC<JarvisFirstHUDProps> = ({
  state,
  onToggleMic,
  onOpenSettings,
  onOpenDesktop,
  onOpenChat,
  onOpenLogs,
  lastTranscript,
  lastResponse,
  onSendCommand,
}) => {
  const [inputText, setInputText] = useState('');

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (inputText.trim() && onSendCommand) {
      onSendCommand(inputText.trim());
      setInputText('');
    }
  };

  const getStatusLabel = () => {
    switch (state) {
      case 'listening':
        return 'Слушаю вас, сэр...';
      case 'thinking':
        return 'Анализирую команду...';
      case 'executing':
        return 'Выполняю действие...';
      case 'speaking':
        return 'Отвечаю...';
      case 'error':
        return 'Сбой распознавания';
      case 'idle':
      default:
        return 'Ожидание голосовой команды';
    }
  };

  const getStatusColor = () => {
    switch (state) {
      case 'listening':
        return '#00ff88';
      case 'thinking':
      case 'executing':
        return '#0ea5e9';
      case 'speaking':
        return '#a855f7';
      case 'error':
        return '#ef4444';
      default:
        return '#00ff88';
    }
  };

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 50,
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'space-between',
        padding: '24px 32px',
        background: 'radial-gradient(circle at center, rgba(10, 20, 28, 0.7) 0%, rgba(5, 10, 15, 0.95) 100%)',
        backdropFilter: 'blur(10px)',
        fontFamily: 'var(--font-mono, monospace)',
        userSelect: 'none',
      }}
    >
      {/* Top Bar: Brand, Status Badge & Desktop Toggle */}
      <div
        style={{
          width: '100%',
          maxWidth: 960,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <span style={{ fontSize: 18, color: '#00ff88' }}>⚡</span>
          <div>
            <div style={{ fontSize: 13, fontWeight: 700, letterSpacing: 2, color: '#e6edf3' }}>
              J.A.R.V.I.S.
            </div>
            <div style={{ fontSize: 9, color: '#8b949e', letterSpacing: 1 }}>
              TACTICAL ASSISTANT CORE
            </div>
          </div>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <button
            onClick={onOpenDesktop}
            style={{
              padding: '6px 14px',
              borderRadius: 20,
              background: 'rgba(255, 255, 255, 0.05)',
              border: '1px solid rgba(255, 255, 255, 0.15)',
              color: '#c9d1d9',
              cursor: 'pointer',
              fontSize: 11,
              display: 'flex',
              alignItems: 'center',
              gap: 6,
              transition: 'all 0.2s ease',
            }}
          >
            <span>🖥️</span>
            <span>Рабочий стол SysForge</span>
          </button>

          <button
            onClick={onOpenSettings}
            style={{
              padding: '6px 12px',
              borderRadius: 20,
              background: 'rgba(255, 255, 255, 0.05)',
              border: '1px solid rgba(255, 255, 255, 0.15)',
              color: '#c9d1d9',
              cursor: 'pointer',
              fontSize: 11,
            }}
          >
            ⚙️
          </button>
        </div>
      </div>

      {/* Center 3D Orb and Speech status */}
      <div
        style={{
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          position: 'relative',
        }}
      >
        <div
          onClick={onToggleMic}
          style={{
            cursor: 'pointer',
            position: 'relative',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            width: 440,
            height: 440,
          }}
          title="Нажмите для голосового ввода (Push-to-Talk)"
        >
          <JarvisOrb3D state={state} size={420} isFollowUp={false} />
        </div>

        {/* Status indicator */}
        <div
          style={{
            marginTop: 12,
            padding: '4px 16px',
            borderRadius: 16,
            background: 'rgba(0,0,0,0.4)',
            border: `1px solid ${getStatusColor()}55`,
            boxShadow: `0 0 15px ${getStatusColor()}22`,
            display: 'flex',
            alignItems: 'center',
            gap: 8,
          }}
        >
          <span
            style={{
              width: 8,
              height: 8,
              borderRadius: '50%',
              background: getStatusColor(),
              boxShadow: `0 0 8px ${getStatusColor()}`,
            }}
          />
          <span style={{ fontSize: 12, color: getStatusColor(), fontWeight: 600, letterSpacing: 0.5 }}>
            {getStatusLabel()}
          </span>
        </div>

        {/* Live response / subtitle display */}
        {(lastTranscript || lastResponse) && (
          <div
            style={{
              marginTop: 16,
              maxWidth: 620,
              textAlign: 'center',
              padding: '10px 18px',
              borderRadius: 8,
              background: 'rgba(13, 17, 23, 0.75)',
              border: '1px solid rgba(48, 54, 61, 0.6)',
              fontSize: 13,
              color: '#e6edf3',
              lineHeight: 1.5,
              animation: 'fadeIn 0.3s ease',
            }}
          >
            {lastTranscript && (
              <div style={{ color: '#8b949e', fontSize: 11, marginBottom: 4 }}>
                «{lastTranscript}»
              </div>
            )}
            {lastResponse && <div style={{ color: '#58a6ff' }}>{lastResponse}</div>}
          </div>
        )}
      </div>

      {/* Bottom Command Bar & Action shortcuts */}
      <div
        style={{
          width: '100%',
          maxWidth: 720,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          gap: 12,
        }}
      >
        <form
          onSubmit={handleSubmit}
          style={{
            width: '100%',
            display: 'flex',
            alignItems: 'center',
            gap: 8,
            background: 'rgba(22, 27, 34, 0.8)',
            border: '1px solid rgba(48, 54, 61, 0.8)',
            borderRadius: 30,
            padding: '6px 14px',
            boxShadow: '0 4px 20px rgba(0, 0, 0, 0.5)',
          }}
        >
          <button
            type="button"
            onClick={onToggleMic}
            style={{
              background: state === 'listening' ? '#00ff88' : 'rgba(255, 255, 255, 0.1)',
              border: 'none',
              borderRadius: '50%',
              width: 36,
              height: 36,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              cursor: 'pointer',
              fontSize: 15,
              color: state === 'listening' ? '#000000' : '#ffffff',
              transition: 'all 0.2s',
            }}
          >
            🎙️
          </button>

          <input
            type="text"
            value={inputText}
            onChange={(e) => setInputText(e.target.value)}
            placeholder="Скажите или напишите приказ (напр. «Открой калькулятор»)..."
            style={{
              flex: 1,
              background: 'transparent',
              border: 'none',
              outline: 'none',
              color: '#e6edf3',
              fontSize: 13,
              fontFamily: 'inherit',
            }}
          />

          <button
            type="submit"
            style={{
              background: 'rgba(0, 255, 136, 0.15)',
              border: '1px solid rgba(0, 255, 136, 0.4)',
              borderRadius: 20,
              padding: '6px 14px',
              color: '#00ff88',
              fontSize: 12,
              fontWeight: 600,
              cursor: 'pointer',
            }}
          >
            Ввод
          </button>
        </form>

        <div style={{ display: 'flex', gap: 12, fontSize: 11, color: '#8b949e', flexWrap: 'wrap', justifyContent: 'center' }}>
          <button
            onClick={() => useTeacherStore.getState().setActiveView('coach')}
            style={{
              background: 'rgba(124, 106, 255, 0.15)',
              border: '1px solid rgba(124, 106, 255, 0.35)',
              color: '#c4b5fd',
              borderRadius: 14,
              padding: '3px 10px',
              cursor: 'pointer',
              fontWeight: 600,
            }}
          >
            🇬🇧 English Coach
          </button>
          <button
            onClick={() => useTeacherStore.getState().setActiveView('fsrs')}
            style={{
              background: 'rgba(0, 212, 255, 0.12)',
              border: '1px solid rgba(0, 212, 255, 0.35)',
              color: '#38bdf8',
              borderRadius: 14,
              padding: '3px 10px',
              cursor: 'pointer',
              fontWeight: 600,
            }}
          >
            🧠 FSRS Карточки
          </button>
          <button
            onClick={() => useTeacherStore.getState().setActiveView('research')}
            style={{
              background: 'rgba(16, 185, 129, 0.12)',
              border: '1px solid rgba(16, 185, 129, 0.35)',
              color: '#34d399',
              borderRadius: 14,
              padding: '3px 10px',
              cursor: 'pointer',
              fontWeight: 600,
            }}
          >
            🎓 Изучить тему
          </button>
          <button
            onClick={() => useVoiceStore.getState().setModalOpen(true)}
            style={{
              background: 'rgba(6, 182, 212, 0.15)',
              border: '1px solid rgba(6, 182, 212, 0.4)',
              color: '#67e8f9',
              borderRadius: 14,
              padding: '3px 10px',
              cursor: 'pointer',
              fontWeight: 600,
            }}
          >
            🎙️ Голос и клонирование
          </button>
          <span>•</span>
          <button
            onClick={onOpenChat}
            style={{ background: 'none', border: 'none', color: '#8b949e', cursor: 'pointer' }}
          >
            💬 Диалог
          </button>
          <span>•</span>
          <button
            onClick={onOpenLogs}
            style={{ background: 'none', border: 'none', color: '#8b949e', cursor: 'pointer' }}
          >
            📋 Журнал
          </button>
        </div>
      </div>
    </div>
  );
};
