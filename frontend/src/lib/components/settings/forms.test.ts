import { describe, expect, it } from 'vitest';
import type { Settings } from './api.js';
import {
  cuesDraft,
  cuesPatch,
  folderDraft,
  folderError,
  folderPatch,
  reach,
  suiteDraft,
  suitePatch,
  urlError,
} from './forms.js';

const settings: Settings = {
  openprocessor_url: null,
  openprocessor_key_set: false,
  openprocessor_write_key_set: false,
  hearth_url: 'http://hearth:8000',
  hearth_key_set: true,
  transcribe_url: null,
  transcribe_key_set: false,
  transcribe_model: 'whisper-1',
  transcribe_client: null,
  transcribe_client_secret_set: false,
  openspeakers_key_set: false,
  fcp_path_from: null,
  fcp_path_to: null,
  films_dir: '/data/films',
  transcribe_backend_url: null,
  transcribe_backend_token_set: false,
  cues_enabled: false,
  cues_emotion: false,
};

describe('cues patch', () => {
  it('sends only what changed, and a token only when typed or removed', () => {
    expect(cuesPatch(settings, cuesDraft(settings))).toEqual({});
    const draft = {
      ...cuesDraft(settings),
      enabled: true,
      url: ' http://ot:8080 ',
      token: ' otst_x ',
    };
    expect(cuesPatch(settings, draft)).toEqual({
      cues_enabled: true,
      transcribe_backend_url: 'http://ot:8080',
      transcribe_backend_token: 'otst_x',
    });
    const saved = { ...settings, transcribe_backend_token_set: true, cues_emotion: true };
    expect(cuesPatch(saved, { ...cuesDraft(saved), emotion: false, removeToken: true })).toEqual({
      cues_emotion: false,
      transcribe_backend_token: '',
    });
  });
});

describe('suite patch', () => {
  it('is empty when nothing changed, so a saved key is not overwritten', () => {
    expect(suitePatch(settings, 'hearth', suiteDraft(settings, 'hearth'))).toEqual({});
  });

  it('sends a changed address and a new key', () => {
    const draft = {
      ...suiteDraft(settings, 'openprocessor'),
      url: ' http://op:5174 ',
      key: ' op_x ',
    };
    expect(suitePatch(settings, 'openprocessor', draft)).toEqual({
      openprocessor_url: 'http://op:5174',
      openprocessor_key: 'op_x',
    });
  });

  it('removes a key with an empty string', () => {
    const draft = { ...suiteDraft(settings, 'hearth'), key: 'ignored', removeKey: true };
    expect(suitePatch(settings, 'hearth', draft)).toEqual({ hearth_key: '' });
  });
});

describe('folders', () => {
  it('sends only the changed folders', () => {
    const draft = { ...folderDraft(settings), fcp_path_from: '/data', fcp_path_to: '/Volumes/a' };
    expect(folderPatch(settings, draft)).toEqual({
      fcp_path_from: '/data',
      fcp_path_to: '/Volumes/a',
    });
  });

  it('wants both Final Cut paths or neither, all of them full', () => {
    const draft = folderDraft(settings);
    expect(folderError(draft)).toBe('');
    expect(folderError({ ...draft, fcp_path_from: '/data' })).toMatch(/both/);
    expect(folderError({ ...draft, fcp_path_from: 'data', fcp_path_to: '/v' })).toMatch(/full/);
    expect(folderError({ ...draft, films_dir: 'films' })).toMatch(/films/);
    // As the server judges it: a Windows drive path is full, and `..` is refused.
    expect(folderError({ ...draft, films_dir: 'C:\\films' })).toBe('');
    expect(folderError({ ...draft, films_dir: '/data/../etc' })).toMatch(/\.\./);
  });
});

describe('addresses and reachability', () => {
  it('accepts http addresses without credentials', () => {
    expect(urlError('')).toBe('');
    expect(urlError('http://hearth:8000')).toBe('');
    expect(urlError('hearth')).not.toBe('');
    expect(urlError('file:///etc')).not.toBe('');
    expect(urlError('http://u:p@host')).not.toBe('');
  });

  it('names the state a check found', () => {
    expect(reach(undefined).label).toBe('Not checked');
    const found = { configured: true, state: 'partly', state_label: 'Partly ready' } as const;
    const rest = { message: '', reached: true, scopes: [], abilities: [], models: [] };
    expect(reach({ ...found, ...rest })).toEqual({ state: 'partly', label: 'Partly ready' });
  });
});
