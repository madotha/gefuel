/** `X.Y.Z` as numbers. A version in preparation (`0.6.0-dev`) counts as the release it becomes, as on the server. */
function numbers(version: string): [number, number, number] | null {
	const match = /^(\d{1,5})\.(\d{1,5})\.(\d{1,5})(?:[-+].*)?$/.exec(version);
	return match && [Number(match[1]), Number(match[2]), Number(match[3])];
}

/** Whether release `a` is newer than `b`. What is no version is newer than nothing, and nothing is newer than it. */
export function isNewer(a: string, b: string): boolean {
	const [left, right] = [numbers(a), numbers(b)];
	if (left === null || right === null) return false;
	const at = left.findIndex((part, index) => part !== right[index]);
	return at !== -1 && left[at] > right[at];
}

/** A version that is not released yet. */
export const inPreparation = (version: string): boolean => !/^\d+\.\d+\.\d+$/.test(version);
