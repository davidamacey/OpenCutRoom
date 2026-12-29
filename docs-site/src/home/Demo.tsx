import {useState, type ReactNode} from 'react';
import useBaseUrl from '@docusaurus/useBaseUrl';

import {demo} from './content';
import styles from '../pages/index.module.css';

/** The recording of the app. It can be paused, and stands still for readers who asked for less motion. */
export default function Demo(): ReactNode {
  const [paused, setPaused] = useState(false);
  const gif = useBaseUrl(demo.gif);
  const still = useBaseUrl(demo.still);
  return (
    <div className={styles.demo}>
      <picture>
        {!paused && <source media="(prefers-reduced-motion: no-preference)" srcSet={gif} type="image/gif" />}
        <img src={still} alt={demo.alt} width={1072} height={872} />
      </picture>
      <button type="button" className={styles.pause} onClick={() => setPaused(!paused)}>
        {paused ? 'Play' : 'Pause'}
      </button>
    </div>
  );
}
