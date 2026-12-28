// What a real editor session works out from its own fields, for a fake one: the whole video is shown, nothing is open.
interface Fake {
  timeline?: { version?: string } | null;
  playhead?: number;
  range?: unknown;
  selectedClipIds?: readonly string[];
  seek?: (time: number) => void;
}

export function withPlace<S extends object>(session: S): S {
  const derived: PropertyDescriptorMap & ThisType<Fake> = {
    opened: { value: [], writable: true },
    openedNames: { value: [], writable: true },
    shown: {
      get() {
        return this.timeline;
      },
    },
    place: {
      get() {
        return {
          version: this.timeline?.version,
          playhead: this.playhead,
          range: this.range,
          clipIds: this.selectedClipIds,
        };
      },
    },
    closeCompound: { value() {} },
    seekVideo: {
      value(time: number) {
        this.seek?.(time);
      },
    },
  };
  for (const [name, property] of Object.entries(derived)) {
    if (!(name in session)) Object.defineProperty(session, name, property);
  }
  return session;
}
