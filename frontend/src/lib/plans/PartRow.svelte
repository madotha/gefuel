<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Cost } from '#lib/api/client.ts';
	import { amountOf, costTitle } from '#lib/costs/answers.ts';
	import { categoryIcon } from '#lib/costs/categories.ts';
	import { warrantyText } from '#lib/costs/texts.ts';
	import { refOf } from '#lib/history/entry.ts';
	import { formatDate } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell } from '#lib/ui/index.ts';

	/** A part, tyres, or something else with a warranty: a cost, shown by what matters later. */
	interface Props {
		part: Cost;
		/** Little room: only what it is, and how long the warranty lasts. */
		short?: boolean;
	}

	let { part, short = false }: Props = $props();

	const warranty = $derived(warrantyText(part));
</script>

<Cell
	icon={categoryIcon(part.category)}
	tinted
	label={costTitle(part)}
	hint={[
		warranty ? m.part_warranty({ until: warranty }) : '',
		short ? '' : part.vendor,
		short && warranty ? '' : formatDate(part.local_date),
		part.amount && !short ? amountOf(part) : ''
	]
		.filter(Boolean)
		.join(' · ')}
	href={resolve('/history/[id]', { id: refOf(part) })}
/>
