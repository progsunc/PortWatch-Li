import type { ApiErrorBody, Issue, UploadResponse } from './types.ts';

export class ApiError extends Error {
	status: number;
	code: string;
	issues: Issue[];
	body: unknown;

	constructor(status: number, code: string, message: string, issues: Issue[] = [], body: unknown = null) {
		super(message);
		this.name = 'ApiError';
		this.status = status;
		this.code = code;
		this.issues = issues;
		this.body = body;
	}
}

async function parseResponse<T>(response: Response): Promise<T> {
	const text = await response.text();
	let body: unknown = null;
	if (text.length > 0) {
		try {
			body = JSON.parse(text);
		} catch {
			body = text;
		}
	}
	if (!response.ok) {
		const errorBody = body as ApiErrorBody | null;
		const error = errorBody && typeof errorBody === 'object' ? errorBody.error : null;
		const message =
			error && typeof error.message === 'string'
				? error.message
				: `Request failed with status ${response.status}`;
		throw new ApiError(
			response.status,
			error && typeof error.code === 'string' ? error.code : 'request_failed',
			message,
			Array.isArray(error?.issues) ? error.issues : [],
			body
		);
	}
	return body as T;
}

export async function apiGet<T>(path: string, signal?: AbortSignal): Promise<T> {
	const response = await fetch(path, {
		method: 'GET',
		headers: { Accept: 'application/json' },
		signal
	});
	return parseResponse<T>(response);
}

export async function apiPost<T>(path: string, body: unknown, signal?: AbortSignal): Promise<T> {
	const response = await fetch(path, {
		method: 'POST',
		headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
		body: JSON.stringify(body),
		signal
	});
	return parseResponse<T>(response);
}

export async function uploadRawFile(file: File, signal?: AbortSignal): Promise<UploadResponse> {
	const params = new URLSearchParams();
	params.set('filename', file.name);
	const response = await fetch(`/api/imports?${params.toString()}`, {
		method: 'POST',
		headers: {
			Accept: 'application/json',
			'Content-Type': 'application/octet-stream'
		},
		body: await file.arrayBuffer(),
		signal
	});
	return parseResponse<UploadResponse>(response);
}

export function describeError(error: unknown): string {
	if (error instanceof ApiError) {
		return error.message;
	}
	if (error instanceof Error) {
		return error.message;
	}
	return 'Unexpected error';
}

export function issuesFromError(error: unknown): Issue[] {
	if (error instanceof ApiError) {
		return error.issues;
	}
	return [];
}
