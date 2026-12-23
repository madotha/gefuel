<script lang="ts">
	import { BATCH_MAX } from '#lib/api/client.ts';
	import { currencyDecimals } from '#lib/currency.ts';
	import { formatDecimals, regionLocale } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Icon } from '#lib/ui/index.ts';
	import { batch } from './batch.svelte.ts';
	import { progressText } from './report.ts';
	import { selection } from './selection.svelte.ts';
	import { sumsOf } from './selection.ts';
	import { formatLitres } from './stops.ts';

	/** What is ticked in the table, and what can be done with it. A toolbar: one tab stop, the arrow keys inside. */
	interface Props {
		/** The vehicle's. */
		currency: string;
		/** Else the bar says why there is only the export. */
		writable: boolean;
		offline: boolean;
		onstation: () => void;
		oncsv: () => void;
		ondelete: () => void;
		onend: () => void;
	}

	let { currency, writable, offline, onstation, oncsv, ondelete, onend }: Props = $props();

	const sums = $derived(sumsOf(selection.stops, currency));
	const count = $derived(String(sums.count));
	const busy = $derived(batch.running !== null);
	const text = $derived.by(() => {
		const running = batch.running;
		// One part is over at once; a number that stands still says nothing.
		if (running && running.action !== 'restore' && running.total > BATCH_MAX && !batch.question)
			return progressText(running.action, running.count, running.total);
		const converted = new Intl.ListFormat(regionLocale(), { type: 'conjunction' }).format(
			sums.converted
		);
		return [
			`${formatLitres(sums.litres)} ${m.unit_litre()}`,
			`${formatDecimals(sums.paid, currencyDecimals(currency))} ${currency}`,
			converted && m.select_converted({ currencies: converted })
		]
			.filter(Boolean)
			.join(' · ');
	});

	let toolbar = $state<HTMLElement>();
	/** The button that Tab reaches. */
	let at = $state(0);
	const buttons = () => [...(toolbar?.querySelectorAll<HTMLButtonElement>('button') ?? [])];
	const actions = $derived([
		...(writable && !offline
			? [
					{ icon: 'pin', text: m.select_station({ count }), run: onstation } as const,
					{
						icon: 'share',
						text: m.select_csv({ count }),
						run: oncsv
					} as const,
					{ icon: 'trash', text: m.select_delete({ count }), run: ondelete } as const
				]
			: offline
				? []
				: [
						{
							icon: 'share',
							text: m.select_csv({ count }),
							run: oncsv
						} as const
					]),
		{ icon: 'close', text: m.select_end(), run: onend } as const
	]);
	const reached = $derived(Math.min(at, actions.length - 1));

	function keys(event: KeyboardEvent) {
		if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
		const last = actions.length - 1;
		const to = {
			ArrowRight: reached === last ? 0 : reached + 1,
			ArrowLeft: reached === 0 ? last : reached - 1,
			Home: 0,
			End: last
		}[event.key];
		if (to === undefined) return;
		event.preventDefault();
		at = to;
		buttons()[to]?.focus();
	}

	/** The end of the page and the messages keep clear of the bar, however many lines it has. */
	function room(bar: HTMLElement) {
		const root = document.documentElement;
		const size = new ResizeObserver(() =>
			root.style.setProperty('--bar-room', `${bar.offsetHeight + 12}px`)
		);
		size.observe(bar);
		return () => {
			size.disconnect();
			root.style.removeProperty('--bar-room');
		};
	}
</script>

<div class="glass glass-footer bar" {@attach room}>
	<div class="sums">
		<p class="count">{m.select_count({ count })}</p>
		<p class="text">{text}</p>
	</div>
	{#if offline || !writable}
		<p class="reason" id="selection-reason">
			<Icon name={offline ? 'cloud-off' : 'lock'} size={18} weight={2.2} />
			<span>{offline ? m.select_no_connection() : m.select_read_only()}</span>
		</p>
	{/if}
	<!-- The keys are for the buttons inside, one of which always has the focus. -->
	<!-- svelte-ignore a11y_interactive_supports_focus -->
	<div
		class="buttons"
		role="toolbar"
		aria-label={m.select_bar()}
		aria-describedby={offline || !writable ? 'selection-reason' : undefined}
		bind:this={toolbar}
		onkeydown={keys}
	>
		{#each actions as { icon, text: name, run }, index (icon)}
			<button
				type="button"
				tabindex={index === reached ? 0 : -1}
				aria-disabled={busy}
				onfocus={() => (at = index)}
				onclick={() => {
					if (!busy) run();
				}}
			>
				<Icon name={icon} size={20} weight={2.2} />
				<span class={{ 'visually-hidden': icon === 'close' }}>{name}</span>
				{#if icon === 'close'}<kbd aria-hidden="true">Esc</kbd>{/if}
			</button>
		{/each}
	</div>
</div>

<style>
	.bar {
		--focus: var(--on-hero);
		container-type: inline-size;
		position: fixed;
		inset: auto calc(var(--sheet-room) + var(--page-side)) 1.25rem
			calc(var(--nav-width) + var(--page-side));
		z-index: 9;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: flex-end;
		gap: var(--space-2) var(--space-4);
		max-width: 70rem;
		margin-inline: auto;
		padding: 0.75rem 0.875rem 0.75rem 1.25rem;
		border: 1px solid var(--edge-footer);
		border-radius: 1.375rem;
		color: var(--on-hero);
		box-shadow: var(--shadow-footer);
	}
	.sums {
		flex: 1 1 13rem;
		min-width: 0;
		font-variant-numeric: tabular-nums;
		overflow-wrap: anywhere;
	}
	.count {
		font-weight: 700;
	}
	.text {
		color: var(--on-hero-secondary);
		font-size: var(--text-callout);
	}
	.reason {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-width: 0;
		font-size: var(--text-callout);
		font-weight: 600;
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	button {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-width: var(--tap);
		min-height: var(--tap);
		padding: 0 0.875rem;
		border: 1px solid var(--hero-edge);
		border-radius: var(--radius-button);
		background: transparent;
		color: inherit;
		font-size: var(--text-callout);
		font-weight: 700;
		cursor: pointer;
	}
	button:hover {
		background: var(--hero-slot);
	}
	button[aria-disabled='true'] {
		opacity: 0.5;
		cursor: not-allowed;
	}
	kbd {
		padding: 0.125rem 0.375rem;
		border-radius: 0.375rem;
		background: var(--hero-slot);
		font: inherit;
		font-size: var(--text-caption);
	}
	/* Beside a sheet in a narrow window all buttons stay on one line. */
	@container (max-width: 40rem) {
		kbd {
			display: none;
		}
	}
</style>
