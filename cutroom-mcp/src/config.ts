import { closeSync, constants, fstatSync, openSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, sep } from 'node:path';

/** Where cutroom's own API is, and the bearer token it takes. */
export interface ApiConfig {
  url: string;
  token: string;
}

export const CONFIG_FILE = 'cutroom-mcp.json';

/**
 * The folders that may hold the config file. Claude Code gives this server no `SCARLET_HOME`: Scarlet strips `SCARLET_*`
 * from the CLI's environment and composes only a few for MCP servers. `SCARLET_WORKDIR` is one of them and lives at
 * `<home>/work/tasks-v2/...`, so the home is read back from it.
 */
export function configPaths(env: NodeJS.ProcessEnv): string[] {
  const marker = `${sep}work${sep}tasks-v2${sep}`;
  const workDir = env.SCARLET_WORKDIR;
  const at = workDir?.lastIndexOf(marker) ?? -1;
  const homes = [
    env.SCARLET_HOME,
    workDir && at > 0 ? workDir.slice(0, at) : undefined,
    join(homedir(), '.scarlet'),
  ];
  return [...new Set(homes.filter((h): h is string => !!h))].map((h) => join(h, CONFIG_FILE));
}

/** The file holds a token, so it is read only when it is a small regular file private to its owner. */
function readConfigFile(path: string): Partial<ApiConfig> | undefined {
  let fd: number;
  try {
    fd = openSync(
      path,
      constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0) | (constants.O_NONBLOCK ?? 0)
    );
  } catch (err) {
    if ((err as NodeJS.ErrnoException).code === 'ENOENT') return undefined;
    throw err;
  }
  try {
    const st = fstatSync(fd);
    if (!st.isFile() || st.size > 4096 || (process.platform !== 'win32' && st.mode & 0o077)) {
      throw new Error(`${CONFIG_FILE} must be a small file only its owner can read.`);
    }
    const data = JSON.parse(readFileSync(fd, 'utf8')) as { url?: unknown; token?: unknown };
    return {
      ...(typeof data.url === 'string' && { url: data.url }),
      ...(typeof data.token === 'string' && { token: data.token }),
    };
  } finally {
    closeSync(fd);
  }
}

/** `CUTROOM_API_URL` and `CUTROOM_API_TOKEN`, each falling back to the config file. */
export function loadConfig(env: NodeJS.ProcessEnv = process.env): ApiConfig {
  let url = env.CUTROOM_API_URL || undefined;
  let token = env.CUTROOM_API_TOKEN || undefined;
  if (!url || !token) {
    for (const path of configPaths(env)) {
      const file = readConfigFile(path);
      if (!file) continue;
      url ??= file.url;
      token ??= file.token;
      break;
    }
  }
  if (!url || !token) {
    throw new Error(
      "OpenCutRoom's API is not configured, so generation and library tools cannot run."
    );
  }
  return { url: url.replace(/\/+$/, ''), token };
}
