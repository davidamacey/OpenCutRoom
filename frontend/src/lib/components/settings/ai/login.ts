import type { LoginView } from './api.js';

/** Waiting for Claude Code to print its address, or to judge a code that was sent. */
export function shouldPoll(login: LoginView | null | undefined, codeSent: boolean): boolean {
  return login?.state === 'waiting' && (!login.url || codeSent);
}

/** The address comes from a program's output, so only an https one becomes a link. */
export function safeLink(url: string | null | undefined): string | undefined {
  if (!url || !URL.canParse(url)) return undefined;
  return new URL(url).protocol === 'https:' ? url : undefined;
}
