// The one-click edits. Each is a request like one typed in the chat: a skill command, a fixed first sentence that
// says which button sent it, and a line for each option. The engine resolves the command to its skill, and Scarlet's
// own dialogue commands to its dialogue operations (contracts/scarlet.md §3.7, §7).
import { AspectPreset, type MediaAsset } from '@scarlet/timeline';
import type { IconName } from '#lib/components/ui/iconRegistry.js';

export interface Choice {
  value: string;
  label: string;
  /** The line this adds to the request; empty when it adds none. */
  say: string;
}

export interface OptionSpec {
  key: string;
  label: string;
  choices: Choice[];
  /** The choice until the editor picks one; the first when absent. */
  initial?: string;
}

/** What the editor session knows when an action is pressed. */
export interface QuickContext {
  range: { start: number; end: number } | null;
  clipIds: readonly string[];
  media: readonly MediaAsset[];
}

/** The options picked for one action, by key. */
export type Values = Readonly<Record<string, string>>;

export interface QuickAction {
  id: string;
  label: string;
  hint: string;
  icon: IconName;
  /** The request's first sentence, the same whatever the options, so its chat is recognised later. */
  lead: string;
  /** The skill or built-in command, and any other one the action can send. */
  command: string;
  passageCommand?: string;
  options: (context: QuickContext) => OptionSpec[];
  words?: Words;
  needsMusic?: boolean;
  /** Video files the project needs before the action can run. */
  needsCameras?: number;
}

/** The editor's own words: one line, or a pasted block with its lines kept. */
export interface Words {
  key: string;
  label: string;
  say: (text: string) => string;
  multiline?: boolean;
  /** Why the action can't run until something is written. */
  required?: string;
}

const pick = (key: string, label: string, choices: Choice[], initial?: string): OptionSpec => ({
  key,
  label,
  choices,
  initial,
});
const choice = (value: string, label: string, say: string): Choice => ({ value, label, say });

/** The shapes a wide video is remade into, from Scarlet's presets. */
const SHAPES = AspectPreset.options.filter((a) => a !== '16:9' && a !== 'custom');

const length = (seconds: number[]): OptionSpec =>
  pick('length', 'Length', [
    choice('auto', 'Automatic', 'Choose the length that suits the footage.'),
    ...seconds.map((s) => choice(String(s), `${s} seconds`, `Make it about ${s} seconds long.`)),
  ]);

const audioFiles = (context: QuickContext) => context.media.filter((m) => m.kind === 'audio');

const music = (context: QuickContext): OptionSpec =>
  pick('music', 'Music', [
    choice('auto', 'Let the assistant choose', ''),
    ...audioFiles(context).map((m) =>
      choice(m.id, m.name, `Use the music file ${JSON.stringify(m.name)} (media id ${m.id}).`)
    ),
  ]);

const count = (what: string, numbers: number[], say: (n: number) => string): OptionSpec =>
  pick('count', 'How many', [
    choice('auto', 'Automatic', `Choose how many ${what} suit the footage.`),
    ...numbers.map((n) => choice(String(n), String(n), say(n))),
  ]);

