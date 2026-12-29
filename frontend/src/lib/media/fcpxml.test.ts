// @vitest-environment jsdom
import {
  clipDuration,
  clipEnd,
  createProject,
  emptyTimeline,
  makeMediaClip,
  makeTrack,
  mediaSourceAt,
  timelinePlanningIssue,
  toFcpxml,
  Timeline as TimelineSchema,
  type HandoffSource,
  type MediaAsset,
  type MediaClip,
  type Project,
  type Timeline,
  type Track,
} from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { adjustment } from '#lib/timeline/testFixtures.js';
import { FcpxmlError, readFcpxmlCut } from './fcpxml.js';

const FPS = 25;
const video = (id: string, name: string, more: Partial<MediaAsset> = {}): MediaAsset => ({
  id,
  kind: 'video',
  name,
  path: `/media/${name}`,
  duration: 60,
  width: 1920,
  height: 1080,
  fps: FPS,
  hasAudio: true,
  ...more,
});
const MEDIA: MediaAsset[] = [
  video('beach', 'Beach day.mov'),
  video('dog', 'dog.mov'),
  { id: 'song', kind: 'audio', name: 'song.wav', path: '/media/song.wav', duration: 120 },
  {
    id: 'photo',
    kind: 'image',
    name: 'photo.jpg',
    path: '/media/photo.jpg',
    width: 4000,
    height: 3000,
  },
];

const project = (): Project => ({ ...createProject('Trip', { fps: FPS }), media: MEDIA });
const cut = (tracks: Track[], more: Partial<Timeline> = {}): Timeline => ({
  ...emptyTimeline('p'),
  version: 'v_now',
  tracks,
  ...more,
});
const track = (kind: Track['kind'], id: string, clips: Track['clips']): Track => ({
  ...makeTrack(kind, id.toUpperCase(), id),
  clips,
});

/** The handoff's own description of the footage, with a camera's timecode on one file. */
const SOURCES = new Map<string, HandoffSource>(
  MEDIA.map((m) => [
    m.id,
    {
      url: `file:///Volumes/Edit/Trip/Media/${encodeURIComponent(m.name)}`,
      fileName: m.name,
      rate: m.kind === 'video' ? { num: FPS, den: 1 } : undefined,
      width: m.width,
      height: m.height,
      hasVideo: m.kind !== 'audio',
      hasAudio: m.kind !== 'image',
      duration: m.duration ?? 0,
      still: m.kind === 'image',
      ...(m.id === 'dog' && {
        timecode: { frames: 90_000, rate: { num: FPS, den: 1 }, dropFrame: false },
      }),
    },
  ])
);

/** `against` is the cut open when the file comes back, which what the file cannot say is taken from. */
function roundTrip(base: Timeline, edit = (xml: string) => xml, against = base) {
  const result = readFcpxmlCut(edit(toFcpxml(project(), base, SOURCES)), project(), against);
  // What the engine checks before it takes a timeline.
  TimelineSchema.parse(result.timeline);
  expect(timelinePlanningIssue(result.timeline)).toBeUndefined();
  return result;
}
const clipsOf = (timeline: Timeline) => timeline.tracks.flatMap((t) => t.clips) as MediaClip[];
const byId = (timeline: Timeline, id: string) => clipsOf(timeline).find((c) => c.id === id)!;

/** A file as Final Cut writes one, around a storyline. */
const file = (
  spine: string,
  resources = '',
  sequence = ''
) => `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE fcpxml>
<fcpxml version="1.11">
  <resources>
    <format id="r1" name="FFVideoFormat1080p25" frameDuration="100/2500s" width="1920" height="1080"/>
    <asset id="r2" name="Beach day" start="0s" duration="60s" hasVideo="1" hasAudio="1" format="r1">
      <media-rep kind="original-media" src="file:///Volumes/Card/Beach%20day.mov"/>
    </asset>
    <asset id="r3" name="dog" start="3600s" duration="60s" hasVideo="1" hasAudio="1" format="r1">
      <media-rep kind="proxy-media" src="file:///Volumes/Card/proxy.mov"/>
      <media-rep kind="original-media" src="file:///Volumes/Card/dog.mov"/>
    </asset>
    <asset id="r4" name="song" start="0s" duration="120s" hasAudio="1" src="file:///Volumes/Card/song.wav"/>
    ${resources}
  </resources>
  <library location="file:///Users/me/Movies/Trip.fcpbundle/">
    <event name="Trip"><project name="Trip">
      <sequence format="r1" duration="10s" tcFormat="NDF" ${sequence}><spine>${spine}</spine></sequence>
    </project></event>
  </library>
</fcpxml>`;
const read = (xml: string, base = cut([])) => {
  const result = readFcpxmlCut(xml, project(), base);
  TimelineSchema.parse(result.timeline);
  return result;
};
const placement = (timeline: Timeline) =>
  timeline.tracks
    .filter((t) => t.clips.length)
    .map((t) => [
      t.kind,
      ...(t.clips as MediaClip[]).map((c) => [
        c.mediaId,
        c.timelineIn,
        Number((c.timelineIn + clipDuration(c)).toFixed(6)),
        c.sourceIn,
      ]),
    ]);

