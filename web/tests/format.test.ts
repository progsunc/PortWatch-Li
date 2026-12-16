import test from 'node:test';
import assert from 'node:assert/strict';
import {
	evidenceLabel,
	formatBytes,
	formatCompareIds,
	formatIssue,
	formatMetricValue,
	formatSignedDelta,
	metadataFields,
	metadataWarnings,
	methodLabel,
	metricDeltaIsRegression,
	parseCompareIds,
	scoreDeltaIsRegression,
	statusLabel
} from '../src/lib/format.ts';
import {
	buildCompletionPayload,
	initialImportForm,
	issuesByField
} from '../src/lib/importForm.ts';
import type { ImportRecord } from '../src/lib/types.ts';

test('method labels use the required wording', () => {
	assert.equal(methodLabel('log_measured'), 'log measured');
	assert.equal(methodLabel('buildwatch_reported'), 'BuildWatch reported');
	assert.equal(methodLabel('unknown'), 'method not available');
});

test('evidence labels map API keys to the required wording', () => {
	assert.equal(evidenceLabel('measured_from_log'), 'measured from log');
	assert.equal(evidenceLabel('buildwatch_reported'), 'reported');
	assert.equal(evidenceLabel('rated_by_me'), 'rated by me');
	assert.equal(evidenceLabel(null), 'no evidence');
});

test('metric values and deltas are formatted without recomputation', () => {
	assert.equal(formatMetricValue(27.369580886846162, 'fps'), '27.37');
	assert.equal(formatMetricValue(1234, 'frames'), '1,234');
	assert.equal(formatMetricValue(null, 'fps'), '—');
	assert.equal(formatSignedDelta(-2.5, 'fps'), '−2.5');
	assert.equal(formatSignedDelta(0.5, 'fps'), '+0.5');
	assert.equal(formatSignedDelta(null, 'fps'), '—');
});

test('datetime-independent formatting helpers', () => {
	assert.equal(formatBytes(2048), '2 KiB');
	assert.equal(formatBytes(1536 * 1024), '1.5 MiB');
	assert.equal(statusLabel('awaiting_details'), 'awaiting_details');
	assert.equal(statusLabel('imported'), 'imported');
	assert.equal(statusLabel('rejected'), 'rejected');
	assert.equal(statusLabel('duplicate'), 'duplicate');
});

test('compare ids parse and round-trip supported slot references', () => {
	const refs = parseCompareIds('run:1,build:2,run:3,run:4');
	assert.deepEqual(refs, [
		{ kind: 'run', id: 1 },
		{ kind: 'build', id: 2 },
		{ kind: 'run', id: 3 },
		{ kind: 'run', id: 4 }
	]);
	assert.equal(formatCompareIds(refs), 'run:1,build:2,run:3,run:4');
	assert.deepEqual(parseCompareIds('run:0,bogus,run:abc,build:5'), [{ kind: 'build', id: 5 }]);
});

test('issue formatting includes line, column and JSON pointer', () => {
	assert.equal(
		formatIssue({ line: 4, column: 9, field: '/a/b', code: 'bad_value', message: 'unexpected' }),
		'line 4, column 9, pointer /a/b [bad_value]: unexpected'
	);
	assert.equal(
		formatIssue({ field: '/run/ratings', code: 'required', message: 'missing' }),
		'pointer /run/ratings [required]: missing'
	);
	assert.equal(formatIssue({ code: 'empty', message: 'no rows' }), 'file [empty]: no rows');
});

test('regression helpers only flag metrics with a known direction and scores below zero', () => {
	assert.equal(metricDeltaIsRegression('average_fps', -1.5), true);
	assert.equal(metricDeltaIsRegression('average_fps', 1.5), false);
	assert.equal(metricDeltaIsRegression('frametime_p99_ms', 2), true);
	assert.equal(metricDeltaIsRegression('frametime_p99_ms', -2), false);
	assert.equal(metricDeltaIsRegression('vram_peak_gib', 99), false);
	assert.equal(metricDeltaIsRegression('average_fps', null), false);
	assert.equal(scoreDeltaIsRegression(-0.5), true);
	assert.equal(scoreDeltaIsRegression(0.5), false);
	assert.equal(scoreDeltaIsRegression(null), false);
});

