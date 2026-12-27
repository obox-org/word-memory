import React, { useCallback, useEffect, useRef, useState } from 'react';
import { BookOpen, Footprints, Lock, Sparkles, X } from 'lucide-react';
import type { PetEventItem, PetInteractResult, PetStateData } from '../types';
import {
  getLocalHHMM,
  getLocalToday,
  getLocalWeekdaySun0,
  invokeWordCommand,
  useOboxHost,
} from '../hooks/useOboxHost';
import { Live2DController, type PetActionId } from './live2dModel';
import { renderLive2DPet } from './live2dRenderer';

const CANVAS_W = 216;
const CANVAS_H = 170;
const WIN_W = 216;
const WIN_H = 252;

interface WinBounds {
  x: number;
  y: number;
  width: number;
  height: number;
  workArea: { x: number; y: number; width: number; height: number };
}

interface SpeechBubbleState {
  text: string;
  tone: 'normal' | 'reward' | 'levelup' | 'reminder';
  shownLen: number;
}

const VALID_ACTIONS = new Set<PetActionId>([
  'idle',
  'walk',
  'wave',
  'poke',
  'nod',
  'jump',
  'study',
  'shy',
  'cheer',
  'sleepy',
  'spin',
  'starry',
  'concert',
  'drag',
]);

function toActionId(raw: string): PetActionId {
  return VALID_ACTIONS.has(raw as PetActionId) ? (raw as PetActionId) : 'wave';
}

function actionDurationSec(act: PetActionId): number {
  switch (act) {
    case 'spin':
      return 1.25;
    case 'poke':
      return 1.6;
    case 'jump':
      return 2.2;
    case 'study':
      return 4.6;
    case 'sleepy':
      return 4.5;
    case 'concert':
      return 4.6;
    case 'starry':
      return 3.8;
    default:
      return 3.0;
  }
}