export const QUICK_ACTIONS: QuickAction[] = [
  {
    id: 'remove-silences',
    label: 'Remove silences',
    hint: 'Cut the dead air and keep every word.',
    icon: 'volume-x',
    command: 'tighten-pauses',
    lead: 'Remove the silences only.',
    options: () => [
      pick(
        'longer',
        'Silences longer than',
        [0.5, 1, 2].map((s) =>
          choice(
            String(s),
            `${s} ${s === 1 ? 'second' : 'seconds'}`,
            `Cut stretches longer than ${s} ${s === 1 ? 'second' : 'seconds'} where nobody speaks and nothing happens on screen.`
          )
        ),
        '1'
      ),
    ],
  },
  {
    id: 'remove-fillers',
    label: 'Remove fillers and retakes',
    hint: 'Cut the ums, false starts and repeated takes.',
    icon: 'scissors',
    command: 'dialogue-pass',
    lead: 'Clean up what is said and leave the pauses as they are.',
    options: () => [
      pick('what', 'Cut', [
        choice('both', 'Fillers and retakes', 'Cut filler words and repeated or abandoned takes.'),
        choice('fillers', 'Fillers only', 'Cut only filler words.'),
        choice('retakes', 'Retakes only', 'Cut only repeated or abandoned takes.'),
      ]),
      pick(
        'strength',
        'How much',
        [
          choice('gentle', 'Gentle', "Keep anything that sounds like the speaker's natural way."),
          choice('standard', 'Standard', 'Cut what gets in the way of following the speaker.'),
          choice('tight', 'Tight', 'Cut every stumble that joins cleanly.'),
        ],
        'standard'
      ),
    ],
  },
  {
    id: 'tighten-pauses',
    label: 'Tighten pauses',
    hint: 'Shorten the waits between words and sentences.',
    icon: 'pause',
    command: 'tighten-pauses',
    passageCommand: 'tighten-pauses-here',
    lead: 'Tighten the pauses.',
    options: () => [
      pick(
        'pace',
        'Pace',
        [
          choice('relaxed', 'Relaxed', 'Leave about 0.4 seconds at each pause.'),
          choice('tight', 'Tight', 'Leave about 0.15 seconds at each pause.'),
          choice('fastest', 'Very tight', 'Leave about 0.05 seconds at each pause.'),
        ],
        'tight'
      ),
      pick('where', 'Where', [
        choice('all', 'Whole edit', ''),
        choice('here', 'Around the playhead', ''),
      ]),
    ],
  },
  {
    id: 'vertical-short',
    label: 'Make a vertical short',
    hint: 'A version for phones, framed on the speaker, in its own mix.',
    icon: 'square-dashed',
    command: 'vertical-short',
    lead: 'Make a vertical version in a mix of its own.',
    options: () => [
      pick(
        'aspect',
        'Shape',
        SHAPES.map((a) => choice(a, a, `Shape it ${a}.`))
      ),
      length([30, 60, 90]),
      pick('captions', 'Captions', [
        choice('on', 'Burned in', 'Add captions.'),
        choice('off', 'None', 'No captions.'),
      ]),
    ],
  },
  {
    id: 'highlight-reel',
    label: 'Highlight reel',
    hint: 'The best moments, cut to music.',
    icon: 'wand-sparkles',
    command: 'highlight-reel',
    lead: 'Make a highlight reel from this footage.',
    options: (context) => [
      length([30, 60, 120, 180]),
      pick('aspect', 'Shape', [
        choice('keep', 'As it is', ''),
        ...SHAPES.map((a) => choice(a, a, `Make it ${a}, in a mix of its own.`)),
      ]),
      music(context),
    ],
  },
  {
    id: 'beat-cut',
    label: 'Cut to the beat',
    hint: 'Place every picture cut on a beat of the music.',
    icon: 'audio-waveform',
    command: 'beat-cut',
    lead: 'Cut the footage to the music.',
    needsMusic: true,
    options: (context) => [
      music(context),
      pick(
        'every',
        'Cut',
        [
          choice('beat', 'Every beat', 'Cut on every beat.'),
          choice('bar', 'Every bar', 'Cut on every bar.'),
          choice('two-bars', 'Every two bars', 'Cut on every two bars.'),
        ],
        'bar'
      ),
      length([15, 30, 60]),
    ],
  },
  {
    id: 'broll',
    label: 'Add B-roll from the library',
    hint: 'Show what is being talked about with your own footage.',
    icon: 'library',
    command: 'broll-from-library',
    lead: 'Add B-roll over the speech from the project and the library.',
    words: { key: 'topic', label: 'Look for (optional)', say: (text) => `Look for: ${text}.` },
    options: () => [
      pick(
        'amount',
        'How much',
        [
          choice('few', 'A few', 'Add a few shots.'),
          choice('some', 'Some', 'Add some shots.'),
          choice('lots', 'A lot', 'Add a lot of shots.'),
        ],
        'few'
      ),
    ],
  },
  {
    id: 'music-under-speech',
    label: 'Music under speech',
    hint: 'Dip the music while someone speaks.',
    icon: 'audio-lines',
    command: 'music-under-speech',
    lead: 'Dip the music under the speech.',
    needsMusic: true,
    options: () => [
      pick(
        'depth',
        'Dip',
        [
          choice('12', 'Gentle', 'Dip it about 12 dB while someone speaks.'),
          choice('18', 'Standard', 'Dip it about 18 dB while someone speaks.'),
          choice('24', 'Strong', 'Dip it about 24 dB while someone speaks.'),
        ],
        '18'
      ),
    ],
  },
  {
    id: 'clips',
    label: 'Clips from a long video',
    hint: 'The strongest moments as separate mixes with captions.',
    icon: 'combine',
    command: 'clips',
    lead: 'Make short clips from the strongest moments of this video.',
    options: () => [
      count('clips', [3, 5, 10], (n) => `Make ${n} clips.`),
      pick('length', 'Length', [
        choice('auto', 'Automatic', ''),
        ...[30, 60, 90].map((s) =>
          choice(String(s), `${s} seconds`, `Make each about ${s} seconds long.`)
        ),
      ]),
      pick('aspect', 'Shape', [
        choice('keep', 'As it is', ''),
        ...SHAPES.map((a) => choice(a, a, `Shape each ${a}.`)),
      ]),
    ],
  },
  {
    id: 'chapters',
    label: 'Make chapters',
    hint: 'Mark where each topic starts, with a short title.',
    icon: 'tags',
    command: 'chapters',
    lead: 'Add chapter markers where the topic changes.',
    options: () => [count('chapters', [4, 8, 12], (n) => `Make about ${n} chapters.`)],
  },
  {
    id: 'multi-cam',
    label: 'Multicam by speaker',
    hint: 'Sync the cameras and switch to whoever is speaking.',
    icon: 'users',
    command: 'multi-cam',
    lead: 'Sync the cameras and cut between them by speaker.',
    needsCameras: 2,
    options: () => [
      pick(
        'pace',
        'Pace',
        [
          choice('calm', 'Calm', 'Hold each shot and switch rarely.'),
          choice('natural', 'Natural', 'Cut at a natural pace.'),
          choice('fast', 'Fast', 'Cut quickly, as in a debate.'),
        ],
        'natural'
      ),
    ],
  },
  {
    id: 'auto-mix',
    label: 'Automatic mix',
    hint: 'Even out voices, keep music under speech and set the loudness.',
    icon: 'volume-2',
    command: 'auto-mix',
    lead: 'Mix the sound of this edit.',
    options: () => [
      pick('target', 'Loudness for', [
        choice('online', 'Online video', 'Aim for about -14 LUFS integrated.'),
        choice('podcast', 'Podcast', 'Aim for about -16 LUFS integrated.'),
        choice('broadcast', 'Broadcast', 'Aim for about -23 LUFS integrated.'),
      ]),
    ],
  },
  {
    id: 'script-cut',
    label: 'Rough cut from a script',
    hint: 'Assemble the footage in the order of a script you paste.',
    icon: 'message-square-text',
    command: 'script-cut',
    lead: 'Make a rough cut from this script.',
    words: {
      key: 'script',
      label: 'Script',
      multiline: true,
      required: 'Paste the script under Options first.',
      say: (text) => `The script:\n${text}\nThe script ends here.`,
    },
    options: () => [
      pick('takes', 'Takes', [
        choice('best', 'Best take', 'Use the best take of each line.'),
        choice('first', 'First complete', 'Use the first complete take of each line.'),
        choice('last', 'Last complete', 'Use the last complete take of each line.'),
      ]),
    ],
  },
  {
    id: 'find-music',
    label: 'Find free music, sound or clips',
    hint: 'Searches sound libraries and the web: your search words are sent to the sites searched.',
    icon: 'search',
    command: 'find-music',
    lead: 'Find free material on the web and add it to the project.',
    words: {
      key: 'query',
      label: 'Look for',
      required: 'Say under Options what to look for first.',
      say: (text) => `Search for: ${text}.`,
    },
    options: () => [
      pick('kind', 'Kind', [
        choice('music', 'Music', 'Look for music.'),
        choice('sound', 'Sound effect', 'Look for a sound effect.'),
        choice('clip', 'Video clip', 'Look for a video clip.'),
      ]),
      pick('license', 'Licence', [
        choice('free', 'Free to use', 'Only material whose licence allows free use.'),
        choice('cc0', 'No credit needed', 'Only CC0 or public domain material.'),
      ]),
    ],
  },
];