describe('our own export, read back', () => {
  it('puts every clip back where it was, on its own track', () => {
    const base = cut([
      track('video', 'v1', [
        makeMediaClip('beach', 2, 6, 0, { id: 'a' }),
        // The dog's camera counts from 01:00:00:00.
        makeMediaClip('dog', 10, 13, 5, { id: 'b' }),
      ]),
      track('video', 'v2', [
        makeMediaClip('photo', 0, 2, 1, { id: 'still' }),
        makeMediaClip('beach', 20, 22, 6, { id: 'top', volume: 0 }),
      ]),
      track('audio', 'a1', [makeMediaClip('song', 30, 38, 0, { id: 'music' })]),
    ]);

    const { timeline, leftOut } = roundTrip(base);

    expect(placement(timeline)).toEqual(placement(base));
    expect(timeline.tracks.map((t) => [t.id, t.clips.map((c) => c.id)])).toEqual(
      base.tracks.map((t) => [t.id, t.clips.map((c) => c.id)])
    );
    expect(byId(timeline, 'top').volume).toBe(0);
    expect(timeline.parent).toBe('v_now');
    expect(leftOut).toEqual([]);
  });

  it('reads frame, crop, opacity and level, still and moving, from the file alone', () => {
    const base = cut([
      track('video', 'v1', [
        makeMediaClip('beach', 0, 4, 0, {
          id: 'a',
          opacity: 0.5,
          volume: 0.5,
          audioFadeIn: 0.4,
          audioFadeOut: 1,
          transform: {
            x: 0.1, y: -0.2, scale: 1.5, rotation: 10,
            cropLeft: 0.1, cropRight: 0, cropTop: 0.2, cropBottom: 0,
          }, // prettier-ignore
        }),
        makeMediaClip('beach', 10, 14, 4, {
          id: 'b',
          keyframes: [
            { time: 0, transform: { x: 0, y: 0, scale: 1 }, ease: 'easeInOut' },
            { time: 2, transform: { x: 0.25, y: 0.1, scale: 2 }, ease: 'linear' },
          ],
          volumeKeyframes: [
            { time: 1, db: 0, ease: 'linear' },
            { time: 2, db: -12, ease: 'linear' },
          ],
          opacityKeyframes: [
            { time: 0, opacity: 0, ease: 'linear' },
            { time: 1, opacity: 1, ease: 'linear' },
          ],
        }),
      ]),
    ]);

    const { timeline } = roundTrip(base, undefined, cut([]));
    const [a, b] = clipsOf(timeline) as [MediaClip, MediaClip];
    for (const [name, value] of Object.entries(
      (base.tracks[0]!.clips[0] as MediaClip).transform!
    )) {
      expect(a.transform![name as 'x'], name).toBeCloseTo(value as number, 4);
    }
    expect(a.opacity).toBe(0.5);
    expect(a.volume).toBeCloseTo(0.5, 4);
    expect([a.audioFadeIn, a.audioFadeOut]).toEqual([0.4, 1]);

    expect(b.keyframes).toMatchObject([
      { time: 0, ease: 'easeInOut', transform: { x: 0, scale: 1 } },
      { time: 2, transform: { scale: 2 } },
    ]);
    expect(b.keyframes![1]!.transform.x).toBeCloseTo(0.25, 4);
    expect(b.keyframes![1]!.transform.y).toBeCloseTo(0.1, 4);
    expect(b.volumeKeyframes!.find((k) => k.time === 2)?.db).toBeCloseTo(-12, 3);
    expect(b.opacityKeyframes![0]).toMatchObject({ time: 0, opacity: 0 });
    expect(b.opacityKeyframes!.find((k) => k.time === 1)?.opacity).toBe(1);
  });

  it('keeps speed, reverse, transitions, captions, markers and switched-off clips', () => {
    const base = cut(
      [
        track('video', 'v1', [
          makeMediaClip('beach', 0, 8, 0, { id: 'fast', speed: 2 }),
          makeMediaClip('beach', 20, 24, 4, {
            id: 'back',
            reverse: true,
            transitionIn: { type: 'dip', duration: 0.8, direction: 'left', color: '#ffffff' },
          }),
          makeMediaClip('dog', 5, 8, 8, { id: 'off', enabled: false }),
        ]),
        track('caption', 'c1', [
          {
            id: 'line', kind: 'caption', text: 'Sea & sand\nagain', timelineIn: 1, timelineOut: 3,
            enabled: true, style: { color: '#ff0000' },
          }, // prettier-ignore
        ]),
      ],
      {
        markers: [
          { id: 'm1', time: 2, kind: 'chapter', text: 'Beach', resolved: false },
          { id: 'm2', time: 5, end: 7, kind: 'todo', text: 'Trim', resolved: true },
        ],
      }
    );

    const { timeline } = roundTrip(base);

    expect(byId(timeline, 'fast')).toMatchObject({ speed: 2, sourceIn: 0, sourceOut: 8 });
    expect(byId(timeline, 'back')).toMatchObject({
      reverse: true,
      sourceIn: 20,
      sourceOut: 24,
      transitionIn: { type: 'dip', duration: 0.8, color: '#ffffff' },
    });
    expect(byId(timeline, 'off').enabled).toBe(false);
    expect(timeline.tracks.at(-1)!.clips).toEqual(base.tracks[1]!.clips);
    expect(timeline.markers).toEqual(base.markers);
  });

  it('keeps what the file cannot say: effects, a muted track, a held frame and an eased ramp', () => {
    const subjectMask = {
      mediaId: 'beach-mask',
      sourceStart: 0,
      use: 'effects' as const,
      invert: true,
      feather: 0.01,
      grow: 0,
    };
    const base = cut([
      track('video', 'v1', [
        makeMediaClip('beach', 0, 4, 0, {
          id: 'a',
          effects: [{ type: 'blur', params: { sigma: 4 }, enabled: true }],
          subjectMask,
        }),
        makeMediaClip('beach', 30, 32, 4, { id: 'hold', freezeFrame: true }),
        makeMediaClip('beach', 40, 46, 6, {
          id: 'ramp',
          speedKeyframes: [
            { time: 0, speed: 1, ease: 'easeInOut' },
            { time: 4, speed: 2, ease: 'linear' },
          ],
        }),
      ]),
      { ...track('audio', 'a1', [makeMediaClip('song', 0, 8, 0, { id: 'music' })]), muted: true },
    ]);

    const { timeline } = roundTrip(base);

    expect(byId(timeline, 'a').effects).toEqual(byId(base, 'a').effects);
    expect(byId(timeline, 'a').subjectMask).toEqual(subjectMask);
    expect(byId(timeline, 'hold')).toMatchObject({
      freezeFrame: true,
      sourceIn: 30,
      sourceOut: 32,
    });
    expect(byId(timeline, 'ramp').speedKeyframes).toEqual(byId(base, 'ramp').speedKeyframes);
    expect(timeline.tracks[1]).toMatchObject({ id: 'a1', muted: true });
    expect(byId(timeline, 'music').enabled).toBe(true);
  });

  it('keeps a 360° camera on its footage when Final Cut trims the clip', () => {
    const pose = { yaw: 0, pitch: 0, roll: 0, fov: 90 };
    const sphericalCamera = {
      ...pose,
      keyframes: [
        { ...pose, time: 0, ease: 'linear' as const },
        { ...pose, yaw: 40, time: 4, ease: 'linear' as const },
      ],
    };
    const base = cut([
      track('video', 'v1', [makeMediaClip('beach', 2, 6, 0, { id: 'a', sphericalCamera })]),
    ]);
    expect(byId(roundTrip(base).timeline, 'a').sphericalCamera).toEqual(sphericalCamera);
    const { timeline } = roundTrip(base, (xml) =>
      xml.replace('start="2s" duration="4s"', 'start="3s" duration="2s"')
    );
    expect(byId(timeline, 'a').sphericalCamera?.keyframes).toMatchObject([
      { time: -1, yaw: 0 },
      { time: 3, yaw: 40 },
    ]);
  });

  it('reads speed and direction from the file alone', () => {
    const clip = { id: 'a', speed: 0.5, reverse: true };
    const base = cut([track('video', 'v1', [makeMediaClip('dog', 20, 24, 0, clip)])]);
    const { timeline } = roundTrip(base, undefined, cut([]));
    expect(clipsOf(timeline)).toMatchObject([
      { speed: 0.5, reverse: true, sourceIn: 20, sourceOut: 24, timelineIn: 0 },
    ]);
  });

  it('takes a trim made in Final Cut', () => {
    const base = cut([track('video', 'v1', [makeMediaClip('beach', 2, 6, 0, { id: 'a' })])]);
    const { timeline } = roundTrip(base, (xml) =>
      xml.replace('start="2s" duration="4s"', 'start="3s" duration="2s"')
    );
    expect(placement(timeline)).toEqual([['video', ['beach', 0, 2, 3]]]);
  });
});

