import type { IconName } from './components/ui/iconRegistry';

export interface NavGroup {
  label: string;
  items: { href: string; label: string; icon: IconName }[];
}

export const NAV: NavGroup[] = [
  {
    label: 'Edit',
    items: [
      { href: '/', label: 'Projects', icon: 'library' },
      { href: '/styles', label: 'Styles', icon: 'wand-sparkles' },
    ],
  },
  {
    label: 'System',
    items: [{ href: '/settings', label: 'Settings', icon: 'settings' }],
  },
];

/** The nav entry a path belongs to; a project's pages are part of Projects. */
export function currentEntry(pathname: string): string {
  if (pathname === '/' || pathname.startsWith('/p/')) return '/';
  return (
    NAV.flatMap((g) => g.items).find(
      (i) => i.href !== '/' && (pathname === i.href || pathname.startsWith(`${i.href}/`))
    )?.href ?? ''
  );
}
