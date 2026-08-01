import { describe, expect, it } from 'vitest';

// Proves the npm/vitest test harness runs end to end. Later tasks replace
// this with real provider tests as they add TypeScript source under src/lib.
describe('test harness', () => {
	it('runs', () => {
		expect(1 + 1).toBe(2);
	});
});
