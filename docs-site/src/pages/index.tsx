import type {ReactNode} from 'react';
import Link from '@docusaurus/Link';
import useBaseUrl from '@docusaurus/useBaseUrl';
import CodeBlock from '@theme/CodeBlock';
import Heading from '@theme/Heading';
import Layout from '@theme/Layout';

import {siteConfig} from '@site/site.config';
import {ShortComparison} from '@site/src/components/Comparison';
import Bench from '../home/Bench';
import Demo from '../home/Demo';
import {compare, credit, demo, hero, install, more, scarlet, steps, yours} from '../home/content';
import styles from './index.module.css';

function Credit() {
  return (
    <p className={styles.credit}>
      {credit.text} <Link href={credit.licence.href}>{credit.licence.label}</Link>.
    </p>
  );
}

function Step({step}: {step: (typeof steps)[number]}) {
  return (
    <div className={styles.step}>
      <div>
        <h3>{step.title}</h3>
        <p>{step.text}</p>
        <Link to={step.link.to}>{step.link.label}</Link>
      </div>
      <img src={useBaseUrl(step.image)} alt={step.alt} loading="lazy" />
    </div>
  );
}

export default function Home(): ReactNode {
  return (
    <Layout description={siteConfig.tagline}>
      <header className={styles.hero}>
        <div className={styles.heroInner}>
          <h1 className={styles.title}>{hero.title}</h1>
          <div>
            <p className={styles.lead}>{hero.lead}</p>
            <div className={styles.actions}>
              <Link className={styles.primary} to={hero.primary.to}>
                {hero.primary.label}
              </Link>
              <Link className={styles.secondary} to={hero.secondary.to}>
                {hero.secondary.label}
              </Link>
            </div>
          </div>
        </div>
        <div className={styles.picture}>
          <Bench />
        </div>
      </header>

      <main>
        <section className={styles.section}>
          <h2>{demo.heading}</h2>
          <p className={styles.intro}>{demo.text}</p>
          <Demo />
          <Credit />
        </section>

        <section className={styles.band}>
          <div className={styles.section}>
            {steps.map((step) => (
              <Step key={step.title} step={step} />
            ))}
            <Credit />
          </div>
        </section>

        <section className={`${styles.section} ${styles.scarlet}`}>
          <h2>{scarlet.heading}</h2>
          <div>
            <p>{scarlet.text}</p>
            <p>{scarlet.aside}</p>
            <p className={styles.scarletLinks}>
              {scarlet.links.map((link) => (
                <Link key={link.href} to={link.href}>
                  {link.label}
                </Link>
              ))}
            </p>
          </div>
        </section>

        <section className={styles.section}>
          <h2>{more.heading}</h2>
          <div className={styles.more}>
            {more.items.map((item) => (
              <p key={item.title}>
                <Link to={item.to}>{item.title}</Link>
                {item.text}
              </p>
            ))}
          </div>
        </section>

        <section className={styles.band}>
          <div className={styles.section}>
            <h2>{yours.heading}</h2>
            <div className={styles.yours}>
              {yours.items.map((item) => (
                <div key={item.title}>
                  <h3>{item.title}</h3>
                  <p>{item.text}</p>
                </div>
              ))}
            </div>
          </div>
        </section>

        <section className={styles.section}>
          <h2>{compare.heading}</h2>
          <p className={styles.intro}>{compare.text}</p>
          <ShortComparison />
          <Link to={compare.link.to}>{compare.link.label}</Link>
        </section>

        <section className={styles.band}>
          <div className={`${styles.section} ${styles.install}`}>
            <div>
              <Heading as="h2" id="install">
                {install.heading}
              </Heading>
              <p>{install.text}</p>
            </div>
            <ul>
              {install.notes.map((note) => (
                <li key={note.label}>
                  <Link to={note.to}>{note.label}</Link>
                </li>
              ))}
            </ul>
            <div className={styles.command}>
              <CodeBlock language="bash">{install.code}</CodeBlock>
            </div>
          </div>
        </section>
      </main>
    </Layout>
  );
}
