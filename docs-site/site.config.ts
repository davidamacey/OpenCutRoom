/**
 * Single site-identity module.
 *
 * Every project-specific value (name, repo, URLs, nav/footer links, sibling
 * cross-links, landing-page quick start) lives here so this whole docs-site/
 * directory stays a clone of the shared docs framework: a sibling project
 * edits ONLY this file, the data JSONs under `src/data/`, `docs/**`, and
 * `static/img/**`.
 *
 * Nothing here is client-only code (no browser APIs, no JSX) so it can be
 * imported by both `docusaurus.config.ts` (Node.js, build time) and React
 * components (browser, via `@site/site.config`).
 */

export type SiteLink = {label: string; to?: string; href?: string};
export type SiteLinkGroup = {title: string; items: SiteLink[]};

const githubRepo = 'https://github.com/davidamacey/OpenCutRoom';

export const siteConfig = {
  title: 'OpenCutRoom',
  tagline: 'A self-hosted video editor you can talk to',
  favicon: 'img/favicon.svg',
  logo: 'img/logo.svg',

  // GitHub Pages deployment target.
  organizationName: new URL(githubRepo).pathname.split('/')[1],
  projectName: 'OpenCutRoom',
  url: 'https://davidamacey.github.io',
  baseUrl: '/OpenCutRoom/',

  githubRepo,
  editUrlBase: `${githubRepo}/tree/main/docs-site/`,

  license: 'AGPL-3.0-or-later',
  copyrightHolder: 'OpenCutRoom Contributors',

  // Hero badges.
  badges: ['Self-hosted', 'Web and desktop', 'In development'],

  // Hero walkthrough GIF. Set to null to hide it.
  heroDemo: null as {src: string; alt: string} | null,

  // Cross-links to sibling projects sharing this docs framework / product family.
  siblingProjects: [
    {
      label: 'OpenProcessor',
      href: 'https://github.com/davidamacey/OpenProcessor',
      docs: 'https://davidamacey.github.io/OpenProcessor/',
      description: 'Self-hosted visual AI: the photo and video library.',
    },
    {
      label: 'OpenTranscribe',
      href: 'https://github.com/attevon-llc/OpenTranscribe',
      docs: 'https://docs.opentranscribe.app',
      description: 'Self-hosted transcription: word times for cutting by text.',
    },
    {
      label: 'OpenAudio',
      href: 'https://github.com/davidamacey/OpenAudio',
      docs: 'https://davidamacey.github.io/OpenAudio/',
      description: 'Self-hosted audio cleaning and analysis.',
    },
    {
      label: 'OpenSpeakers',
      href: 'https://github.com/attevon-llc/OpenSpeakers',
      docs: 'https://attevon-llc.github.io/OpenSpeakers/',
      description: 'Self-hosted speech synthesis: narration.',
    },
  ],

  announcementBar: {
    id: 'in-development',
    content:
      'OpenCutRoom is <b>in development</b> and has one shared password over plain HTTP: keep it on a ' +
      'trusted network and never expose it to the public internet. ' +
      '<a href="/OpenCutRoom/docs/installation/security">Read the security notes</a>.',
    backgroundColor: '#2a1a1a',
    textColor: '#f5b5b5',
  },

  // Landing-page quick start (rendered by src/components/QuickStart).
  quickStart: {
    intro:
      'Clone, run the setup script, start the stack, then open http://127.0.0.1:5673. ' +
      'Until the v0.1.0 image is published, a clone builds its own with --build.',
    command:
      'git clone https://github.com/davidamacey/OpenCutRoom.git\n' +
      'cd OpenCutRoom\n' +
      './setup-opencutroom.sh --build\n' +
      './opencutroom.sh start',
    guideLabel: 'Full quick-start guide',
    guidePath: '/docs/getting-started/quick-start',
  },

  // The "How it works" section's closing link.
  howItWorksMore: {
    prefix: 'Make your first cut with',
    label: 'your first project',
    to: '/docs/getting-started/first-project',
  },

  navbar: {
    title: 'OpenCutRoom',
    items: [
      {to: '/docs/getting-started/introduction', position: 'left' as const, label: 'Docs'},
      {to: '/docs/user-guide/editing-with-the-assistant', position: 'left' as const, label: 'User guide'},
      {to: '/docs/api-reference/overview', position: 'left' as const, label: 'API'},
      {to: '/docs/architecture/overview', position: 'left' as const, label: 'Architecture'},
      {href: githubRepo, position: 'right' as const, label: 'GitHub'},
    ],
  },

  footerLinkGroups: [
    {
      title: 'Documentation',
      items: [
        {label: 'Getting started', to: '/docs/getting-started/introduction'},
        {label: 'User guide', to: '/docs/user-guide/editing-with-the-assistant'},
        {label: 'Configuration', to: '/docs/configuration/environment-variables'},
        {label: 'Operations', to: '/docs/operations/commands'},
        {label: 'API Reference', to: '/docs/api-reference/overview'},
        {label: 'Troubleshooting', to: '/docs/operations/troubleshooting'},
      ],
    },
    {
      title: 'Project',
      items: [
        {label: 'About and licences', to: '/docs/about'},
        {label: 'GitHub Issues', href: `${githubRepo}/issues`},
        {label: 'GitHub Repository', href: githubRepo},
      ],
    },
    {
      title: 'Related projects',
      items: [
        {label: 'OpenProcessor', href: 'https://davidamacey.github.io/OpenProcessor/'},
        {label: 'OpenTranscribe', href: 'https://docs.opentranscribe.app'},
        {label: 'OpenAudio', href: 'https://davidamacey.github.io/OpenAudio/'},
        {label: 'Scarlet', href: 'https://github.com/Forward-Future/scarlet'},
      ],
    },
  ] satisfies SiteLinkGroup[],
};

export type SiteConfig = typeof siteConfig;
