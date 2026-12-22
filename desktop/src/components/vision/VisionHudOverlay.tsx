import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { JarvisSnapshot, VoiceCaptionEvent, VoiceEventPayload } from "../../lib/types";
import type { CompanionMood } from "../companion/KipCharacter";
import type { AgentCursorState, AgentCursorTarget } from "./AlphaAgentCursor";
import {
  DesktopPerceptionOverlay,
  type LiveCaptionLine,
  type PerceptionElementBox,
} from "./DesktopPerceptionOverlay";

interface Vision2HudEvent {
  session_id: string;
  task_id: string;
  timestamp_ms: number;
  event_type: string;
  payload?: {
    state?: string;
    objective?: string | null;
    tool?: string;
    last_verified_result?: string | null;
    delta?: string;
    text?: string;
    error?: string | null;
    elements?: PerceptionElementBox[];
  };
}

function stateToMood(state: string): CompanionMood {
  const s = state.toUpperCase();
  if (s === "LISTENING" || s === "TRANSCRIBING") return "listening";
  if (s === "THINKING" || s === "UNDERSTANDING" || s === "PLANNING" || s === "OBSERVING")
    return "thinking";
  if (s === "SPEAKING") return "speaking";
  if (s === "EXECUTING" || s === "VERIFYING") return "executing";
  if (s === "COMPLETED") return "completed";
  if (s === "FAILED" || s === "ERROR") return "error";
  return "idle";
}

function cursorKindToState(kind?: string): AgentCursorState {
  const k = (kind || "").toLowerCase();
  if (k === "click" || k === "clicking") return "clicking";
  if (k === "type" || k === "typing") return "typing";
  if (k === "move" || k === "moving") return "moving";
  if (k === "thinking") return "thinking";
  if (k === "waiting") return "waiting";
  if (k === "working") return "moving";
  return "idle";
}

