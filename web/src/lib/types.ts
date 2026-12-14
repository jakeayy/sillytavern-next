export interface Doc<T> {
  id: string;
  updated_at: number;
  data: T;
}

export interface Character {
  name: string;
  description: string;
  personality: string;
  scenario: string;
  first_mes: string;
  mes_example: string;
  creator_notes: string;
  system_prompt: string;
  post_history_instructions: string;
  alternate_greetings: string[];
  tags: string[];
  creator: string;
  character_version: string;
  extensions: Record<string, any>;
  character_book?: any;
  avatar?: string;
  fav?: boolean;
  chub?: { full_path: string; id?: number; imported_at?: number };
  world_ids?: string[];
  last_chat_at?: number;
}

export interface ChatData {
  title: string;
  character_id?: string;
  group_id?: string;
  created_at: number;
  author_note?: string;
  an_depth?: number;
  an_role?: Role;
  persona_id?: string;
  world_ids?: string[];
}

export interface ChatSummary extends Doc<ChatData> {
  message_count: number;
  preview: string;
}

export type Role = 'system' | 'user' | 'assistant';

export interface Usage {
  prompt_tokens?: number;
  completion_tokens?: number;
  cached_tokens?: number;
  reasoning_tokens?: number;
}

export interface SwipeInfo {
  reasoning?: string;
  usage?: Usage;
  finish?: string;
  model?: string;
  gen_ms?: number;
}

export interface MsgData {
  role: 'user' | 'char' | 'system';
  name: string;
  char_id?: string;
  swipes: string[];
  swipe_id: number;
  swipe_info?: SwipeInfo[];
  created: number;
  hidden?: boolean;
}

export interface Msg {
  id: string;
  seq: number;
  data: MsgData;
}

export interface Persona {
  name: string;
  description: string;
  avatar?: string;
}

export type WIPosition = 'before' | 'after' | 'depth' | 'an_top' | 'an_bottom';

export interface WIEntry {
  id: string;
  comment: string;
  keys: string[];
  secondary: string[];
  logic: 'and_any' | 'and_all' | 'not_any' | 'not_all';
  content: string;
  constant: boolean;
  enabled: boolean;
  order: number;
  position: WIPosition;
  depth: number;
  role: Role;
  case_sensitive: boolean;
  whole_words: boolean;
  probability: number;
}

export interface World {
  name: string;
  description?: string;
  entries: WIEntry[];
  book?: any;
}

export interface Group {
  name: string;
  members: string[];
  disabled: string[];
  strategy: 'natural' | 'list' | 'manual';
  avatar?: string;
}

export type ConnType = 'openai' | 'anthropic' | 'openai-text';

export interface Connection {
  name: string;
  type: ConnType;
  base_url: string;
  model: string;
  headers?: Record<string, string>;
  extra_body?: Record<string, any>;
  usage_in_stream: boolean;
  has_key?: boolean;
  api_key?: string;
}

export interface Instruct {
  enabled: boolean;
  name: string;
  system_prefix: string;
  system_suffix: string;
  input_prefix: string;
  input_suffix: string;
  output_prefix: string;
  output_suffix: string;
  stop: string[];
  names: boolean;
}

export interface Preset {
  name: string;
  // Sampling
  max_tokens: number;
  context_size: number;
  temperature: number | null;
  top_p: number | null;
  top_k: number | null;
  min_p: number | null;
  frequency_penalty: number | null;
  presence_penalty: number | null;
  repetition_penalty: number | null;
  seed: number | null;
  reasoning_effort: string | null;
  thinking_budget: number | null;
  stop: string[];
  stream: boolean;
  extra_json: string;
  // Prompts
  main_prompt: string;
  aux_prompt: string;
  post_history_prompt: string;
  prefill: string;
  continue_nudge: string;
  impersonate_prompt: string;
  group_nudge: string;
  example_mode: 'system' | 'messages' | 'none';
  prefer_char_prompt: boolean;
  prefer_char_post: boolean;
  names_in_messages: 'never' | 'group' | 'always';
  // Text completion
  instruct: Instruct;
  story_string: string;
  // Cost and truncation control
  trim_step: number;
  auto_continue: number;
  trim_incomplete: boolean;
  stop_on_user_name: boolean;
}

export interface Settings {
  user_name: string;
  active_connection?: string;
  active_preset?: string;
  active_persona?: string;
  active_worlds: string[];
  wi_scan_depth: number;
  wi_budget: number;
  wi_recursive: boolean;
  theme: 'dark' | 'light' | 'midnight';
  accent: string;
  font_scale: number;
  chat_width: number;
  avatar_style: 'round' | 'square' | 'none';
  show_reasoning: boolean;
  send_on_enter: 'always' | 'desktop' | 'never';
  custom_css: string;
  chub_nsfw: boolean;
  show_usage: boolean;
}
