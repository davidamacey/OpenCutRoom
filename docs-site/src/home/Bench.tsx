import {useState, type CSSProperties, type ReactNode} from 'react';
import clsx from 'clsx';

import {bench} from './content';
import Frame from './frames';
import styles from './Bench.module.css';

const clock = (seconds: number) => `0:${String(seconds).padStart(2, '0')}`;
const length = (takes: {seconds: number}[]) => takes.reduce((sum, take) => sum + take.seconds, 0);

/**
 * The hero picture: a recording on an editor's light table, each frame above its words. The false starts are struck
 * in red pencil, and the strip below is what is left. Pressing a line cuts it or puts it back.
 */
export default function Bench(): ReactNode {
  const [cut, setCut] = useState(() => new Set(bench.takes.filter((t) => t.cut).map((t) => t.id)));
  const kept = bench.takes.filter((take) => !cut.has(take.id));

  const toggle = (id: string) =>
    setCut((before) => {
      const after = new Set(before);
      if (!after.delete(id)) after.add(id);
      return after;
    });

  return (
    <section className={styles.bench} aria-label="An example: a recording and the cut made from it">
      <p className={styles.label}>
        <b>{bench.recorded}</b>
        <span>
          {bench.file}, {clock(length(bench.takes))}
        </span>
        <span className={styles.hint}>{bench.hint}</span>
      </p>
      <div className={styles.strip}>
        {bench.takes.map((take, i) => (
          <button
            key={take.id}
            type="button"
            className={clsx(styles.take, cut.has(take.id) && styles.struck)}
            style={{'--i': i} as CSSProperties}
            aria-pressed={cut.has(take.id)}
            aria-label={`Cut: ${take.words}`}
            onClick={() => toggle(take.id)}>
            <span className={styles.film}>
              <Frame id={take.id} />
              <svg className={styles.pencil} viewBox="0 0 160 112" aria-hidden="true">
                <path pathLength="1" d="M14 98C52 66 96 40 148 12" />
                <path pathLength="1" d="M16 16c40 22 88 52 130 84" />
              </svg>
            </span>
            <span className={styles.words}>{take.words}</span>
          </button>
        ))}
      </div>

      <p className={styles.request}>
        <span className={styles.who}>You ask</span>
        <q>{bench.request}</q>
      </p>

      <p className={styles.label} aria-live="polite">
        <b>{bench.result}</b>
        <span>
          <s>{clock(length(bench.takes))}</s> <strong>{clock(length(kept))}</strong>
        </span>
      </p>
      <div className={styles.strip}>
        {kept.map((take, i) => {
          const source = bench.takes.indexOf(take);
          const spliced = i > 0 && bench.takes[source - 1] !== kept[i - 1];
          return (
            <div key={take.id} className={clsx(styles.take, spliced && styles.spliced)}>
              <span className={styles.film}>
                <Frame id={take.id} />
              </span>
              <span className={styles.words}>{take.words}</span>
            </div>
          );
        })}
        {kept.length === 0 && <p className={styles.empty}>{bench.empty}</p>}
      </div>
    </section>
  );
}