describe('an adjustment clip, which the file cannot say', () => {
  const look = (timelineIn: number, timelineOut: number) =>
    adjustment('look', timelineIn, timelineOut, { opacity: 0.8 });
  const a = makeMediaClip('beach', 0, 4, 0, { id: 'a' });
  const b = makeMediaClip('dog', 10, 13, 4, { id: 'b' });
  const c = makeMediaClip('beach', 20, 25, 7, { id: 'c' });
  const over = track('video', 'v3', [makeMediaClip('photo', 0, 2, 1, { id: 'over' })]);
  const graded = cut([
    track('video', 'v1', [a, b, c]),
    track('video', 'v2', [look(2, 12)]),
    over,
    track('audio', 'a1', [makeMediaClip('song', 0, 12, 0, { id: 'music' })]),
  ]);
  const places = (tl: Timeline) =>
    tl.tracks.map((t) => [t.id, t.clips.map((x) => [x.id, x.timelineIn, clipEnd(x)])]);

  it('is over the same pictures, between the same tracks, when nothing was changed there', () => {
    const { timeline } = roundTrip(graded);
    expect(places(timeline)).toEqual(places(graded));
    expect(byId(timeline, 'look')).toEqual(look(2, 12));
  });

  it('follows the pictures left when some were taken out there', () => {
    const without = cut([
      track('video', 'v1', [a, { ...c, timelineIn: 4 }]),
      track('audio', 'a1', [makeMediaClip('song', 0, 9, 0, { id: 'music' })]),
    ]);
    const { timeline } = roundTrip(without, undefined, graded);
    expect(places(timeline).slice(0, 2)).toEqual([
      ['v1', [['a', 0, 4], ['c', 4, 9]]],
      ['v2', [['look', 2, 9]]],
    ]); // prettier-ignore
    const gone = roundTrip(
      cut([track('video', 'v1', [{ ...a, sourceOut: 2 }])]),
      undefined,
      graded
    );
    expect(places(gone.timeline)).toEqual([['v1', [['a', 0, 2]]]]);
  });
});