export const PetStage: React.FC = () => {
  useOboxHost();

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const controllerRef = useRef<Live2DController | null>(null);
  if (!controllerRef.current) {
    controllerRef.current = new Live2DController();
  }

  const [petState, setPetState] = useState<PetStateData | null>(null);
  const [bubble, setBubble] = useState<SpeechBubbleState | null>(null);
  const [hovered, setHovered] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);

  const petStateRef = useRef<PetStateData | null>(null);
  petStateRef.current = petState;

  const menuOpenRef = useRef(false);
  menuOpenRef.current = menuOpen;

  const hoveredRef = useRef(false);
  hoveredRef.current = hovered;

  const boundsRef = useRef<WinBounds | null>(null);
  const draggingRef = useRef<{
    pointerId: number;
    startScreenX: number;
    startScreenY: number;
    lastScreenX: number;
    startWinX: number;
    startWinY: number;
    moved: boolean;
    localY: number;
  } | null>(null);
  const dragRafRef = useRef<number>(0);
  const pendingDragPosRef = useRef<{ x: number; y: number } | null>(null);

  const bubbleTimerRef = useRef<number | null>(null);
  const typingTimerRef = useRef<number | null>(null);
  const walkingRef = useRef<{
    active: boolean;
    targetX: number;
    dir: 1 | -1;
    nextAt: number;
  }>({
    active: false,
    targetX: 0,
    dir: 1,
    nextAt: Date.now() + 9000,
  });

  const speak = useCallback(
    (
      text: string,
      tone: SpeechBubbleState['tone'] = 'normal',
      action?: PetActionId,
      holdMs?: number,
    ) => {
      if (bubbleTimerRef.current) {
        window.clearTimeout(bubbleTimerRef.current);
        bubbleTimerRef.current = null;
      }
      if (typingTimerRef.current) {
        window.clearInterval(typingTimerRef.current);
        typingTimerRef.current = null;
      }

      const ctrl = controllerRef.current!;
      if (action && action !== 'idle') {
        walkingRef.current.active = false;
        ctrl.setAction(action, actionDurationSec(action));
      }
      ctrl.setSpeaking(true);
      setBubble({ text, tone, shownLen: 1 });

      let idx = 1;
      typingTimerRef.current = window.setInterval(() => {
        idx += 2;
        if (idx >= text.length) {
          if (typingTimerRef.current) {
            window.clearInterval(typingTimerRef.current);
            typingTimerRef.current = null;
          }
          ctrl.setSpeaking(false);
          setBubble((prev) => (prev ? { ...prev, shownLen: text.length } : null));
        } else {
          setBubble((prev) => (prev ? { ...prev, shownLen: idx } : null));
        }
      }, 42);

      const duration = holdMs ?? (tone === 'reminder' ? 12000 : tone === 'levelup' ? 8500 : 5800);
      bubbleTimerRef.current = window.setTimeout(() => {
        ctrl.setSpeaking(false);
        setBubble(null);
        bubbleTimerRef.current = null;
      }, duration);
    },
    [],
  );

  const clampToWorkArea = useCallback((x: number, y: number, b: WinBounds) => {
    const minX = b.workArea.x + 4;
    const maxX = Math.max(minX, b.workArea.x + b.workArea.width - WIN_W - 4);
    const minY = b.workArea.y + 4;
    const maxY = Math.max(minY, b.workArea.y + b.workArea.height - WIN_H - 4);
    return {
      x: Math.round(Math.max(minX, Math.min(maxX, x))),
      y: Math.round(Math.max(minY, Math.min(maxY, y))),
    };
  }, []);

  // Load pet state & place window neatly at saved position or bottom-right corner
  useEffect(() => {
    let alive = true;

    const init = async () => {
      let loadedPet: PetStateData | null = null;
      try {
        const res = await invokeWordCommand<{ ok: boolean; pet?: PetStateData }>(
          'wordMemory.getPetState',
        );
        if (alive && res?.pet) {
          loadedPet = res.pet;
          setPetState(res.pet);
        }
      } catch {
        // Fallback minimal state for preview
      }

      if (window.obox?.window?.getBounds && window.obox?.window?.setBounds) {
        try {
          const b = await window.obox.window.getBounds();
          if (alive && b) {
            boundsRef.current = b;
            const defaultX = b.workArea.x + b.workArea.width - WIN_W - 26;
            const defaultY = b.workArea.y + b.workArea.height - WIN_H - 12;
            const target = clampToWorkArea(
              loadedPet?.posX ?? defaultX,
              loadedPet?.posY ?? defaultY,
              b,
            );
            await window.obox.window.setBounds({
              x: target.x,
              y: target.y,
              width: WIN_W,
              height: WIN_H,
            });
            boundsRef.current = { ...b, x: target.x, y: target.y, width: WIN_W, height: WIN_H };
          }
        } catch {
          // Ignore bounds errors outside Electron
        }
      }

      if (alive) {
        const lvl = loadedPet?.level ?? 1;
        speak(
          `前辈好呀！Lv.${lvl} 小咲已就位，今天也一起背单词吧♪`,
          'normal',
          'wave',
          5200,
        );
      }
    };

    void init();

    return () => {
      alive = false;
      if (bubbleTimerRef.current) window.clearTimeout(bubbleTimerRef.current);
      if (typingTimerRef.current) window.clearInterval(typingTimerRef.current);
      if (dragRafRef.current) window.cancelAnimationFrame(dragRafRef.current);
    };
  }, [clampToWorkArea, speak]);

  // Poll cross-window pet events (EXP rewards, Level ups, Daily Reminders)
  useEffect(() => {
    let alive = true;
    const poll = async () => {
      try {
        const res = await invokeWordCommand<{
          ok: boolean;
          events?: PetEventItem[];
          pet?: PetStateData;
        }>('wordMemory.pollPetEvents');
        if (!alive) return;
        if (res?.pet) setPetState(res.pet);
        if (res?.events && res.events.length > 0) {
          const latest = res.events[res.events.length - 1];
          const tone: SpeechBubbleState['tone'] =
            latest.eventType === 'reminder'
              ? 'reminder'
              : latest.eventType === 'level_up'
                ? 'levelup'
                : 'reward';
          speak(latest.message, tone, toActionId(latest.action));
        }
      } catch {
        // Ignore transient IPC error
      }
    };

    const timer = window.setInterval(() => void poll(), 1600);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [speak]);

  // Autonomous daily reminder check so reminders show via pet dialogue even when main study window is closed
  useEffect(() => {
    const check = () => {
      void invokeWordCommand('wordMemory.checkDueReminders', {
        today: getLocalToday(),
        nowTime: getLocalHHMM(),
        weekday: getLocalWeekdaySun0(),
      }).catch(() => {});
    };
    const initial = window.setTimeout(check, 4000);
    const timer = window.setInterval(check, 20_000);
    return () => {
      window.clearTimeout(initial);
      window.clearInterval(timer);
    };
  }, []);

  // Live2D 60fps Canvas Render Loop
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const dpr = Math.min(2, window.devicePixelRatio || 1);
    canvas.width = Math.round(CANVAS_W * dpr);
    canvas.height = Math.round(CANVAS_H * dpr);

    let rafId = 0;
    let lastTs = performance.now();

    const loop = (now: number) => {
      const dt = (now - lastTs) / 1000;
      lastTs = now;
      const ctrl = controllerRef.current!;
      ctrl.update(dt);

      ctx.save();
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      renderLive2DPet(
        ctx,
        CANVAS_W,
        CANVAS_H,
        ctrl.params,
        ctrl.particles,
        petStateRef.current?.level ?? 1,
      );
      ctx.restore();

      rafId = window.requestAnimationFrame(loop);
    };

    rafId = window.requestAnimationFrame(loop);
    return () => window.cancelAnimationFrame(rafId);
  }, []);

  // Autonomous Desktop Walking Loop (moves transparent Electron window smoothly along desktop workArea)
  useEffect(() => {
    let busy = false;
    const tick = () => {
      if (busy) return;
      const state = petStateRef.current;
      const ctrl = controllerRef.current!;
      const walk = walkingRef.current;

      if (
        !state?.walkEnabled ||
        draggingRef.current ||
        menuOpenRef.current ||
        hoveredRef.current ||
        !window.obox?.window?.setBounds
      ) {
        if (walk.active) {
          walk.active = false;
          if (ctrl.getAction() === 'walk') ctrl.setAction('idle');
        }
        return;
      }

      const b = boundsRef.current;
      if (!b) return;

      const curAction = ctrl.getAction();
      if (!walk.active) {
        if (curAction !== 'idle') return;
        if (Date.now() < walk.nextAt) return;

        const minX = b.workArea.x + 12;
        const maxX = Math.max(minX, b.workArea.x + b.workArea.width - WIN_W - 12);
        if (maxX - minX < 80) return;

        // Pick a cute stroll distance 110..300px within desktop workArea
        const dist = 110 + Math.random() * 190;
        let dir: 1 | -1 = Math.random() > 0.5 ? 1 : -1;
        if (b.x + dir * dist < minX || b.x + dir * dist > maxX) {
          dir = dir === 1 ? -1 : 1;
        }
        const targetX = Math.round(Math.max(minX, Math.min(maxX, b.x + dir * dist)));
        if (Math.abs(targetX - b.x) < 40) {
          walk.nextAt = Date.now() + 6000;
          return;
        }

        walk.active = true;
        walk.dir = targetX >= b.x ? 1 : -1;
        walk.targetX = targetX;
        ctrl.setFacing(walk.dir);
        ctrl.setAction('walk', 0);
        return;
      }

      // Advance walk step
      const step = 1.65;
      const diff = walk.targetX - b.x;
      if (Math.abs(diff) <= step) {
        walk.active = false;
        walk.nextAt = Date.now() + 9500 + Math.random() * 8000;
        if (ctrl.getAction() === 'walk') ctrl.setAction('idle');
        // Save resting position silently
        void invokeWordCommand('wordMemory.setPetConfig', {
          posX: Math.round(b.x),
          posY: Math.round(b.y),
        }).catch(() => {});
        return;
      }

      const nextX = Math.round(b.x + Math.sign(diff) * step);
      b.x = nextX;
      busy = true;
      void window.obox.window
        .setBounds({ x: nextX, y: b.y, width: WIN_W, height: WIN_H })
        .catch(() => {})
        .finally(() => {
          busy = false;
        });
    };

    const timer = window.setInterval(tick, 33);
    return () => window.clearInterval(timer);
  }, []);

  // Pointer interactions: gaze tracking, smooth dragging, click feedback, double-click open study
  const handlePointerMove = useCallback((ev: React.PointerEvent<HTMLCanvasElement>) => {
    const rect = ev.currentTarget.getBoundingClientRect();
    const nx = ((ev.clientX - rect.left) / rect.width - 0.5) * 2;
    const ny = ((ev.clientY - rect.top) / rect.height - 0.42) * 2;
    controllerRef.current?.setGaze(nx, ny);

    const drag = draggingRef.current;
    if (!drag || drag.pointerId !== ev.pointerId) return;

    const dxTotal = ev.screenX - drag.startScreenX;
    const dyTotal = ev.screenY - drag.startScreenY;
    const vx = ev.screenX - drag.lastScreenX;
    drag.lastScreenX = ev.screenX;

    if (!drag.moved && Math.hypot(dxTotal, dyTotal) >= 5) {
      drag.moved = true;
      walkingRef.current.active = false;
      setMenuOpen(false);
      controllerRef.current?.setAction('drag', 0);
    }

    if (drag.moved) {
      controllerRef.current?.applyDragVelocity(vx);
      const b = boundsRef.current;
      if (b && window.obox?.window?.setBounds) {
        const clamped = clampToWorkArea(drag.startWinX + dxTotal, drag.startWinY + dyTotal, b);
        pendingDragPosRef.current = clamped;
        if (!dragRafRef.current) {
          dragRafRef.current = window.requestAnimationFrame(() => {
            dragRafRef.current = 0;
            const pos = pendingDragPosRef.current;
            if (!pos || !boundsRef.current) return;
            boundsRef.current.x = pos.x;
            boundsRef.current.y = pos.y;
            void window.obox?.window
              ?.setBounds?.({ x: pos.x, y: pos.y, width: WIN_W, height: WIN_H })
              .catch(() => {});
          });
        }
      }
    }
  }, [clampToWorkArea]);

  const handlePointerDown = useCallback((ev: React.PointerEvent<HTMLCanvasElement>) => {
    if (ev.button !== 0) return;
    ev.currentTarget.setPointerCapture(ev.pointerId);
    const rect = ev.currentTarget.getBoundingClientRect();
    const localY = ev.clientY - rect.top;

    const cached = boundsRef.current;
    draggingRef.current = {
      pointerId: ev.pointerId,
      startScreenX: ev.screenX,
      startScreenY: ev.screenY,
      lastScreenX: ev.screenX,
      startWinX: cached?.x ?? 0,
      startWinY: cached?.y ?? 0,
      moved: false,
      localY,
    };

    // Refresh bounds asynchronously in case user moved monitors
    if (!cached && window.obox?.window?.getBounds) {
      void window.obox.window
        .getBounds()
        .then((b) => {
          if (b) {
            boundsRef.current = b;
            if (draggingRef.current) {
              draggingRef.current.startWinX = b.x;
              draggingRef.current.startWinY = b.y;
            }
          }
        })
        .catch(() => {});
    }
  }, []);

  const handlePointerUp = useCallback(
    (ev: React.PointerEvent<HTMLCanvasElement>) => {
      const drag = draggingRef.current;
      if (!drag || drag.pointerId !== ev.pointerId) return;
      draggingRef.current = null;
      try {
        ev.currentTarget.releasePointerCapture(ev.pointerId);
      } catch {
        // Ignore if not captured
      }

      const ctrl = controllerRef.current!;
      if (drag.moved) {
        ctrl.setAction('idle');
        walkingRef.current.nextAt = Date.now() + 9000;
        const b = boundsRef.current;
        if (b) {
          void invokeWordCommand('wordMemory.setPetConfig', {
            posX: Math.round(b.x),
            posY: Math.round(b.y),
          }).catch(() => {});
        }
        return;
      }

      // Single click / headpat feedback!
      if (menuOpenRef.current) {
        setMenuOpen(false);
        return;
      }
      const kind = drag.localY < 82 ? 'headpat' : 'click';
      void invokeWordCommand<{ ok: boolean; interaction?: PetInteractResult }>(
        'wordMemory.petInteract',
        { kind },
      )
        .then((res) => {
          if (res?.interaction) {
            setPetState(res.interaction.state);
            speak(res.interaction.message, 'normal', toActionId(res.interaction.action));
          }
        })
        .catch(() => {
          speak('嘿嘿，今天也要坚持背单词哦♪', 'normal', 'poke');
        });
    },
    [speak],
  );

  const handleDoubleClick = useCallback(() => {
    void invokeWordCommand('wordMemory.openStudyWindow').catch(() => {});
    speak('打开单词记忆啦，一起加油吧♪', 'normal', 'wave', 3200);
  }, [speak]);

  const handleTriggerAction = useCallback(
    (actionId: string) => {
      setMenuOpen(false);
      if (actionId === 'walk') {
        if (!petState?.walkEnabled) {
          void invokeWordCommand<{ ok: boolean; pet?: PetStateData }>('wordMemory.setPetConfig', {
            walkEnabled: true,
          })
            .then((r) => {
              if (r?.pet) setPetState(r.pet);
            })
            .catch(() => {});
        }
        walkingRef.current.nextAt = Date.now() + 300;
        speak('那我去桌面散散步啦♪', 'normal', 'walk', 3000);
        return;
      }

      void invokeWordCommand<{ ok: boolean; interaction?: PetInteractResult }>(
        'wordMemory.petInteract',
        { kind: 'action', action: actionId },
      )
        .then((res) => {
          if (res?.interaction) {
            setPetState(res.interaction.state);
            speak(res.interaction.message, 'normal', toActionId(res.interaction.action));
          }
        })
        .catch(() => {});
    },
    [petState?.walkEnabled, speak],
  );

  const handleToggleWalk = useCallback(() => {
    const next = !(petState?.walkEnabled ?? true);
    void invokeWordCommand<{ ok: boolean; pet?: PetStateData }>('wordMemory.setPetConfig', {
      walkEnabled: next,
    })
      .then((res) => {
        if (res?.pet) setPetState(res.pet);
      })
      .catch(() => {});
    if (!next) {
      walkingRef.current.active = false;
      if (controllerRef.current?.getAction() === 'walk') {
        controllerRef.current.setAction('idle');
      }
      speak('好哒，我乖乖待在这里陪你♪', 'normal', 'nod', 3200);
    } else {
      walkingRef.current.nextAt = Date.now() + 2500;
      speak('自由散步开启啦，待会出去溜达一下♪', 'normal', 'wave', 3200);
    }
    setMenuOpen(false);
  }, [petState?.walkEnabled, speak]);

  const displayedText = bubble ? bubble.text.slice(0, bubble.shownLen) : '';

  return (
    <div
      className="wm-pet-stage"
      onContextMenu={(e) => {
        e.preventDefault();
        setMenuOpen((prev) => !prev);
      }}
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => {
        setHovered(false);
        controllerRef.current?.setGaze(0, 0);
      }}
    >
      {/* Top transparent headroom: Speech Bubble */}
      <div className="wm-pet-bubble-slot">
        {bubble && !menuOpen && (
          <div
            className={`wm-pet-bubble is-${bubble.tone}`}
            role="status"
            onClick={() => setBubble(null)}
            title="点击收起"
          >
            {bubble.tone === 'reminder' && <span className="wm-pet-bubble-tag">学习提醒</span>}
            {bubble.tone === 'levelup' && <span className="wm-pet-bubble-tag is-gold">升级啦</span>}
            <p className="wm-pet-bubble-text">{displayedText}</p>
          </div>
        )}
      </div>

      {/* Compact Live2D Anime Character Canvas */}
      <div className="wm-pet-canvas-wrap">
        <canvas
          ref={canvasRef}
          className="wm-pet-canvas"
          style={{ width: CANVAS_W, height: CANVAS_H }}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onDoubleClick={handleDoubleClick}
        />

        {hovered && !menuOpen && petState && (
          <div className="wm-pet-hover-chip">
            <Sparkles size={10} />
            <span>
              {petState.name} Lv.{petState.level}
            </span>
          </div>
        )}
      </div>

      {/* Right-click Compact Popover Menu (inside transparent window) */}
      {menuOpen && (
        <div className="wm-pet-menu" role="menu">
          <div className="wm-pet-menu-head">
            <div className="wm-pet-menu-title">
              <strong>{petState?.name ?? '小咲'}</strong>
              <span>
                Lv.{petState?.level ?? 1} · {petState?.title ?? '初一新生'}
              </span>
            </div>
            <button
              type="button"
              className="wm-pet-menu-close"
              onClick={() => setMenuOpen(false)}
              aria-label="关闭菜单"
            >
              <X size={12} />
            </button>
          </div>

          {petState && (
            <div className="wm-pet-exp-box">
              <div className="wm-pet-exp-bar">
                <div
                  className="wm-pet-exp-fill"
                  style={{ width: `${Math.round(petState.progressPercent)}%` }}
                />
              </div>
              <div className="wm-pet-exp-meta">
                <span>
                  成长值 {petState.exp}
                  {petState.level < petState.maxLevel ? `/${petState.nextLevelExp}` : ' (满级)'}
                </span>
                <span>对话 {petState.unlockedDialogueCount} 条</span>
              </div>
            </div>
          )}

          <div className="wm-pet-action-grid">
            {(petState?.actions ?? []).map((act) => (
              <button
                key={act.id}
                type="button"
                disabled={!act.unlocked}
                className={`wm-pet-action-btn ${act.unlocked ? '' : 'is-locked'}`}
                onClick={() => handleTriggerAction(act.id)}
                title={act.unlocked ? `执行动作：${act.label}` : `Lv.${act.unlockLevel} 解锁`}
              >
                {!act.unlocked && <Lock size={9} />}
                <span>{act.label}</span>
                {!act.unlocked && <em className="wm-pet-lock-lvl">Lv.{act.unlockLevel}</em>}
              </button>
            ))}
          </div>

          <div className="wm-pet-menu-foot">
            <button type="button" className="wm-pet-foot-btn" onClick={handleToggleWalk}>
              <Footprints size={11} />
              <span>散步: {petState?.walkEnabled ? '开' : '关'}</span>
            </button>
            <button
              type="button"
              className="wm-pet-foot-btn is-primary"
              onClick={() => {
                setMenuOpen(false);
                void invokeWordCommand('wordMemory.openStudyWindow').catch(() => {});
              }}
            >
              <BookOpen size={11} />
              <span>背单词</span>
            </button>
          </div>
        </div>
      )}
    </div>
  );
};
