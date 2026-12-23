// The fixtures every spec uses: the complaint monitor (always on), a fresh project, and a fresh project whose
// timeline already holds the synthetic clip, open in the editor.
import { expect, test as base } from '@playwright/test';
import { append, openEditor } from './editor';
import { Monitor } from './monitor';
import { Project, projectName } from './project';

export const test = base.extend<{ monitor: Monitor; project: Project; cut: Project }>({
  monitor: [
    async ({ context }, use, testInfo) => {
      const monitor = new Monitor(context);
      await use(monitor);
      const { problems } = monitor;
      if (problems.length) {
        await testInfo.attach('console-and-requests', {
          body: problems.join('\n'),
          contentType: 'text/plain',
        });
      }
      expect(problems, 'console errors and failed requests (e2e/allowlist.json)').toEqual([]);
    },
    { auto: true },
  ],
  project: async ({ page }, use) => {
    const project = await Project.create(page, projectName());
    await use(project);
    await project.remove();
  },
  cut: async ({ page, project }, use) => {
    await project.upload('bars.mp4');
    await openEditor(page, project);
    await append(page, project, 'bars.mp4');
    await use(project);
  },
});

export { expect };
