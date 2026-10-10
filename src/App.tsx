import { useState, useEffect, lazy, Suspense, useCallback } from 'react';
import BootScreen from './components/BootScreen/BootScreen';
import BackgroundEffects from './components/effects/BackgroundEffects';
import ErrorBoundary from './components/ErrorBoundary/ErrorBoundary';
import StatusBar from './components/StatusBar/StatusBar';
import Sidebar from './components/Sidebar/Sidebar';
import SideRail from './components/SideRail/SideRail';
import TelemetryBar from './components/TelemetryBar/TelemetryBar';
import Taskbar from './components/Taskbar/Taskbar';
import WindowFrame from './components/WindowFrame/WindowFrame';
import ThemeManager from './components/Settings/ThemeManager';
import DraggableWidget from './components/widgets/DraggableWidget';
import { JarvisChat } from './components/JarvisUI/JarvisChat';
import { JarvisLog, LogEntry } from './components/JarvisUI/JarvisLog';
import { JarvisSettings } from './components/JarvisUI/JarvisSettings';
import { JarvisOrb3D } from './components/JarvisUI/JarvisOrb3D';
import { JarvisFirstHUD } from './components/JarvisUI/JarvisFirstHUD';
import { PhysicalConfirmationModal } from './components/JarvisUI/PhysicalConfirmationModal';
import { useWindowStore } from './store/windowStore';
import { useSettingsStore } from './store/settingsStore';
import { getVoiceService, JarvisState } from './lib/jarvis/voice-service';
import { getOrchestrator } from './lib/jarvis/orchestrator';
import { executeTool } from './lib/jarvis/tool-executor';
import { registerUICallbacks } from './lib/jarvis/tool-executor';
import { getThresholdWatcher } from './lib/jarvis/threshold-watcher';
import { useTeacherStore } from './store/teacherStore';
import { EnglishCoachView } from './components/JarvisUI/Teacher/EnglishCoachView';
import { FSRSReviewModal } from './components/JarvisUI/Teacher/FSRSReviewModal';
import { ResearchStudyView } from './components/JarvisUI/Teacher/ResearchStudyView';
import { VoiceControlModal } from './components/JarvisUI/Voice/VoiceControlModal';
const ClockWidget = lazy(() => import('./components/widgets/ClockWidget'));

const APP_ICONS: Record<string, string> = {
  ping: '📡', traceroute: '🛤️', 'port-scanner': '🔌', bandwidth: '📊',
  dns: '🌐', ssh: '💻', wol: '⚡', hash: '#️⃣', ssl: '🔒',
  password: '🔑', 'ip-intel': '🕵️', subnet: '🖧', jwt: '🎫', cve: '🐛',
  processes: '⚙️', 'system-overview': '💾', logs: '📋', 'file-hash': '🔍', 'app-scheduler': '⏱️', 'net-processes': '🌐',
  'api-tester': '🧪', formatter: '{ }', encoder: '🔢', regex: '🔤',
  snippets: '📝', diff: '↔️',
  // Patch v5
  terminal: '⬛', 'startup-manager': '🚀', 'disk-analyzer': '💿', 'duplicate-finder': '🗂️', 'file-explorer': '🔎',
};

