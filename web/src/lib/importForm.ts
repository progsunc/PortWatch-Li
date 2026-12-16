import type { ImportRecord, Issue } from './types.ts';
import { metadataFields, slugify } from './format.ts';

export interface ImportFormState {
	gameId: string;
	gameSlug: string;
	gameTitle: string;
	portId: string;
	portSlug: string;
	portName: string;
	buildId: string;
	buildVersion: string;
	buildCommit: string;
	buildDate: string;
	gpu: string;
	cpu: string;
	driver: string;
	mesa: string;
	kernel: string;
	runtime: string;
	resolutionWidth: string;
	resolutionHeight: string;
	graphicsPreset: string;
	upscaler: string;
	frameGeneration: string;
	rayTracing: string;
	scene: string;
	targetFps: string;
	testerNotes: string;
	crashes: string;
	hangs: string;
	artifactEvents: string;
	fidelity: string;
	reason: string;
	source: string;
}

function text(value: string | number | null | undefined): string {
	if (value === null || value === undefined) return '';
	return String(value);
}

function firstField(fields: Record<string, string>, keys: string[]): string {
	const lower = new Map<string, string>();
	for (const [key, value] of Object.entries(fields)) {
		lower.set(key.toLowerCase(), value);
	}
	for (const key of keys) {
		const value = lower.get(key.toLowerCase());
		if (value !== undefined && value.trim() !== '') return value.trim();
	}
	return '';
}

export function initialImportForm(record: ImportRecord): ImportFormState {
	const prefill = record.prefill;
	const fields = metadataFields(record.metadata);
	const gameTitle = firstField(fields, ['game_title', 'game', 'title']);
	const gameSlug = firstField(fields, ['game_slug']) || (gameTitle ? slugify(gameTitle) : '');
	const portName = firstField(fields, ['port_name', 'port', 'port_title']);
	const portSlug = firstField(fields, ['port_slug']) || (portName ? slugify(portName) : '');
	const buildVersion = firstField(fields, ['build_version', 'version', 'build']);
	const buildCommit = firstField(fields, ['build_commit', 'commit', 'commit_ref']);
	const buildDate = firstField(fields, ['build_date', 'built_on', 'date']);

	return {
		gameId: '',
		gameSlug,
		gameTitle,
		portId: '',
		portSlug,
		portName,
		buildId: '',
		buildVersion,
		buildCommit,
		buildDate,
		gpu: text(prefill?.gpu),
		cpu: text(prefill?.cpu),
		driver: text(prefill?.driver),
		mesa: text(prefill?.mesa),
		kernel: text(prefill?.kernel),
		runtime: text(prefill?.runtime),
		resolutionWidth: text(prefill?.resolution?.width),
		resolutionHeight: text(prefill?.resolution?.height),
		graphicsPreset: text(prefill?.graphics_preset),
		upscaler: text(prefill?.upscaler),
		frameGeneration: text(prefill?.frame_generation),
		rayTracing: text(prefill?.ray_tracing),
		scene: text(prefill?.scene),
		targetFps: text(prefill?.target_fps),
		testerNotes: text(prefill?.tester_notes),
		crashes: '',
		hangs: '',
		artifactEvents: '',
		fidelity: '',
		reason: '',
		source: 'web'
	};
}

function optionalText(value: string): string | null {
	const trimmed = value.trim();
	return trimmed === '' ? null : trimmed;
}

export interface CompletionPayloadResult {
	payload: Record<string, unknown>;
	issues: Issue[];
}

