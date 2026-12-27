// The grade copied from a clip, to paste onto others. It lasts while the page is open.
import type { Effect } from '@scarlet/timeline';

class GradeClipboard {
  held = $state.raw<{ grades: Effect[]; mediaId: string } | null>(null);
}

export const gradeClipboard = new GradeClipboard();
