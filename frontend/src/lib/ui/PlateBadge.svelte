<script lang="ts" module>
	/** What a badge shows of a vehicle's plates. */
	export interface PlateSummary {
		plate: string;
		/** How many plates the vehicle has besides this one. */
		more: number;
		/** Read once instead of the badge: "Plate ZH 123 456, 2 more". */
		label: string;
	}
</script>

<script lang="ts">
	interface Props {
		plate: string;
		more?: number;
		/** For screen readers. Left out where the text around it says already that it is a plate. */
		label?: string;
		large?: boolean;
		/** On an accent surface instead of a card. */
		onHero?: boolean;
		/** Several lines instead of an ellipsis: where the whole plate has to be readable. */
		whole?: boolean;
	}

	let { plate, more = 0, label, large = false, onHero = false, whole = false }: Props = $props();
</script>

<span class={['plate', large && 'large', onHero && 'on-hero']}>
	{#if label}<span class="visually-hidden">{label}</span>{/if}
	<span class={['badge', whole && 'whole']} aria-hidden={label ? 'true' : undefined}>{plate}</span>
	{#if more > 0}<span class="more" aria-hidden={label ? 'true' : undefined}>+{more}</span>{/if}
</span>

<style>
	.plate {
		position: relative;
		display: inline-flex;
		align-items: center;
		gap: 0.375rem;
		min-width: 0;
		max-width: 100%;
		font-size: var(--text-footnote);
	}
	/* White rim, dark line inside it: the badge stands out on light and on dark surfaces. */
	.badge {
		min-width: 0;
		padding: 0.125rem 0.4375rem;
		border-radius: 0.25rem;
		background: var(--plate-bg);
		color: var(--plate-text);
		box-shadow:
			inset 0 0 0 1px var(--plate-bg),
			inset 0 0 0 2.25px var(--plate-text),
			var(--shadow-plate);
		font-family: var(--font-plate);
		font-weight: 700;
		font-variant-numeric: tabular-nums;
		line-height: 1.3;
		letter-spacing: 0.04em;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.whole {
		white-space: normal;
		overflow-wrap: anywhere;
	}
	.more {
		flex: none;
		font-weight: 600;
		color: var(--text-secondary);
	}
	.large {
		font-size: var(--text-body);
	}
	.large .badge {
		padding: 0.1875rem 0.625rem;
		border-radius: 0.375rem;
	}
	.on-hero .more {
		color: var(--on-hero-secondary);
	}
</style>
