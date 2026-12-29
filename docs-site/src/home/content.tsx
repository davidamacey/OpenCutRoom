import {version} from '@site/package.json';

/** All words on the home page. The layout is in src/pages/index.tsx, the picture in Bench.tsx. */

export const hero = {
  title: 'Edit video by its words, or just ask.',
  lead:
    'OpenCutRoom is a free, open-source video editor that runs on your own computer. Strike the words you ' +
    'don’t want, or hand the assistant your script and say what to do. Its changes are listed, so you can play ' +
    'each one before and after, then keep it or take it back.',
  primary: {label: 'Get started', to: '/docs/getting-started/introduction'},
  secondary: {label: 'Install command', to: '#install'},
};

/** One line of the recording in the hero picture. `cut` is how the assistant left it. */
export type Take = {id: string; words: string; seconds: number; cut: boolean};

export const bench = {
  file: 'take_01.mp4',
  recorded: 'What you recorded',
  result: 'The cut',
  request: 'Follow my script. Drop the false starts and the dog.',
  hint: 'Try it: press a line to cut it, or to put it back.',
  empty: 'Nothing left. Press a line above to put it back.',
  takes: [
    {id: 'hello', words: 'Hi, so, um,', seconds: 2, cut: true},
    {id: 'today', words: 'today I’m building a bird box', seconds: 3, cut: false},
    {id: 'sorry', words: 'from one, no, sorry, start again.', seconds: 4, cut: true},
    {id: 'plank', words: 'from a single plank.', seconds: 2, cut: false},
    {id: 'dog', words: 'Biscuit! Down!', seconds: 5, cut: true},
    {id: 'pieces', words: 'Cut six pieces,', seconds: 3, cut: false},
    {id: 'pencil', words: 'the, uh, where’s my pencil?', seconds: 6, cut: true},
    {id: 'screws', words: 'screw them together,', seconds: 3, cut: false},
    {id: 'tenant', words: 'and wait for the first tenant.', seconds: 4, cut: false},
  ] satisfies Take[],
};

export const demo = {
  heading: 'The same thing in the real app',
  text:
    'Six words are chosen in the transcript and cut, and the picture and sound go with them. Then the assistant ' +
    'is asked for the rest in one sentence. Its waiting time is left out of this recording.',
  gif: '/img/home/demo.gif',
  still: '/img/home/demo-still.jpg',
  alt:
    'OpenCutRoom at work: words are chosen in the transcript and cut from the video, then the assistant is asked ' +
    'to start the video at a line, and its change is played before and after and kept.',
};

export const credit = {
  text: 'Footage: Tears of Steel, (C) Blender Foundation | mango.blender.org,',
  licence: {label: 'CC BY 3.0', href: 'https://creativecommons.org/licenses/by/3.0/'},
};

export const steps = [
  {
    title: 'Cut by reading',
    text:
      'Speech is transcribed on your computer as you add a file. Choose words and cut them, search for a line, put ' +
      'cut words back, or drag a paragraph to another place. Picture, sound and captions follow.',
    link: {label: 'Editing by transcript', to: '/docs/user-guide/editing-by-transcript'},
    image: '/img/home/transcript.jpg',
    alt: 'The transcript beside the player, with six words chosen and the Cut button under them',
  },
  {
    title: 'Ask, then check',
    text:
      'Describe an edit, paste a script, or press a quick edit such as removing silences. What the assistant does ' +
      'is listed in Review with Before and After. Keep it, send it back with a note, or reject it.',
    link: {label: 'Editing with the assistant', to: '/docs/user-guide/editing-with-the-assistant'},
    image: '/img/home/review.jpg',
    alt: 'A change the assistant made, in Review, with Before, After, Revise, Reject and Keep',
  },
  {
    title: 'Finish by hand',
    text:
      'It is a full timeline too: ripple, roll, slip and slide, linked sound, transitions, keyframes, colour ' +
      'grading and up to nine cameras. Export an MP4, or a folder that Final Cut Pro opens.',
    link: {label: 'The timeline', to: '/docs/user-guide/timeline-and-transcript'},
    image: '/img/home/timeline.jpg',
    alt: 'The timeline with captions, a title, an adjustment clip, and pictures with their linked sound on a track below',
  },
];

