# The browser of scripts/e2e.sh: Playwright's own image, and ffprobe for the length of an exported MP4. The tag is the
# installed @playwright/test's version, which finds only the browsers made for it, so no digest is pinned beside it.
# https://playwright.dev/docs/docker
ARG PLAYWRIGHT_VERSION
FROM mcr.microsoft.com/playwright:v${PLAYWRIGHT_VERSION}-noble
RUN apt-get update \
  && apt-get install -y --no-install-recommends ffmpeg \
  && rm -rf /var/lib/apt/lists/*
# The image ships this unprivileged user. scripts/e2e.sh runs it as the calling user.
USER pwuser
