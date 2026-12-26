export interface Merged<Values, Field> {
	/** For the form: what the user typed, and the current value where they changed nothing. */
	values: Values;
	/** Changed by both, differently: the form keeps what the user typed. */
	kept: Field[];
	/** Changed elsewhere only: the form shows the current value now. */
	taken: Field[];
	/** The entry is stored just as it was typed: an earlier attempt arrived without its answer. */
	same: boolean;
}

/**
 * After a version conflict: `base` is what the form started with, `typed` what is in it, `current` the entry as it is
 * now. Nothing typed is dropped, and nothing changed elsewhere is overwritten without being named. `fields`: what is compared and
 * named, each with its inputs; `canonical`: such a field as text, the same for the same meaning.
 */
export function mergeFields<Values extends object, Field extends string>(
	fields: Record<Field, readonly (keyof Values)[]>,
	canonical: (field: Field, form: Values) => string,
	base: Values,
	typed: Values,
	current: Values
): Merged<Values, Field> {
	const values = { ...typed };
	const merged: Merged<Values, Field> = { values, kept: [], taken: [], same: true };
	for (const field of Object.keys(fields) as Field[]) {
		const now = canonical(field, current);
		const mine = canonical(field, typed);
		if (mine === now) continue;
		merged.same = false;
		if (mine === canonical(field, base)) {
			for (const part of fields[field]) values[part] = current[part];
			merged.taken.push(field);
		} else if (canonical(field, base) !== now) {
			merged.kept.push(field);
		}
	}
	return merged;
}
