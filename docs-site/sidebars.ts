import type {SidebarsConfig} from '@docusaurus/plugin-content-docs';

const sidebars: SidebarsConfig = {
  docsSidebar: [
    {
      type: 'category',
      label: 'Getting Started',
      items: ['getting-started/introduction', 'getting-started/first-project'],
    },
    {
      type: 'category',
      label: 'Installation',
      items: ['installation/requirements', 'installation/docker', 'installation/desktop'],
    },
    {
      type: 'category',
      label: 'User Guide',
      items: [
        'user-guide/editing-with-the-assistant',
        'user-guide/timeline-and-transcript',
        'user-guide/generating',
        'user-guide/exports',
      ],
    },
    {type: 'category', label: 'AI Providers', items: ['ai-providers/overview']},
    {type: 'category', label: 'Integrations', items: ['integrations/suite']},
    {type: 'category', label: 'Configuration', items: ['configuration/environment-variables']},
    {
      type: 'category',
      label: 'Operations',
      items: ['operations/commands', 'operations/backup-and-update', 'operations/troubleshooting'],
    },
    {type: 'category', label: 'Architecture', items: ['architecture/overview']},
    {type: 'category', label: 'Developer Guide', items: ['developer-guide/development']},
    'about',
  ],
};

export default sidebars;
