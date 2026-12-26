import type { CostCategory, CostGroup } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import type { IconName } from '#lib/ui/icons.ts';

/** The kinds of costs in the order of the form; the server has the same list and knows the group of each (`costs.rs`). */
const categories: Record<CostCategory, { name: () => string; icon: IconName }> = {
	service: { name: m.cost_kind_service, icon: 'wrench' },
	repair: { name: m.cost_kind_repair, icon: 'wrench' },
	tyres: { name: m.cost_kind_tyres, icon: 'tyre' },
	part: { name: m.cost_kind_part, icon: 'box' },
	inspection: { name: m.cost_kind_inspection, icon: 'shield' },
	insurance: { name: m.cost_kind_insurance, icon: 'document' },
	tax: { name: m.cost_kind_tax, icon: 'document' },
	toll: { name: m.cost_kind_toll, icon: 'route' },
	parking: { name: m.cost_kind_parking, icon: 'parking' },
	wash: { name: m.cost_kind_wash, icon: 'drop' },
	finance: { name: m.cost_kind_finance, icon: 'document' },
	membership: { name: m.cost_kind_membership, icon: 'users' },
	fine: { name: m.cost_kind_fine, icon: 'alert' },
	other: { name: m.cost_kind_other, icon: 'coin' }
};

export const categoryKeys = Object.keys(categories) as CostCategory[];

/** One that this app does not know yet (the server is newer) is "other". */
const of = (category: string) => categories[category as CostCategory] ?? categories.other;
export const categoryName = (category: string): string => of(category).name();
export const categoryIcon = (category: string): IconName => of(category).icon;

export const hasWarranty = (category: string): boolean =>
	category === 'part' || category === 'tyres';

const groups: Record<CostGroup, () => string> = {
	upkeep: m.cost_group_upkeep,
	fixed: m.cost_group_fixed,
	on_the_road: m.cost_group_road,
	other: m.cost_group_other
};
export const groupName = (group: CostGroup): string => (groups[group] ?? groups.other)();

// ---- The kind used last stands first ----

const KEY = 'gefuel.cost-kind';

/** The kinds as the form offers them: the last one used on this device first. */
export function offeredKinds(): CostCategory[] {
	let last: string | null = null;
	try {
		last = localStorage.getItem(KEY);
	} catch {
		// The usual order then.
	}
	const first = categoryKeys.filter((key) => key === last);
	return [...first, ...categoryKeys.filter((key) => key !== last)];
}

export function rememberKind(category: CostCategory): void {
	try {
		localStorage.setItem(KEY, category);
	} catch {
		// Nothing depends on it.
	}
}
