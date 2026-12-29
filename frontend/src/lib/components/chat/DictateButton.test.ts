// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ScarletApiError } from '@scarlet/shared';
import { fakeMicrophone } from '#lib/test/fakeMicrophone.js';
import { mountUi } from '#lib/test/mountUi.js';

const engine = vi.hoisted(() => ({ speechToText: vi.fn(), warmSpeech: vi.fn() }));
vi.mock('#lib/engine/client.js', async () => ({
  engine,
  engineError: (await import('#lib/engine/errors.js')).engineError,
}));
import Composer from './Composer.svelte';

let mic: ReturnType<typeof fakeMicrophone>;
beforeEach(() => {
  vi.useFakeTimers();
  mic = fakeMicrophone();
  engine.warmSpeech.mockReset().mockResolvedValue(undefined);
  engine.speechToText.mockReset().mockResolvedValue({ text: 'cut the ums' });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

async function pass(ms: number) {
  await vi.advanceTimersByTimeAsync(ms);
  flushSync();
}

function open() {
  const onsend = vi.fn(async () => {});
  const ondictate = vi.fn();
  const target = mountUi(Composer as never, {
    skills: [],
    placeholder: 'Ask',
    sendLabel: 'Send',
    disabled: false,
    onsend,
    ondictate,
  });
  const box = target.querySelector('textarea')!;
  const button = (name: string) =>
    [...target.querySelectorAll('button')].find(
      (b) => (b.getAttribute('aria-label') ?? b.textContent?.trim()) === name
    )!;
  const alert = () =>
    target.querySelector('[role="alert"]')?.textContent?.replace(/\s+/g, ' ').trim();
  const status = () => target.querySelector('[role="status"]')?.textContent?.trim();
  return { target, box, button, alert, status, onsend, ondictate };
}

function key(type: 'keydown' | 'keyup', init: KeyboardEventInit, on: EventTarget = document.body) {
  const event = new KeyboardEvent(type, { bubbles: true, cancelable: true, ...init });
  on.dispatchEvent(event);
  flushSync();
  return event;
}
const ALT_V = { key: '√', code: 'KeyV', altKey: true };

describe('dictation in the message box', () => {
  it('writes what was said in the box and sends nothing', async () => {
    const { box, button, status, onsend } = open();
    box.value = 'Please';
    box.dispatchEvent(new Event('input', { bubbles: true }));
    button('Dictate').click();
    await pass(1000);
    expect(status()).toBe('Listening');
    expect(engine.warmSpeech).toHaveBeenCalledOnce();
    button('Stop and write it down').click();
    await pass(0);
    expect(engine.speechToText.mock.calls[0]![0].type).toContain('audio/webm');
    expect(box.value).toBe('Please cut the ums');
    expect(onsend).not.toHaveBeenCalled();
    button('Send').click();
    expect(onsend).toHaveBeenCalledWith('Please cut the ums');
  });

  it('does not send while words are on their way', async () => {
    const { box, button, onsend } = open();
    box.value = 'Please';
    box.dispatchEvent(new Event('input', { bubbles: true }));
    button('Dictate').click();
    await pass(1000);
    key('keydown', { key: 'Enter' }, box);
    expect(onsend).not.toHaveBeenCalled();
    expect(button('Send').disabled).toBe(true);
  });

  it('records while the button is held down, and a short press leaves it on', async () => {
    const { box, button } = open();
    const press = (type: string) =>
      button('Dictate')?.dispatchEvent(new MouseEvent(type, { bubbles: true })) ??
      button('Stop and write it down').dispatchEvent(new MouseEvent(type, { bubbles: true }));
    press('pointerdown');
    await pass(1000);
    press('pointerup');
    press('click');
    await pass(0);
    expect(box.value).toBe('cut the ums');

    press('pointerdown');
    await pass(100);
    press('pointerup');
    press('click');
    await pass(2000);
    expect(button('Stop and write it down')).toBeTruthy();
    expect(engine.speechToText).toHaveBeenCalledOnce();
  });

  it('records while Alt+V is held, in the box and out of it, and types no letter', async () => {
    const { box, ondictate } = open();
    expect(key('keydown', ALT_V).defaultPrevented).toBe(true);
    expect(ondictate).toHaveBeenCalledOnce();
    await pass(1000);
    expect(key('keydown', { ...ALT_V, repeat: true }).defaultPrevented).toBe(true);
    key('keyup', ALT_V);
    await pass(0);
    expect(box.value).toBe('cut the ums');

    box.focus();
    key('keydown', ALT_V, box);
    await pass(1000);
    key('keyup', { key: 'Alt' }, box);
    await pass(0);
    expect(box.value).toBe('cut the ums cut the ums');
  });

  it('leaves the key to another text field that has the focus', async () => {
    open();
    const other = document.body.appendChild(document.createElement('input'));
    other.focus();
    expect(key('keydown', ALT_V, other).defaultPrevented).toBe(false);
    expect(mic.getUserMedia).not.toHaveBeenCalled();
    other.remove();
  });

  it('stops when the window loses the held key', async () => {
    open();
    key('keydown', ALT_V);
    await pass(1000);
    window.dispatchEvent(new Event('blur'));
    await pass(0);
    expect(engine.speechToText).toHaveBeenCalledOnce();
  });

  it('discards on Escape, which does nothing else', async () => {
    const { box, button } = open();
    const elsewhere = vi.fn();
    window.addEventListener('keydown', elsewhere);
    button('Dictate').click();
    await pass(1000);
    key('keydown', { key: 'Escape' });
    window.removeEventListener('keydown', elsewhere);
    await pass(0);
    expect(elsewhere).not.toHaveBeenCalled();
    expect(engine.speechToText).not.toHaveBeenCalled();
    expect(mic.track.stop).toHaveBeenCalledOnce();
    expect(box.value).toBe('');
  });

  it('drops the words of a reading that was cancelled', async () => {
    let answer = (_: { text: string }) => {};
    engine.speechToText.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    const { box, button, status } = open();
    button('Dictate').click();
    await pass(1000);
    button('Stop and write it down').click();
    await pass(9000);
    expect(status()).toContain('downloads a speech model');
    button('Cancel').click();
    flushSync();
    expect(engine.speechToText.mock.calls[0]![1].signal.aborted).toBe(true);
    answer({ text: 'too late' });
    await pass(0);
    expect(box.value).toBe('');
    expect(button('Dictate')).toBeTruthy();
  });
});

describe('when dictation does not work', () => {
  it('says that plain HTTP has no microphone and what to do', async () => {
    vi.stubGlobal('isSecureContext', false);
    const { button, alert, target } = open();
    button('Dictate').click();
    await pass(0);
    expect(alert()).toContain('plain HTTP');
    expect(alert()).toContain('HTTPS');
    expect(target.querySelector('[role="alert"] a')?.getAttribute('href')).toContain('dictation');
    expect(mic.getUserMedia).not.toHaveBeenCalled();
  });

  it.each([
    ['NotAllowedError', 'blocked'],
    ['NotFoundError', 'No microphone was found'],
    ['NotReadableError', 'Another program'],
  ])('explains %s', async (name, words) => {
    mic.getUserMedia.mockRejectedValue(new DOMException('x', name));
    const { button, alert } = open();
    button('Dictate').click();
    await pass(0);
    expect(alert()).toContain(words);
    expect(button('Dictate').disabled).toBe(false);
  });

  it('reads the same recording again after a failure, without saying it again', async () => {
    engine.speechToText.mockRejectedValueOnce(new ScarletApiError(500, 'internal_error', 'x'));
    const { box, button, alert } = open();
    button('Dictate').click();
    await pass(1000);
    button('Stop and write it down').click();
    await pass(0);
    expect(alert()).toContain('The engine hit a problem');
    button('Try again').click();
    await pass(0);
    expect(engine.speechToText.mock.calls[1]![0]).toBe(engine.speechToText.mock.calls[0]![0]);
    expect(box.value).toBe('cut the ums');
  });

  it('does not offer to read silence again', async () => {
    engine.speechToText.mockRejectedValueOnce(
      new ScarletApiError(400, 'no_speech', 'Didn’t catch any words. Try again, or type it.')
    );
    const { button, alert } = open();
    button('Dictate').click();
    await pass(1000);
    button('Stop and write it down').click();
    await pass(0);
    expect(alert()).toBe('Didn’t catch any words. Try again, or type it.');
  });
});
