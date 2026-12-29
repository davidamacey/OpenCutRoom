import type {ReactNode} from 'react';
import clsx from 'clsx';
import useBaseUrl from '@docusaurus/useBaseUrl';

import styles from './styles.module.css';

/** A drawing from docs-site/diagrams: a wide and a narrow layout, each in the colours of both themes. */
export default function Diagram({name, alt}: {name: string; alt: string}): ReactNode {
  const base = useBaseUrl('/img/diagrams/');
  return (
    <>
      {(['light', 'dark'] as const).map((theme) => (
        <picture key={theme} className={clsx(styles.diagram, styles[theme])}>
          <source media="(max-width: 700px)" srcSet={`${base}${name}-narrow-${theme}.svg`} />
          <img src={`${base}${name}-wide-${theme}.svg`} alt={alt} loading="lazy" />
        </picture>
      ))}
    </>
  );
}