export default function App() {
  const [bootComplete, setBootComplete] = useState(false);
  const [viewMode, setViewMode] = useState<'jarvis-hud' | 'desktop'>('jarvis-hud');
  const [jarvisChatOpen, setJarvisChatOpen] = useState(false);
  const [jarvisSettingsOpen, setJarvisSettingsOpen] = useState(false);
  const [jarvisLogOpen, setJarvisLogOpen] = useState(false);
  const [jarvisState, setJarvisState] = useState<JarvisState>('idle');
  const [lastTranscript, setLastTranscript] = useState<string>('');
  const [lastResponse, setLastResponse] = useState<string>('');
  const [hudLogs, setHudLogs] = useState<LogEntry[]>([]);

  const windows = useWindowStore((s) => s.windows);
  const openWindow = useWindowStore((s) => s.openWindow);
  const closeWindow = useWindowStore((s) => s.closeWindow);
  const widgets = useSettingsStore((s) => s.widgets);
  const setTheme = useSettingsStore((s) => s.setTheme);
  const setBackground = useSettingsStore((s) => s.setBackground);
  const jarvisConfig = useSettingsStore((s) => s.jarvis);
  const activeTeacherView = useTeacherStore((s) => s.activeView);

  useEffect(() => {
    if (jarvisConfig?.thresholds) {
      getThresholdWatcher(jarvisConfig.thresholds);
    }
  }, [jarvisConfig?.thresholds]);

  useEffect(() => {
    registerUICallbacks({
      openApp: (appId: string) => {
        if (APP_ICONS[appId]) {
          openWindow(appId, appId.toUpperCase(), APP_ICONS[appId], appId);
          setViewMode('desktop');
        }
      },
      closeApp: (appId: string) => {
        closeWindow(appId);
      },
      setTheme: (theme: string) => {
        setTheme(theme as any);
      },
      setBackground: (bg: string) => {
        setBackground(bg as any);
      },
    });
  }, [openWindow, closeWindow, setTheme, setBackground]);

  const handleToggleJarvisMic = useCallback(() => {
    const vs = getVoiceService();
    if (jarvisState === 'listening') {
      vs.stopListening();
      setJarvisState('idle');
    } else {
      setJarvisChatOpen(true);
      vs.startListening();
    }
  }, [jarvisState]);

  const handleSendCommand = useCallback(
    async (text: string) => {
      setLastTranscript(text);
      setJarvisState('thinking');
      const orch = getOrchestrator({
        provider: jarvisConfig.provider,
        local: jarvisConfig.local,
        cloud: jarvisConfig.cloud,
        cloudProviders: jarvisConfig.cloudProviders,
        activeCloudProviderId: jarvisConfig.activeCloudProviderId,
      });

      try {
        const res = await orch.processCommand(text);
        setLastResponse(res.response);
        setJarvisState('speaking');
        if (res.actions && res.actions.length > 0) {
          for (const act of res.actions) {
            await executeTool({
              toolName: act.toolName,
              args: act.args,
              matchedVia: 'llm',
            });
          }
        }
      } catch (err) {
        setLastResponse(`Ошибка: ${(err as Error).message}`);
        setJarvisState('error');
      }
    },
    [jarvisConfig]
  );

  const handleNewLog = useCallback((entry: LogEntry) => {
    setHudLogs((prev) => [...prev.slice(-49), entry]);
  }, []);

  if (!bootComplete) {
    return <BootScreen onComplete={() => setBootComplete(true)} />;
  }

  return (
    <div style={{ width: '100%', height: '100%', display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
      {/* Dynamic CSS theme manager */}
      <ThemeManager />

      {/* Global Physical Click Confirmation Modal for T2/T3 Security Guard */}
      <PhysicalConfirmationModal />

      {/* Jarvis-First Floating Sphere HUD Mode */}
      {viewMode === 'jarvis-hud' ? (
        <JarvisFirstHUD
          state={jarvisState}
          onToggleMic={handleToggleJarvisMic}
          onOpenSettings={() => setJarvisSettingsOpen(true)}
          onOpenDesktop={() => setViewMode('desktop')}
          onOpenChat={() => setJarvisChatOpen(true)}
          onOpenLogs={() => setJarvisLogOpen(true)}
          lastTranscript={lastTranscript}
          lastResponse={lastResponse}
          onSendCommand={handleSendCommand}
        />
      ) : (
        <>
          {/* Background effects layer */}
          <ErrorBoundary fallback={<div className="animated-gradient" style={{ position: 'fixed', inset: 0, zIndex: 0, pointerEvents: 'none' }} />}>
            <BackgroundEffects />
          </ErrorBoundary>

          {/* Ambient 3D Jarvis Orb (centered background layer) */}
          <ErrorBoundary fallback={null}>
            <div style={{
              position: 'fixed',
              top: '50%',
              left: '50%',
              transform: 'translate(-50%, -50%)',
              zIndex: 1,
              pointerEvents: 'none',
              opacity: jarvisState === 'speaking' ? 0.95 : 0.65,
              transition: 'opacity 0.4s ease',
            }}>
              <JarvisOrb3D state={jarvisState} size={520} isFollowUp={false} />
            </div>
          </ErrorBoundary>

          {/* Top eDEX-UI Status Bar with Jarvis HUD */}
          <ErrorBoundary fallback={null}>
            <StatusBar
              jarvisState={jarvisState}
              isChatOpen={jarvisChatOpen}
              onToggleChat={() => setJarvisChatOpen((v) => !v)}
              onToggleMic={handleToggleJarvisMic}
              onOpenJarvisSettings={() => setJarvisSettingsOpen(true)}
              onToggleLog={() => setJarvisLogOpen((v) => !v)}
              isLogOpen={jarvisLogOpen}
              onToggleHudMode={() => setViewMode('jarvis-hud')}
            />
          </ErrorBoundary>

          {/* Center workspace section */}
          <div style={{ flex: 1, display: 'flex', overflow: 'hidden', position: 'relative' }}>
            {/* Left navigation sidebar */}
            <ErrorBoundary fallback={null}>
              <Sidebar />
            </ErrorBoundary>

        {/* Desktop window area */}
        <div data-workspace style={{ flex: 1, position: 'relative', overflow: 'hidden' }}>
          {/* Optional Ambient Clock & Globe */}
          {widgets.clock && (
            <ErrorBoundary fallback={null}>
              <DraggableWidget id="clock" anchor="top-right" width={280} title="Clock">
                <Suspense fallback={null}>
                  <ClockWidget />
                </Suspense>
              </DraggableWidget>
            </ErrorBoundary>
          )}

          {/* Windows layer */}
          <ErrorBoundary>
            {Array.from(windows.values()).map((win) => (
              <WindowFrame key={win.id} window={win} />
            ))}
          </ErrorBoundary>
        </div>

        {/* Right side telemetry rail */}
        <ErrorBoundary fallback={null}>
          <SideRail />
        </ErrorBoundary>
      </div>

          {/* Bottom Telemetry Bar */}
          <ErrorBoundary fallback={null}>
            <TelemetryBar />
          </ErrorBoundary>

          {/* Bottom Taskbar */}
          <ErrorBoundary fallback={null}>
            <Taskbar />
          </ErrorBoundary>
        </>
      )}

      {/* Jarvis Log Modal */}
      <ErrorBoundary fallback={null}>
        <JarvisLog
          entries={hudLogs}
          visible={jarvisLogOpen}
          onClose={() => setJarvisLogOpen(false)}
        />
      </ErrorBoundary>

      {/* Jarvis slide-up / floating chat interface */}
      <ErrorBoundary fallback={null}>
        <JarvisChat
          isOpen={jarvisChatOpen}
          onOpen={() => setJarvisChatOpen(true)}
          onClose={() => setJarvisChatOpen(false)}
          onStateChange={setJarvisState}
          onNewLog={handleNewLog}
        />
      </ErrorBoundary>

      {/* Jarvis standalone settings dialog */}
      <ErrorBoundary fallback={null}>
        <JarvisSettings
          isOpen={jarvisSettingsOpen}
          onClose={() => setJarvisSettingsOpen(false)}
        />
      </ErrorBoundary>

      {/* Stage 5: Teacher Module Overlays */}
      {activeTeacherView === 'coach' && (
        <div style={{ position: 'fixed', inset: '4% 8%', zIndex: 9980, borderRadius: 12, overflow: 'hidden', boxShadow: '0 0 50px rgba(0,0,0,0.85)', border: '1px solid rgba(124, 106, 255, 0.4)' }}>
          <EnglishCoachView />
        </div>
      )}

      {activeTeacherView === 'fsrs' && <FSRSReviewModal />}

      {activeTeacherView === 'research' && (
        <div style={{ position: 'fixed', inset: '4% 8%', zIndex: 9980, borderRadius: 12, overflow: 'hidden', boxShadow: '0 0 50px rgba(0,0,0,0.85)', border: '1px solid rgba(0, 212, 255, 0.4)' }}>
          <ResearchStudyView />
        </div>
      )}

      {/* Stage 6: Voice & Cloning Modal */}
      <VoiceControlModal />
    </div>
  );
}
