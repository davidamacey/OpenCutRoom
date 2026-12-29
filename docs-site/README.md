# OpenCutRoom documentation site

[Docusaurus](https://docusaurus.io/) site, published at <https://davidamacey.github.io/OpenCutRoom/>.

```bash
npm install
npm start        # local preview
npm run build    # fails on a broken link or anchor
npm run typecheck
```

`site.config.ts` holds the site identity, `src/home/` the home page (its words in `content.tsx`), `src/data/comparison.ts` the comparison with other editors, `diagrams/` the sources of the drawings (`export.mjs` there redraws them), `docs/` the pages and `static/img/` the images.

Check a claim about another editor on its maker's own page before you change it, and change the date in `comparison.ts`.

Screenshots must come from an instance that holds test footage only.
