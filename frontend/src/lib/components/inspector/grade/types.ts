// What each part of the grade panel is given: the grade as saved, and how to show and to save a change of it.
import type { Grade } from '@scarlet/timeline';

export type Change = (grade: Grade) => Grade;

export interface GradeControls {
  grade: Grade;
  /** Draw the change, without saving it. */
  edit: (change: Change) => void;
  /** Save the change. */
  commit: (change: Change, description: string) => void;
}
