export interface HistoryEntry {
  id: number;
  text: string;
  model: string;
  timestamp: number;
  duration_ms: number | null;
  audio_path: string | null;
}

export interface AppSettings {
  provider: string;
  api_key: string;
  groq_api_key: string;
  model: string;
  language: string;
  shortcut: string;
  sound_enabled: boolean;
  overlay_x: number | null;
  overlay_y: number | null;
}