/** The choice in force: the editor's, else the default. A value no longer offered (a removed file) is the default. */
export function chosen(spec: OptionSpec, values: Values): Choice {
  const by = (value: string | undefined) => spec.choices.find((c) => c.value === value);
  return by(values[spec.key]) ?? by(spec.initial) ?? spec.choices[0];
}

function scopeLine(context: QuickContext, passage: boolean): string {
  if (context.range) return 'Work only on the marked stretch of the timeline.';
  if (passage) return 'Work on the passage around the playhead.';
  if (context.clipIds.length > 0) return 'Work only on the selected clips.';
  return 'Work on the whole edit.';
}

/**
 * The editor's words as they are sent. A space after each leading slash keeps the engine from reading a pasted line as
 * a command.
 */
function ownText(text: string | undefined, multiline: boolean | undefined): string {
  const lines = (text ?? '')
    .split(multiline ? /\r?\n/ : /(?!)/)
    .map((line) => line.replace(/\s+/g, ' ').trim());
  return lines
    .join('\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim()
    .replace(/(^|[\s([{"'“‘])\/(?=[a-z0-9])/gi, '$1/ ');
}

/** The words the action sends, the command first so the engine runs it as typed in the chat. */
export function instructionFor(action: QuickAction, values: Values, context: QuickContext): string {
  // Scarlet's command for one passage, when the action has one and the editor means a passage.
  const passage = !!action.passageCommand && (!!context.range || values.where === 'here');
  const command = passage ? action.passageCommand : action.command;
  const lines = action.options(context).map((spec) => chosen(spec, values).say);
  const words = action.words && ownText(values[action.words.key], action.words.multiline);
  if (action.words && words) lines.push(action.words.say(words));
  lines.push(scopeLine(context, passage));
  return [`/${command} ${action.lead}`, ...lines.filter(Boolean)].join('\n');
}

/** Why the action can't run here, if it can't. */
export function blockedReason(
  action: QuickAction,
  context: QuickContext,
  values: Values = {}
): string | undefined {
  if (action.needsMusic && audioFiles(context).length === 0) {
    return 'Add a music file to the project first.';
  }
  const cameras = context.media.filter((m) => m.kind === 'video').length;
  if (action.needsCameras && cameras < action.needsCameras) {
    return 'Add at least two video files, one for each camera.';
  }
  if (action.words?.required && !values[action.words.key]?.trim()) return action.words.required;
}

/** The action whose button sent a request. */
export function actionOfRequest(text: string): QuickAction | undefined {
  const first = text.split('\n', 1)[0];
  return QUICK_ACTIONS.find((action) =>
    [action.command, action.passageCommand].some(
      (command) => command && first === `/${command} ${action.lead}`
    )
  );
}
