// Why there is no microphone, and what to do about it, as sentences for the page.
// https://developer.mozilla.org/en-US/docs/Web/API/MediaDevices/getUserMedia#exceptions

export const DICTATION_DOCS =
  'https://davidamacey.github.io/OpenCutRoom/docs/user-guide/dictation#when-the-microphone-does-not-work';

export interface MicrophoneProblem {
  message: string;
  /** The user guide has the steps. */
  help: boolean;
}

/** Why this page can't record at all, or null. A plain-HTTP page has no `mediaDevices`, so that is asked first. */
export function recordingProblem(): MicrophoneProblem | null {
  if (!window.isSecureContext) {
    return {
      message:
        'The browser gives the microphone only to a secure page, and this one is plain HTTP. Open it over HTTPS or on the computer it runs on. Your computer’s own dictation also types into this box.',
      help: true,
    };
  }
  if (!navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === 'undefined') {
    return {
      message:
        'This browser can’t record sound. Your computer’s own dictation also types into this box.',
      help: true,
    };
  }
  return null;
}

/** Why a recording did not start or broke off. */
export function startProblem(error: unknown): MicrophoneProblem {
  switch ((error as { name?: unknown } | null)?.name) {
    case 'NotAllowedError':
    case 'SecurityError':
      return {
        message:
          'The microphone is blocked. Allow it for this page in the browser, and in your computer’s privacy settings, then try again.',
        help: true,
      };
    case 'NotFoundError':
      return { message: 'No microphone was found. Connect one and try again.', help: false };
    case 'NotReadableError':
    case 'AbortError':
      return {
        message: 'The microphone did not start. Another program may be using it.',
        help: false,
      };
    default:
      return { message: 'The recording failed. Try again.', help: false };
  }
}
