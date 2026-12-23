# OpenCutRoom documentation site

[Docusaurus](https://docusaurus.io/) site, meant for <https://davidamacey.github.io/OpenCutRoom/>. It is not published yet.

```bash
npm install
npm start        # local preview
npm run build    # fails on a broken link or anchor
npm run typecheck
```

`site.config.ts` holds the site identity, `src/data/` the landing page content, `docs/` the pages and `static/img/` the images. The rest is the framework shared with the sibling projects.

Screenshots must come from an instance that holds test footage only.
