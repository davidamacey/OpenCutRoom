import type {SidebarsConfig} from '@docusaurus/plugin-content-docs';

const sidebars: SidebarsConfig = {
  docsSidebar: [
    {
      type: 'category',
      label: 'Getting Started',
      items: [
        'getting-started/introduction',
        'getting-started/comparison',
        'getting-started/quick-start',
        'getting-started/first-project',
      ],
    },
    {
      type: 'category',
      label: 'Installation',
      items: [
        'installation/requirements',
        'installation/install',
        'installation/desktop',
        'installation/security',
      ],
    },
    {
      type: 'category',
      label: 'User Guide',
      items: [
        'user-guide/make-a-video',
        'user-guide/media',
        'user-guide/music',
        'user-guide/sound',
        'user-guide/colour',
        'user-guide/masks',
        'user-guide/editing-with-the-assistant',
        'user-guide/dictation',
        'user-guide/timeline-and-transcript',
        'user-guide/keyframes',
        'user-guide/editing-by-transcript',
        'user-guide/multicam',
        'user-guide/editing-cues',
        'user-guide/narration',
        'user-guide/titles',
        'user-guide/styles',
        'user-guide/generating',
        'user-guide/exports',
      ],
    },
    {
      type: 'category',
      label: 'Integrations',
      items: ['integrations/suite', 'integrations/open-webui'],
    },
    {
      type: 'category',
      label: 'API Reference',
      items: ['api-reference/overview', 'api-reference/routes'],
    },
    {
      type: 'category',
      label: 'Configuration',
      items: [
        'configuration/environment-variables',
        'configuration/compose-files',
        'configuration/app-settings',
      ],
    },
    {
      type: 'category',
      label: 'Operations',
      items: [
        'operations/commands',
        'operations/update',
        'operations/backup-restore',
        'operations/database',
        'operations/uninstall',
        'operations/second-instance',
        'operations/troubleshooting',
      ],
    },
    {type: 'category', label: 'AI Providers', items: ['ai-providers/overview']},
    {type: 'category', label: 'Architecture', items: ['architecture/overview']},
    {
      type: 'category',
      label: 'Developer Guide',
      items: [
        'developer-guide/development',
        'developer-guide/testing',
        'developer-guide/api-types',
        'developer-guide/releasing',
        'developer-guide/contributing',
      ],
    },
    'faq',
    'about',
  ],
};

export default sidebars;
