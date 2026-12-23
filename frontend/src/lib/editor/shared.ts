// The objects one editor's panels share, made once by the editor page and put in context: the chat store (the chat
// and quick edits both read it) and the timeline controller (the timeline and the clip inspector both save through
// it, so one save runs at a time and the timeline shows the inspector's pending edit).
import { getContext, setContext } from 'svelte';
import type { ChatStore } from '#lib/chat/chatStore.svelte.js';
import type { TimelineController } from '#lib/timeline/controller.svelte.js';

const CHAT = Symbol('chat-store');
const TIMELINE = Symbol('timeline-controller');

export function provideEditorShared(shared: { chat: ChatStore; timeline: TimelineController }) {
  setContext(CHAT, shared.chat);
  setContext(TIMELINE, shared.timeline);
  return shared;
}

function required<T>(key: symbol, name: string): T {
  const found = getContext<T | undefined>(key);
  if (!found) throw new Error(`No ${name}: this panel belongs inside the editor.`);
  return found;
}

export const chatStore = (): ChatStore => required(CHAT, 'chat store');
export const timelineController = (): TimelineController =>
  required(TIMELINE, 'timeline controller');
