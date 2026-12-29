/**
 * The comparison with other editors: one source for the home page (the rows marked `short`) and
 * docs/getting-started/comparison.mdx. Every claim about another product comes from its maker's own pages. When you
 * change a cell, check the page again and change `checked`.
 */

export const checked = '28 December 2026';

export type Mark = 'yes' | 'part' | 'no';
export type Cell = {mark?: Mark; text: string; sources?: SourceId[]};
export type Row = {name: string; short?: boolean; cells: Cell[]};
export type Group = {title: string; rows: Row[]};

/** In the order of every row's cells. */
export const editors = [
  'OpenCutRoom',
  'Scarlet',
  'DaVinci Resolve',
  'Final Cut Pro',
  'Premiere',
  'CapCut',
  'Descript',
  'Kdenlive',
];

export const sources = {
  scarlet: {
    maker: 'Scarlet',
    title: 'README at v0.1.1682 (29 December 2026)',
    href: 'https://github.com/Forward-Future/scarlet/blob/v0.1.1682/README.md',
  },
  scarletSite: {
    maker: 'Scarlet',
    title: 'Website: systems, models, price',
    href: 'https://forwardfuture.com/scarlet',
  },
  scarletReleases: {
    maker: 'Scarlet',
    title: 'Releases and installers',
    href: 'https://github.com/Forward-Future/scarlet/releases',
  },
  resolve: {
    maker: 'DaVinci Resolve',
    title: 'Product page: free and Studio versions, price, systems',
    href: 'https://www.blackmagicdesign.com/products/davinciresolve',
  },
  resolveEdit: {
    maker: 'DaVinci Resolve',
    title: 'Edit page: multicam and text based editing',
    href: 'https://www.blackmagicdesign.com/products/davinciresolve/edit',
  },
  resolveTable: {
    maker: 'DaVinci Resolve',
    title: 'Studio and iPad features, version 21.1 (PDF)',
    href: 'https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_Studio_21_Features.pdf',
  },
  resolveAssistant: {
    maker: 'DaVinci Resolve',
    title: 'Announcement of version 21.1: AI assistants',
    href: 'https://www.blackmagicdesign.com/media/partial/release/20260908-03',
  },
  finalCut: {
    maker: 'Final Cut Pro',
    title: 'Product page: price, systems, Transcript Search, Magnetic Mask',
    href: 'https://www.apple.com/final-cut-pro/',
  },
  finalCutNotes: {
    maker: 'Final Cut Pro',
    title: 'Release notes to version 13.0.1',
    href: 'https://support.apple.com/en-us/102825',
  },
  finalCutAi: {
    maker: 'Final Cut Pro',
    title: 'Announcement, June 2026: on-device captions, Auto Mask',
    href: 'https://www.apple.com/newsroom/2026/06/apple-creator-studio-gets-smarter-faster-and-more-connected/',
  },
  finalCutMulticam: {
    maker: 'Final Cut Pro',
    title: 'User guide: multicam editing workflow',
    href: 'https://support.apple.com/guide/final-cut-pro/multicam-editing-workflow-ver10e087fd/mac',
  },
  premierePlans: {
    maker: 'Premiere',
    title: 'Plans and prices',
    href: 'https://www.adobe.com/creativecloud/plans.html',
  },
  premiereSystems: {
    maker: 'Premiere',
    title: 'System requirements',
    href: 'https://helpx.adobe.com/premiere/desktop/get-started/technical-requirements/adobe-premiere-pro-technical-requirements.html',
  },
  premiereText: {
    maker: 'Premiere',
    title: 'Text-based editing',
    href: 'https://helpx.adobe.com/premiere/desktop/edit-projects/edit-video-using-text-based-editing/overview-of-text-based-editing.html',
  },
  premiereAssistant: {
    maker: 'Premiere',
    title: 'AI Assistant (beta)',
    href: 'https://helpx.adobe.com/premiere/desktop/premiere-ai-assistant/overview.html',
  },
  premiereMask: {
    maker: 'Premiere',
    title: 'Announcement, January 2026: Object Mask, on the device',
    href: 'https://blog.adobe.com/en/publish/2026/01/20/new-ai-powered-video-editing-tools-premiere-major-motion-design-upgrades-after-effects',
  },
  premiereRemove: {
    maker: 'Premiere',
    title: 'Generative Remove (beta), processed in the cloud',
    href: 'https://helpx.adobe.com/premiere/desktop/edit-projects/edit-with-generative-ai/generative-remove.html',
  },
  premiereMulticam: {
    maker: 'Premiere',
    title: 'Create and edit multi-camera sequences',
    href: 'https://helpx.adobe.com/premiere/desktop/edit-projects/set-up-multi-camera-sequences-for-editing/create-and-edit-a-multi-camera-target-sequence.html',
  },
  capcutPlans: {
    maker: 'CapCut',
    title: 'Standard and Pro',
    href: 'https://www.capcut.com/resource/capcut-standard-vs-pro',
  },
  capcutDesktop: {
    maker: 'CapCut',
    title: 'Desktop guide: systems, free version, cloud sync',
    href: 'https://www.capcut.com/resource/capcut-desktop-tutorial',
  },
  capcutText: {
    maker: 'CapCut',
    title: 'Editing a video by its transcript',
    href: 'https://www.capcut.com/resource/tools-to-edit-a-video-by-editing-its-transcript-what-actually-cuts-the-clip',
  },
  capcutPilot: {
    maker: 'CapCut',
    title: 'EditPilot, and the list of apps',
    href: 'https://www.capcut.com/tools/edit-pilot',
  },
  capcutCutout: {
    maker: 'CapCut',
    title: 'Removing a video’s background',
    href: 'https://www.capcut.com/resource/how-to-remove-the-background-from-a-video-in-capcut',
  },
  capcutMulticam: {
    maker: 'CapCut',
    title: 'Multi-camera clips',
    href: 'https://www.capcut.com/resource/multicam-editing',
  },
  descriptPlans: {
    maker: 'Descript',
    title: 'Plans and features',
    href: 'https://www.descript.com/pricing',
  },
  descriptEditing: {
    maker: 'Descript',
    title: 'Video editing: text-based editing, Underlord, systems',
    href: 'https://www.descript.com/video-editing',
  },
  descriptSaving: {
    maker: 'Descript',
    title: 'Saving to the cloud',
    href: 'https://help.descript.com/working-in-projects/save.md',
  },
  descriptSystems: {
    maker: 'Descript',
    title: 'System requirements',
    href: 'https://help.descript.com/getting-started/descript-system-requirements.md',
  },
  descriptMulticam: {
    maker: 'Descript',
    title: 'Automatic multicam',
    href: 'https://help.descript.com/visuals/automatic-multicam',
  },
  kdenlive: {
    maker: 'Kdenlive',
    title: 'Project site',
    href: 'https://kdenlive.org/',
  },
  kdenliveDownload: {
    maker: 'Kdenlive',
    title: 'Downloads and systems',
    href: 'https://kdenlive.org/download/',
  },
  kdenliveSpeech: {
    maker: 'Kdenlive',
    title: 'Manual: speech to text and the speech editor',
    href: 'https://docs.kdenlive.org/en/effects_and_filters/speech_to_text.html',
  },
  kdenliveMask: {
    maker: 'Kdenlive',
    title: 'Manual: Object Mask',
    href: 'https://docs.kdenlive.org/en/effects_and_filters/video_effects/alpha_mask_keying/object_mask.html',
  },
  kdenliveLocal: {
    maker: 'Kdenlive',
    title: 'Release 25.04: object masks made locally',
    href: 'https://kdenlive.org/news/releases/25.04.0/',
  },
  kdenliveMulticam: {
    maker: 'Kdenlive',
    title: 'Manual: the multicam tool',
    href: 'https://docs.kdenlive.org/en/cutting_and_assembling/editing.html#multicam-tool',
  },
} satisfies Record<string, {maker: string; title: string; href: string}>;

