import type { ApiErrorShape } from './types';

export class ApiError extends Error {
  code: string;
  detail?: any;
  remediation?: { kind: string; label: string; value?: string }[];
  status?: number;

  constructor(code: string, message: string, opts?: { detail?: any; remediation?: any[]; status?: number }) {
    super(message);
    this.name = 'ApiError';
    this.code = code;
    this.detail = opts?.detail;
    this.remediation = opts?.remediation;
    this.status = opts?.status;
  }
}

let unauthorizedHandler: (() => void) | null = null;

export function setUnauthorizedHandler(fn: (() => void) | null) {
  unauthorizedHandler = fn;
}

export async function appInfo(): Promise<{ name: string; version: string; os: string; arch: string; authenticated: boolean }> {
  const res = await fetch('/api/v1/app_info', { method: 'POST', credentials: 'same-origin' });
  if (!res.ok) throw new ApiError('HTTP_' + res.status, '无法连接本地服务');
  return res.json();
}

/** 调用后端命令：POST /api/v1/commands/<name>，body 为 { args }。 */
export async function call<T = any>(name: string, args: Record<string, any> = {}): Promise<T> {
  let res: Response;
  try {
    res = await fetch(`/api/v1/commands/${name}`, {
      method: 'POST',
      credentials: 'same-origin',
      headers: {
        'Content-Type': 'application/json',
        'X-MCPhub-CSRF': '1',
      },
      body: JSON.stringify({ args }),
    });
  } catch (e) {
    throw new ApiError('NETWORK', '无法连接本地 MCPhub 服务，请确认服务仍在运行。');
  }
  if (res.status === 401) {
    unauthorizedHandler?.();
    throw new ApiError('UNAUTHORIZED', '未登录或会话已失效，请重新通过启动链接访问。', { status: 401 });
  }
  let json: any = null;
  try {
    json = await res.json();
  } catch {
    json = null;
  }
  if (!res.ok) {
    const err: ApiErrorShape | undefined = json?.error;
    if (err) throw new ApiError(err.code, err.message, { detail: err.detail, remediation: err.remediation, status: res.status });
    throw new ApiError('HTTP_' + res.status, `请求失败（HTTP ${res.status}）`, { status: res.status });
  }
  if (!json || json.ok !== true) {
    const err: ApiErrorShape = json?.error || { code: 'UNKNOWN', message: '服务端返回了无法识别的响应' };
    throw new ApiError(err.code, err.message, { detail: err.detail, remediation: err.remediation });
  }
  return json.result as T;
}

export function errorMessage(e: unknown): string {
  if (e instanceof ApiError) return e.message;
  if (e instanceof Error) return e.message;
  return String(e);
}

export function errorCode(e: unknown): string {
  if (e instanceof ApiError) return e.code;
  return 'UNKNOWN';
}
