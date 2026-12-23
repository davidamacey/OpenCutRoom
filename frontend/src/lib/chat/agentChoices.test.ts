import { describe, expect, it } from 'vitest';
import type { AgentHost } from '@scarlet/shared';
import { agentChoices, runChoiceOf, selectChoice } from './agentChoices.js';

const effort = (id: string) => ({ id });

function host(agents: AgentHost['agents'], online = true): AgentHost {
  return { id: 'hst_1', userId: 'usr_1', name: 'server', platform: 'linux', agents, online };
}

const hosts = [
  host([
    {
      id: 'claude',
      installed: true,
      loggedIn: true,
      models: ['sonnet', 'opus'],
      modelLabels: { opus: 'Claude Opus' },
      modelOptions: { opus: { efforts: [effort('low'), effort('high')], speeds: [] } },
    },
    { id: 'lmstudio', installed: true, models: ['local-model'] },
    { id: 'codex', installed: true, loggedIn: false, models: ['gpt-x'] },
  ]),
  host([{ id: 'gemini', installed: true, loggedIn: true, models: ['g'] }], false),
];

describe('agentChoices', () => {
  it('lists the models of signed-in agents on online hosts only', () => {
    expect(agentChoices(hosts).map((c) => c.key)).toEqual([
      'claude:sonnet',
      'claude:opus',
      'lmstudio:local-model',
    ]);
    expect(agentChoices(hosts)[1]).toMatchObject({
      label: 'Claude Opus',
      efforts: [{ id: 'low' }, { id: 'high' }],
    });
  });

  it('offers the provider default for a signed-in agent with no model list', () => {
    const only = agentChoices([host([{ id: 'claude', installed: true, loggedIn: true }])]);
    expect(only).toMatchObject([{ key: 'claude:', agent: 'claude', model: undefined }]);
  });
});

describe('selectChoice', () => {
  const choices = agentChoices(hosts);

  // Privacy rule (plan §1/§5, build plan ai-providers): a cloud model is never chosen by default when a local one is
  // set, unless the owner picks it. This used to expect claude:opus here.
  it('takes the local model when the project names none and one is set up', () => {
    expect(selectChoice(choices, undefined).choice?.key).toBe('lmstudio:local-model');
  });

  it("prefers the local host's default model among several local ones", () => {
    const local = agentChoices([
      host([
        { id: 'claude', installed: true, loggedIn: true, models: ['opus'] },
        { id: 'ollama', installed: true, models: ['small', 'big'], model: 'big' },
      ]),
    ]);
    expect(selectChoice(local, undefined).choice?.key).toBe('ollama:big');
  });

  it('takes a recommended cloud model only when no local model is set up', () => {
    const cloud = agentChoices([
      host([{ id: 'claude', installed: true, loggedIn: true, models: ['sonnet', 'opus'] }]),
    ]);
    expect(selectChoice(cloud, undefined).choice?.key).toBe('claude:opus');
  });

  it("takes the project's model", () => {
    expect(selectChoice(choices, { agent: 'lmstudio', model: 'local-model' }).choice?.key).toBe(
      'lmstudio:local-model'
    );
  });

  it('never moves a pinned model to another one', () => {
    expect(selectChoice(choices, { agent: 'ollama', model: 'x' })).toEqual({
      choice: undefined,
      unavailable: true,
    });
  });

  it('has nothing to select with no agent', () => {
    expect(selectChoice([], undefined)).toEqual({ choice: undefined, unavailable: false });
  });
});

describe('runChoiceOf', () => {
  it('keeps only an effort the model offers', () => {
    const opus = agentChoices(hosts)[1];
    expect(runChoiceOf(opus, 'high')).toEqual({ agent: 'claude', model: 'opus', effort: 'high' });
    expect(runChoiceOf(opus, 'max')).toEqual({ agent: 'claude', model: 'opus' });
  });
});