export function buildCompletionPayload(form: ImportFormState): CompletionPayloadResult {
	const issues: Issue[] = [];
	const localIssue = (field: string, message: string) => {
		issues.push({ field, code: 'invalid_value', message });
	};

	const parsePositiveId = (raw: string, field: string): number | null => {
		const trimmed = raw.trim();
		if (!trimmed) return null;
		const value = Number(trimmed);
		if (!Number.isInteger(value) || value <= 0) {
			localIssue(field, 'ID must be a positive integer.');
			return null;
		}
		return value;
	};

	const parseOptionalNumber = (
		raw: string,
		field: string,
		options: { integer?: boolean; min?: number; max?: number } = {}
	): number | null => {
		const trimmed = raw.trim();
		if (!trimmed) return null;
		const value = Number(trimmed);
		if (!Number.isFinite(value)) {
			localIssue(field, 'Enter a valid number.');
			return null;
		}
		if (options.integer && !Number.isInteger(value)) {
			localIssue(field, 'Enter a whole number.');
			return null;
		}
		if (options.min !== undefined && value < options.min) {
			localIssue(field, `Value must be at least ${options.min}.`);
			return null;
		}
		if (options.max !== undefined && value > options.max) {
			localIssue(field, `Value must be at most ${options.max}.`);
			return null;
		}
		return value;
	};

	const gameId = parsePositiveId(form.gameId, '/game/id');
	const game = gameId !== null
		? { id: gameId }
		: { slug: optionalText(form.gameSlug), title: optionalText(form.gameTitle) };

	const portId = parsePositiveId(form.portId, '/port/id');
	const port = portId !== null
		? { id: portId }
		: { slug: optionalText(form.portSlug), name: optionalText(form.portName) };

	const buildId = parsePositiveId(form.buildId, '/build/id');
	const build = buildId !== null
		? { id: buildId }
		: {
				version: optionalText(form.buildVersion),
				commit: optionalText(form.buildCommit),
				date: optionalText(form.buildDate)
			};

	const widthRaw = form.resolutionWidth.trim();
	const heightRaw = form.resolutionHeight.trim();
	let resolution: { width: number; height: number } | null = null;
	if (widthRaw || heightRaw) {
		if (!widthRaw || !heightRaw) {
			localIssue('/run/resolution', 'Both resolution width and height are required.');
		} else {
			const width = parseOptionalNumber(widthRaw, '/run/resolution', { integer: true, min: 0 });
			const height = parseOptionalNumber(heightRaw, '/run/resolution', { integer: true, min: 0 });
			if (width !== null && height !== null) {
				resolution = { width, height };
			}
		}
	}

	const targetFps = parseOptionalNumber(form.targetFps, '/run/target_fps');
	const crashes = parseOptionalNumber(form.crashes, '/ratings/crashes', { integer: true, min: 0, max: 4294967295 });
	const hangs = parseOptionalNumber(form.hangs, '/ratings/hangs', { integer: true, min: 0, max: 4294967295 });
	const artifactEvents = parseOptionalNumber(form.artifactEvents, '/ratings/artifact_events', {
		integer: true,
		min: 0,
		max: 4294967295
	});
	const fidelity = parseOptionalNumber(form.fidelity, '/ratings/fidelity', { integer: true });

	const ratings =
		crashes === null && hangs === null && artifactEvents === null && fidelity === null
			? null
			: {
					crashes,
					hangs,
					artifact_events: artifactEvents,
					fidelity
				};

	const payload: Record<string, unknown> = {
		game,
		port,
		build,
		run: {
			gpu: optionalText(form.gpu),
			cpu: optionalText(form.cpu),
			driver: optionalText(form.driver),
			mesa: optionalText(form.mesa),
			kernel: optionalText(form.kernel),
			runtime: optionalText(form.runtime),
			resolution,
			graphics_preset: optionalText(form.graphicsPreset),
			upscaler: optionalText(form.upscaler),
			frame_generation: optionalText(form.frameGeneration),
			ray_tracing: optionalText(form.rayTracing),
			scene: optionalText(form.scene),
			target_fps: targetFps,
			tester_notes: form.testerNotes
		},
		ratings,
		reason: form.reason.trim()
	};
	// Always send source explicitly; default the form field to "web".
	payload.source = optionalText(form.source) ?? 'web';

	return { payload, issues };
}

export function issuesByField(issues: Issue[]): Record<string, string[]> {
	const out: Record<string, string[]> = {};
	for (const issue of issues) {
		if (!issue.field) continue;
		const key = issue.field.startsWith('/') ? issue.field : `/${issue.field}`;
		const bucket = out[key] ?? [];
		bucket.push(issue.message);
		out[key] = bucket;
	}
	return out;
}
