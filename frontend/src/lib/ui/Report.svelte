<script lang="ts">
	import type { Report } from '#lib/toast.svelte.ts';
	import { comeIn, goOut } from '#lib/motion/index.ts';
	import Icon from './Icon.svelte';

	interface Props {
		report: Report | null;
		closeLabel: string;
		onclose: () => void;
	}

	let { report, closeLabel, onclose }: Props = $props();

	const id = $props.id();

	let box = $state<HTMLElement>();
	const there = $derived(report !== null);
	// Before it is taken out of the page.
	$effect.pre(() => {
		if (!there && box) goOut(box, 'report');
	});
	$effect(() => {
		if (there && box) comeIn(box, 'report');
	});

	/** What was clicked goes with the report. */
	function close(run?: () => void | Promise<void>) {
		const shown = report;
		onclose();
		if (run) void run();
		shown?.onclosed?.();
	}
</script>

<!-- An alert is announced at once when it appears. -->
{#if report}
	<div role="alert">
		<section bind:this={box} class="report" aria-labelledby="{id}-title">
			<div class="head">
				<Icon name="alert" size={20} weight={2.2} />
				<h2 id="{id}-title">{report.title}</h2>
				<button type="button" class="close give" aria-label={closeLabel} onclick={() => close()}>
					<Icon name="close" size={18} weight={2.6} />
				</button>
			</div>
			<ul>
				{#each report.lines as line, index (index)}
					<li>
						<Icon name={line.icon} size={20} weight={2.2} />
						<div class="what">
							<h3>{line.title}</h3>
							<p>{line.text}</p>
						</div>
						{#if line.action}
							<button type="button" class="action give" onclick={() => close(line.action?.run)}>
								{#if line.action.icon}<Icon name={line.action.icon} size={18} weight={2.4} />{/if}
								{line.action.label}
							</button>
						{/if}
					</li>
				{/each}
			</ul>
		</section>
	</div>
{/if}

<style>
	.report {
		max-height: 60vh;
		overflow-y: auto;
		padding: var(--space-1) var(--space-2) var(--space-1) var(--space-4);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--text);
		box-shadow: var(--shadow-sheet);
	}
	.head,
	li {
		display: flex;
		align-items: center;
		gap: var(--space-3);
	}
	h2 {
		flex: 1;
		min-width: 0;
		font-size: var(--text-body);
		overflow-wrap: anywhere;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		flex-wrap: wrap;
		align-items: flex-start;
		padding-block: var(--space-3);
		border-top: 1px solid var(--separator);
	}
	.what {
		flex: 1 1 14rem;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	h3 {
		margin: 0;
		font-size: var(--text-callout);
	}
	p {
		color: var(--text-secondary);
		font-size: var(--text-callout);
	}
	button {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: var(--space-2);
		min-width: var(--tap);
		min-height: var(--tap);
		padding: 0 var(--space-3);
		border: 0;
		border-radius: var(--radius-pill);
		background: transparent;
		color: var(--accent-text);
		font-weight: 700;
		cursor: pointer;
	}
	.action {
		margin-block: -0.5rem;
		margin-inline-start: auto;
	}
	.close {
		flex: none;
		padding: 0;
		color: var(--text-secondary);
	}
	button:active {
		opacity: 0.7;
	}
</style>