export type SourceId = keyof typeof sources;

export const groups: Group[] = [
  {
    title: 'Cost and ownership',
    rows: [
      {
        name: 'Price',
        short: true,
        cells: [
          {text: 'Free. A cloud model, if you use one, is billed by its provider'},
          {text: 'Free. A cloud model, if you use one, is billed by its provider', sources: ['scarletSite']},
          {text: 'Free version. Studio $295 once', sources: ['resolve']},
          {text: '$299.99 once, or $12.99 a month in Apple Creator Studio', sources: ['finalCut']},
          {text: '$22.99 a month on a yearly plan', sources: ['premierePlans']},
          {text: 'Free version. Pro $19.99 a month', sources: ['capcutPlans']},
          {text: 'Free plan. Paid from $16 a person a month, billed yearly', sources: ['descriptPlans']},
          {text: 'Free', sources: ['kdenlive']},
        ],
      },
      {
        name: 'Open source',
        short: true,
        cells: [
          {mark: 'yes', text: 'Yes, AGPL-3.0-or-later'},
          {mark: 'yes', text: 'Yes, MIT', sources: ['scarlet']},
          {mark: 'no', text: 'No'},
          {mark: 'no', text: 'No'},
          {mark: 'no', text: 'No'},
          {mark: 'no', text: 'No'},
          {mark: 'no', text: 'No'},
          {mark: 'yes', text: 'Yes', sources: ['kdenlive']},
        ],
      },
      {
        name: 'Where your footage is',
        short: true,
        cells: [
          {text: 'Your computer or server. A cloud model is sent transcripts and frames; a local one keeps them home'},
          {
            text: 'Your computer, or one you link to it. A cloud model gets the parts it needs; local models work too',
            sources: ['scarlet', 'scarletSite'],
          },
          {text: 'Your computer. Blackmagic Cloud if you want it', sources: ['resolve']},
          {text: 'Your Mac or iPad. Captions and Auto Mask work on the device', sources: ['finalCutAi']},
          {
            text: 'Your computer. Some AI tools, such as Generative Remove (beta), work in the cloud',
            sources: ['premiereRemove'],
          },
          {text: 'Your computer in the desktop app, with cloud sync when signed in', sources: ['capcutDesktop']},
          {text: 'Descript’s cloud, saved as you edit. No offline editing', sources: ['descriptSaving']},
          {text: 'Your computer', sources: ['kdenliveLocal']},
        ],
      },
    ],
  },
  {
    title: 'Editing by words and by asking',
    rows: [
      {
        name: 'Delete words to cut the video',
        short: true,
        cells: [
          {mark: 'yes', text: 'Yes. Also put cut words back and move paragraphs'},
          {
            mark: 'part',
            text: 'Search the words, select a passage and ask for the change',
            sources: ['scarlet'],
          },
          {mark: 'yes', text: 'Yes, in Studio', sources: ['resolve', 'resolveEdit']},
          {
            mark: 'part',
            text: 'Finds words in transcripts. We found no cutting by them',
            sources: ['finalCut', 'finalCutNotes'],
          },
          {mark: 'yes', text: 'Yes', sources: ['premiereText']},
          {mark: 'yes', text: 'Yes, on the desktop and online', sources: ['capcutText']},
          {mark: 'yes', text: 'Yes, it is built around it', sources: ['descriptEditing']},
          {
            mark: 'part',
            text: 'In a clip’s transcript, then as a new sequence or playlist',
            sources: ['kdenliveSpeech'],
          },
        ],
      },
      {
        name: 'Ask for an edit in a sentence',
        short: true,
        cells: [
          {mark: 'yes', text: 'Yes, with Claude Code and a model you provide, cloud or local'},
          {
            mark: 'yes',
            text: 'Yes, it is built around it: Claude, Codex, Gemini, OpenCode or a local model',
            sources: ['scarlet'],
          },
          {
            mark: 'yes',
            text: 'Yes, in Studio, through an assistant you connect, such as Claude or Codex',
            sources: ['resolveAssistant', 'resolveTable'],
          },
          {mark: 'no', text: 'We found none', sources: ['finalCut', 'finalCutNotes']},
          {mark: 'part', text: 'AI Assistant, in beta', sources: ['premiereAssistant']},
          {
            mark: 'yes',
            text: 'EditPilot, in the desktop app; varies by version and region',
            sources: ['capcutPilot'],
          },
          {mark: 'yes', text: 'Yes, Underlord', sources: ['descriptEditing']},
          {mark: 'no', text: 'We found none', sources: ['kdenlive']},
        ],
      },
    ],
  },
  {
    title: 'Pictures and cameras',
    rows: [
      {
        name: 'AI masks',
        short: true,
        cells: [
          {mark: 'no', text: 'Not yet: the controls are there, the mask service they need does not ship'},
          {mark: 'no', text: 'We found none. Shape masks with keyframes', sources: ['scarlet']},
          {mark: 'yes', text: 'Magic Mask, in Studio', sources: ['resolveTable']},
          {mark: 'yes', text: 'Magnetic Mask and Auto Mask, on a Mac', sources: ['finalCut', 'finalCutAi']},
          {mark: 'yes', text: 'Object Mask', sources: ['premiereMask']},
          {mark: 'part', text: 'Takes the background away from a subject', sources: ['capcutCutout']},
          {mark: 'part', text: 'Takes the background away, no green screen needed', sources: ['descriptPlans']},
          {mark: 'yes', text: 'Object Mask, after you install its model', sources: ['kdenliveMask']},
        ],
      },
      {
        name: 'Multicam',
        cells: [
          {mark: 'yes', text: '2 to 9 cameras. Lining them up by sound needs the assistant'},
          {mark: 'yes', text: 'The assistant syncs cameras and microphones and picks angles', sources: ['scarlet']},
          {mark: 'yes', text: '4, 9, 16, 25 or more cameras', sources: ['resolveEdit']},
          {mark: 'yes', text: 'Yes', sources: ['finalCutMulticam']},
          {mark: 'yes', text: 'Yes', sources: ['premiereMulticam']},
          {mark: 'yes', text: 'Views of 4 or 9 cameras', sources: ['capcutMulticam']},
          {mark: 'yes', text: 'Automatic, between speakers', sources: ['descriptMulticam']},
          {mark: 'yes', text: 'Cameras on tracks, chosen with the number keys', sources: ['kdenliveMulticam']},
        ],
      },
    ],
  },
  {
    title: 'Where it runs',
    rows: [
      {
        name: 'Computers',
        short: true,
        cells: [
          {text: 'A Linux machine with Docker, used from a browser. Desktop packages: Linux only, from release 0.2.1'},
          {text: 'Mac, Windows, Linux (Ubuntu)', sources: ['scarletSite', 'scarletReleases']},
          {text: 'Mac, Windows, Linux', sources: ['resolve']},
          {text: 'Mac', sources: ['finalCut']},
          {text: 'Windows, Mac', sources: ['premiereSystems']},
          {text: 'Windows, Mac, online', sources: ['capcutDesktop']},
          {text: 'Windows, Mac, online', sources: ['descriptSystems']},
          {text: 'Linux, Windows, Mac', sources: ['kdenliveDownload']},
        ],
      },
      {
        name: 'Phones and tablets',
        cells: [
          {mark: 'no', text: 'No app'},
          {mark: 'no', text: 'No downloads for them', sources: ['scarletReleases']},
          {mark: 'part', text: 'iPad, with fewer features', sources: ['resolveTable']},
          {mark: 'yes', text: 'iPad', sources: ['finalCut']},
          {mark: 'yes', text: 'iPhone', sources: ['premierePlans']},
          {mark: 'yes', text: 'Phones and tablets', sources: ['capcutPilot']},
          {mark: 'no', text: 'No editing there', sources: ['descriptSystems']},
          {mark: 'no', text: 'No downloads for them', sources: ['kdenliveDownload']},
        ],
      },
    ],
  },
];
