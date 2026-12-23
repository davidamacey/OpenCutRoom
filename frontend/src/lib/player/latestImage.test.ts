import { describe, expect, it } from 'vitest';
import { LatestImage } from './latestImage.svelte';

describe('LatestImage', () => {
  it('shows the first picture at once and holds the next until it has loaded', () => {
    const image = new LatestImage();
    image.want('a');
    expect(image.shown).toBe('a');
    image.want('b');
    image.want('c');
    expect(image.shown).toBe('a');
    image.settled();
    // Only the latest is asked for: b was passed over while a loaded.
    expect(image.shown).toBe('c');
    image.settled();
    expect(image.shown).toBe('c');
    image.want('d');
    expect(image.shown).toBe('d');
  });

  it('lets go at once of a picture no longer wanted', () => {
    const image = new LatestImage();
    image.want('a');
    image.want(null);
    expect(image.shown).toBeNull();
    image.want('b');
    expect(image.shown).toBe('b');
  });
});