test('parser metadata extraction keeps scalar fields and warnings', () => {
	const metadata = {
		fields: { gpu: 'TEST GPU', target_fps: '60', empty: '' },
		warnings: ['sample warning']
	};
	assert.deepEqual(metadataFields(metadata), {
		gpu: 'TEST GPU',
		target_fps: '60',
		empty: ''
	});
	assert.deepEqual(metadataWarnings(metadata), ['sample warning']);
});

const stagedRecord: ImportRecord = {
	id: 7,
	origin: 'upload',
	filename: 'TEST-sample.csv',
	sha256: 'abc',
	byte_size: 123,
	modified_at_ms: null,
	status: 'awaiting_details',
	detected_format: 'mangohud_frames',
	parser: 'mangohud_frames',
	parser_version: '1',
	issues: [],
	run_id: null,
	created_at_ms: 0,
	completed_at_ms: null,
	prefill: {
		gpu: 'TEST GPU',
		cpu: null,
		driver: 'TEST driver',
		mesa: null,
		kernel: null,
		runtime: null,
		resolution: { width: 1920, height: 1080 },
		graphics_preset: null,
		upscaler: null,
		frame_generation: null,
		ray_tracing: null,
		scene: null,
		target_fps: 60,
		tester_notes: ''
	},
	metadata: {
		fields: { title: 'TEST Game', game_slug: 'test-game', port_name: 'TEST Port', build_version: 'TEST-build' },
		warnings: []
	}
};

test('completion form prefills from parser metadata and server prefill', () => {
	const form = initialImportForm(stagedRecord);
	assert.equal(form.gameTitle, 'TEST Game');
	assert.equal(form.gameSlug, 'test-game');
	assert.equal(form.portName, 'TEST Port');
	assert.equal(form.portSlug, 'test-port');
	assert.equal(form.buildVersion, 'TEST-build');
	assert.equal(form.gpu, 'TEST GPU');
	assert.equal(form.resolutionWidth, '1920');
	assert.equal(form.resolutionHeight, '1080');
	assert.equal(form.targetFps, '60');
	assert.equal(form.reason, '');
	assert.equal(form.source, 'web');

	const built = buildCompletionPayload(form);
	assert.equal(built.payload.source, 'web');
	assert.deepEqual(built.issues, []);
	assert.deepEqual(built.payload.game, { slug: 'test-game', title: 'TEST Game' });
	assert.equal(built.payload.ratings, null);
	assert.equal(built.payload.reason, '');
	const run = built.payload.run as Record<string, unknown>;
	assert.deepEqual(run.resolution, { width: 1920, height: 1080 });
	assert.equal(run.target_fps, 60);
});

test('completion payload sends IDs when supplied and reports local parse issues', () => {
	const form = initialImportForm(stagedRecord);
	form.gameId = '3';
	form.portId = '4';
	form.buildId = '5';
	form.resolutionWidth = '1920';
	form.resolutionHeight = '';
	form.crashes = '1';
	form.hangs = '2.5';
	form.fidelity = '6';
	form.reason = 'TEST reason';

	const built = buildCompletionPayload(form);
	assert.deepEqual(built.payload.game, { id: 3 });
	assert.deepEqual(built.payload.port, { id: 4 });
	assert.deepEqual(built.payload.build, { id: 5 });
	// fidelity 6 is sent to the server so its validation response owns field errors.
	const ratings = built.payload.ratings as Record<string, unknown>;
	assert.equal(ratings.fidelity, 6);
	assert.equal(ratings.crashes, 1);
	const fields = built.issues.map((issue) => issue.field);
	assert.ok(fields.includes('/run/resolution'));
	assert.ok(fields.includes('/ratings/hangs'));
	assert.ok(!fields.includes('/ratings/fidelity'));
});

test('validation issues map onto form field pointers', () => {
	const grouped = issuesByField([
		{ field: '/game/slug', code: 'required', message: 'game.slug is required' },
		{ field: '/game/slug', code: 'invalid', message: 'bad slug' },
		{ code: 'invalid_json', message: 'not json' }
	]);
	assert.deepEqual(grouped, {
		'/game/slug': ['game.slug is required', 'bad slug']
	});
});