export const more = {
  heading: 'Also in the box',
  items: [
    {
      title: 'Compound clips',
      text: 'Make a scene into one clip, then move, trim, retime or grade it as one.',
      to: '/docs/user-guide/timeline-and-transcript#compound-clips',
    },
    {
      title: 'Adjustment clips',
      text: 'One grade, push in or blur over everything under it.',
      to: '/docs/user-guide/timeline-and-transcript#adjustment-clips',
    },
    {
      title: 'Colour',
      text: 'Wheels, curves, hue bands, windows, looks and scopes.',
      to: '/docs/user-guide/colour',
    },
    {
      title: 'Sound',
      text: 'Clean-up, loudness, ducking under speech, and music fitted to the cut.',
      to: '/docs/user-guide/sound',
    },
    {
      title: 'Titles and captions',
      text: 'Captions in a style of your own, and titles from ready-made designs.',
      to: '/docs/user-guide/titles',
    },
    {
      title: 'A video from a sentence',
      text: 'Pick footage, say what it should be, and review a first cut.',
      to: '/docs/user-guide/make-a-video',
    },
  ],
};

export const yours = {
  heading: 'Your footage stays yours',
  items: [
    {
      title: 'On your computer',
      text: 'The app, the projects and the films are on your machine. The footage folder is mounted read-only.',
    },
    {
      title: 'You choose the model',
      text:
        'Use a model on your own hardware, or a cloud one. A cloud model is sent what the assistant reads and looks ' +
        'at, such as transcripts and frames.',
    },
    {
      title: 'Works without AI',
      text: 'Cutting by hand, transcripts and exports need no model account and no key.',
    },
    {
      title: 'Open source',
      text: 'AGPL-3.0-or-later. Read it, change it, and run it for as long as you like.',
    },
  ],
};

export const scarlet = {
  heading: 'Inspired by and built on Scarlet',
  text:
    'Scarlet is a free, open-source AI video editor by Forward Future, under the MIT licence. Its engine does the work ' +
    'under ours: the timeline, transcripts, rendering, change review, the assistant host and most of the editing ' +
    'skills. Without it there would be no OpenCutRoom.',
  aside: 'On a Mac or Windows, or want an app instead of a server? Try Scarlet itself.',
  links: [
    {label: 'Scarlet’s website', href: 'https://forwardfuture.com/scarlet'},
    {label: 'Scarlet on GitHub', href: 'https://github.com/Forward-Future/scarlet'},
  ],
};

export const compare = {
  heading: 'How it compares',
  text:
    'Scarlet is where OpenCutRoom comes from. The commercial editors and Kdenlive are more mature, and most do more. ' +
    'These are the points where the choice differs for you.',
  link: {label: 'The full comparison, with sources', to: '/docs/getting-started/comparison'},
};

export const install = {
  heading: 'Install it',
  text:
    'On Linux x86_64 with Docker. Setup makes the settings, a password and the folders, and asks before anything ' +
    'optional. Then open http://127.0.0.1:5673.',
  code:
    'curl -fsSL \\\n' +
    `  https://raw.githubusercontent.com/davidamacey/OpenCutRoom/v${version}/setup-opencutroom.sh \\\n` +
    '  | bash\n' +
    'cd opencutroom\n' +
    './opencutroom.sh start',
  notes: [
    {label: 'Requirements', to: '/docs/installation/requirements'},
    {label: 'Every option', to: '/docs/installation/install'},
    {label: 'Desktop app for Linux', to: '/docs/installation/desktop'},
    {label: 'Set up the assistant', to: '/docs/ai-providers/overview'},
  ],
};