export function VisionHudOverlay() {
  const [rawState, setRawState] = useState("OBSERVING");
  const [objective, setObjective] = useState("");
  const [caption, setCaption] = useState("");
  const [elements, setElements] = useState<PerceptionElementBox[]>([]);
  const [cursor, setCursor] = useState<AgentCursorTarget>({ state: "idle" });
  const [muted, setMuted] = useState(false);
  const [micActive, setMicActive] = useState(false);
  const [micLevel, setMicLevel] = useState(0);
  const [micError, setMicError] = useState<string | null>(null);
  const [captionsVisible, setCaptionsVisible] = useState(true);
  const [liveCaptions, setLiveCaptions] = useState<LiveCaptionLine[]>([]);

  const mutedRef = useRef(muted);
  mutedRef.current = muted;
  const micActiveRef = useRef(micActive);
  micActiveRef.current = micActive;
  const overlayOwnedMicRef = useRef(false);
  const [speaking, setSpeaking] = useState(false);
  const lastSpokenRef = useRef<string>("");
  const fadeTimerRef = useRef<number | null>(null);

  const pushLiveCaption = useCallback((speaker: "user" | "agent", text: string, isFinal: boolean) => {
    const clean = text.trim();
    if (!clean) return;
    setLiveCaptions((prev) => {
      const next = [...prev];
      const last = next[next.length - 1];
      if (last && last.speaker === speaker && (!last.isFinal || last.text === clean)) {
        if (last.text === clean && last.isFinal === isFinal) return prev;
        next[next.length - 1] = {
          id: last.id,
          speaker,
          text: clean,
          isFinal,
        };
      } else {
        next.push({
          id: `${speaker}-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          speaker,
          text: clean,
          isFinal,
        });
      }
      return next.slice(-2);
    });
    if (fadeTimerRef.current !== null) {
      window.clearTimeout(fadeTimerRef.current);
    }
    fadeTimerRef.current = window.setTimeout(() => {
      if (!micActiveRef.current) {
        setLiveCaptions([]);
      }
      fadeTimerRef.current = null;
    }, 7000);
  }, []);

  const narrate = useCallback(
    (phrase: string) => {
      const clean = phrase.trim();
      if (!clean || lastSpokenRef.current === clean) return;
      lastSpokenRef.current = clean;
      pushLiveCaption("agent", clean, true);
      if (!mutedRef.current && isTauriRuntime()) {
        void alphaIpc.voiceSpeak(clean.slice(0, 120)).catch(() => {});
      }
    },
    [pushLiveCaption]
  );

  const handleToggleMute = () => {
    setMuted((prev) => {
      const next = !prev;
      if (next && isTauriRuntime()) {
        void alphaIpc.voiceStopSpeaking().catch(() => {});
      }
      return next;
    });
  };

  const handleToggleMic = async () => {
    if (!isTauriRuntime()) return;
    if (micActive) {
      overlayOwnedMicRef.current = false;
      setMicActive(false);
      setMicLevel(0);
      await alphaIpc.stopMic().catch(() => {});
      return;
    }
    setMicError(null);
    try {
      overlayOwnedMicRef.current = true;
      await alphaIpc.startMic();
      setMicActive(true);
    } catch (err) {
      overlayOwnedMicRef.current = false;
      setMicActive(false);
      setMicError(String(err));
      pushLiveCaption("agent", `Microphone unavailable: ${String(err)}`, true);
    }
  };

  const handleStopSession = () => {
    if (!isTauriRuntime()) return;
    setMicActive(false);
    setMicLevel(0);
    void alphaIpc.stopMic().catch(() => {});
    void alphaIpc.voiceStopSpeaking().catch(() => {});
    void alphaIpc.vision2StopAll().catch(() => {});
  };

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    const unlisteners: (() => void)[] = [];

    void listen<Vision2HudEvent>("alpha://vision2-event", (ev) => {
      if (!active || !ev.payload) return;
      const p = ev.payload.payload;
      if (ev.payload.event_type === "vision.task.state") {
        if (p?.state) setRawState(p.state);
        if (typeof p?.objective === "string") setObjective(p.objective);
        if (typeof p?.last_verified_result === "string" && p.last_verified_result) {
          setCaption(p.last_verified_result);
        }
        if (p?.state === "CANCELLED" || p?.state === "IDLE") {
          setCursor({ state: "idle" });
        } else if (p?.state === "WAITING_FOR_APPROVAL") {
          setCursor((prev) => ({ ...prev, state: "waiting", label: "Waiting for approval" }));
        }
      } else if (ev.payload.event_type === "vision.action.started" && p?.tool) {
        const label = p.tool.replace(/_/g, " ");
        setRawState("EXECUTING");
        setCaption(`Working on ${label}`);
        narrate(`Performing ${label}`);
        setCursor((prev) => ({
          ...prev,
          state: label.toLowerCase().includes("type") ? "typing" : "clicking",
          label,
          pulseId: Date.now(),
        }));
      } else if (ev.payload.event_type === "vision.response.delta" && p?.delta) {
        setCaption((prev) => (prev + p.delta!).slice(-240));
      } else if (ev.payload.event_type === "vision.response.completed") {
        setRawState(p?.state || "COMPLETED");
        if (typeof p?.text === "string" && p.text) {
          setCaption(p.text.slice(0, 180));
        }
        setCursor({ state: "idle" });
      } else if (ev.payload.event_type === "vision.perception.elements" && Array.isArray(p?.elements)) {
        setElements(p.elements.slice(0, 24));
      } else if (ev.payload.event_type === "vision.error" && p?.error) {
        setRawState("FAILED");
        setCaption(p.error.slice(0, 160));
        setCursor({ state: "idle" });
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<JarvisSnapshot>("alpha://jarvis-event", (ev) => {
      if (!active || !ev.payload) return;
      setRawState(ev.payload.state);
      if (ev.payload.current_task) setObjective(ev.payload.current_task);
      if (ev.payload.assistant_subtitle) {
        setCaption(ev.payload.assistant_subtitle);
      } else if (ev.payload.user_subtitle) {
        setCaption(ev.payload.user_subtitle);
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<VoiceCaptionEvent>("voice://caption", (ev) => {
      if (!active || !ev.payload) return;
      const speaker = ev.payload.speaker === "user" ? "user" : "agent";
      const text = ev.payload.text.trim();
      if (!text) return;
      pushLiveCaption(speaker, text, Boolean(ev.payload.is_final));
      if (speaker === "user" && ev.payload.is_final && overlayOwnedMicRef.current) {
        setCaption(text);
        setRawState("THINKING");
        void alphaIpc
          .voiceProcessTranscript(text, "act", true)
          .then((outcome) => {
            if (!outcome.handled) {
              return alphaIpc.jarvisSubmitInput({
                text,
                input_modality: "voice",
              });
            }
          })
          .catch(() => {});
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<
      VoiceEventPayload & {
        live_mic?: boolean;
        speaking?: boolean;
        completed?: boolean;
        subtitle_text?: string;
        stt_notice?: string;
      }
    >(
      "alpha://voice-event",
      (ev) => {
        if (!active || !ev.payload) return;
        if (typeof ev.payload.level === "number") {
          setMicLevel(ev.payload.level);
        }
        if (ev.payload.state === "speaking" || ev.payload.speaking === true) {
          setSpeaking(true);
          if (ev.payload.subtitle_text) {
            setCaption(ev.payload.subtitle_text);
            pushLiveCaption("agent", ev.payload.subtitle_text, true);
          }
        } else if (ev.payload.completed === true || ev.payload.speaking === false) {
          setSpeaking(false);
        } else if (ev.payload.state === "recording") {
          setMicActive(true);
          setMicError(null);
        } else if (ev.payload.state === "idle" && ev.payload.live_mic === false) {
          overlayOwnedMicRef.current = false;
          setMicActive(false);
          setMicLevel(0);
        } else if (ev.payload.state === "error" && ev.payload.error) {
          overlayOwnedMicRef.current = false;
          setMicActive(false);
          setMicLevel(0);
          setMicError(ev.payload.error);
        }
      }
    ).then((fn) => unlisteners.push(fn));

    void listen<{ kind?: string; x?: number; y?: number; label?: string }>(
      "alpha://companion-cursor",
      (ev) => {
        if (!active || !ev.payload) return;
        const st = cursorKindToState(ev.payload.kind);
        setCursor({
          state: st,
          x: typeof ev.payload.x === "number" ? ev.payload.x : undefined,
          y: typeof ev.payload.y === "number" ? ev.payload.y : undefined,
          label: ev.payload.label,
          pulseId: Date.now(),
        });
      }
    ).then((fn) => unlisteners.push(fn));

    return () => {
      active = false;
      if (fadeTimerRef.current !== null) {
        window.clearTimeout(fadeTimerRef.current);
      }
      for (const fn of unlisteners) fn();
    };
  }, [narrate, pushLiveCaption]);

  const mood = speaking ? "speaking" : micActive ? "listening" : stateToMood(rawState);
  const label =
    rawState === "IDLE"
      ? "Alpha Vision Active"
      : rawState
          .replace(/_/g, " ")
          .toLowerCase()
          .replace(/^\w/, (c) => c.toUpperCase());

  return (
    <DesktopPerceptionOverlay
      active={true}
      stateLabel={label}
      objective={objective}
      caption={caption}
      mood={mood}
      cursor={cursor}
      elements={elements}
      muted={muted}
      onToggleMute={handleToggleMute}
      onStopSession={handleStopSession}
      micActive={micActive}
      micLevel={micLevel}
      micError={micError}
      onToggleMic={() => void handleToggleMic()}
      captionsVisible={captionsVisible}
      onToggleCaptions={() => setCaptionsVisible((v) => !v)}
      liveCaptions={liveCaptions}
    />
  );
}