describe('a file from Final Cut', () => {
  it('places connected clips by their parent’s own clock, and a secondary storyline by its own', () => {
    const { timeline } = read(
      file(`
        <asset-clip ref="r2" offset="0s" name="Beach day" start="10s" duration="5s">
          <asset-clip ref="r4" lane="-1" offset="12s" name="song" start="7s" duration="3s"/>
          <spine lane="1" offset="11s">
            <asset-clip ref="r3" offset="0s" name="dog" start="3605s" duration="1s"/>
            <asset-clip ref="r3" offset="1s" name="dog" start="3620s" duration="2s"/>
          </spine>
        </asset-clip>
        <gap name="Gap" offset="5s" start="3600s" duration="2s">
          <asset-clip ref="r2" lane="1" offset="3601s" name="Beach day" start="40s" duration="4s"/>
        </gap>`)
    );
    expect(placement(timeline)).toEqual([
      ['video', ['beach', 0, 5, 10]],
      ['video', ['dog', 1, 2, 5], ['dog', 2, 4, 20], ['beach', 6, 10, 40]],
      ['audio', ['song', 2, 5, 7]],
    ]);
  });

  it('counts from the sequence’s timecode, and one after another where no offset is written', () => {
    const { timeline } = read(
      file(
        `<asset-clip ref="r2" offset="3600s" duration="2s"/><asset-clip ref="r3" start="3601s" duration="1s"/>`,
        '',
        'tcStart="3600s"'
      )
    );
    expect(placement(timeline)).toEqual([['video', ['beach', 0, 2, 0], ['dog', 2, 3, 1]]]);
  });

  it('joins the picture and sound a clip writes apart', () => {
    const { timeline } = read(
      file(`<clip name="Beach day" offset="0s" start="4s" duration="3s">
        <adjust-volume amount="-6dB"/>
        <video ref="r2" offset="0s" start="0s" duration="60s">
          <audio ref="r2" lane="-1" offset="0s" start="0s" duration="60s" srcCh="1"/>
          <audio ref="r2" lane="-2" offset="0s" start="0s" duration="60s" srcCh="2"/>
        </video></clip>`)
    );
    expect(placement(timeline)).toEqual([['video', ['beach', 0, 3, 4]]]);
    expect(clipsOf(timeline)[0]!.volume).toBeCloseTo(0.501, 3);
  });

  it('opens a compound clip cut to its length, and shows a multicam clip’s angles', () => {
    const resources = `
      <media id="r8" name="Walk"><sequence format="r1"><spine>
        <asset-clip ref="r2" offset="0s" duration="4s"/>
        <asset-clip ref="r3" offset="4s" start="3600s" duration="4s"/></spine></sequence></media>
      <media id="r9" name="Cams"><multicam format="r1">
        <mc-angle name="A" angleID="a"><asset-clip ref="r2" offset="0s" duration="30s"/></mc-angle>
        <mc-angle name="B" angleID="b"><gap offset="0s" duration="1s"/>
          <asset-clip ref="r3" offset="1s" start="3600s" duration="30s"/></mc-angle></multicam></media>`;
    const { timeline } = read(
      file(
        `<ref-clip ref="r8" offset="0s" start="3s" duration="2s"/>
         <mc-clip ref="r9" offset="2s" start="5s" duration="2s">
           <mc-source angleID="a" srcEnable="audio"/><mc-source angleID="b" srcEnable="video"/></mc-clip>`,
        resources
      )
    );
    expect(placement(timeline)).toEqual([
      ['video', ['beach', 0, 1, 3], ['dog', 1, 2, 0], ['dog', 2, 4, 4]],
      ['audio', ['beach', 2, 4, 5]],
    ]);
  });

  it('refuses compound clips that hold each other', () => {
    const loop = `<media id="r8"><sequence format="r1"><spine>
      <ref-clip ref="r8" offset="0s" duration="4s"/><ref-clip ref="r8" offset="4s" duration="4s"/>
    </spine></sequence></media>`;
    expect(() => read(file(`<ref-clip ref="r8" offset="0s" duration="4s"/>`, loop))).toThrow(
      /deeply nested/
    );
  });

  it('cuts a speed change that stops and turns round into clips', () => {
    // Apple's own example (page: timeMap), with a hold in the middle.
    const { timeline } = read(
      file(`<asset-clip ref="r2" offset="0s" start="0s" duration="12s"><timeMap>
        <timept time="0s" value="0s" interp="linear"/><timept time="6s" value="3s" interp="linear"/>
        <timept time="8s" value="3s" interp="linear"/><timept time="12s" value="1s" interp="linear"/>
      </timeMap></asset-clip>`)
    );
    const clips = clipsOf(timeline);
    expect(clips.map((c) => [c.timelineIn, clipDuration(c), c.speed])).toEqual([
      [0, 6, 0.5],
      [6, 2, 1],
      [8, 4, 0.5],
    ]);
    expect(clips.map((c) => [!!c.freezeFrame, !!c.reverse])).toEqual([
      [false, false],
      [true, false],
      [false, true],
    ]);
    expect(mediaSourceAt(clips[2]!, 9)).toBeCloseTo(2.5);
  });

  it('sets a split edit’s sound apart from its picture', () => {
    const { timeline } = read(
      file(`<asset-clip ref="r2" offset="0s" start="0s" duration="4s"/>
        <asset-clip ref="r3" offset="4s" start="3610s" duration="4s" audioStart="3609s" audioDuration="5s"/>`)
    );
    expect(placement(timeline)).toEqual([
      ['video', ['beach', 0, 4, 0], ['dog', 4, 8, 10]],
      ['audio', ['dog', 3, 8, 9]],
    ]);
    const [, picture, sound] = clipsOf(timeline);
    expect(picture).toMatchObject({ volume: 0, link: sound!.link });
  });

  it('makes a transition at a gap a fade, and one between clips a transition', () => {
    const { timeline } = read(
      file(`<transition name="Cross Dissolve" offset="0s" duration="1s"><filter-video ref="r7" name="Cross Dissolve"/></transition>
        <asset-clip ref="r2" offset="0s" start="5s" duration="4s"/>
        <transition name="Cross Dissolve" offset="3.5s" duration="1s"><filter-video ref="r7" name="Cross Dissolve"/></transition>
        <asset-clip ref="r3" offset="4s" start="3610s" duration="4s"/>`)
    );
    const [first, second] = clipsOf(timeline);
    expect(first).toMatchObject({ videoFadeIn: 1, videoFadeOut: 0 });
    expect(first!.transitionIn).toBeUndefined();
    expect(second!.transitionIn).toMatchObject({ type: 'dissolve', duration: 1 });
  });

  it('plays 25 fps footage frame for frame in a 23.98 timeline, as Final Cut does', () => {
    const slow = (xml: string) => xml.replace('100/2500s', '1001/24000s');
    const { timeline, leftOut } = read(
      slow(
        file(`<asset-clip ref="r2" offset="0s" duration="4s">
          <conform-rate srcFrameRate="25"/></asset-clip>`)
      )
    );
    expect(clipsOf(timeline)[0]!.speed).toBeCloseTo(24_000 / 1001 / 25, 6);
    expect(leftOut).toEqual(['Its frame rate: cuts at 23.98 fps moved to the nearest frame at 25']);
  });

  it('says what it left out', () => {
    const { leftOut } = read(
      file(`<asset-clip ref="r2" offset="0s" duration="4s">
        <title ref="r7" lane="1" offset="0s" name="Lower third" duration="2s"/>
        <filter-video ref="r7" name="Gaussian"/><filter-video ref="r7" name="Off" enabled="0"/>
      </asset-clip>`)
    );
    expect(leftOut).toEqual(['Effects: Gaussian', 'Titles: Lower third']);
  });

  it('names the footage the project does not have', () => {
    const asset = `<asset id="r5" hasVideo="1"><media-rep src="file:///Volumes/Card/lost%20cat.mov"/></asset>`;
    let error: unknown;
    try {
      read(file(`<asset-clip ref="r5" offset="0s" duration="4s"/>`, asset));
    } catch (e) {
      error = e;
    }
    expect(error).toBeInstanceOf(FcpxmlError);
    expect((error as FcpxmlError).missing).toEqual(['lost cat.mov']);
  });
});

describe('a file that is not what it seems', () => {
  it('does not read one that declares entities or a DTD of its own', () => {
    const body = file('<asset-clip ref="r2" offset="0s" duration="4s"/>');
    for (const doctype of [
      '<!DOCTYPE fcpxml [<!ENTITY x "boom">]>',
      '<!DOCTYPE fcpxml [<!ENTITY x SYSTEM "file:///etc/passwd">]>',
      '<!DOCTYPE fcpxml SYSTEM "http://example.com/a.dtd" [ ]>',
    ]) {
      expect(() => read(body.replace('<!DOCTYPE fcpxml>', doctype))).toThrow(/entities/);
    }
  });

  it('refuses other XML, damaged XML and a file with no project', () => {
    expect(() => read('<xmeml version="5"/>')).toThrow(/Final Cut Pro 7/);
    expect(() => read('<fcpxml><resources>')).toThrow(/damaged/);
    expect(() => read('<svg/>')).toThrow(/not a Final Cut/);
    expect(() => read('<fcpxml version="1.11"><resources/></fcpxml>')).toThrow(/no project/);
  });
});
