import type {ReactNode} from 'react';
import clsx from 'clsx';

import {checked, editors, groups, sources, type Cell, type Row, type SourceId} from '@site/src/data/comparison';
import styles from './styles.module.css';

const ids = Object.keys(sources) as SourceId[];
const number = (id: SourceId) => ids.indexOf(id) + 1;

function Value({cell, cite}: {cell: Cell; cite: boolean}) {
  return (
    <>
      {cell.mark && <span className={clsx(styles.mark, styles[cell.mark])} aria-hidden="true" />}
      {cell.text}
      {cite &&
        cell.sources?.map((id) => (
          <sup key={id}>
            <a href={sources[id].href} title={`${sources[id].maker}: ${sources[id].title}`}>
              {number(id)}
            </a>
          </sup>
        ))}
    </>
  );
}

function Table({caption, rows, cite}: {caption: string; rows: Row[]; cite: boolean}) {
  return (
    <div className={styles.scroll} role="region" aria-label={caption} tabIndex={0}>
      <table className={styles.table}>
        <caption className={cite ? styles.caption : styles.hidden}>{caption}</caption>
        <thead>
          <tr>
            <td />
            {editors.map((name) => (
              <th key={name} scope="col">
                {name}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row.name}>
              <th scope="row">{row.name}</th>
              {row.cells.map((cell, i) => (
                <td key={editors[i]}>
                  <Value cell={cell} cite={cite} />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** The rows for the home page, without footnotes. */
export function ShortComparison(): ReactNode {
  const rows = groups.flatMap((group) => group.rows.filter((row) => row.short));
  return <Table caption="OpenCutRoom beside other video editors" rows={rows} cite={false} />;
}

/** Every row, with a footnote for each claim about another editor. */
export default function Comparison(): ReactNode {
  return groups.map((group) => <Table key={group.title} caption={group.title} rows={group.rows} cite />);
}

export function Sources(): ReactNode {
  return (
    <>
      <p>Checked on {checked}.</p>
      <ol className={styles.sources}>
        {ids.map((id) => (
          <li key={id}>
            {sources[id].maker}: <a href={sources[id].href}>{sources[id].title}</a>
          </li>
        ))}
      </ol>
    </>
  );
}
