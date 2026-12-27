import { RenderRequest } from '@scarlet/shared';
import { EXPORT_EXTENSIONS, EXPORT_FORMATS } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import {
  blankForm,
  downloadName,
  exportQuery,
  exportRequest,
  filmChoices,
  offers,
  PRESETS,
  stillFrame,
  timesFrom,
  type ExportForm,
} from './options';

const request = (over: Partial<ExportForm> = {}, duration = 60) =>
  exportRequest({ ...blankForm(), ...over }, 'v7', duration);
const body = (over: Partial<ExportForm> = {}) => {
  const made = request(over);
  if (!made.ok) throw new Error(made.message);
  return made.body;
};

describe('export presets', () => {
  it('has one for every format the engine writes, and each is a request it takes', () => {
    const covered = new Set(PRESETS.map((p) => p.format ?? 'h264'));
    expect([...covered].sort()).toEqual([...EXPORT_FORMATS].sort());
    for (const preset of PRESETS) {
      expect(RenderRequest.safeParse(body({ preset: preset.id })).success).toBe(true);
    }
  });

  it('asks for nothing the engine already decides', () => {
    expect(body()).toEqual({ kind: 'export', version: 'v7', quality: 'delivery' });
    expect(body({ preset: 'draft' })).toEqual({
      kind: 'export',
      version: 'v7',
      quality: 'preview',
    });
    expect(body({ preset: 'original' })).toMatchObject({ exportOptions: { bestQuality: true } });
    expect(body({ preset: 'h265' })).toMatchObject({ exportOptions: { format: 'h265' } });
  });
});

describe('advanced settings', () => {
  it('knows from the engine’s schema which a format takes', () => {
    expect(offers('h264')).toEqual({ picture: true, fps: true, bitrate: true, crf: true });
    expect(offers('prores422')).toEqual({ picture: true, fps: true, bitrate: false, crf: false });
    expect(offers('wav')).toEqual({ picture: false, fps: false, bitrate: false, crf: false });
  });

  it('sends only what was typed and the format takes', () => {
    const typed = { height: '720', fps: '24', crf: '20', omitCaptions: true };
    expect(body(typed).exportOptions).toEqual({
      height: 720,
      fps: 24,
      crf: 20,
      omitCaptions: true,
    });
    expect(body({ ...typed, preset: 'wav' }).exportOptions).toEqual({ format: 'wav' });
    expect(body({ ...typed, preset: 'prores422' }).exportOptions).toEqual({
      format: 'prores422',
      height: 720,
      fps: 24,
      omitCaptions: true,
    });
  });

  it('refuses in the engine’s own words', () => {
    expect(request({ crf: '20', videoBitrateKbps: '8000' })).toMatchObject({
      ok: false,
      message: expect.stringContaining('Choose a quality or a bitrate, not both.'),
    });
    expect(request({ height: '721' })).toMatchObject({
      ok: false,
      message: expect.stringContaining('Height'),
    });
    expect(request({ preset: 'gif', fps: '60' })).toMatchObject({
      ok: false,
      message: expect.stringContaining('at most 50'),
    });
  });
});

describe('range', () => {
  it('reads timecodes, filling the open end from the video', () => {
    expect(body({ from: '0:05.000', to: '1:00' }).range).toEqual({ start: 5, end: 60 });
    expect(body({ from: '5' }).range).toEqual({ start: 5, end: 60 });
    expect(body({ to: '2.5' }).range).toEqual({ start: 0, end: 2.5 });
    expect(body({ to: '999' }).range).toEqual({ start: 0, end: 60 });
  });

  it('refuses one that is unreadable or empty', () => {
    expect(request({ from: 'soon' }).ok).toBe(false);
    expect(request({ from: '9', to: '4' }).ok).toBe(false);
  });

  it('travels from the editor in the page address', () => {
    const query = exportQuery(12.3456, { start: 5, end: 8 });
    expect(query).toBe('at=12.346&in=5&out=8');
    expect(timesFrom(new URLSearchParams(query))).toEqual({
      at: '0:12.346',
      from: '0:05.000',
      to: '0:08.000',
    });
    expect(timesFrom(new URLSearchParams(exportQuery(0, null)))).toEqual({
      at: '0:00.000',
      from: '',
      to: '',
    });
  });
});

describe('files', () => {
  it('names a download by project, version and the format’s extension', () => {
    expect(downloadName('Trip: day 1/2', 'v7', 'prores422')).toBe(
      `Trip_ day 1_2-v7.${EXPORT_EXTENSIONS.prores422}`
    );
    expect(downloadName('  ', 'v7', 'png')).toBe('export-v7.tar');
  });

  it('picks the frame shown at a time, inside the video', () => {
    expect(stillFrame(1, 30, 10)).toBe(30);
    expect(stillFrame(1.019, 30, 10)).toBe(30);
    expect(stillFrame(99, 30, 10)).toBe(299);
    expect(stillFrame(-1, 30, 10)).toBe(0);
  });
});

describe('the mixes a film can be made of', () => {
  it('lists every mix but the open one, with its saved version and shape', () => {
    const mix = (name: string, settings: object, head: string | null) => ({ name, head, settings });
    const listed = [
      mix('main', { aspect: '16:9', width: 1920, height: 1080 }, 'a'),
      mix('9:16', { aspect: '9:16', width: 1080, height: 1920 }, null),
      mix('Old', { width: 640, height: 480 }, 'c'),
    ];

    expect(filmChoices(listed as never, 'main')).toEqual([
      { name: '9:16', head: null, shape: '9:16' },
      { name: 'Old', head: 'c', shape: '640x480' },
    ]);
  });
});
