import type { Character, Connection, Instruct, Preset, Settings, WIEntry } from './types';
import { uid } from './api';

export const INSTRUCT_TEMPLATES: Record<string, Omit<Instruct, 'enabled' | 'names'>> = {
  ChatML: {
    name: 'ChatML',
    system_prefix: '<|im_start|>system\n',
    system_suffix: '<|im_end|>\n',
    input_prefix: '<|im_start|>user\n',
    input_suffix: '<|im_end|>\n',
    output_prefix: '<|im_start|>assistant\n',
    output_suffix: '<|im_end|>\n',
    stop: ['<|im_end|>'],
  },
  'Llama 3': {
    name: 'Llama 3',
    system_prefix: '<|start_header_id|>system<|end_header_id|>\n\n',
    system_suffix: '<|eot_id|>',
    input_prefix: '<|start_header_id|>user<|end_header_id|>\n\n',
    input_suffix: '<|eot_id|>',
    output_prefix: '<|start_header_id|>assistant<|end_header_id|>\n\n',
    output_suffix: '<|eot_id|>',
    stop: ['<|eot_id|>'],
  },
  'Mistral V7': {
    name: 'Mistral V7',
    system_prefix: '[SYSTEM_PROMPT]',
    system_suffix: '[/SYSTEM_PROMPT]',
    input_prefix: '[INST]',
    input_suffix: '[/INST]',
    output_prefix: '',
    output_suffix: '</s>',
    stop: ['</s>'],
  },
  'Gemma 2': {
    name: 'Gemma 2',
    system_prefix: '<start_of_turn>user\n',
    system_suffix: '<end_of_turn>\n',
    input_prefix: '<start_of_turn>user\n',
    input_suffix: '<end_of_turn>\n',
    output_prefix: '<start_of_turn>model\n',
    output_suffix: '<end_of_turn>\n',
    stop: ['<end_of_turn>'],
  },
  Alpaca: {
    name: 'Alpaca',
    system_prefix: '',
    system_suffix: '\n\n',
    input_prefix: '### Instruction:\n',
    input_suffix: '\n\n',
    output_prefix: '### Response:\n',
    output_suffix: '\n\n',
    stop: ['### Instruction:'],
  },
  Vicuna: {
    name: 'Vicuna',
    system_prefix: '',
    system_suffix: '\n\n',
    input_prefix: 'USER: ',
    input_suffix: '\n',
    output_prefix: 'ASSISTANT: ',
    output_suffix: '</s>\n',
    stop: ['USER:'],
  },
};

export const DEFAULT_STORY_STRING = `{{#if system}}{{system}}
{{/if}}{{#if wiBefore}}{{wiBefore}}
{{/if}}{{#if description}}{{description}}
{{/if}}{{#if personality}}{{char}}'s personality: {{personality}}
{{/if}}{{#if scenario}}Scenario: {{scenario}}
{{/if}}{{#if wiAfter}}{{wiAfter}}
{{/if}}{{#if persona}}{{persona}}
{{/if}}`;

export function defaultPreset(name = 'Default'): Preset {
  return {
    name,
    max_tokens: 1500,
    context_size: 16384,
    temperature: 1,
    top_p: null,
    top_k: null,
    min_p: null,
    frequency_penalty: null,
    presence_penalty: null,
    repetition_penalty: null,
    seed: null,
    reasoning_effort: null,
    thinking_budget: null,
    stop: [],
    stream: true,
    extra_json: '',
    main_prompt:
      "Write {{char}}'s next reply in a fictional roleplay chat between {{char}} and {{user}}. Stay in character. Write only {{char}}'s reply; never speak or act for {{user}}. Finish your reply with a complete sentence.",
    aux_prompt: '',
    post_history_prompt: '',
    prefill: '',
    continue_nudge:
      '[Continue your last message exactly where it stopped. Do not repeat any of it; start with the next word.]',
    impersonate_prompt:
      "[Write {{user}}'s next reply in the chat, in first person, matching {{user}}'s style so far. Write only as {{user}}.]",
    group_nudge: '[Write the next reply only as {{char}}.]',
    example_mode: 'system',
    prefer_char_prompt: true,
    prefer_char_post: true,
    names_in_messages: 'group',
    instruct: { ...INSTRUCT_TEMPLATES.ChatML, enabled: true, names: true },
    story_string: DEFAULT_STORY_STRING,
    trim_step: 10,
    auto_continue: 0,
    trim_incomplete: true,
    stop_on_user_name: true,
  };
}

export function defaultSettings(): Settings {
  return {
    user_name: 'User',
    active_worlds: [],
    wi_scan_depth: 4,
    wi_budget: 2048,
    wi_recursive: true,
    theme: 'dark',
    accent: '#8b7cf6',
    font_scale: 1,
    chat_width: 820,
    avatar_style: 'round',
    show_reasoning: true,
    send_on_enter: 'desktop',
    custom_css: '',
    chub_nsfw: false,
    show_usage: true,
  };
}

export const CONNECTION_TEMPLATES: Record<string, Partial<Connection>> = {
  DeepSeek: { type: 'openai', base_url: 'https://api.deepseek.com/v1', model: 'deepseek-chat' },
  OpenRouter: { type: 'openai', base_url: 'https://openrouter.ai/api/v1', model: '' },
  OpenAI: { type: 'openai', base_url: 'https://api.openai.com/v1', model: '' },
  Anthropic: { type: 'anthropic', base_url: 'https://api.anthropic.com/v1', model: '' },
  'Google AI (OpenAI-compatible)': {
    type: 'openai',
    base_url: 'https://generativelanguage.googleapis.com/v1beta/openai',
    model: '',
  },
  'NanoGPT': { type: 'openai', base_url: 'https://nano-gpt.com/api/v1', model: '' },
  'KoboldCpp / llama.cpp (chat)': { type: 'openai', base_url: 'http://127.0.0.1:5001/v1', model: '' },
  'KoboldCpp / llama.cpp (text)': { type: 'openai-text', base_url: 'http://127.0.0.1:5001/v1', model: '' },
  Ollama: { type: 'openai', base_url: 'http://127.0.0.1:11434/v1', model: '' },
  Custom: { type: 'openai', base_url: '', model: '' },
};

export function newConnection(template = 'DeepSeek'): Connection {
  return {
    name: template,
    type: 'openai',
    base_url: '',
    model: '',
    usage_in_stream: true,
    ...CONNECTION_TEMPLATES[template],
  };
}

export function emptyCharacter(): Character {
  return {
    name: '',
    description: '',
    personality: '',
    scenario: '',
    first_mes: '',
    mes_example: '',
    creator_notes: '',
    system_prompt: '',
    post_history_instructions: '',
    alternate_greetings: [],
    tags: [],
    creator: '',
    character_version: '',
    extensions: {},
  };
}

export function emptyEntry(): WIEntry {
  return {
    id: uid(),
    comment: '',
    keys: [],
    secondary: [],
    logic: 'and_any',
    content: '',
    constant: false,
    enabled: true,
    order: 100,
    position: 'before',
    depth: 4,
    role: 'system',
    case_sensitive: false,
    whole_words: true,
    probability: 100,
  };
}
